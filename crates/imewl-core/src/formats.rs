// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 格式导入/导出 trait：design 决策 2 中「trait 只保留 IO/格式等真正可替换点」。
//!
//! 由 `imewl-core` 定义，使 `ConversionPipeline` 不反向依赖 `imewl-formats`；
//! `imewl-formats::traits` 重导出这些类型，格式实现无需改动。
//!
//! 统一以字节为边界：导入接收完整字节、导出返回完整字节，使文件输出与 GUI 流式预览
//! 复用同一份结果（对应 conversion-pipeline spec 的「流输出与文件输出等价」场景）。

use crate::error::Result;
use crate::model::WordEntry;
use crate::options::{ExportOptions, ImportOptions};

/// 导入结果。
#[derive(Clone, Debug, Default)]
pub struct ImportOutcome {
    pub entries: Vec<WordEntry>,
}

/// 导出结果：写出的词条数与完整字节内容。
#[derive(Clone, Debug, Default)]
pub struct ExportOutcome {
    pub entry_count: usize,
    pub bytes: Vec<u8>,
}

/// 词库格式导入器。实现必须是无状态、可并发调用的（只读码表通过 `imewl-codedata` 获取）。
pub trait FormatImporter: Send + Sync {
    /// 稳定的格式 ID，与 `imewl-formats::registry::FORMATS` 一致。
    fn id(&self) -> &'static str;

    /// 从完整字节解析词条；`options` 提供显式编码名等导入选项。
    fn import(&self, input: &[u8], options: &ImportOptions) -> Result<ImportOutcome>;
}

/// 词库格式导出器。
pub trait FormatExporter: Send + Sync {
    /// 稳定的格式 ID，与 `imewl-formats::registry::FORMATS` 一致。
    fn id(&self) -> &'static str;

    /// 把词条序列化为完整字节；编码/BOM/换行/元数据由各格式与 `options` 决定。
    fn export(&self, entries: &[WordEntry], options: &ExportOptions) -> Result<ExportOutcome>;
}
