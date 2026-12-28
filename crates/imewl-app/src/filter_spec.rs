// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 过滤条件 DSL 解析：`-f/--filter` 字符串 → `FilterConfig`。
//!
//! 纯参数映射，不执行过滤；`FilterConfig` 各开关的语义由 `imewl-core` 过滤器链实现。
//! Try 模式：非法条件返回 `invalid-filter` 的 `CliError`，用户输入路径不 panic。

use imewl_core::error::{CliError, ErrorCode};
use imewl_core::options::FilterConfig;

/// `len:` 条件省略上限时的缺省值。
pub const FILTER_LENGTH_MAX: i32 = 9999;
/// `rank:` 条件省略上限时的缺省值。
pub const FILTER_RANK_MAX: i32 = 999999;
/// 错误文案中列出的合法条件形状（与 `--json` 失败输出金样一致）。
pub const FILTER_SPEC_USAGE: &str =
    "支持 len:min-max、rank:min-max、rm:eng、rm:num、rm:space、rm:pun";

/// 未知条件的结构化错误，消息包含非法片段，无 `target`（退出码 1）。
pub fn invalid_filter(part: &str) -> CliError {
    CliError::new(
        ErrorCode::InvalidFilter,
        format!("无效的过滤参数: \"{part}\"（{FILTER_SPEC_USAGE}）"),
    )
}

/// 数字区间形状错误：不是 `min` 或 `min-max` 形式的整数区间。
fn invalid_range(part: &str) -> CliError {
    CliError::new(
        ErrorCode::InvalidFilter,
        format!("无效的过滤参数: \"{part}\"（应为 min 或 min-max 形式的数字区间）"),
    )
}

/// 非法区间：下限大于上限。
fn invalid_interval(part: &str) -> CliError {
    CliError::new(
        ErrorCode::InvalidFilter,
        format!("无效的过滤参数: \"{part}\"（区间下限不能大于上限）"),
    )
}

/// 解析 `min` 或 `min-max`；超出 `i32` 或含多余分隔符均视为非法形状。
fn parse_range(text: &str, part: &str, default_max: i32) -> Result<(i32, i32), CliError> {
    let mut segments = text.split('-');
    let min = segments
        .next()
        .and_then(|s| s.parse::<i32>().ok())
        .ok_or_else(|| invalid_range(part))?;
    let max = match segments.next() {
        None => default_max,
        Some(s) => s.parse::<i32>().map_err(|_| invalid_range(part))?,
    };
    if segments.next().is_some() {
        return Err(invalid_range(part));
    }
    if min > max {
        return Err(invalid_interval(part));
    }
    Ok((min, max))
}

/// 解析以 `|` 分隔的条件串到 `FilterConfig`；空串返回 `Ok(None)` 表示未指定过滤。
///
/// 未由 DSL 设置的字段保持默认值：`word_rank_percentage = 100`（不过滤）、
/// `ignore_first_cjk`/`ignore_no_alphabet_code` 及替换开关均为 false、
/// `no_filter = false` 且整体 `is_noop()` 为真（无显式过滤条件时）。
pub fn try_parse_filter_spec(spec: Option<&str>) -> Result<Option<FilterConfig>, CliError> {
    let spec = spec.unwrap_or("");
    if spec.is_empty() {
        return Ok(None);
    }

    let mut config = FilterConfig::default();
    for part in spec.split('|') {
        // 空片段（如 "len:2|"）没有可指认的名称，报告整个条件串以便定位。
        if part.is_empty() {
            return Err(invalid_filter(spec));
        }
        if let Some(text) = part.strip_prefix("len:") {
            let (from, to) = parse_range(text, part, FILTER_LENGTH_MAX)?;
            config.word_length_from = from;
            config.word_length_to = to;
        } else if let Some(text) = part.strip_prefix("rank:") {
            let (from, to) = parse_range(text, part, FILTER_RANK_MAX)?;
            config.word_rank_from = from;
            config.word_rank_to = to;
        } else {
            match part {
                "rm:eng" => config.ignore_english = true,
                "rm:num" => config.ignore_number = true,
                "rm:space" => config.ignore_space = true,
                "rm:pun" => config.ignore_punctuation = true,
                _ => return Err(invalid_filter(part)),
            }
        }
    }
    Ok(Some(config))
}

/// 解析条件串；`None`/空串表示不启用过滤，返回默认 `FilterConfig`。
pub fn parse_filter_spec(spec: Option<&str>) -> Result<FilterConfig, CliError> {
    Ok(try_parse_filter_spec(spec)?.unwrap_or_default())
}
