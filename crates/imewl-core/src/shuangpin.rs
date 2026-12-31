// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 双拼方案解析（别名白名单 / 编码类型冲突校验）与双拼替换。
//!
//! 在编码生成之后执行：把 `WordCode` 中的全拼音节按 `Shuangpin.txt` 方案表替换为双拼码；
//! 未指定方案或「全拼」时是恒等变换，导入时携带的编码不会被意外改写。
//! 只改编码，词文本、词频、编码类型与英文标记均保留。

use imewl_codedata::shuangpin;

use crate::error::{CliError, ErrorCode};
use crate::model::{CodeType, WordCode, WordEntry};

/// 别名白名单：`别名 → Shuangpin.txt 表头名`；空串表示全拼（不转换）。
/// 中文表头名未列出时由 [`resolve_scheme`] 回退到码表 `schemes()` 精确匹配。
pub const SHUANGPIN_ALIASES: [(&str, &str); 24] = [
    ("full", ""),
    ("quanpin", ""),
    ("全拼", ""),
    ("xiaohe", "小鹤双拼"),
    ("小鹤", "小鹤双拼"),
    ("ziranma", "自然码"),
    ("自然码", "自然码"),
    ("microsoft", "微软双拼"),
    ("ms", "微软双拼"),
    ("微软", "微软双拼"),
    ("微软双拼", "微软双拼"),
    ("abc", "智能ABC"),
    ("zhinengabc", "智能ABC"),
    ("智能ABC", "智能ABC"),
    ("ziguang", "紫光拼音"),
    ("紫光拼音", "紫光拼音"),
    ("pyjj", "拼音加加"),
    ("拼音加加", "拼音加加"),
    ("xingkong", "星空键道"),
    ("星空键道", "星空键道"),
    ("daniu", "大牛双拼"),
    ("大牛双拼", "大牛双拼"),
    ("xiaolang", "小浪双拼"),
    ("小浪双拼", "小浪双拼"),
];

/// `--shuangpin` 错误文案中列出的可用方案（与 `--json` 失败输出金样一致）。
pub const SHUANGPIN_USAGE: &str = "full, xiaohe, ziranma, microsoft, abc, ziguang, pyjj, xingkong, daniu, xiaolang，或 Shuangpin.txt 表头中文名";

/// 解析别名/表头名为规范化表头名；全拼返回 `None`，未知方案返回 `invalid-shuangpin`。
pub fn resolve_scheme(spec: Option<&str>) -> Result<Option<&'static str>, CliError> {
    let Some(spec) = spec else {
        return Ok(None);
    };
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    for (alias, name) in SHUANGPIN_ALIASES {
        if trimmed.eq_ignore_ascii_case(alias) {
            return Ok((!name.is_empty()).then_some(name));
        }
    }
    if let Some(&name) = shuangpin().schemes().iter().find(|&&s| s == trimmed) {
        return Ok(Some(name));
    }
    Err(CliError::with_target(
        ErrorCode::InvalidShuangpin,
        "--shuangpin",
        format!("未知双拼方案: \"{trimmed}\"（可用: {SHUANGPIN_USAGE}）"),
    ))
}

/// 冲突校验：双拼只作用于全拼（Pinyin）；NoCode 不算冲突（源词库可能自带拼音编码）。
pub fn validate_code_type(scheme: Option<&str>, code_type: CodeType) -> Result<(), CliError> {
    if scheme.is_none() || code_type == CodeType::Pinyin || code_type == CodeType::NoCode {
        return Ok(());
    }
    Err(CliError::new(
        ErrorCode::InvalidSpec,
        format!(
            "--shuangpin 仅适用于拼音编码，但当前编码类型为 {code_type:?}（由 -t/--code-type 或输出格式推断）。请改用 -t pinyin 或去掉 --shuangpin。"
        ),
    ))
}

/// 解析 + 冲突校验一步完成，供转换管道在双拼阶段前调用。
pub fn parse_shuangpin(
    spec: Option<&str>,
    code_type: CodeType,
) -> Result<Option<&'static str>, CliError> {
    let scheme = resolve_scheme(spec)?;
    validate_code_type(scheme, code_type)?;
    Ok(scheme)
}

/// 双拼替换器：持有解析后的方案（可能为「全拼」）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShuangpinConverter {
    scheme: Option<&'static str>,
}

impl ShuangpinConverter {
    /// 由 `--shuangpin` 原始值与目标编码类型构建。
    pub fn new(spec: Option<&str>, code_type: CodeType) -> Result<Self, CliError> {
        Ok(Self {
            scheme: parse_shuangpin(spec, code_type)?,
        })
    }

    pub fn scheme(&self) -> Option<&'static str> {
        self.scheme
    }

    /// 只替换编码；全拼或没有编码时原样返回词条。
    pub fn convert_entry(&self, entry: &WordEntry) -> WordEntry {
        match (entry.code.as_ref(), self.scheme) {
            (Some(code), Some(scheme)) => WordEntry {
                code: Some(replace_code(code, scheme)),
                ..entry.clone()
            },
            _ => entry.clone(),
        }
    }

    /// 双拼阶段入口；全拼时原样返回整批词条。
    pub fn convert(&self, entries: Vec<WordEntry>) -> Vec<WordEntry> {
        if self.scheme.is_none() {
            return entries;
        }
        entries
            .iter()
            .map(|entry| self.convert_entry(entry))
            .collect()
    }
}

/// 逐 segment、逐候选码替换；`'` 分隔的每个音节独立查表，未收录音节保持原样。
pub fn replace_code(code: &WordCode, scheme: &str) -> WordCode {
    WordCode::new(
        code.segments()
            .iter()
            .map(|segment| {
                segment
                    .iter()
                    .map(|candidate| replace_candidate(candidate, scheme))
                    .collect()
            })
            .collect(),
    )
}

fn replace_candidate(candidate: &str, scheme: &str) -> String {
    candidate
        .split('\'')
        .map(|syllable| shuangpin().code(scheme, syllable).unwrap_or(syllable))
        .collect::<Vec<_>>()
        .join("'")
}
