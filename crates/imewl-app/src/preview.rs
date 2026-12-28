// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 转换结果预览服务：文本精简显示、二进制摘要与保存对话框建议文件名。
//!
//! 纯逻辑，不依赖 GUI 框架；GUI 只负责把返回的文本放入预览区/对话框。

/// 超过该字符数且启用「显示更少」时精简显示。
pub const PREVIEW_TRUNCATE_THRESHOLD: usize = 200_000;
/// 精简显示时首尾各保留的字符数。
pub const PREVIEW_EDGE_CHARS: usize = 100_000;
/// 精简显示的提示文字。
pub const PREVIEW_HINT: &str =
    "结果内容超过 200000 字符，已启用「显示更少」，仅显示首尾各 100000 字符：";
/// 首尾之间的省略分隔。
pub const PREVIEW_ELLIPSIS: &str = "\r\n……（中间内容已省略）……\r\n";
/// 无固定默认文件名时使用的文件名主干。
pub const DEFAULT_FILE_STEM: &str = "转换结果";

/// 文本预览结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextPreview {
    /// 预览区显示的文本（精简时含提示与省略分隔）。
    pub text: String,
    /// 是否发生了精简显示。
    pub truncated: bool,
    /// 原始文本字符数。
    pub total_chars: usize,
}

/// 二进制结果摘要。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BinaryPreview {
    /// 导出词条数。
    pub entry_count: u64,
    /// 导出字节数。
    pub byte_count: u64,
}

impl BinaryPreview {
    /// 可读摘要，代替二进制乱码文本。
    pub fn summary(&self) -> String {
        format!(
            "二进制结果：导出 {} 条，共 {} 字节",
            self.entry_count, self.byte_count
        )
    }
}

/// 预览内容。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Preview {
    Text(TextPreview),
    Binary(BinaryPreview),
}

impl Preview {
    /// 预览区显示的文本。
    pub fn display_text(&self) -> String {
        match self {
            Self::Text(p) => p.text.clone(),
            Self::Binary(p) => p.summary(),
        }
    }
}

/// 预览服务（无状态）。
#[derive(Clone, Copy, Debug, Default)]
pub struct PreviewService;

impl PreviewService {
    pub fn new() -> Self {
        Self
    }

    /// 文本结果预览；`show_less` 为「显示更少」开关。
    pub fn preview_text(&self, text: &str, show_less: bool) -> Preview {
        Preview::Text(truncate_text(text, show_less))
    }

    /// 二进制结果预览（只显示摘要）。
    pub fn preview_binary(&self, entry_count: u64, byte_count: u64) -> Preview {
        Preview::Binary(BinaryPreview {
            entry_count,
            byte_count,
        })
    }

    /// 保存对话框建议文件名。
    pub fn suggested_file_name(
        &self,
        extension: Option<&str>,
        fixed_default: Option<&str>,
    ) -> String {
        suggested_file_name(extension, fixed_default)
    }
}

/// 文本精简显示：按字符计数并在字符边界切分，避免截断 UTF-8。
pub fn truncate_text(text: &str, show_less: bool) -> TextPreview {
    let total_chars = text.chars().count();
    if !show_less || total_chars <= PREVIEW_TRUNCATE_THRESHOLD {
        return TextPreview {
            text: text.to_owned(),
            truncated: false,
            total_chars,
        };
    }

    let head: String = text.chars().take(PREVIEW_EDGE_CHARS).collect();
    let tail: String = text
        .chars()
        .skip(total_chars - PREVIEW_EDGE_CHARS)
        .collect();
    let mut display = String::with_capacity(
        PREVIEW_HINT.len() + PREVIEW_ELLIPSIS.len() + head.len() + tail.len(),
    );
    display.push_str(PREVIEW_HINT);
    display.push_str(&head);
    display.push_str(PREVIEW_ELLIPSIS);
    display.push_str(&tail);
    TextPreview {
        text: display,
        truncated: true,
        total_chars,
    }
}

/// 保存对话框建议文件名：固定默认文件名优先，否则「转换结果<扩展名>」。
pub fn suggested_file_name(extension: Option<&str>, fixed_default: Option<&str>) -> String {
    if let Some(name) = fixed_default.filter(|s| !s.is_empty()) {
        return name.to_owned();
    }
    let suffix = match extension.unwrap_or("") {
        "" => String::new(),
        ext if ext.starts_with('.') => ext.to_owned(),
        ext => format!(".{ext}"),
    };
    format!("{DEFAULT_FILE_STEM}{suffix}")
}
