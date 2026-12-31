// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 转换请求与结果：CLI 和 GUI 共用同一套输入输出值对象。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{ConversionError, ExitCodes};
use crate::options::{ConversionOptions, FilterConfig};

/// 一次完整转换的输入描述。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConversionRequest {
    pub input_format_id: String,
    pub output_format_id: String,
    pub input_paths: Vec<PathBuf>,
    /// 输出文件路径；`stream_output` 为 true 时不写文件。
    pub output_path: Option<PathBuf>,
    /// 逐文件导出模式的输出目录（`merge_to_one_file` 为 false 时使用）。
    pub output_directory: Option<PathBuf>,
    /// 合并全部输入到一个输出（默认 true）。
    pub merge_to_one_file: bool,
    /// 导出到内存流供 GUI 预览；结果写入 `ConversionResult::export_content` / `export_data`。
    pub stream_output: bool,
    pub options: ConversionOptions,
    /// None 表示不启用过滤。
    pub filter_config: Option<FilterConfig>,
}

impl ConversionRequest {
    pub fn new(
        input_format_id: impl Into<String>,
        output_format_id: impl Into<String>,
        input_paths: impl IntoIterator<Item = impl Into<PathBuf>>,
    ) -> Self {
        Self {
            input_format_id: input_format_id.into(),
            output_format_id: output_format_id.into(),
            input_paths: input_paths.into_iter().map(Into::into).collect(),
            output_path: None,
            output_directory: None,
            merge_to_one_file: true,
            stream_output: false,
            options: ConversionOptions::default(),
            filter_config: None,
        }
    }

    pub fn with_output_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.output_path = Some(path.into());
        self
    }

    pub fn with_output_directory(mut self, dir: impl Into<PathBuf>) -> Self {
        self.output_directory = Some(dir.into());
        self
    }

    pub fn with_filter_config(mut self, config: FilterConfig) -> Self {
        self.filter_config = Some(config);
        self
    }
}

/// `--json` 成功输出中 `result.outputs` 的单项。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputInfo {
    pub path: String,
    pub entries: usize,
}

/// 完整转换结果；`--json` 的 `result` 对象直接由此序列化（字段顺序固定）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversionResult {
    #[serde(rename = "imported")]
    pub imported_count: usize,
    #[serde(rename = "exported")]
    pub exported_count: usize,
    #[serde(rename = "filtered")]
    pub filtered_count: usize,
    pub outputs: Vec<OutputInfo>,
    pub errors: Vec<ConversionError>,
    /// 流式导出的文本内容（二进制格式用 `export_data`）；不进入 JSON 契约。
    #[serde(skip)]
    pub export_content: Option<String>,
    #[serde(skip)]
    pub export_data: Option<Vec<u8>>,
}

impl ConversionResult {
    pub fn is_success(&self) -> bool {
        self.errors.is_empty()
    }

    /// 至少一个文件成功且至少一个文件失败。
    pub fn is_partial_success(&self) -> bool {
        !self.errors.is_empty() && (self.exported_count > 0 || !self.outputs.is_empty())
    }

    /// 成功 0；部分失败 3；全部失败 2。
    pub fn exit_code(&self) -> i32 {
        if self.errors.is_empty() {
            ExitCodes::SUCCESS
        } else if self.is_partial_success() {
            ExitCodes::PARTIAL_SUCCESS
        } else {
            ExitCodes::INPUT_ERROR
        }
    }
}
