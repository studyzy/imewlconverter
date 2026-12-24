//! GUI 二进制入口（任务 6.6）：有命令行参数时委托共享 CLI 运行器并透传退出码，
//! 无参数或 Windows 无法附着父进程控制台时进入 Slint 事件循环。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use imewl_app::request_factory::{ConversionRequestFactory, RequestParams};
use imewl_core::formats::{ExportOutcome, FormatExporter, FormatImporter, ImportOutcome};
use imewl_core::model::WordEntry;
use imewl_core::options::{ExportOptions, ImportOptions};
use imewl_core::pipeline::{
    ConversionPipeline, DirectoryExportFn, DirectoryImportFn, FormatBindings, IsDirectoryFn,
};
use imewl_core::request::ConversionRequest;
use imewl_formats::detection::FormatDetectionService;
use imewl_formats::registry::{self, Direction};
use imewl_formats::text_encoding;
use imewl_formats::{
    binary_formats, extra_binary_formats, extra_windows_formats, special_formats, text_formats,
    wetype,
};
use slint::{ComponentHandle, DataTransfer};
use tokio_util::sync::CancellationToken;

use imewl_gui::about::{self, LaunchMode};
use imewl_gui::app_state::{AppState, OutputTarget};
use imewl_gui::config_dialogs::FormatEncodingConfig;
use imewl_gui::settings::GuiSettings;
use imewl_gui::ui::{self, MainWindow};
use imewl_gui::worker::{
    CancelSignal, ConversionBackend, ConvertFuture, Worker, WorkerJob, WorkerState,
    spawn_event_dispatch,
};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match about::launch_mode(args.iter().cloned(), about::attach_parent_console) {
        LaunchMode::Cli => {
            let code = imewl_app::runner::run(|args, progress| {
                imewl_app::assembly::convert(args, progress)
            });
            std::process::exit(code);
        }
        LaunchMode::Gui => run_gui(),
    }
}

fn run_gui() {
    let window = MainWindow::new().expect("创建主窗口失败");
    let state = Arc::new(Mutex::new(AppState::new()));
    let settings = Arc::new(Mutex::new(GuiSettings::load().unwrap_or_default()));
    let config = Arc::new(Mutex::new(FormatEncodingConfig::default()));

    {
        let app = state.lock().unwrap();
        ui::push_state(&window, &app);
    }

    {
        let weak = window.as_weak();
        let state = Arc::clone(&state);
        window.on_import_index_changed(move |index| {
            state.lock().unwrap().set_import_combo_index(index);
            if let Some(window) = weak.upgrade() {
                ui::push_state(&window, &state.lock().unwrap());
            }
        });
    }
    {
        let weak = window.as_weak();
        let state = Arc::clone(&state);
        window.on_export_index_changed(move |index| {
            state.lock().unwrap().set_export_combo_index(index);
            if let Some(window) = weak.upgrade() {
                ui::push_state(&window, &state.lock().unwrap());
            }
        });
    }
    {
        let weak = window.as_weak();
        let state = Arc::clone(&state);
        window.on_shuangpin_index_changed(move |index| {
            state.lock().unwrap().shuangpin_index = usize::try_from(index).unwrap_or(0);
            if let Some(window) = weak.upgrade() {
                ui::push_state(&window, &state.lock().unwrap());
            }
        });
    }

    {
        let weak = window.as_weak();
        let state = Arc::clone(&state);
        window.on_choose_files(move || {
            if let Some(files) = rfd::FileDialog::new().pick_files() {
                let detected = detect_first_file(&files);
                {
                    let mut app = state.lock().unwrap();
                    app.set_files(files);
                    app.apply_detection(detected.as_deref());
                }
                if let Some(window) = weak.upgrade() {
                    ui::push_state(&window, &state.lock().unwrap());
                }
            }
        });
    }

    {
        let weak = window.as_weak();
        let state = Arc::clone(&state);
        window.on_files_dropped(move |data: DataTransfer| {
            let paths: Vec<PathBuf> = data
                .file_paths()
                .map(|iter| iter.map(PathBuf::from).collect())
                .unwrap_or_default();
            if paths.is_empty() {
                return;
            }
            let detected = detect_first_file(&paths);
            {
                let mut app = state.lock().unwrap();
                app.set_files(paths);
                app.apply_detection(detected.as_deref());
            }
            if let Some(window) = weak.upgrade() {
                ui::push_state(&window, &state.lock().unwrap());
            }
        });
    }

    let worker_slot: Arc<Mutex<Option<Worker>>> = Arc::new(Mutex::new(None));
    {
        let weak = window.as_weak();
        let state = Arc::clone(&state);
        let settings = Arc::clone(&settings);
        let config = Arc::clone(&config);
        let worker_slot = Arc::clone(&worker_slot);
        window.on_convert_requested(move || {
            let job = {
                let app = state.lock().unwrap();
                if !app.can_convert() {
                    return;
                }
                build_job(&app, &settings.lock().unwrap(), &config.lock().unwrap())
            };
            let job = match job {
                Ok(job) => job,
                Err(message) => {
                    state.lock().unwrap().status = format!("转换失败：{message}");
                    if let Some(window) = weak.upgrade() {
                        ui::push_state(&window, &state.lock().unwrap());
                    }
                    return;
                }
            };
            {
                let mut app = state.lock().unwrap();
                app.converting = true;
                app.progress_percent = 0;
                app.status = imewl_gui::worker::CONVERTING_STATUS.to_string();
                app.preview.clear();
            }
            if let Some(window) = weak.upgrade() {
                ui::push_state(&window, &state.lock().unwrap());
            }
            match Worker::spawn(job, GuiBackend) {
                Ok(mut worker) => {
                    if let Some(receiver) = worker.take_events() {
                        let weak_event = weak.clone();
                        let state_event = Arc::clone(&state);
                        let _ = spawn_event_dispatch(receiver, move |event| {
                            let mut ws = WorkerState::new();
                            ws.apply(event);
                            let mut app = state_event.lock().unwrap();
                            app.converting = ws.converting;
                            app.progress_percent = ws.progress_percent;
                            app.status = ws.status.clone();
                            app.preview = ws.preview.clone();
                            if let Some(window) = weak_event.upgrade() {
                                ui::push_state(&window, &app);
                            }
                        });
                    }
                    *worker_slot.lock().unwrap() = Some(worker);
                }
                Err(err) => {
                    let mut app = state.lock().unwrap();
                    app.converting = false;
                    app.status = format!("转换失败：{err}");
                    if let Some(window) = weak.upgrade() {
                        ui::push_state(&window, &app);
                    }
                }
            }
        });
    }

    window.run().expect("运行主窗口失败");
}

fn detect_first_file(files: &[PathBuf]) -> Option<String> {
    if files.len() != 1 {
        return None;
    }
    let first = files.first()?;
    let bytes = std::fs::read(first).ok()?;
    let text = text_encoding::decode(&bytes, None).ok()?;
    FormatDetectionService::detect(first, &text).map(str::to_string)
}

struct GuiBackend;

impl ConversionBackend for GuiBackend {
    fn convert(
        &self,
        job: WorkerJob,
        _cancel: CancelSignal,
        progress: Arc<dyn imewl_core::pipeline::ProgressSink>,
    ) -> ConvertFuture {
        Box::pin(async move {
            let request = job.request;
            let (importer, exporter) = format_instances(&request)?;
            let bindings = build_bindings(importer, exporter, &request);
            let pipeline = ConversionPipeline::new(bindings);
            let token = CancellationToken::new();
            pipeline
                .execute(&request, Some(progress), token)
                .await
                .map_err(|err| err.to_string())
        })
    }
}

fn build_job(
    state: &AppState,
    settings: &GuiSettings,
    config: &FormatEncodingConfig,
) -> Result<WorkerJob, String> {
    let target = state.output_target();
    let base = default_output_path(state, target);
    let mut params: RequestParams = state.request_params(Some(base));
    params.stream_output = false;
    let factory = ConversionRequestFactory::create(&params).map_err(|err| err.message)?;
    let mut request = factory.request;
    settings.apply_to(&mut params, &mut request);
    config.apply_to(&mut params, &mut request);
    let mut job = WorkerJob::new(request);
    job.direct_export = state.direct_export;
    job.show_less = state.show_less;
    if let Some(export_id) = state.export_id() {
        if let Some(meta) = registry::find(export_id) {
            if let Some(info) = meta.info(Direction::Export) {
                job.extension = Some(info.extension.to_string());
                job.is_binary = info.is_binary;
            }
        }
        job.fixed_default_name =
            imewl_gui::worker::fixed_default_name(export_id).map(str::to_string);
    }
    Ok(job)
}

fn default_output_path(state: &AppState, _target: OutputTarget) -> String {
    let base = std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("转换结果");
    state.output_value(&base)
}

fn format_instances(
    request: &ConversionRequest,
) -> Result<(Arc<dyn FormatImporter>, Arc<dyn FormatExporter>), String> {
    let mut importers: HashMap<String, Arc<dyn FormatImporter>> = HashMap::new();
    for boxed in special_formats::importers()
        .into_iter()
        .chain(binary_formats::importers())
        .chain(extra_binary_formats::importers())
        .chain(extra_windows_formats::importers())
        .chain(text_formats::importers())
    {
        let id = boxed.id().to_string();
        importers.entry(id).or_insert_with(|| Arc::from(boxed));
    }
    let mut exporters: HashMap<String, Arc<dyn FormatExporter>> = HashMap::new();
    for boxed in special_formats::exporters()
        .into_iter()
        .chain(binary_formats::exporters())
        .chain(extra_binary_formats::exporters())
        .chain(extra_windows_formats::exporters())
        .chain(text_formats::exporters())
    {
        let id = boxed.id().to_string();
        exporters.entry(id).or_insert_with(|| Arc::from(boxed));
    }
    let importer = importers
        .remove(&request.input_format_id)
        .ok_or_else(|| format!("未知的格式: {}", request.input_format_id))?;
    let exporter = exporters
        .remove(&request.output_format_id)
        .ok_or_else(|| format!("未知的格式: {}", request.output_format_id))?;
    Ok((importer, exporter))
}

fn build_bindings(
    importer: Arc<dyn FormatImporter>,
    exporter: Arc<dyn FormatExporter>,
    request: &ConversionRequest,
) -> FormatBindings {
    let directory_check: Arc<IsDirectoryFn> =
        Arc::new(|id| registry::find(id).is_some_and(|meta| meta.is_directory));
    let directory_importer: Arc<DirectoryImportFn> =
        Arc::new(|path: &Path, options: &ImportOptions| {
            let outcome = wetype::import_from_dir(path, options)?;
            Ok(ImportOutcome {
                entries: outcome.entries,
            })
        });
    let directory_exporter: Arc<DirectoryExportFn> = Arc::new(
        |path: &Path, entries: &[WordEntry], options: &ExportOptions| {
            let outcome = wetype::export_to_dir(entries, path, options)?;
            Ok(ExportOutcome {
                entry_count: outcome.entry_count,
                bytes: Vec::new(),
            })
        },
    );
    let extension = registry::find(&request.output_format_id)
        .and_then(|meta| meta.info(Direction::Export))
        .map(|info| info.extension.to_string())
        .unwrap_or_else(|| ".txt".to_string());
    FormatBindings::new(importer, exporter)
        .with_directory_check(directory_check)
        .with_export_extension(extension)
        .with_directory_importer(directory_importer)
        .with_directory_exporter(directory_exporter)
}
