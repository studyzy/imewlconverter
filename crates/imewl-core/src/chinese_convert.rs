// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 简繁转换阶段：使用内嵌只读映射表逐字转换词条文本。
//!
//! 三种模式由 `ChineseConversionMode` 表达；转换只重建 `WordEntry::word`，
//! 编码、词频与编码类型原样保留（与替换变换阶段一致）。

use imewl_codedata::{CharMap, s2t, t2s};

use crate::error::{CoreError, Result};
use crate::model::{ChineseConversionMode, WordEntry};

/// 按单字映射逐字转换文本；表未收录的字符原样保留，映射目标可含多字。
pub fn convert_text(map: &CharMap, text: &str) -> String {
    let mut converted = String::with_capacity(text.len());
    for c in text.chars() {
        match map.get(c) {
            Some(mapped) => converted.push_str(mapped),
            None => converted.push(c),
        }
    }
    converted
}

/// 简繁转换阶段入口；`None` 时原样返回，不加载映射表。
pub fn convert_entries(
    mode: ChineseConversionMode,
    entries: Vec<WordEntry>,
) -> Result<Vec<WordEntry>> {
    let map = match mode {
        ChineseConversionMode::None => return Ok(entries),
        ChineseConversionMode::SimplifiedToTraditional => s2t(),
        ChineseConversionMode::TraditionalToSimplified => t2s(),
    };
    if map.is_empty() {
        return Err(CoreError::ChineseConversion(format!(
            "简繁映射表为空（模式 {mode:?}）"
        )));
    }
    Ok(entries
        .into_iter()
        .map(|entry| {
            let word = convert_text(map, &entry.word);
            entry.with_word(word)
        })
        .collect())
}
