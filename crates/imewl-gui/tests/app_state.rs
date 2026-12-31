// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 任务 6.1 状态模型单元测试：`lib.rs` 接线完成前用 `#[path]` 直接包含源码。

#![allow(dead_code)]

#[path = "../src/app_state.rs"]
mod app_state;

use std::path::{Path, PathBuf};

use app_state::{
    AppState, FILE_SEPARATOR, FormatItem, Formats, NO_SHUANGPIN, OutputTarget, PLACEHOLDER,
    WETYPE_ID, WETYPE_OVERWRITE_LABEL, WINDOW_TITLE,
};
use imewl_app::output::list_formats_text;
use imewl_app::request_factory::{ConversionRequestFactory, SHUANGPIN_SCHEMES};
use imewl_core::model::ExistingDataMode;

/// 共享工厂在转换前校验输入存在性，测试参数使用仓库内真实文件。
fn existing_input() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")
}

/// 从 `--list-formats` 人类可读清单中提取某一段的 id 顺序。
fn ids_of(text: &str) -> Vec<&str> {
    text.lines()
        .skip(1)
        .filter_map(|line| line.split_whitespace().next())
        .collect()
}

#[test]
fn format_models_follow_list_formats_order() {
    assert_eq!(WINDOW_TITLE, "深蓝词库转换");
    let formats = Formats::load();
    assert_eq!(formats.import.len(), 56);
    assert_eq!(formats.export.len(), 49);

    let text = list_formats_text();
    let (import_text, export_text) = text.split_once("支持的输出格式：").unwrap();
    assert_eq!(
        formats
            .import
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        ids_of(import_text)
    );
    assert_eq!(
        formats
            .export
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        ids_of(export_text)
    );

    for (model, items) in [
        (formats.import_model(), &formats.import),
        (formats.export_model(), &formats.export),
    ] {
        assert_eq!(model[0], PLACEHOLDER);
        assert_eq!(model.len(), items.len() + 1);
        for (index, item) in items.iter().enumerate() {
            // 下拉项只展示格式名称，与 C# 版菜单一致（不再拼接内部 id）
            assert_eq!(model[index + 1], item.name);
        }
    }
    // 微信输入法词库已加密，不再出现在 GUI 下拉列表中
    assert!(formats.import_by_id(WETYPE_ID).is_none());
    assert!(formats.export_by_id(WETYPE_ID).is_none());
}

/// wetype 已从列表隐藏，但 AppState 的 wetype 选项逻辑保留：测试时直接注入目录型格式项。
fn inject_wetype_export(state: &mut AppState) {
    if state.formats.export_by_id(WETYPE_ID).is_none() {
        state.formats.export.push(FormatItem {
            id: WETYPE_ID.to_string(),
            name: "微信输入法".to_string(),
            is_binary: true,
            extension: String::new(),
            is_directory: true,
        });
    }
}

#[test]
fn default_state_does_not_convert_and_wetype_options_toggle() {
    let mut state = AppState::new();
    assert_eq!(state.import_combo_index(), 0);
    assert_eq!(state.export_combo_index(), 0);
    assert!(!state.can_convert());
    assert!(!state.show_wetype_options());
    assert!(WETYPE_OVERWRITE_LABEL.contains("默认合并、只增不删"));

    inject_wetype_export(&mut state);
    assert!(state.select_export_by_id(WETYPE_ID));
    assert!(state.show_wetype_options());
    assert_eq!(state.export_id(), Some(WETYPE_ID));
    assert_eq!(
        state.export_combo_index(),
        i32::try_from(state.formats.export_by_id(WETYPE_ID).unwrap() + 1).unwrap()
    );

    // 切换为其他输出格式时隐藏，并清除覆盖开关。
    state.overwrite_wetype = true;
    state.select_export_by_id("sgpy");
    assert!(!state.show_wetype_options());
    assert!(!state.overwrite_wetype);

    // 越界/占位索引视为未选择。
    state.set_export_combo_index(0);
    assert_eq!(state.export_index, None);
    state.set_import_combo_index(10_000);
    assert_eq!(state.import_index, None);
    assert!(!state.can_convert());
}

#[test]
fn multiple_file_paths_are_separated() {
    let mut state = AppState::new();
    assert_eq!(state.file_paths_text(), "");
    let second = PathBuf::from("b").join("c.txt");
    state.set_files(vec![
        PathBuf::from("a.txt"),
        second.clone(),
        PathBuf::from("d.txt"),
    ]);
    assert_eq!(
        state.file_paths_text(),
        format!(
            "a.txt{FILE_SEPARATOR}{}{FILE_SEPARATOR}d.txt",
            second.display()
        )
    );
    state.add_files(vec![PathBuf::from("e.txt")]);
    assert!(
        state
            .file_paths_text()
            .ends_with(&format!("{FILE_SEPARATOR}e.txt"))
    );
    assert!(!state.can_convert());
    assert!(state.select_import_by_id("scel"));
    assert!(state.select_export_by_id("sgpy"));
    assert!(state.can_convert());
}

#[test]
fn detection_only_applies_to_single_known_import_format() {
    let mut state = AppState::new();
    assert!(state.select_import_by_id("sgpy"));
    state.set_files(vec![PathBuf::from("in.scel")]);
    assert!(state.apply_detection(Some("scel")));
    assert_eq!(state.import_id(), Some("scel"));

    // 识别失败或未知 ID 保留手动选择。
    assert!(!state.apply_detection(None));
    assert!(!state.apply_detection(Some("")));
    assert!(!state.apply_detection(Some("not-a-format")));
    assert_eq!(state.import_id(), Some("scel"));

    // 多文件不覆盖手动选择。
    assert!(state.select_import_by_id("sgpy"));
    state.add_files(vec![PathBuf::from("second.scel")]);
    assert!(!state.apply_detection(Some("scel")));
    assert_eq!(state.import_id(), Some("sgpy"));
}

#[test]
fn shuangpin_selection_maps_to_scheme() {
    let model = AppState::shuangpin_model();
    assert_eq!(model[0], NO_SHUANGPIN);
    assert_eq!(model.len(), SHUANGPIN_SCHEMES.len() + 1);
    assert_eq!(model[1], SHUANGPIN_SCHEMES[0]);

    let mut state = AppState::new();
    assert_eq!(state.shuangpin_scheme(), None);
    state.shuangpin_index = 1;
    assert_eq!(state.shuangpin_scheme(), Some(SHUANGPIN_SCHEMES[0]));
    state.shuangpin_index = SHUANGPIN_SCHEMES.len();
    assert_eq!(state.shuangpin_scheme(), SHUANGPIN_SCHEMES.last().copied());
    state.shuangpin_index = SHUANGPIN_SCHEMES.len() + 1;
    assert_eq!(state.shuangpin_scheme(), None);
}

#[test]
fn switches_map_to_request_params_and_factory_request() {
    let mut state = AppState::new();
    assert!(state.select_import_by_id("scel"));
    assert!(state.select_export_by_id("sgpy"));
    state.set_files(vec![existing_input(), existing_input()]);
    state.shuangpin_index = 1;
    state.direct_export = true;
    state.show_less = true;

    let base = Path::new("out").join("result.txt");
    let output = state.output_value(&base);
    assert_eq!(state.output_target(), OutputTarget::SingleFile);
    assert_eq!(output, base.to_string_lossy());
    let params = state.request_params(Some(output));
    assert_eq!(params.input_format.as_deref(), Some("scel"));
    assert_eq!(params.output_format.as_deref(), Some("sgpy"));
    assert_eq!(params.input_files.len(), 2);
    assert_eq!(params.shuangpin.as_deref(), Some(SHUANGPIN_SCHEMES[0]));
    assert!(!params.stream_output);
    assert_eq!(params.wetype_mode, None);
    let produced = ConversionRequestFactory::create(&params).unwrap();
    assert!(produced.request.merge_to_one_file);
    assert_eq!(
        produced.request.options.shuangpin_scheme.as_deref(),
        Some(SHUANGPIN_SCHEMES[0])
    );
    assert_eq!(produced.request.input_paths.len(), 2);

    // 逐文件 + 流式导出。
    state.merge_output = false;
    state.stream_export = true;
    let dir = state.output_value(Path::new("dist"));
    assert!(dir.ends_with(std::path::MAIN_SEPARATOR));
    assert_eq!(state.output_target(), OutputTarget::Directory);
    let params = state.request_params(Some(dir));
    assert!(params.stream_output);
    let produced = ConversionRequestFactory::create(&params).unwrap();
    assert!(produced.request.stream_output);
    assert!(produced.request.output_path.is_none());
    assert!(produced.request.output_directory.is_none());
}

#[test]
fn wetype_overwrite_maps_to_replace_mode() {
    let mut state = AppState::new();
    assert!(state.select_import_by_id("scel"));
    inject_wetype_export(&mut state);
    assert!(state.select_export_by_id(WETYPE_ID));
    state.set_files(vec![existing_input()]);
    state.overwrite_wetype = true;
    assert_eq!(state.wetype_mode().as_deref(), Some("replace"));
    let params = state.request_params(Some(state.output_value(Path::new("out"))));
    assert_eq!(params.wetype_mode.as_deref(), Some("replace"));
    let produced = ConversionRequestFactory::create(&params).unwrap();
    assert_eq!(
        produced.request.options.export.existing_data_mode,
        ExistingDataMode::Replace
    );

    // 默认合并（None 由共享工厂解析为 Merge）。
    state.overwrite_wetype = false;
    assert_eq!(state.wetype_mode(), None);
    let produced = ConversionRequestFactory::create(
        &state.request_params(Some(state.output_value(Path::new("out")))),
    )
    .unwrap();
    assert_eq!(
        produced.request.options.export.existing_data_mode,
        ExistingDataMode::Merge
    );
}

#[test]
fn progress_ratio_and_conversion_guard() {
    let mut state = AppState::new();
    state.set_progress_percent(37);
    assert_eq!((state.progress_ratio() * 100.0).round() as u32, 37);
    state.set_progress_percent(500);
    assert_eq!(state.progress_ratio(), 1.0);

    assert!(state.select_import_by_id("scel"));
    assert!(state.select_export_by_id("sgpy"));
    state.set_files(vec![PathBuf::from("a.scel")]);
    assert!(state.can_convert());
    state.converting = true;
    assert!(!state.can_convert());
}
