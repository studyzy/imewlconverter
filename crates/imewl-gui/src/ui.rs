//! Slint 生成组件与状态模型的接线辅助（任务 6.1）。
//!
//! `slint::include_modules!()` 引入 `build.rs` 编译 `ui/main-window.slint` 生成的
//! `MainWindow`；主线程只需 `mod ui;` 并在回调里调用 `pull_state` / `push_state`。

use slint::{ModelRc, SharedString, VecModel};

use crate::app_state::AppState;

slint::include_modules!();

/// 把状态模型推送到视图（启动接线与每次状态变更后调用）。
pub fn push_state(ui: &MainWindow, state: &AppState) {
    ui.set_import_model(strings(&state.formats.import_model()));
    ui.set_export_model(strings(&state.formats.export_model()));
    ui.set_import_index(state.import_combo_index());
    ui.set_export_index(state.export_combo_index());
    ui.set_file_paths(state.file_paths_text().into());
    ui.set_merge_output(state.merge_output);
    ui.set_stream_export(state.stream_export);
    ui.set_direct_export(state.direct_export);
    ui.set_show_less(state.show_less);
    ui.set_overwrite_wetype(state.overwrite_wetype);
    ui.set_show_wetype_options(state.show_wetype_options());
    ui.set_shuangpin_model(strings(&AppState::shuangpin_model()));
    ui.set_shuangpin_index(i32::try_from(state.shuangpin_index).unwrap_or(0));
    ui.set_progress(state.progress_ratio());
    ui.set_converting(state.converting);
    ui.set_status_text(state.status.as_str().into());
    ui.set_preview_text(state.preview.as_str().into());
}

/// 从视图读回用户交互产生的状态（下拉/开关回调中调用）。
pub fn pull_state(ui: &MainWindow, state: &mut AppState) {
    state.set_import_combo_index(ui.get_import_index());
    state.set_export_combo_index(ui.get_export_index());
    state.merge_output = ui.get_merge_output();
    state.stream_export = ui.get_stream_export();
    state.direct_export = ui.get_direct_export();
    state.show_less = ui.get_show_less();
    state.overwrite_wetype = ui.get_overwrite_wetype();
    state.shuangpin_index = usize::try_from(ui.get_shuangpin_index()).unwrap_or(0);
}

fn strings(values: &[String]) -> ModelRc<SharedString> {
    let items: Vec<SharedString> = values
        .iter()
        .map(|value| SharedString::from(value.as_str()))
        .collect();
    ModelRc::new(VecModel::from(items))
}
