// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! Slint 主窗口的状态模型（任务 6.1）：纯逻辑、无 UI 依赖，可无头测试。
//!
//! 数据来自 `imewl-app` 共享服务：`output::json_formats()` 提供按 `sort_order`
//! 排列的格式清单，`request_factory::RequestParams` 是开关映射的目标形状。
//! 格式识别的具体嗅探由接线层调用共享服务后交给 `apply_detection`，本模块不读文件。

use std::path::{Path, PathBuf};

use imewl_app::output::json_formats;
use imewl_app::request_factory::{RequestParams, SHUANGPIN_SCHEMES};
use serde::Deserialize;

pub const WINDOW_TITLE: &str = "深蓝词库转换";
pub const PLACEHOLDER: &str = "（请选择）";
pub const NO_SHUANGPIN: &str = "不转换（全拼）";
pub const FILE_SEPARATOR: &str = " | ";
pub const WETYPE_ID: &str = "wetype";
pub const WETYPE_OVERWRITE_LABEL: &str = "覆盖个人词条（默认合并、只增不删）";

/// `--list-formats --json` 中的格式项；顺序即 `sort_order` 升序。
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatItem {
    pub id: String,
    pub name: String,
    pub is_binary: bool,
    pub extension: String,
    pub is_directory: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FormatsEnvelope {
    import_formats: Vec<FormatItem>,
    export_formats: Vec<FormatItem>,
}

/// 编译期静态注册表的 GUI 侧只读投影。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Formats {
    pub import: Vec<FormatItem>,
    pub export: Vec<FormatItem>,
}

impl Formats {
    /// 通过共享服务的 `--list-formats --json` 契约读取，顺序与 `--list-formats` 一致。
    pub fn load() -> Self {
        let envelope: FormatsEnvelope = serde_json::from_str(&json_formats())
            .expect("imewl-app 的格式清单是固定形状的契约对象");
        Self {
            import: envelope.import_formats,
            export: envelope.export_formats,
        }
    }

    pub fn import_model(&self) -> Vec<String> {
        combo_model(&self.import)
    }

    pub fn export_model(&self) -> Vec<String> {
        combo_model(&self.export)
    }

    pub fn import_by_id(&self, id: &str) -> Option<usize> {
        self.import.iter().position(|item| item.id == id)
    }

    pub fn export_by_id(&self, id: &str) -> Option<usize> {
        self.export.iter().position(|item| item.id == id)
    }

    pub fn export_item(&self, index: usize) -> Option<&FormatItem> {
        self.export.get(index)
    }
}

fn combo_model(formats: &[FormatItem]) -> Vec<String> {
    std::iter::once(PLACEHOLDER.to_string())
        .chain(formats.iter().map(|item| item.name.clone()))
        .collect()
}

/// 合并/逐文件导出对应的 `-O` 路径形态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputTarget {
    SingleFile,
    Directory,
}

/// GUI 交互状态；格式索引是 `Formats` 列表下标（不含下拉占位项）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppState {
    pub formats: Formats,
    pub import_index: Option<usize>,
    pub export_index: Option<usize>,
    pub input_files: Vec<PathBuf>,
    pub merge_output: bool,
    pub stream_export: bool,
    pub direct_export: bool,
    pub show_less: bool,
    pub overwrite_wetype: bool,
    pub shuangpin_index: usize,
    pub progress_percent: u32,
    pub converting: bool,
    pub status: String,
    pub preview: String,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            formats: Formats::load(),
            import_index: None,
            export_index: None,
            input_files: Vec::new(),
            merge_output: true,
            stream_export: false,
            direct_export: false,
            show_less: true,
            overwrite_wetype: false,
            shuangpin_index: 0,
            progress_percent: 0,
            converting: false,
            status: "欢迎使用深蓝词库转换工具".to_string(),
            preview: String::new(),
        }
    }
}

impl AppState {
    pub fn new() -> Self {
        Self::default()
    }

    // ---- 格式下拉 ----

    /// Slint 下拉索引：0 为占位（未选择），i+1 为格式 i。
    pub fn import_combo_index(&self) -> i32 {
        combo_index(self.import_index)
    }

    pub fn export_combo_index(&self) -> i32 {
        combo_index(self.export_index)
    }

    pub fn set_import_combo_index(&mut self, index: i32) {
        self.import_index = valid_index(index, self.formats.import.len());
    }

    pub fn set_export_combo_index(&mut self, index: i32) {
        self.export_index = valid_index(index, self.formats.export.len());
        if !self.show_wetype_options() {
            self.overwrite_wetype = false;
        }
    }

    pub fn select_import_by_id(&mut self, id: &str) -> bool {
        self.import_index = self.formats.import_by_id(id);
        self.import_index.is_some()
    }

    pub fn select_export_by_id(&mut self, id: &str) -> bool {
        self.export_index = self.formats.export_by_id(id);
        if !self.show_wetype_options() {
            self.overwrite_wetype = false;
        }
        self.export_index.is_some()
    }

    pub fn import_id(&self) -> Option<&str> {
        self.import_index
            .and_then(|index| self.formats.import.get(index))
            .map(|item| item.id.as_str())
    }

    pub fn export_id(&self) -> Option<&str> {
        self.export_index
            .and_then(|index| self.formats.export.get(index))
            .map(|item| item.id.as_str())
    }

    /// 目标为目录型词库时显示微信输入法写入选项（当前仅 wetype 是目录型）。
    pub fn show_wetype_options(&self) -> bool {
        self.export_index
            .and_then(|index| self.formats.export_item(index))
            .is_some_and(|item| item.is_directory && item.id == WETYPE_ID)
    }

    /// 默认未选择或没有输入文件时不触发转换。
    pub fn can_convert(&self) -> bool {
        self.import_index.is_some()
            && self.export_index.is_some()
            && !self.input_files.is_empty()
            && !self.converting
    }

    // ---- 文件与识别 ----

    pub fn set_files(&mut self, files: Vec<PathBuf>) {
        self.input_files = files;
    }

    /// 用户直接在路径框编辑时按 ` | ` 拆分路径。
    pub fn set_paths_text(&mut self, text: &str) {
        self.input_files = text
            .split('|')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(PathBuf::from)
            .collect();
    }

    pub fn add_files(&mut self, files: Vec<PathBuf>) {
        self.input_files.extend(files);
    }

    /// 多个文件路径以 ` | ` 分隔显示。
    pub fn file_paths_text(&self) -> String {
        self.input_files
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(FILE_SEPARATOR)
    }

    /// 应用共享识别服务的结果：仅单文件且识别到有效导入格式时选中，
    /// 识别失败（None/未知 ID）或多文件时保留用户手动选择。
    pub fn apply_detection(&mut self, detected: Option<&str>) -> bool {
        if self.input_files.len() != 1 {
            return false;
        }
        let Some(id) = detected.filter(|id| !id.is_empty()) else {
            return false;
        };
        self.formats.import_by_id(id).is_some_and(|index| {
            self.import_index = Some(index);
            true
        })
    }

    // ---- 双拼 ----

    pub fn shuangpin_model() -> Vec<String> {
        std::iter::once(NO_SHUANGPIN.to_string())
            .chain(SHUANGPIN_SCHEMES.iter().map(|name| (*name).to_string()))
            .collect()
    }

    /// 0 表示不转换（全拼），其余为 `Shuangpin.txt` 表头方案名。
    pub fn shuangpin_scheme(&self) -> Option<&'static str> {
        let index = self.shuangpin_index.checked_sub(1)?;
        SHUANGPIN_SCHEMES.get(index).copied()
    }

    // ---- 开关映射到请求选项 ----

    pub fn output_target(&self) -> OutputTarget {
        if self.merge_output {
            OutputTarget::SingleFile
        } else {
            OutputTarget::Directory
        }
    }

    /// 按合并/逐文件模式生成 `-O` 值；目录形态以平台分隔符结尾。
    pub fn output_value(&self, base: &Path) -> String {
        let mut text = base.to_string_lossy().into_owned();
        if self.output_target() == OutputTarget::Directory
            && !text.chars().last().is_some_and(std::path::is_separator)
        {
            text.push(std::path::MAIN_SEPARATOR);
        }
        text
    }

    /// 覆盖个人词条 → `--wetype-mode replace`；默认 None 由共享工厂解析为 merge。
    pub fn wetype_mode(&self) -> Option<String> {
        (self.show_wetype_options() && self.overwrite_wetype).then(|| "replace".to_string())
    }

    /// 把 GUI 开关映射到共享层 `RequestParams`（`ConversionRequestFactory` 输入）。
    pub fn request_params(&self, output: Option<String>) -> RequestParams {
        RequestParams {
            input_format: self.import_id().map(str::to_string),
            output_format: self.export_id().map(str::to_string),
            input_files: self
                .input_files
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            output,
            shuangpin: self.shuangpin_scheme().map(str::to_string),
            wetype_mode: self.wetype_mode(),
            stream_output: self.stream_export,
            ..RequestParams::default()
        }
    }

    // ---- 进度/状态 ----

    pub fn set_progress_percent(&mut self, percent: u32) {
        self.progress_percent = percent.min(100);
    }

    /// Slint `ProgressIndicator.progress`（0.0–1.0）。
    pub fn progress_ratio(&self) -> f32 {
        self.progress_percent as f32 / 100.0
    }
}

fn combo_index(index: Option<usize>) -> i32 {
    index.map_or(0, |index| i32::try_from(index + 1).unwrap_or(i32::MAX))
}

fn valid_index(index: i32, len: usize) -> Option<usize> {
    usize::try_from(index.checked_sub(1)?)
        .ok()
        .filter(|index| *index < len)
}
