// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
// Windows 下按窗口子系统链接：双击只打开 GUI 不弹黑色控制台；带参数时由 AttachConsole 附着父控制台输出。
#![windows_subsystem = "windows"]
//! GUI 二进制入口：有参数时委托共享 CLI；无参数进入 Slint 事件循环。
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use imewl_gui::worker::{SaveDialogRequest, WorkerEvent, WorkerJob};

use imewl_app::request_factory::{ConversionRequestFactory, RequestParams};
use imewl_core::formats::{ExportOutcome, FormatExporter, FormatImporter, ImportOutcome};
use imewl_core::model::{ExistingDataMode, WordEntry};
use imewl_core::options::{ExportOptions, ImportOptions};
use imewl_core::pipeline::{
    ConversionPipeline, DirectoryExportFn, DirectoryImportFn, FormatBindings, IsDirectoryFn,
    TextDecodeFn,
};
use imewl_core::request::ConversionRequest;
use imewl_formats::detection::FormatDetectionService;
use imewl_formats::registry::{self, Direction};
use imewl_formats::text_encoding;
use imewl_formats::wetype;
use slint::{ComponentHandle, DataTransfer};
use tokio_util::sync::CancellationToken;

use imewl_gui::about::{self, LaunchMode};
use imewl_gui::app_state::AppState;
use imewl_gui::config_dialogs::{self, FormatEncodingConfig};
#[cfg(target_os = "macos")]
use imewl_gui::macos;
use imewl_gui::settings::{GuiSettings, RankMode};
use imewl_gui::ui::{self, MainWindow, Theme};
use imewl_gui::worker::{
    CancelSignal, ConversionBackend, ConvertFuture, Worker, WorkerState, spawn_event_dispatch,
};

// rfd 的 add_filter 接收不带 "*." 的扩展名（内部拼成 "*.{ext}"）；
// 传 "*.txt" 会生成 "*.*.txt"，"所有文件" 用 "*" 生成标准的 "*.*"。
const IMPORT_FILE_FILTERS: [(&str, &str); 11] = [
    ("文本文件", "txt"),
    ("细胞词库", "scel"),
    ("QQ分类词库", "qpyd"),
    ("百度分类词库", "bdict"),
    ("百度分类词库", "bcd"),
    ("搜狗备份词库", "bin"),
    ("紫光分类词库", "uwl"),
    ("微软拼音词库", "dat"),
    ("Gboard词库", "zip"),
    ("灵格斯词库", "ld2"),
    ("所有文件", "*"),
];

#[derive(Clone, Copy)]
enum MsgButtons {
    Ok,
    YesNo,
    YesNoCancel,
}
#[derive(Clone, Copy)]
enum MsgIcon {
    Info,
    Warning,
    Question,
    Error,
}

const IDCANCEL: i32 = 2;
const IDYES: i32 = 6;

#[cfg(windows)]
fn message_box_owned(
    owner: isize,
    text: &str,
    title: &str,
    buttons: MsgButtons,
    icon: MsgIcon,
) -> i32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW;
    let wide = |s: &str| {
        s.encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let b = match buttons {
        MsgButtons::Ok => 0x0,
        MsgButtons::YesNo => 0x4,
        MsgButtons::YesNoCancel => 0x3,
    };
    let i = match icon {
        MsgIcon::Info => 0x40,
        MsgIcon::Warning => 0x30,
        MsgIcon::Question => 0x20,
        MsgIcon::Error => 0x10,
    };
    unsafe {
        MessageBoxW(
            owner as *mut core::ffi::c_void,
            wide(text).as_ptr(),
            wide(title).as_ptr(),
            b | i,
        ) as i32
    }
}
#[cfg(not(windows))]
fn message_box_owned(
    _owner: isize,
    _text: &str,
    _title: &str,
    buttons: MsgButtons,
    _icon: MsgIcon,
) -> i32 {
    match buttons {
        MsgButtons::YesNo | MsgButtons::YesNoCancel => IDYES,
        _ => 1,
    }
}
fn message_box(text: &str, title: &str, buttons: MsgButtons, icon: MsgIcon) -> i32 {
    message_box_owned(0, text, title, buttons, icon)
}
/// 当前前台窗口句柄，作为系统 MessageBox 的 owner，保证弹窗位于主窗口之上并模态。
#[cfg(windows)]
fn foreground_window_handle() -> isize {
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() as isize }
}
#[cfg(not(windows))]
fn foreground_window_handle() -> isize {
    0
}

/// 把主窗口句柄包装成 raw-window-handle，供 rfd 文件对话框作为 owner（居中于主窗口并保持模态）。
#[cfg(windows)]
struct DialogParent(isize);
#[cfg(windows)]
impl raw_window_handle::HasWindowHandle for DialogParent {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        let hwnd = std::num::NonZeroIsize::new(self.0)
            .ok_or(raw_window_handle::HandleError::Unavailable)?;
        let handle = raw_window_handle::Win32WindowHandle::new(hwnd);
        // SAFETY: 句柄来自当前进程窗口，仅在 set_parent 读取其原始值期间使用。
        Ok(unsafe {
            raw_window_handle::WindowHandle::borrow_raw(raw_window_handle::RawWindowHandle::Win32(
                handle,
            ))
        })
    }
}
#[cfg(windows)]
impl raw_window_handle::HasDisplayHandle for DialogParent {
    fn display_handle(
        &self,
    ) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Err(raw_window_handle::HandleError::Unavailable)
    }
}

/// 主窗口作为 owner 的原生文件对话框。
fn native_file_dialog() -> rfd::FileDialog {
    let dlg = rfd::FileDialog::new();
    #[cfg(windows)]
    {
        let owner = foreground_window_handle();
        if owner != 0 {
            let parent = DialogParent(owner);
            return dlg.set_parent(&parent);
        }
    }
    dlg
}
fn show_info(t: &str, title: &str, icon: MsgIcon) {
    message_box(t, title, MsgButtons::Ok, icon);
}
fn show_status_msg(window: &MainWindow, state: &Arc<Mutex<AppState>>, text: &str, boxed: bool) {
    {
        state.lock().unwrap().status = text.to_string();
        ui::push_state(window, &state.lock().unwrap());
    }
    if boxed {
        show_info(text, "深蓝词库转换", MsgIcon::Info);
    }
}

#[derive(Clone)]
struct UiPrefs {
    rime_os: i32,
    pinyin_scheme: i32,
    phrase_preset: i32,
    phrase_format: String,
    self_code_type: i32,
    self_code_format: i32,
    self_encode_path: String,
    self_text_encoding: i32,
    self_include_code: bool,
    self_include_rank: bool,
    self_order_code: i32,
    self_order_hanzi: i32,
    self_order_rank: i32,
    self_split_before: bool,
    self_split_behind: bool,
    self_code_split: i32,
    self_field_split: i32,
    self_line_split: i32,
    self_code_format_text: String,
    keep_english: bool,
    keep_number: bool,
    keep_punctuation: bool,
    keep_english_alt: bool,
    keep_number_alt: bool,
    keep_punctuation_alt: bool,
    keep_space: bool,
    keep_space_alt: bool,
    full_width: bool,
    chs_number: bool,
    prefix_english: bool,
}
impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            rime_os: 0,
            pinyin_scheme: 0,
            phrase_preset: 0,
            phrase_format: "编码<排序位置>短语".into(),
            self_code_type: 0,
            self_code_format: 0,
            self_encode_path: String::new(),
            self_text_encoding: 1,
            self_include_code: true,
            self_include_rank: true,
            self_order_code: 1,
            self_order_hanzi: 2,
            self_order_rank: 3,
            self_split_before: false,
            self_split_behind: false,
            self_code_split: 3,
            self_field_split: 0,
            self_line_split: 0,
            self_code_format_text: String::new(),
            // 默认值对齐 CodeGenerationOptions::default()（经 *_in_code 映射后），刻意不取 .slint 的初始占位值，避免未改动选项时改变转换行为。
            keep_english: true,
            keep_number: true,
            keep_punctuation: false,
            keep_english_alt: false,
            keep_number_alt: false,
            keep_punctuation_alt: true,
            keep_space: false,
            keep_space_alt: true,
            full_width: false,
            chs_number: false,
            prefix_english: false,
        }
    }
}

#[derive(Clone, Default)]
struct JobFlags {
    dir_output: bool,
    merge_output: bool,
    stream_export: bool,
    direct_export: bool,
    export_name: String,
    extension: String,
    default_name: Option<String>,
    export_path: String,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match about::launch_mode(args.iter().cloned(), about::attach_parent_console) {
        LaunchMode::Cli => {
            about::fix_missing_console_std_handles();
            let code = imewl_app::runner::run(|args, progress| {
                imewl_app::assembly::convert(args, progress)
            });
            std::process::exit(code);
        }
        LaunchMode::Gui => run_gui(),
    }
}

fn push_config_dialog(
    window: &MainWindow,
    kind: &str,
    state: &AppState,
    config: &FormatEncodingConfig,
    prefs: &UiPrefs,
) {
    window.set_config_kind(kind.into());
    match kind {
        "rime" => {
            window.set_rime_code_index(config.rime.index());
            window.set_rime_os_index(prefs.rime_os);
        }
        "erbi" => {
            let ui = match config.erbi.index() {
                0 => 0,
                1 => 1,
                2 => 3,
                3 => 2,
                _ => 1,
            };
            window.set_erbi_code_index(ui);
        }
        "xiaoxiao" => {
            let ui = match config.xiaoxiao.index() {
                1 => 0,
                5 => 1,
                2 => 2,
                0 => 3,
                _ => 4,
            };
            window.set_xiaoxiao_code_index(ui);
        }
        "ld2" => {
            let ui = match config.ld2.encoding_index {
                2 => 0,
                1 => 1,
                5 => 2,
                4 => 3,
                6 => 4,
                3 => 5,
                7 => 6,
                _ => 1,
            };
            window.set_ld2_encoding_index(ui);
        }
        "pinyin" => {
            let ui = match state.shuangpin_index {
                0 => 0,
                3 => 1,
                1 => 2,
                4 => 3,
                2 => 4,
                6 => 5,
                7 => 6,
                8 => 7,
                9 => 8,
                5 => 9,
                _ => 0,
            };
            window.set_pinyin_scheme_index(ui);
        }
        "phrase" => {
            window.set_phrase_preset_index(config.phrase.preset.index());
            window.set_phrase_user_format(prefs.phrase_format.clone().into());
            window.set_phrase_code_index(config.phrase.code_type.index());
        }
        "self" => {
            window.set_self_code_type_index(prefs.self_code_type);
            window.set_self_code_format_index(prefs.self_code_format);
            window.set_self_encode_path(prefs.self_encode_path.clone().into());
            window.set_self_text_encoding_index(prefs.self_text_encoding);
            window.set_self_include_code(prefs.self_include_code);
            window.set_self_include_rank(prefs.self_include_rank);
            window.set_self_order_code(prefs.self_order_code);
            window.set_self_order_hanzi(prefs.self_order_hanzi);
            window.set_self_order_rank(prefs.self_order_rank);
            window.set_self_split_before(prefs.self_split_before);
            window.set_self_split_behind(prefs.self_split_behind);
            window.set_self_code_split_index(prefs.self_code_split);
            window.set_self_field_split_index(prefs.self_field_split);
            window.set_self_line_split_index(prefs.self_line_split);
            window.set_self_code_format_text(prefs.self_code_format_text.clone().into());
        }
        _ => {}
    }
    window.set_config_visible(true);
}

/// 各平台优先使用系统自带的中文界面字体，避免回退到混排字体。
fn ui_font_family() -> &'static str {
    if cfg!(target_os = "windows") {
        "Microsoft YaHei UI"
    } else if cfg!(target_os = "macos") {
        "PingFang SC"
    } else {
        "Noto Sans SC"
    }
}

fn run_gui() {
    let window = MainWindow::new().expect("创建主窗口失败");
    window
        .global::<Theme>()
        .set_ui_font(ui_font_family().into());
    window.set_native_menu(cfg!(target_os = "macos"));
    let state = Arc::new(Mutex::new(AppState::new()));
    let settings = Arc::new(Mutex::new(GuiSettings::load().unwrap_or_default()));
    let config = Arc::new(Mutex::new(FormatEncodingConfig::default()));
    let prefs = Arc::new(Mutex::new(UiPrefs::default()));
    window.set_window_title(about::window_title().into());
    {
        let app = state.lock().unwrap();
        ui::push_state(&window, &app);
    }
    // 格式选择（配置窗体弹出）
    {
        let weak = window.as_weak();
        let state = Arc::clone(&state);
        let config = Arc::clone(&config);
        let prefs = Arc::clone(&prefs);
        window.on_import_index_changed(move |index| {
            let id = {
                let mut app = state.lock().unwrap();
                app.set_import_combo_index(index);
                let id = app.import_id().map(str::to_string);
                if let Some(fid) = id.as_deref() {
                    let meta = registry::find(fid);
                    if meta.is_some_and(|m| m.is_directory) {
                        let p = app.file_paths_text();
                        if !Path::new(p.trim()).is_dir()
                            && let Ok(root) = wetype::default_root()
                            && root.is_dir()
                        {
                            app.set_files(vec![root]);
                        }
                    }
                }
                id
            };
            if let Some(window) = weak.upgrade() {
                ui::push_state(&window, &state.lock().unwrap());
                if let Some(kind) = id.as_deref().and_then(format_config_kind) {
                    push_config_dialog(
                        &window,
                        kind,
                        &state.lock().unwrap(),
                        &config.lock().unwrap(),
                        &prefs.lock().unwrap(),
                    );
                }
            }
        });
    }
    {
        let weak = window.as_weak();
        let state = Arc::clone(&state);
        let config = Arc::clone(&config);
        let prefs = Arc::clone(&prefs);
        window.on_export_index_changed(move |index| {
            let id = {
                let mut app = state.lock().unwrap();
                app.set_export_combo_index(index);
                app.shuangpin_index = 0;
                app.export_id().map(str::to_string)
            };
            if let Some(window) = weak.upgrade() {
                ui::push_state(&window, &state.lock().unwrap());
                if let Some(kind) = id.as_deref().and_then(format_config_kind) {
                    push_config_dialog(
                        &window,
                        kind,
                        &state.lock().unwrap(),
                        &config.lock().unwrap(),
                        &prefs.lock().unwrap(),
                    );
                }
            }
        });
    }
    {
        let weak = window.as_weak();
        let state = Arc::clone(&state);
        window.on_shuangpin_index_changed(move |index| {
            state.lock().unwrap().shuangpin_index = usize::try_from(index).unwrap_or(0);
            if let Some(w) = weak.upgrade() {
                ui::push_state(&w, &state.lock().unwrap());
            }
        });
    }
    {
        let weak = window.as_weak();
        let state = Arc::clone(&state);
        window.on_path_edited(move |text| {
            let mut app = state.lock().unwrap();
            app.set_paths_text(text.as_str());
            if let Some(w) = weak.upgrade() {
                ui::push_input_hints(&w, &app);
            }
        });
    }
    {
        let weak = window.as_weak();
        let state = Arc::clone(&state);
        let config = Arc::clone(&config);
        let prefs = Arc::clone(&prefs);
        window.on_choose_files(move || {
            let mut dlg = native_file_dialog();
            for (name, ext) in IMPORT_FILE_FILTERS {
                dlg = dlg.add_filter(name, &[ext]);
            }
            if let Some(files) = dlg.pick_files() {
                let detected = detect_first_file(&files);
                let mut should_open = false;
                {
                    let mut app = state.lock().unwrap();
                    app.set_files(files);
                    let is_self = app.import_id() == Some("self");
                    if !is_self && detected.is_some() {
                        app.apply_detection(detected.as_deref());
                        should_open = true;
                    }
                }
                if let Some(window) = weak.upgrade() {
                    ui::push_state(&window, &state.lock().unwrap());
                    let config_kind = if should_open {
                        state
                            .lock()
                            .unwrap()
                            .import_id()
                            .and_then(format_config_kind)
                    } else {
                        None
                    };
                    if let Some(kind) = config_kind {
                        push_config_dialog(
                            &window,
                            kind,
                            &state.lock().unwrap(),
                            &config.lock().unwrap(),
                            &prefs.lock().unwrap(),
                        );
                    }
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
                .map(|it| it.map(PathBuf::from).collect())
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
    let job_flags: Arc<Mutex<JobFlags>> = Arc::new(Mutex::new(JobFlags::default()));
    let job_generation: Arc<AtomicU64> = Arc::new(AtomicU64::new(0));
    // 转换按钮
    {
        let weak = window.as_weak();
        let state = Arc::clone(&state);
        let settings = Arc::clone(&settings);
        let config = Arc::clone(&config);
        let prefs = Arc::clone(&prefs);
        let worker_slot = Arc::clone(&worker_slot);
        let job_flags = Arc::clone(&job_flags);
        let job_generation = Arc::clone(&job_generation);
        window.on_convert_requested(move || {
            let Some(window) = weak.upgrade() else { return; };
            if state.lock().unwrap().converting { return; }
            let (import_id, export_id, import_directory, export_directory, input_paths, merge_output, stream_export) = {
                let app = state.lock().unwrap();
                (app.import_id().map(str::to_string), app.export_id().map(str::to_string), app.import_id().and_then(registry::find).is_some_and(|m| m.is_directory), app.export_id().and_then(registry::find).is_some_and(|m| m.is_directory), app.input_files.clone(), app.merge_output, app.stream_export)
            };
            let (Some(import_id), Some(export_id)) = (import_id, export_id) else {
                show_info("请先选择导入词库类型和导出词库类型", "深蓝词库转换", MsgIcon::Warning); return;
            };
            if input_paths.is_empty() {
                show_info(if import_directory { "请先选择源词库目录" } else { "请先选择源词库文件" }, "深蓝词库转换", MsgIcon::Warning); return;
            }
            // 路径以 AppState 为准：路径框逐字编辑、浏览选择与拖放都会同步到 input_files。
            if import_directory {
                let allow = message_box("读取微信输入法词库前可能需要退出其进程。是否允许自动结束其进程？", "微信输入法", MsgButtons::YesNo, MsgIcon::Question) == IDYES;
                for p in &input_paths {
                    if let Err(e) = wetype::ensure_stopped(p, allow) { show_status_msg(&window, &state, &e.to_string(), false); return; }
                }
            }
            let mut existing_mode = ExistingDataMode::Merge;
            let mut directory_output_path: Option<PathBuf> = None;
            if export_directory {
                let choice = message_box("写入微信输入法：\n\n是 = 合并（只增不删，同键词频取大）\n否 = 覆盖个人词条（保留上下文统计）", "微信输入法词库", MsgButtons::YesNoCancel, MsgIcon::Question);
                if choice == IDCANCEL { return; }
                existing_mode = if choice == IDYES { ExistingDataMode::Merge } else { ExistingDataMode::Replace };
                if !import_directory {
                    let Ok(root) = wetype::default_root() else { show_status_msg(&window, &state, "未找到微信输入法数据目录", false); return; };
                    if !root.is_dir() { show_status_msg(&window, &state, &format!("未找到微信输入法数据目录：{}", root.display()), false); return; }
                    directory_output_path = Some(root);
                } else { directory_output_path = input_paths.first().cloned(); }
            }
            let mut export_path = String::new();
            if stream_export && !export_directory {
                if let Some(p) = native_file_dialog().set_title("请选择导出词库保存的文件位置").save_file() { export_path = p.to_string_lossy().into_owned(); }
                else { show_status_msg(&window, &state, "请选择词库保存的路径，否则将无法进行词库导出", true); return; }
            }
            let mut output_dir = String::new();
            if !merge_output && !export_directory {
                if let Some(p) = native_file_dialog().pick_folder() { output_dir = p.to_string_lossy().into_owned(); }
                else { show_status_msg(&window, &state, "请选择词库保存的路径，否则将无法进行词库导出", true); return; }
            }
            let export_meta = registry::find(&export_id);
            let export_name = export_meta.map(|m| m.name.to_string()).unwrap_or_default();
            let extension = export_meta.and_then(|m| m.info(Direction::Export)).map(|i| i.extension.to_string()).unwrap_or_else(|| ".txt".into());
            let default_name = imewl_gui::worker::fixed_default_name(&export_id).map(str::to_string);
            let in_memory = merge_output && !stream_export && !export_directory;
            let mut params: RequestParams = {
                let app = state.lock().unwrap();
                let mut p = app.request_params(None);
                p.stream_output = in_memory;
                p.input_format = Some(import_id.clone());
                p.output_format = Some(export_id.clone());
                p.input_files = input_paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                p
            };
            if export_directory {
                params.stream_output = false;
                params.output = directory_output_path.as_ref().map(|p| p.to_string_lossy().into_owned());
            } else if !merge_output {
                params.output = Some(format!("{}{}", output_dir, std::path::MAIN_SEPARATOR));
            } else if stream_export {
                params.stream_output = false;
                params.output = Some(export_path.clone());
            }
            let factory = match ConversionRequestFactory::create(&params) {
                Ok(f) => f, Err(e) => { show_info(&format!("转换失败：{}", e.message), "出错", MsgIcon::Error); return; }
            };
            let mut request = factory.request;
            {
                let s = settings.lock().unwrap();
                s.apply_to(&mut params, &mut request);
                config.lock().unwrap().apply_to(&mut params, &mut request);
                // 重新应用简繁/过滤/双拼（factory 之后）
                request.options.chinese_conversion = s.chinese_conversion;
                request.filter_config = Some(s.filter.clone());
            }
            request.options.shuangpin_scheme = state.lock().unwrap().shuangpin_scheme().map(str::to_string);
            if export_directory {
                request.options.export.existing_data_mode = existing_mode;
                request.output_path = directory_output_path.clone();
                request.merge_to_one_file = true;
            }
            apply_codegen_prefs(&prefs.lock().unwrap(), &mut request.options.code_generation);
            let mut job = WorkerJob::new(request);
            job.custom_format_raw = params.custom_format.clone();
            job.direct_export = state.lock().unwrap().direct_export;
            job.show_less = state.lock().unwrap().show_less;
            job.rank_generator = settings.lock().unwrap().rank_generator();
            job.extension = Some(extension.clone());
            job.is_binary = export_meta.and_then(|m| m.info(Direction::Export)).is_some_and(|i| i.is_binary);
            job.fixed_default_name = default_name.clone();
            {
                let mut app = state.lock().unwrap();
                app.converting = true; app.progress_percent = 0; app.status = "正在转换...".into(); app.preview.clear();
                ui::push_state(&window, &app);
            }
            *job_flags.lock().unwrap() = JobFlags { dir_output: export_directory, merge_output, stream_export, direct_export: job.direct_export, export_name, extension, default_name, export_path };
            let generation = job_generation.fetch_add(1, Ordering::SeqCst) + 1;
            match Worker::spawn(job, GuiBackend) {
                Ok(mut worker) => {
                    if let Some(receiver) = worker.take_events() {
                        let job_gen_event = Arc::clone(&job_generation);
                        let weak_event = window.as_weak(); let state_event = Arc::clone(&state);
                        let flags2 = Arc::clone(&job_flags);
                        let _ = spawn_event_dispatch(receiver, move |event| {
                            let detail = match &event {
                                WorkerEvent::Finished(out) => Some((out.result.exported_count, out.result.errors.iter().map(|e| if e.file.is_empty() { e.message.clone() } else { format!("{}：{}", e.file, e.message) }).collect::<Vec<_>>().join("\r\n"))),
                                _ => None,
                            };
                            let failed = matches!(&event, WorkerEvent::Failed(_));
                            let mut ws = WorkerState::new(); ws.apply(event);
                            let finished = ws.progress_percent == 100 && !ws.converting && detail.is_some();
                            let save_request = ws.save_dialog.clone();
                            let mut app = state_event.lock().unwrap();
                            app.converting = ws.converting; app.progress_percent = ws.progress_percent;
                            app.status = if finished { "转换完成".to_string() } else { ws.status.clone() };
                            app.preview = ws.preview.clone();
                            if let Some(window) = weak_event.upgrade() {
                                ui::push_state(&window, &app);
                                drop(app);
                                // 系统模态框（MessageBox / 保存对话框）不能直接在 Slint 事件循环的
                                // invoke_from_event_loop 回调里阻塞：实测此时对话框不可见且事件循环空转。
                                // 交给独立线程弹出并传入主窗口句柄作为 owner，UI 线程可继续重绘预览。
                                let owner = foreground_window_handle();
                                if failed {
                                    let msg = ws.last_error.unwrap_or_default();
                                    std::thread::spawn(move || {
                                        message_box_owned(owner, &format!("转换失败：{msg}"), "出错", MsgButtons::Ok, MsgIcon::Error);
                                    });
                                }
                                if finished && job_gen_event.load(Ordering::SeqCst) == generation {
                                    let (count, errors) = detail.unwrap();
                                    let flags = flags2.lock().unwrap().clone();
                                    if flags.direct_export {
                                        window.set_preview_text("为提高处理速度，“高级设置”中选中了“不显示结果，直接导出”，本文本框中不显示转换后的结果，若要查看转换后的结果再确定是否保存请取消该设置。".into());
                                    }
                                    let weak_dialog = weak_event.clone();
                                    let state_dialog = Arc::clone(&state_event);
                                    std::thread::spawn(move || {
                                        save_flow_after_finish(owner, weak_dialog, state_dialog, save_request, count, errors, flags);
                                    });
                                }
                            }
                        });
                    }
                    *worker_slot.lock().unwrap() = Some(worker);
                }
                Err(err) => {
                    let mut app = state.lock().unwrap(); app.converting = false; app.status = format!("转换失败：{err}");
                    if let Some(w) = weak.upgrade() { ui::push_state(&w, &app); }
                }
            }
        });
    }
    {
        let worker_slot = Arc::clone(&worker_slot);
        window.on_cancel_requested(move || {
            if let Some(w) = worker_slot.lock().unwrap().as_ref() {
                w.cancel();
            }
        });
    }
    // 菜单与弹窗
    {
        let weak = window.as_weak();
        let state = Arc::clone(&state);
        let settings = Arc::clone(&settings);
        let prefs = Arc::clone(&prefs);
        window.on_menu_action(move |action: slint::SharedString| {
            let id = action.as_str().to_string();
            match id.as_str() {
                "show-less" => {
                    let mut s = state.lock().unwrap();
                    s.show_less = !s.show_less;
                }
                "direct-export" => {
                    let mut s = state.lock().unwrap();
                    s.direct_export = !s.direct_export;
                }
                "stream-export" => {
                    let mut s = state.lock().unwrap();
                    s.stream_export = !s.stream_export;
                }
                "merge-output" => {
                    let mut s = state.lock().unwrap();
                    s.merge_output = !s.merge_output;
                }
                "about" => {
                    if let Some(w) = weak.upgrade() {
                        w.set_about_text(about::about_text().into());
                        w.set_about_visible(true);
                    }
                }
                "help" => {
                    if let Some(w) = weak.upgrade() {
                        w.set_help_text(about::help_text().into());
                        w.set_help_visible(true);
                    }
                }
                "donate" => {
                    if let Some(w) = weak.upgrade() {
                        w.set_donate_text(about::donate_text().into());
                        w.set_donate_visible(true);
                    }
                }
                "website" => {
                    let _ = open_url(about::WEBSITE_URL);
                }
                "quit" => {
                    let _ = slint::quit_event_loop();
                }
                "chinese-convert" => {
                    if let Some(w) = weak.upgrade() {
                        w.set_chinese_index(settings.lock().unwrap().chinese_conversion_index());
                        w.set_chinese_visible(true);
                    }
                }
                "rank-generate" => {
                    if let Some(w) = weak.upgrade() {
                        push_rank(&w, &settings.lock().unwrap());
                        w.set_rank_visible(true);
                    }
                }
                "split-file" => {
                    if let Some(w) = weak.upgrade() {
                        w.set_split_visible(true);
                    }
                }
                "merge-wl" => {
                    if let Some(w) = weak.upgrade() {
                        w.set_merge_visible(true);
                    }
                }
                "filter-config" => {
                    if let Some(w) = weak.upgrade() {
                        push_filter(&w, &settings.lock().unwrap().filter);
                        let p = prefs.lock().unwrap().clone();
                        push_filter_prefs(&w, &p);
                        w.set_filter_visible(true);
                    }
                }
                _ => {}
            }
            if let Some(w) = weak.upgrade() {
                ui::push_state(&w, &state.lock().unwrap());
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_close_dialog(move || {
            if let Some(w) = weak.upgrade() {
                w.set_about_visible(false);
                w.set_help_visible(false);
                w.set_donate_visible(false);
                w.set_dialog_visible(false);
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_info_accepted(move || {
            if let Some(w) = weak.upgrade() {
                w.set_about_visible(false);
                w.set_help_visible(false);
                w.set_donate_visible(false);
                w.set_dialog_visible(false);
            }
        });
    }
    // 过滤
    {
        let weak = window.as_weak();
        let settings = Arc::clone(&settings);
        let prefs = Arc::clone(&prefs);
        window.on_filter_accepted(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let filter = collect_filter(&w);
            {
                settings.lock().unwrap().filter = filter;
                let _ = settings.lock().unwrap().save();
            }
            {
                let mut p = prefs.lock().unwrap();
                p.keep_english = w.get_keep_english();
                p.keep_number = w.get_keep_number();
                p.keep_punctuation = w.get_keep_punctuation();
                p.keep_english_alt = w.get_keep_english_alt();
                p.keep_number_alt = w.get_keep_number_alt();
                p.keep_punctuation_alt = w.get_keep_punctuation_alt();
                p.keep_space = w.get_keep_space();
                p.keep_space_alt = w.get_keep_space_alt();
                p.full_width = w.get_full_width();
                p.chs_number = w.get_chs_number();
                p.prefix_english = w.get_prefix_english();
            }
            w.set_filter_visible(false);
        });
    }
    {
        let weak = window.as_weak();
        window.on_filter_cancelled(move || {
            if let Some(w) = weak.upgrade() {
                w.set_filter_visible(false);
            }
        });
    }
    // 简繁
    {
        let weak = window.as_weak();
        let settings = Arc::clone(&settings);
        window.on_chinese_accepted(move || {
            if let Some(w) = weak.upgrade() {
                settings
                    .lock()
                    .unwrap()
                    .set_chinese_conversion_index(w.get_chinese_index());
                let _ = settings.lock().unwrap().save();
                w.set_chinese_visible(false);
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_chinese_cancelled(move || {
            if let Some(w) = weak.upgrade() {
                w.set_chinese_visible(false);
            }
        });
    }
    // 词频
    {
        let weak = window.as_weak();
        let settings = Arc::clone(&settings);
        window.on_rank_accepted(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            {
                let mut s = settings.lock().unwrap();
                let mode = w.get_rank_mode();
                s.rank.mode = if mode == 2 {
                    RankMode::Llm
                } else if mode == 1 {
                    RankMode::Fixed
                } else {
                    RankMode::Default
                };
                s.rank.fixed_rank = w
                    .get_fixed_rank()
                    .to_string()
                    .trim()
                    .parse()
                    .unwrap_or(s.rank.fixed_rank);
                s.rank.force_overwrite = w.get_force_overwrite();
                if mode == 1 {
                    s.rank.force_overwrite = true;
                }
                s.llm.endpoint = w.get_llm_endpoint().to_string();
                s.llm.model = w.get_llm_model().to_string();
                s.llm
                    .update_api_key_from_dialog(w.get_llm_api_key().as_str());
                let _ = s.save();
            }
            w.set_rank_visible(false);
        });
    }
    {
        let weak = window.as_weak();
        window.on_rank_cancelled(move || {
            if let Some(w) = weak.upgrade() {
                w.set_rank_visible(false);
            }
        });
    }
    // 文件分割
    {
        let weak = window.as_weak();
        window.on_split_source_chosen(move || {
            if let Some(f) = native_file_dialog().pick_file()
                && let Some(w) = weak.upgrade()
            {
                w.set_split_path(f.to_string_lossy().into_owned().into());
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_split_accepted(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let path = w.get_split_path().to_string();
            if path.trim().is_empty() {
                show_info("请先选择要分割的文件", "分割", MsgIcon::Warning);
                return;
            }
            let src = PathBuf::from(path.trim());
            if !src.is_file() {
                show_info(
                    &format!("{}，该文件不存在", path.trim()),
                    "分割",
                    MsgIcon::Warning,
                );
                return;
            }
            let kind = w.get_split_kind();
            let raw = match kind {
                0 => w.get_split_max_line(),
                1 => w.get_split_max_size(),
                _ => w.get_split_max_length(),
            };
            let value: usize = raw.to_string().trim().parse().unwrap_or(1).max(1);
            let mode = match kind {
                0 => imewl_app::split_merge::SplitMode::ByLine(value),
                1 => imewl_app::split_merge::SplitMode::BySize(value),
                _ => imewl_app::split_merge::SplitMode::ByLength(value),
            };
            match imewl_app::split_merge::split_file(&src, mode) {
                Ok(out) => {
                    let logs = out
                        .shards
                        .iter()
                        .map(|p| format!("{}\r\n", p.display()))
                        .collect::<String>();
                    w.set_split_logs(logs.into());
                    show_info("恭喜你，文件分割完成!", "分割", MsgIcon::Info);
                }
                Err(e) => {
                    show_info(&e.to_string(), "分割", MsgIcon::Warning);
                }
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_split_cancelled(move || {
            if let Some(w) = weak.upgrade() {
                w.set_split_visible(false);
            }
        });
    }
    // 词库合并（复用 imewl-app 共享的解析/去重/排序/序列化）
    {
        let weak = window.as_weak();
        window.on_merge_main_chosen(move || {
            if let Some(f) = native_file_dialog().pick_file()
                && let Some(w) = weak.upgrade()
            {
                w.set_merge_main_path(f.to_string_lossy().into_owned().into());
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_merge_additional_chosen(move || {
            if let Some(files) = native_file_dialog().pick_files()
                && let Some(w) = weak.upgrade()
            {
                let text = files
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join(" | ");
                w.set_merge_extra_path(text.into());
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_merge_requested(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let main = w.get_merge_main_path().to_string();
            let extra = w.get_merge_extra_path().to_string();
            let sort = w.get_merge_sort_by_code();
            match merge_dictionaries(&main, &extra, sort) {
                Ok(preview) => {
                    w.set_merge_logs(preview.text.into());
                    let ask = format!(
                        "是否将合并的{}条词库保存到本地硬盘上？",
                        preview.entry_count
                    );
                    if message_box(&ask, "是否保存", MsgButtons::YesNo, MsgIcon::Question) == IDYES
                        && let Some(path) = native_file_dialog().save_file()
                    {
                        let _ = std::fs::write(path, &preview.bytes);
                    }
                }
                Err(e) => {
                    show_info(&e, "词库合并", MsgIcon::Warning);
                }
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_merge_cancelled(move || {
            if let Some(w) = weak.upgrade() {
                w.set_merge_visible(false);
            }
        });
    }
    // 格式配置窗体
    {
        let weak = window.as_weak();
        let state = Arc::clone(&state);
        let config = Arc::clone(&config);
        let prefs = Arc::clone(&prefs);
        let settings = Arc::clone(&settings);
        window.on_format_config_accepted(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let kind = w.get_config_kind().to_string();
            let mut cfg = config.lock().unwrap();
            let mut p = prefs.lock().unwrap();
            match kind.as_str() {
                "rime" => {
                    cfg.rime.set_index(w.get_rime_code_index());
                    p.rime_os = w.get_rime_os_index();
                }
                "erbi" => {
                    let ui = w.get_erbi_code_index();
                    cfg.erbi.set_index(match ui {
                        0 => 0,
                        1 => 1,
                        2 => 3,
                        3 => 2,
                        _ => 1,
                    });
                }
                "xiaoxiao" => {
                    let ui = w.get_xiaoxiao_code_index();
                    cfg.xiaoxiao.set_index(match ui {
                        0 => 1,
                        1 => 5,
                        2 => 2,
                        3 => 0,
                        _ => 7,
                    });
                }
                "ld2" => {
                    let ui = w.get_ld2_encoding_index();
                    cfg.ld2.set_index(match ui {
                        0 => 2,
                        1 => 1,
                        2 => 5,
                        3 => 4,
                        4 => 6,
                        5 => 3,
                        6 => 7,
                        _ => 1,
                    });
                }
                "pinyin" => {
                    p.pinyin_scheme = w.get_pinyin_scheme_index();
                    state.lock().unwrap().shuangpin_index = match p.pinyin_scheme {
                        1 => 3,
                        2 => 1,
                        3 => 4,
                        4 => 2,
                        5 => 6,
                        6 => 7,
                        7 => 8,
                        8 => 9,
                        9 => 5,
                        _ => 0,
                    };
                }
                "phrase" => {
                    cfg.phrase.preset =
                        config_dialogs::PhrasePreset::from_index(w.get_phrase_preset_index());
                    p.phrase_preset = w.get_phrase_preset_index();
                    p.phrase_format = w.get_phrase_user_format().to_string();
                    cfg.phrase.user_format = p.phrase_format.clone();
                    cfg.phrase.code_type =
                        config_dialogs::PhraseCodeType::from_index(w.get_phrase_code_index());
                }
                "self" => {
                    p.self_code_type = w.get_self_code_type_index();
                    p.self_code_format = w.get_self_code_format_index();
                    p.self_encode_path = w.get_self_encode_path().to_string();
                    p.self_text_encoding = w.get_self_text_encoding_index();
                    p.self_include_code = w.get_self_include_code();
                    p.self_include_rank = w.get_self_include_rank();
                    p.self_order_code = w.get_self_order_code();
                    p.self_order_hanzi = w.get_self_order_hanzi();
                    p.self_order_rank = w.get_self_order_rank();
                    p.self_split_before = w.get_self_split_before();
                    p.self_split_behind = w.get_self_split_behind();
                    p.self_code_split = w.get_self_code_split_index();
                    p.self_field_split = w.get_self_field_split_index();
                    p.self_line_split = w.get_self_line_split_index();
                    p.self_code_format_text = w.get_self_code_format_text().to_string();
                    let sd = &mut cfg.self_defining;
                    sd.code_file = (!p.self_encode_path.trim().is_empty())
                        .then(|| PathBuf::from(p.self_encode_path.trim()));
                    sd.multi_code_format = if p.self_code_type == 1 {
                        p.self_code_format_text.clone()
                    } else {
                        String::new()
                    };
                    sd.text_encoding_index = match p.self_text_encoding {
                        0 => 2,
                        1 => 1,
                        2 => 5,
                        3 => 4,
                        4 => 6,
                        5 => 3,
                        6 => 7,
                        _ => 0,
                    };
                    if p.self_include_code
                        && p.self_include_rank
                        && p.self_order_code == 1
                        && p.self_order_hanzi == 2
                        && p.self_order_rank == 3
                        && p.self_field_split == 0
                        && p.self_code_split == 3
                        && p.self_line_split == 0
                    {
                        sd.format_spec = config_dialogs::DEFAULT_CUSTOM_FORMAT_SPEC.to_string();
                    } else {
                        let mut slots = [' '; 3];
                        let oc = p.self_order_code.clamp(1, 3) as usize;
                        let oh = p.self_order_hanzi.clamp(1, 3) as usize;
                        let or = p.self_order_rank.clamp(1, 3) as usize;
                        if p.self_include_code {
                            slots[oc - 1] = '1';
                        } else {
                            slots[oc - 1] = '2';
                        }
                        if p.self_include_rank {
                            slots[or - 1] = '3';
                        }
                        if slots[oh - 1] == ' ' {
                            slots[oh - 1] = '2';
                        }
                        let order: String = slots.iter().collect();
                        let csplit = match p.self_code_split {
                            0 => " ",
                            1 => "'",
                            2 => "|",
                            3 => ",",
                            4 => "\t",
                            _ => "",
                        };
                        let fsplit = match p.self_field_split {
                            0 => " ",
                            1 => "'",
                            2 => "|",
                            3 => ",",
                            _ => "\t",
                        };
                        sd.format_spec = format!(
                            "{order}{csplit}{fsplit}n{}{}{}",
                            if p.self_include_code { 'y' } else { 'n' },
                            if p.self_include_code || p.self_include_rank {
                                'y'
                            } else {
                                'n'
                            },
                            if p.self_include_rank { 'y' } else { 'n' }
                        );
                    }
                }
                _ => {}
            }
            let _settings_guard = settings.lock().unwrap();
            w.set_config_visible(false);
        });
    }
    {
        let weak = window.as_weak();
        window.on_format_config_cancelled(move || {
            if let Some(w) = weak.upgrade() {
                w.set_config_visible(false);
            }
        });
    }
    {
        let weak = window.as_weak();
        let prefs = Arc::clone(&prefs);
        window.on_self_define_browse(move || {
            if let Some(f) = native_file_dialog().pick_file() {
                prefs.lock().unwrap().self_encode_path = f.to_string_lossy().into_owned();
                if let Some(w) = weak.upgrade() {
                    w.set_self_encode_path(f.to_string_lossy().into_owned().into());
                }
            }
        });
    }

    window.set_about_text(about::about_text().into());
    window.set_help_text(about::help_text().into());
    window.set_donate_text(about::donate_text().into());
    window.set_about_version(about::display_version().into());
    window.set_format_summary(about::format_summary().into());
    window.set_license_name(imewl_app::cli::LICENSE_NAME.into());
    window.set_copyright_text(imewl_app::cli::COPYRIGHT_LINE.into());
    window.set_legal_note(about::legal_notice_text().into());
    window.show().expect("显示主窗口失败");
    center_window_on_work_area(&window);
    schedule_file_drop(&window, 0);
    schedule_macos_appearance();
    slint::run_event_loop().expect("运行主窗口失败");
}

/// Slint 在事件循环启动时才安装 macOS 原生菜单栏，延迟修正首个菜单标题与应用图标；
/// 未打包运行时系统默认显示进程名 imewlconverter-gui 与通用 exec 图标。
#[cfg(target_os = "macos")]
fn schedule_macos_appearance() {
    slint::Timer::single_shot(std::time::Duration::from_millis(100), || {
        macos::set_app_menu_title(about::APP_NAME);
        macos::set_dock_icon();
    });
}

#[cfg(not(target_os = "macos"))]
fn schedule_macos_appearance() {}

/// 窗口句柄要等事件循环启动（winit resumed）后才创建，因此用 0 延时定时器轮询安装拖放目标。
fn schedule_file_drop(window: &MainWindow, attempt: u32) {
    #[cfg(windows)]
    {
        let weak = window.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(25), move || {
            if let Some(w) = weak.upgrade()
                && !try_setup_file_drop(&w)
                && attempt < 80
            {
                schedule_file_drop(&w, attempt + 1);
            }
        });
    }
    #[cfg(not(windows))]
    let _ = (window, attempt);
}

/// 启用整窗文件拖放（Windows 上由自注册的 OLE IDropTarget 交付拖动路径）。
/// 主窗口句柄尚未创建时返回 false，由定时器稍后重试。
#[cfg(windows)]
fn try_setup_file_drop(window: &MainWindow) -> bool {
    {
        let Some(hwnd) = main_window_hwnd() else {
            return false;
        };
        let weak_accept = window.as_weak();
        let can_accept: Box<dyn Fn() -> bool> = Box::new(move || {
            weak_accept.upgrade().is_some_and(|w| {
                !(w.get_filter_visible()
                    || w.get_chinese_visible()
                    || w.get_rank_visible()
                    || w.get_split_visible()
                    || w.get_merge_visible()
                    || w.get_config_visible()
                    || w.get_about_visible()
                    || w.get_help_visible()
                    || w.get_donate_visible()
                    || w.get_dialog_visible())
            })
        });
        let weak_hover = window.as_weak();
        let on_hover: Box<dyn Fn(bool)> = Box::new(move |hover| {
            let weak = weak_hover.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(w) = weak.upgrade() {
                    w.set_drag_hover(hover);
                }
            });
        });
        let weak_drop = window.as_weak();
        let on_drop: Box<dyn Fn(Vec<PathBuf>)> = Box::new(move |paths| {
            let weak = weak_drop.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(w) = weak.upgrade() {
                    let mut data = DataTransfer::default();
                    data.set_file_paths(paths);
                    w.invoke_files_dropped(data);
                }
            });
        });
        imewl_gui::file_drop::install(hwnd, can_accept, on_hover, on_drop);
    }
    true
}

/// 查找本进程带标题的可见主窗口句柄（跳过 winit 的隐藏事件窗口）。
#[cfg(windows)]
fn main_window_hwnd() -> Option<isize> {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible,
    };
    struct Search {
        pid: u32,
        found: isize,
    }
    unsafe extern "system" fn visit(hwnd: HWND, lparam: isize) -> i32 {
        // SAFETY: lparam 指向 EnumWindows 调用期间存活的 Search。
        let search = unsafe { &mut *(lparam as *mut Search) };
        let mut pid = 0u32;
        // SAFETY: hwnd 由系统在枚举回调中传入。
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid == search.pid
            && unsafe { IsWindowVisible(hwnd) } != 0
            && unsafe { GetWindowTextLengthW(hwnd) } > 0
        {
            search.found = hwnd as isize;
            return 0;
        }
        1
    }
    let mut search = Search {
        pid: std::process::id(),
        found: 0,
    };
    // SAFETY: search 在 EnumWindows 返回前保持有效。
    unsafe {
        EnumWindows(Some(visit), (&raw mut search) as isize);
    }
    (search.found != 0).then_some(search.found)
}

/// 初始窗口居中到主屏工作区（排除任务栏），避免默认级联位置把底部状态栏挡在任务栏下。
#[cfg(windows)]
fn center_window_on_work_area(window: &MainWindow) {
    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    let mut work = Rect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: work 是有效的可写 RECT 缓冲区，SPI_GETWORKAREA 不保留指针。
    let ok = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
            windows_sys::Win32::UI::WindowsAndMessaging::SPI_GETWORKAREA,
            0,
            (&raw mut work).cast(),
            0,
        )
    };
    if ok == 0 {
        return;
    }
    let logical = window.window();
    let size = logical.size();
    let scale = logical.scale_factor();
    let frame_w = (16.0 * scale).round() as i32;
    let frame_h = (39.0 * scale).round() as i32;
    // show() 之前窗口尚未映射，size() 可能为 0，退回 preferred 尺寸估算。
    let (client_w, client_h) = if size.width == 0 || size.height == 0 {
        (
            (1000.0 * scale).round() as i32,
            (720.0 * scale).round() as i32,
        )
    } else {
        (size.width as i32, size.height as i32)
    };
    let work_w = work.right - work.left;
    let work_h = work.bottom - work.top;
    let outer_w = client_w + frame_w;
    let outer_h = client_h + frame_h;
    let x = work.left + ((work_w - outer_w) / 2).max(0);
    let y = work.top + ((work_h - outer_h) / 2).max(0);
    logical.set_position(slint::PhysicalPosition::new(x, y));
}

#[cfg(not(windows))]
fn center_window_on_work_area(_window: &MainWindow) {}

/// 转换完成后的交互流程（确认保存 → 另存为 → 写文件 → 结果提示）。
/// 在独立线程执行，避免阻塞 Slint 事件循环。
fn save_flow_after_finish(
    owner: isize,
    weak: slint::Weak<MainWindow>,
    state: Arc<Mutex<AppState>>,
    save_request: Option<SaveDialogRequest>,
    count: usize,
    errors: String,
    flags: JobFlags,
) {
    let info = |text: &str, title: &str, icon: MsgIcon| {
        message_box_owned(owner, text, title, MsgButtons::Ok, icon);
    };
    let post_state = |preview: Option<String>, status: String| {
        let weak = weak.clone();
        let state = Arc::clone(&state);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(w) = weak.upgrade() {
                let mut app = state.lock().unwrap();
                if let Some(p) = preview {
                    app.preview = p;
                }
                app.status = status;
                ui::push_state(&w, &app);
            }
        });
    };
    if !errors.is_empty() {
        info(&errors, "错误日志", MsgIcon::Error);
    }
    if flags.dir_output {
        let msg =
            format!("已写入微信输入法，共 {count} 条。原词库已备份到同级目录，重启输入法后生效。");
        post_state(Some(msg), "已写入微信输入法".to_string());
        info("转换完成!", "深蓝词库转换", MsgIcon::Info);
        return;
    }
    if !flags.merge_output {
        info("转换完成!", "深蓝词库转换", MsgIcon::Info);
        return;
    }
    if count == 0 {
        info("转换失败，没有找到词条", "深蓝词库转换", MsgIcon::Warning);
        return;
    }
    if !should_prompt_save(&flags, save_request.as_ref(), count) {
        return;
    }
    let ask = format!("是否将导入的{count}条词库保存到本地硬盘上？");
    if message_box_owned(
        owner,
        &ask,
        "是否保存",
        MsgButtons::YesNo,
        MsgIcon::Question,
    ) != IDYES
    {
        return;
    }
    let filter_name = if flags.extension == ".txt" {
        "文本文件".to_string()
    } else {
        flags.export_name.clone()
    };
    let ext_no_dot = flags.extension.trim_start_matches('.');
    let mut dlg = rfd::FileDialog::new()
        .set_title("请选择导出词库保存的文件位置")
        .add_filter(&filter_name, &[ext_no_dot])
        .add_filter("所有文件", &["*"]);
    #[cfg(windows)]
    {
        let parent = DialogParent(owner);
        dlg = dlg.set_parent(&parent);
    }
    let def_name = flags
        .default_name
        .clone()
        .unwrap_or_else(|| format!("转换结果{}", flags.extension));
    dlg = dlg.set_file_name(&def_name);
    let Some(path) = dlg.save_file() else {
        return;
    };
    let written = write_save_output(&path, save_request.as_ref(), &flags);
    match written {
        Ok(()) => {
            let msg = format!("保存成功，词库路径：{}", path.display());
            post_state(None, msg.clone());
            info(&msg, "深蓝词库转换", MsgIcon::Info);
        }
        Err(e) => info(&e, "深蓝词库转换", MsgIcon::Error),
    }
}

fn format_config_kind(id: &str) -> Option<&'static str> {
    match id {
        "rime" => Some("rime"),
        "ld2" => Some("ld2"),
        "xiaoxiao" => Some("xiaoxiao"),
        "self" => Some("self"),
        "erbi" => Some("erbi"),
        "phrase" | "dy" | "qqdy" => Some("phrase"),
        "win10mspy" | "gboard" => Some("pinyin"),
        _ => None,
    }
}

/// 词库合并预览结果：展示文本、词条数与可直接写盘的 Unicode 字节。
struct MergePreview {
    text: String,
    entry_count: usize,
    bytes: Vec<u8>,
}

/// 合并主词库与附加词库；解析、去重、排序与序列化全部委托
/// `imewl_app::split_merge` 的共享纯函数，本函数只做读文件与预览投影。
fn merge_dictionaries(
    main_path: &str,
    extra_text: &str,
    sort_by_code: bool,
) -> Result<MergePreview, String> {
    use imewl_app::split_merge::{decode_text, merge_texts, render_entries};

    fn read_text(path: &str) -> Result<String, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("读取文件 {path} 失败：{e}"))?;
        Ok(decode_text(&bytes))
    }

    let main = read_text(main_path)?;
    let mut additional = Vec::new();
    for extra in extra_text.split('|') {
        let path = extra.trim();
        if !path.is_empty() {
            additional.push(read_text(path)?);
        }
    }
    let refs: Vec<&str> = additional.iter().map(String::as_str).collect();
    let entries = merge_texts(&main, &refs, sort_by_code);
    let bytes = render_entries(&entries);
    // 预览区展示去掉 BOM 的 UTF-16LE 文本；保存时直接使用 bytes。
    let units: Vec<u16> = bytes[2..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|unit| u16::from_le_bytes(*unit))
        .collect();
    Ok(MergePreview {
        text: String::from_utf16_lossy(&units),
        entry_count: entries.len(),
        bytes,
    })
}

fn push_rank(window: &MainWindow, settings: &GuiSettings) {
    window.set_rank_mode(match settings.rank.mode {
        RankMode::Default => 0,
        RankMode::Fixed => 1,
        RankMode::Llm => 2,
    });
    window.set_fixed_rank(settings.rank.fixed_rank.to_string().into());
    window.set_force_overwrite(settings.rank.force_overwrite);
    window.set_llm_endpoint(settings.llm.endpoint.clone().into());
    window.set_llm_model(settings.llm.model.clone().into());
    window.set_llm_api_key(settings.llm.masked_key().into());
}

fn push_filter_prefs(window: &MainWindow, p: &UiPrefs) {
    window.set_keep_english(p.keep_english);
    window.set_keep_number(p.keep_number);
    window.set_keep_punctuation(p.keep_punctuation);
    window.set_keep_english_alt(p.keep_english_alt);
    window.set_keep_number_alt(p.keep_number_alt);
    window.set_keep_punctuation_alt(p.keep_punctuation_alt);
    window.set_keep_space(p.keep_space);
    window.set_keep_space_alt(p.keep_space_alt);
    window.set_full_width(p.full_width);
    window.set_chs_number(p.chs_number);
    window.set_prefix_english(p.prefix_english);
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

fn detect_first_file(files: &[PathBuf]) -> Option<String> {
    if files.len() != 1 {
        return None;
    }
    let first = files.first()?;
    if first.is_dir() {
        return None;
    }
    let bytes = std::fs::read(first).ok()?;
    let text = text_encoding::decode(&bytes, None).ok()?;
    FormatDetectionService::detect(first, &text).map(str::to_string)
}

struct GuiBackend;
impl ConversionBackend for GuiBackend {
    fn convert(
        &self,
        job: WorkerJob,
        cancel: CancelSignal,
        progress: Arc<dyn imewl_core::pipeline::ProgressSink>,
    ) -> ConvertFuture {
        Box::pin(async move {
            let request = job.request;
            let rank_generator = job.rank_generator.clone();
            let (importer, exporter) =
                format_instances(&request, job.custom_format_raw.as_deref())?;
            let bindings = build_bindings(importer, exporter, &request);
            let pipeline = ConversionPipeline::new(bindings).with_rank_generator(rank_generator);
            let token = CancellationToken::new();
            // 把“取消转换”按钮的 CancelSignal 桥接到管道 CancellationToken。
            let watch_token = token.clone();
            let watch_cancel = cancel.clone();
            let done = Arc::new(AtomicBool::new(false));
            let watch_done = Arc::clone(&done);
            std::thread::spawn(move || {
                while !watch_done.load(Ordering::Relaxed) {
                    if watch_cancel.is_cancelled() {
                        watch_token.cancel();
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(30));
                }
            });
            let result = pipeline
                .execute(&request, Some(progress), token)
                .await
                .map_err(|err| err.to_string());
            done.store(true, Ordering::Relaxed);
            result
        })
    }
}

type FormatInstancePair = (Arc<dyn FormatImporter>, Arc<dyn FormatExporter>);
fn format_instances(
    request: &ConversionRequest,
    custom_format_raw: Option<&str>,
) -> Result<FormatInstancePair, String> {
    let custom = imewl_app::request_factory::parse_custom_format(custom_format_raw)
        .map_err(|err| err.message)?;
    let (mut importers, mut exporters) =
        imewl_app::assembly::format_indexes(custom.as_ref()).map_err(|err| err.message)?;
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
    let meta =
        registry::find(&request.output_format_id).and_then(|meta| meta.info(Direction::Export));
    let extension = meta
        .map(|info| info.extension.to_string())
        .unwrap_or_else(|| ".txt".to_string());
    let is_binary = meta.is_some_and(|info| info.is_binary);
    // 流导出预览要按导出编码解码（WinForm 用 StreamReader + OutputEncoding），
    // 否则 UTF-16LE/GB18030 词库只会被当成二进制显示一句摘要。
    let encoding_name = request.options.export.encoding_name.clone();
    let text_decoder: Arc<TextDecodeFn> = Arc::new(move |bytes: &[u8]| {
        if is_binary {
            return None;
        }
        text_encoding::decode(bytes, encoding_name.as_deref()).ok()
    });
    FormatBindings::new(importer, exporter)
        .with_directory_check(directory_check)
        .with_export_extension(extension)
        .with_directory_importer(directory_importer)
        .with_directory_exporter(directory_exporter)
        .with_text_decoder(text_decoder)
}

fn should_prompt_save(
    flags: &JobFlags,
    save_request: Option<&SaveDialogRequest>,
    count: usize,
) -> bool {
    if flags.dir_output || !flags.merge_output || flags.direct_export || count == 0 {
        return false;
    }
    save_request.is_some() || (flags.stream_export && !flags.export_path.is_empty())
}

fn write_save_output(
    path: &Path,
    save_request: Option<&SaveDialogRequest>,
    flags: &JobFlags,
) -> Result<(), String> {
    if let Some(req) = save_request {
        return req.save_to(path);
    }
    if flags.stream_export && !flags.export_path.is_empty() {
        return std::fs::copy(&flags.export_path, path)
            .map(|_| ())
            .map_err(|e| format!("保存文件 {} 失败：{e}", path.display()));
    }
    Err("没有可保存的转换结果数据，未写出文件".to_string())
}

fn apply_codegen_prefs(prefs: &UiPrefs, code_gen: &mut imewl_core::options::CodeGenerationOptions) {
    code_gen.keep_english_in_code = !prefs.keep_english_alt;
    code_gen.prefix_english_with_underscore = prefs.prefix_english;
    code_gen.keep_number_in_code = !prefs.keep_number_alt;
    code_gen.translate_numbers_to_chinese = prefs.chs_number;
    code_gen.keep_punctuation_in_code = !prefs.keep_punctuation_alt;
    code_gen.convert_full_width = prefs.full_width;
}

#[cfg(test)]
mod tests {
    #[test]
    fn self_custom_format_round_trips_through_job_and_format_instances() {
        let mut config = super::FormatEncodingConfig::default();
        config.self_defining.format_spec = "123 =nyyn".to_string();
        let mut params = super::RequestParams::default();
        let mut request = super::ConversionRequest::new("self", "self", ["in.txt"]);
        config.apply_to(&mut params, &mut request);

        // 与 on_convert_requested / GuiBackend::convert 一致的 WorkerJob 字段传递方式。
        let mut job = super::WorkerJob::new(request);
        job.custom_format_raw = params.custom_format.clone();
        assert_eq!(job.custom_format_raw.as_deref(), Some("123 =nyyn"));
        let (importer, exporter) =
            super::format_instances(&job.request, job.custom_format_raw.as_deref()).unwrap();

        let imported = importer
            .import(
                "ni hao=你好
"
                .as_bytes(),
                &job.request.options.import,
            )
            .unwrap();
        assert_eq!(imported.entries.len(), 1);
        assert_eq!(imported.entries[0].word, "你好");
        assert_eq!(
            imported.entries[0]
                .code
                .as_ref()
                .map(|c| c.get_primary_code()),
            Some("ni'hao".to_string())
        );

        let exported = exporter
            .export(&imported.entries, &job.request.options.export)
            .unwrap();
        let text = String::from_utf8(exported.bytes).unwrap();
        assert!(
            text.lines().any(|line| line == "ni hao=你好"),
            "自定义 self 导入→导出应按原规范精确往返，实际输出: {text}"
        );
    }

    #[test]
    fn gbk_self_input_encoding_survives_dialog_bearing_output() {
        let mut config = super::FormatEncodingConfig::default();
        config.self_defining.format_spec = "213',nyyy".to_string();
        config.self_defining.text_encoding_index = 4; // GBK
        let mut params = super::RequestParams::default();
        // 输出格式 rime 自身也带对话框：回归覆盖导入侧编码与规范不得被吞掉。
        let mut request = super::ConversionRequest::new("self", "rime", ["in.txt"]);
        config.apply_to(&mut params, &mut request);

        let (importer, _) =
            super::format_instances(&request, params.custom_format.as_deref()).unwrap();
        // GBK 编码的「你好」：C4 E3 BA C3
        let mut bytes = vec![0xC4, 0xE3, 0xBA, 0xC3];
        bytes.extend_from_slice(
            b",ni'hao,42
",
        );
        let entries = importer.import(&bytes, &request.options.import).unwrap();
        assert_eq!(entries.entries.len(), 1);
        assert_eq!(entries.entries[0].word, "你好");
        assert_eq!(entries.entries[0].rank, 42);
    }

    #[test]
    fn format_instances_handles_missing_and_invalid_custom_spec_safely() {
        let request = super::ConversionRequest::new("self", "self", ["in.txt"]);
        assert!(super::format_instances(&request, None).is_ok());
        assert!(super::format_instances(&request, Some("bad")).is_err());
    }
    #[test]
    fn custom_format_reaches_self_exporter_via_format_instances() {
        let request = super::ConversionRequest::new("self", "self", ["in.txt"]);
        let (_, exporter) = super::format_instances(&request, Some("123 =nyyn")).unwrap();
        let entry = super::WordEntry::new("你好")
            .with_code(imewl_core::model::WordCode::from_single(["ni", "hao"]))
            .with_rank(7);
        let outcome = exporter.export(&[entry], &request.options.export).unwrap();
        let text = String::from_utf8(outcome.bytes).unwrap();
        assert!(
            text.contains("ni hao=你好"),
            "自定义分隔符与字段顺序应生效，实际输出: {text}"
        );
        assert!(!text.contains('7'), "show_rank=n 时词频不应导出: {text}");
    }
    #[test]
    fn write_save_output_writes_in_memory_bytes() {
        let path =
            std::env::temp_dir().join(format!("imewl-write-save-{}.txt", std::process::id()));
        let req = super::SaveDialogRequest {
            suggested_name: "test.txt".to_string(),
            bytes: b"hello-save".to_vec(),
        };
        super::write_save_output(&path, Some(&req), &super::JobFlags::default()).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"hello-save");
        let _ = std::fs::remove_file(&path);
    }

    use super::{
        IMPORT_FILE_FILTERS, JobFlags, UiPrefs, apply_codegen_prefs, should_prompt_save,
        write_save_output,
    };
    use imewl_core::options::CodeGenerationOptions;

    #[test]
    fn prompt_save_skips_direct_export_and_missing_bytes() {
        let merge_flags = JobFlags {
            merge_output: true,
            ..JobFlags::default()
        };
        assert!(
            !should_prompt_save(&merge_flags, None, 10),
            "缺少内存字节时不应提示保存"
        );
        let direct = JobFlags {
            direct_export: true,
            ..merge_flags.clone()
        };
        let req = super::SaveDialogRequest {
            suggested_name: "a.txt".into(),
            bytes: vec![1],
        };
        assert!(
            !should_prompt_save(&direct, Some(&req), 10),
            "直接导出不应提示保存"
        );
        assert!(
            should_prompt_save(&merge_flags, Some(&req), 10),
            "有内存字节且合并导出应提示保存"
        );
        let stream = JobFlags {
            stream_export: true,
            export_path: "/tmp/out.txt".into(),
            ..merge_flags
        };
        assert!(
            should_prompt_save(&stream, None, 10),
            "流式导出可从目标文件复制保存"
        );
    }

    #[test]
    fn write_save_output_missing_bytes_is_error_not_fake_success() {
        let dir = std::env::temp_dir().join(format!("imewl-gui-save-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let target = dir.join("out.txt");
        let _ = std::fs::remove_file(&target);
        let res = write_save_output(
            &target,
            None,
            &JobFlags {
                merge_output: true,
                ..JobFlags::default()
            },
        );
        assert!(res.is_err(), "缺少字节且无流式目标时必须返回错误");
        assert!(!target.exists(), "不得虚报写出文件");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn codegen_prefs_apply_to_code_generation_options() {
        let prefs = UiPrefs {
            keep_english: false,
            keep_english_alt: true,
            prefix_english: false,
            keep_number: false,
            keep_number_alt: false,
            chs_number: true,
            keep_punctuation: true,
            keep_punctuation_alt: false,
            full_width: true,
            ..UiPrefs::default()
        };
        let mut opts = CodeGenerationOptions::default();
        apply_codegen_prefs(&prefs, &mut opts);
        assert!(!opts.keep_english_in_code);
        assert!(!opts.prefix_english_with_underscore);
        assert!(opts.keep_number_in_code);
        assert!(opts.translate_numbers_to_chinese);
        assert!(opts.keep_punctuation_in_code);
        assert!(opts.convert_full_width);
    }

    #[test]
    fn import_filters_are_bare_extensions() {
        for (name, ext) in IMPORT_FILE_FILTERS {
            assert!(!ext.contains('.'), "{name} 的过滤器带了点: {ext}");
            assert!(
                !ext.contains('*') || ext == "*",
                "{name} 的过滤器带了通配符: {ext}"
            );
        }
        assert_eq!(IMPORT_FILE_FILTERS.last().unwrap().1, "*");
    }
}
