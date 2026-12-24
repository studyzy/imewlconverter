//! GUI 二进制入口（任务 6.6）：有命令行参数时委托共享 CLI 运行器并透传退出码，
//! 无参数或 Windows 无法附着父进程控制台时进入 Slint 事件循环。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use imewl_gui::worker::SaveDialogRequest;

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
    // 最近一次成功转换的导出字节，供「保存」对话框写出。
    let last_output: Arc<Mutex<Option<SaveDialogRequest>>> = Arc::new(Mutex::new(None));
    {
        let weak = window.as_weak();
        let state = Arc::clone(&state);
        let settings = Arc::clone(&settings);
        let config = Arc::clone(&config);
        let worker_slot = Arc::clone(&worker_slot);
        let last_output = Arc::clone(&last_output);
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
                        let last_output = Arc::clone(&last_output);
                        let _ = spawn_event_dispatch(receiver, move |event| {
                            let mut ws = WorkerState::new();
                            ws.apply(event);
                            let save_request = ws.save_dialog.clone();
                            let finished = ws.progress_percent == 100 && !ws.converting;
                            let mut app = state_event.lock().unwrap();
                            app.converting = ws.converting;
                            app.progress_percent = ws.progress_percent;
                            app.status = ws.status.clone();
                            app.preview = ws.preview.clone();
                            if let Some(window) = weak_event.upgrade() {
                                ui::push_state(&window, &app);
                                drop(app);
                                if finished && let Some(request) = save_request {
                                    *last_output.lock().unwrap() = Some(request.clone());
                                    show_save_dialog(&window, &state_event, &request);
                                }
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

    // 取消按钮：通知工作线程取消
    {
        let worker_slot = Arc::clone(&worker_slot);
        window.on_cancel_requested(move || {
            if let Some(worker) = worker_slot.lock().unwrap().as_ref() {
                worker.cancel();
            }
        });
    }

    // 菜单动作与弹窗文本
    {
        let weak = window.as_weak();
        let state = Arc::clone(&state);
        let settings = Arc::clone(&settings);
        window.on_menu_action(move |action: slint::SharedString| {
            let id = action.as_str().to_string();
            let mut open = None;
            match id.as_str() {
                "show-less" => {
                    state.lock().unwrap().show_less = !state.lock().unwrap().show_less;
                }
                "direct-export" => {
                    state.lock().unwrap().direct_export = !state.lock().unwrap().direct_export;
                }
                "stream-export" => {
                    state.lock().unwrap().stream_export = !state.lock().unwrap().stream_export;
                }
                "merge-output" => {
                    state.lock().unwrap().merge_output = !state.lock().unwrap().merge_output;
                }
                "about" => {
                    open = Some((about::about_text(), Dialog::About));
                }
                "help" => {
                    open = Some((about::help_text(), Dialog::Help));
                }
                "donate" => {
                    open = Some((about::DONATE_INFO.to_string(), Dialog::Donate));
                }
                "website" => {
                    let _ = open_url(about::WEBSITE_URL);
                }
                "chinese-convert" => {
                    open = Some(("".to_string(), Dialog::Chinese));
                }
                "rank-generate" => {
                    open = Some(("".to_string(), Dialog::Rank));
                }
                "split-file" => {
                    open = Some(("".to_string(), Dialog::Split));
                }
                "merge-wl" => {
                    open = Some(("".to_string(), Dialog::Merge));
                }
                "filter-config" => {
                    let filter = settings.lock().unwrap().filter.clone();
                    if let Some(window) = weak.upgrade() {
                        push_filter(&window, &filter);
                        window.set_filter_visible(true);
                    }
                }
                _ => {}
            }
            if let Some(window) = weak.upgrade() {
                ui::push_state(&window, &state.lock().unwrap());
                if let Some((text, kind)) = open {
                    match kind {
                        Dialog::About => {
                            window.set_about_text(text.into());
                            window.set_about_visible(true);
                        }
                        Dialog::Help => {
                            window.set_help_text(text.into());
                            window.set_help_visible(true);
                        }
                        Dialog::Donate => {
                            window.set_donate_text(text.into());
                            window.set_donate_visible(true);
                        }
                        Dialog::Chinese => {
                            let index = settings.lock().unwrap().chinese_conversion_index();
                            window.set_chinese_index(index);
                            window.set_chinese_visible(true);
                        }
                        Dialog::Rank => {
                            push_rank(&window, &settings.lock().unwrap());
                            window.set_rank_visible(true);
                        }
                        Dialog::Split => {
                            window.set_split_visible(true);
                        }
                        Dialog::Merge => {
                            window.set_merge_visible(true);
                        }
                    }
                }
            }
        });
    }

    // 弹窗关闭
    {
        let weak = window.as_weak();
        window.on_dialog_closed(move || {
            if let Some(window) = weak.upgrade() {
                window.set_about_visible(false);
                window.set_help_visible(false);
                window.set_donate_visible(false);
                window.set_dialog_visible(false);
                window.set_chinese_visible(false);
                window.set_rank_visible(false);
                window.set_split_visible(false);
                window.set_merge_visible(false);
            }
        });
    }

    // 词条过滤对话框：确认时读取界面值写入 GuiSettings.filter 并落盘
    {
        let weak = window.as_weak();
        let settings = Arc::clone(&settings);
        window.on_filter_accepted(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let filter = collect_filter(&window);
            {
                let mut s = settings.lock().unwrap();
                s.filter = filter;
                let _ = s.save();
            }
            window.set_filter_visible(false);
        });
    }
    {
        let weak = window.as_weak();
        window.on_filter_cancelled(move || {
            if let Some(window) = weak.upgrade() {
                window.set_filter_visible(false);
            }
        });
    }

    // 简繁体转换设置：确认时写入 GuiSettings.chinese_conversion 并落盘
    {
        let weak = window.as_weak();
        let settings = Arc::clone(&settings);
        window.on_chinese_accepted(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let index = window.get_chinese_index();
            {
                let mut s = settings.lock().unwrap();
                s.set_chinese_conversion_index(index);
                let _ = s.save();
            }
            window.set_chinese_visible(false);
        });
    }
    {
        let weak = window.as_weak();
        window.on_chinese_cancelled(move || {
            if let Some(window) = weak.upgrade() {
                window.set_chinese_visible(false);
            }
        });
    }

    // 词频生成设置：确认时写入 GuiSettings.rank/llm 并落盘
    {
        let weak = window.as_weak();
        let settings = Arc::clone(&settings);
        window.on_rank_accepted(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            {
                let mut s = settings.lock().unwrap();
                s.rank.mode = imewl_gui::settings::RankMode::from_index(window.get_rank_mode());
                s.rank.fixed_rank = window
                    .get_fixed_rank()
                    .to_string()
                    .trim()
                    .parse()
                    .unwrap_or(s.rank.fixed_rank);
                s.rank.force_overwrite = window.get_force_overwrite();
                s.llm.endpoint = window.get_llm_endpoint().to_string();
                s.llm.model = window.get_llm_model().to_string();
                s.llm
                    .update_api_key_from_dialog(window.get_llm_api_key().as_str());
                let _ = s.save();
            }
            window.set_rank_visible(false);
        });
    }
    {
        let weak = window.as_weak();
        window.on_rank_cancelled(move || {
            if let Some(window) = weak.upgrade() {
                window.set_rank_visible(false);
            }
        });
    }

    // 文件分割：选择源文件、执行、关闭
    let split_source: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
    {
        let weak = window.as_weak();
        let split_source = Arc::clone(&split_source);
        window.on_split_source_chosen(move || {
            if let Some(file) = rfd::FileDialog::new().pick_file() {
                *split_source.lock().unwrap() = Some(file);
                if let Some(window) = weak.upgrade() {
                    window.set_has_split_source(true);
                }
            }
        });
    }
    {
        let weak = window.as_weak();
        let state = Arc::clone(&state);
        let split_source = Arc::clone(&split_source);
        window.on_split_accepted(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let source = split_source.lock().unwrap().clone();
            let kind = window.get_split_kind();
            let value = window.get_split_value().to_string();
            let kind = match kind {
                1 => imewl_gui::tools_ui::SplitKind::BySize,
                2 => imewl_gui::tools_ui::SplitKind::ByLength,
                _ => imewl_gui::tools_ui::SplitKind::ByLine,
            };
            let mut tool = imewl_gui::tools_ui::SplitToolState::new();
            if let Some(path) = source {
                tool.select_source(path);
            }
            tool.kind = kind;
            tool.value = value.trim().parse().unwrap_or(1);
            let message = match tool.run() {
                Ok(outcome) => format!("拆分完成，生成 {} 个分片", outcome.shards.len()),
                Err(error) => error.to_string(),
            };
            window.set_split_visible(false);
            let mut app = state.lock().unwrap();
            app.status = message;
            ui::push_state(&window, &app);
        });
    }
    {
        let weak = window.as_weak();
        window.on_split_cancelled(move || {
            if let Some(window) = weak.upgrade() {
                window.set_split_visible(false);
            }
        });
    }

    // 词库合并：选择主/附加/输出，执行合并
    let merge_state: Arc<Mutex<imewl_gui::tools_ui::MergeToolState>> =
        Arc::new(Mutex::new(imewl_gui::tools_ui::MergeToolState::new()));
    {
        let merge_state = Arc::clone(&merge_state);
        window.on_merge_main_chosen(move || {
            if let Some(file) = rfd::FileDialog::new().pick_file() {
                merge_state.lock().unwrap().select_main(file);
            }
        });
    }
    {
        let merge_state = Arc::clone(&merge_state);
        window.on_merge_additional_chosen(move || {
            if let Some(files) = rfd::FileDialog::new().pick_files() {
                merge_state.lock().unwrap().add_additional(files);
            }
        });
    }
    {
        let merge_state = Arc::clone(&merge_state);
        window.on_merge_output_chosen(move || {
            if let Some(file) = rfd::FileDialog::new().save_file() {
                merge_state.lock().unwrap().select_output(file);
            }
        });
    }
    {
        let weak = window.as_weak();
        let state = Arc::clone(&state);
        let merge_state = Arc::clone(&merge_state);
        window.on_merge_accepted(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let message = {
                let mut tool = merge_state.lock().unwrap();
                tool.sort_by_code = window.get_merge_sort_by_code();
                match tool.run() {
                    Ok(outcome) => format!("合并完成，共 {} 条词条", outcome.entry_count),
                    Err(error) => error.to_string(),
                }
            };
            window.set_merge_visible(false);
            let mut app = state.lock().unwrap();
            app.status = message;
            ui::push_state(&window, &app);
        });
    }
    {
        let weak = window.as_weak();
        window.on_merge_cancelled(move || {
            if let Some(window) = weak.upgrade() {
                window.set_merge_visible(false);
            }
        });
    }

    // 首次填充弹窗文本
    {
        let filter = settings.lock().unwrap().filter.clone();
        push_filter(&window, &filter);
    }
    window.set_about_text(about::about_text().into());
    window.set_help_text(about::help_text().into());
    window.set_donate_text(about::DONATE_INFO.into());

    window.run().expect("运行主窗口失败");
}

fn push_rank(window: &MainWindow, settings: &GuiSettings) {
    window.set_rank_mode(settings.rank.mode.index());
    window.set_fixed_rank(settings.rank.fixed_rank.to_string().into());
    window.set_force_overwrite(settings.rank.force_overwrite);
    window.set_llm_endpoint(settings.llm.endpoint.clone().into());
    window.set_llm_model(settings.llm.model.clone().into());
    window.set_llm_api_key(settings.llm.masked_key().into());
}

fn push_filter(window: &MainWindow, filter: &imewl_core::options::FilterConfig) {
    window.set_no_filter(filter.no_filter);
    window.set_word_length_from(filter.word_length_from);
    window.set_word_length_to(filter.word_length_to);
    window.set_word_rank_from(filter.word_rank_from);
    window.set_word_rank_to(filter.word_rank_to);
    window.set_word_rank_percentage(filter.word_rank_percentage);
    window.set_ignore_english(filter.ignore_english);
    window.set_ignore_number(filter.ignore_number);
    window.set_ignore_space(filter.ignore_space);
    window.set_ignore_punctuation(filter.ignore_punctuation);
    window.set_ignore_no_alphabet_code(filter.ignore_no_alphabet_code);
    window.set_ignore_first_cjk(filter.ignore_first_cjk);
    window.set_replace_english(filter.replace_english);
    window.set_replace_number(filter.replace_number);
    window.set_replace_space(filter.replace_space);
    window.set_replace_punctuation(filter.replace_punctuation);
}

fn collect_filter(window: &MainWindow) -> imewl_core::options::FilterConfig {
    imewl_core::options::FilterConfig {
        no_filter: window.get_no_filter(),
        word_length_from: window.get_word_length_from(),
        word_length_to: window.get_word_length_to(),
        word_rank_from: window.get_word_rank_from(),
        word_rank_to: window.get_word_rank_to(),
        word_rank_percentage: window.get_word_rank_percentage(),
        ignore_english: window.get_ignore_english(),
        ignore_number: window.get_ignore_number(),
        ignore_space: window.get_ignore_space(),
        ignore_punctuation: window.get_ignore_punctuation(),
        ignore_no_alphabet_code: window.get_ignore_no_alphabet_code(),
        ignore_first_cjk: window.get_ignore_first_cjk(),
        replace_english: window.get_replace_english(),
        replace_number: window.get_replace_number(),
        replace_space: window.get_replace_space(),
        replace_punctuation: window.get_replace_punctuation(),
    }
}

enum Dialog {
    About,
    Help,
    Donate,
    Chinese,
    Rank,
    Split,
    Merge,
}

/// 用平台默认方式打开 URL（macOS/Linux/Windows 均支持）。
fn open_url(url: &str) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(url)
            .spawn()
            .map(|_| ())
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map(|_| ())
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", url])
            .spawn()
            .map(|_| ())
    }
}

/// 转换完成后弹出保存对话框并写出导出字节。
fn show_save_dialog(
    window: &MainWindow,
    state: &Arc<Mutex<AppState>>,
    request: &SaveDialogRequest,
) {
    let suggested = request.suggested_name.clone();
    let result = rfd::FileDialog::new().set_file_name(&suggested).save_file();
    let Some(path) = result else {
        return;
    };
    match request.save_to(&path) {
        Ok(()) => {
            let mut app = state.lock().unwrap();
            app.status = format!("保存成功，词库路径：{}", path.display());
            ui::push_state(window, &app);
        }
        Err(message) => {
            let mut app = state.lock().unwrap();
            app.status = message;
            ui::push_state(window, &app);
        }
    }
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
            let rank_generator = job.rank_generator.clone();
            let (importer, exporter) = format_instances(&request)?;
            let bindings = build_bindings(importer, exporter, &request);
            let pipeline = ConversionPipeline::new(bindings).with_rank_generator(rank_generator);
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
    let factory = ConversionRequestFactory::create(&params).map_err(|err| err.message)?;
    let mut request = factory.request;
    settings.apply_to(&mut params, &mut request);
    config.apply_to(&mut params, &mut request);
    let mut job = WorkerJob::new(request);
    job.direct_export = state.direct_export;
    job.show_less = state.show_less;
    job.rank_generator = settings.rank_generator();
    if let Some(export_id) = state.export_id() {
        if let Some(meta) = registry::find(export_id)
            && let Some(info) = meta.info(Direction::Export)
        {
            job.extension = Some(info.extension.to_string());
            job.is_binary = info.is_binary;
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

type FormatInstancePair = (Arc<dyn FormatImporter>, Arc<dyn FormatExporter>);

fn format_instances(request: &ConversionRequest) -> Result<FormatInstancePair, String> {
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
