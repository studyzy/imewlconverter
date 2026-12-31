// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 行式格式：Rime/Wanxiang（YAML 子集）、Rime UserDb、Gboard 文本、libime 文本。

use imewl_core::error::Result;
use imewl_core::model::{CodeType, SortType, WordCode, WordEntry};
use imewl_core::options::{ExportOptions, ImportOptions};

use crate::special_formats::{decode_text, sort_by_rank_descending, utf8_bytes};
use crate::traits::ExportOutcome as ExportResult;

// ---------------------------------------------------------------------------
// 解析公共件
// ---------------------------------------------------------------------------

/// 按 LF 切行并去掉行尾 CR；C# StreamReader.ReadLine 同样归一化换行。
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
}

/// 行式 YAML 子集头部判定：文档边界、ASCII 键行、列表项、注释与空行。
fn is_yaml_metadata(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return true;
    }
    if trimmed == "---" || trimmed == "..." {
        return true;
    }
    if trimmed.starts_with("- ") {
        return true;
    }
    is_yaml_key_line(trimmed)
}

/// 键为 ASCII 标识符的 `key: value` 行。
fn is_yaml_key_line(text: &str) -> bool {
    let bytes = text.as_bytes();
    let Some(colon) = bytes.iter().position(|&b| b == b':') else {
        return false;
    };
    if colon == 0 || !bytes[0].is_ascii_alphabetic() && bytes[0] != b'_' {
        return false;
    }
    bytes[1..colon]
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b' ' | b'\t'))
}

fn has_cjk(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c as u32, 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x323AF | 0x3007))
}

/// Rime/Wanxiang 共用的行解析：word \t code \t rank。
fn parse_yaml_line(line: &str, code_type: CodeType) -> Option<WordEntry> {
    let parts: Vec<&str> = line.split('\t').collect();
    let word = parts.first()?.trim();
    if word.is_empty() {
        return None;
    }
    if parts.len() == 1 && !has_cjk(word) {
        return None;
    }
    let code = parts.get(1).copied().unwrap_or("");
    let rank = parts
        .get(2)
        .and_then(|s| s.trim().parse::<i32>().ok())
        .unwrap_or(0);
    let segments: Vec<String> = code
        .split(' ')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    Some(
        WordEntry::new(word)
            .with_rank(rank)
            .with_code(WordCode::from_single(segments))
            .with_code_type(code_type),
    )
}

fn parse_yaml_dict(
    input: &[u8],
    options: &ImportOptions,
    code_type: CodeType,
) -> Result<Vec<WordEntry>> {
    let text = decode_text(input, options)?;
    let mut entries = Vec::new();
    for line in lines(&text) {
        if is_yaml_metadata(line) {
            continue;
        }
        if let Some(entry) = parse_yaml_line(line, code_type) {
            entries.push(entry);
        }
    }
    Ok(entries)
}

// ---------------------------------------------------------------------------
// 导入
// ---------------------------------------------------------------------------

pub fn parse_rime(input: &[u8], options: &ImportOptions) -> Result<Vec<WordEntry>> {
    parse_yaml_dict(input, options, CodeType::Pinyin)
}

pub fn parse_wanxiang(input: &[u8], options: &ImportOptions) -> Result<Vec<WordEntry>> {
    parse_yaml_dict(input, options, CodeType::WanxiangPinyin)
}

/// Rime UserDb：`code\tword\trank`，编码在前、词面在后。
pub fn parse_rimedb(input: &[u8], options: &ImportOptions) -> Result<Vec<WordEntry>> {
    let text = decode_text(input, options)?;
    let mut entries = Vec::new();
    for line in lines(&text) {
        if line.trim().is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 2 {
            continue;
        }
        let segments: Vec<String> = parts[0]
            .split(' ')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let rank = parts
            .get(2)
            .and_then(|s| s.trim().parse::<i32>().ok())
            .unwrap_or(0);
        entries.push(
            WordEntry::new(parts[1])
                .with_rank(rank)
                .with_code(WordCode::from_single(segments))
                .with_code_type(CodeType::Pinyin),
        );
    }
    Ok(entries)
}

/// Gboard 文本：`pinyin\tword\tzh-CN`，首行 `# Gboard Dictionary version:1` 为头。
pub fn parse_gboard(input: &[u8], options: &ImportOptions) -> Result<Vec<WordEntry>> {
    let text = decode_text(input, options)?;
    let mut entries = Vec::new();
    for line in lines(&text) {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 2 {
            continue;
        }
        entries.push(
            WordEntry::new(parts[1])
                .with_code(WordCode::from_single([parts[0].to_string()]))
                .with_code_type(CodeType::UserDefine),
        );
    }
    Ok(entries)
}

/// fcitx `escapeForValue`：含空白/引号/反斜杠时用引号包裹并转义。
pub fn escape_libime_value(text: &str) -> String {
    let need_escape = text
        .chars()
        .any(|c| matches!(c, '\u{c}' | '\n' | '\r' | '\t' | '\u{b}' | ' ' | '"' | '\\'));
    let mut out = String::with_capacity(text.len() + 2);
    if need_escape {
        out.push('"');
    }
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{b}' => out.push_str("\\v"),
            _ => out.push(c),
        }
    }
    if need_escape {
        out.push('"');
    }
    out
}

/// fcitx `consumeMaybeEscapedValue` 的逐 token 切分。
fn tokenize_libime(line: &str) -> Vec<String> {
    const WHITESPACE: &[char] = &['\u{c}', '\n', '\r', '\t', '\u{b}', ' '];
    let chars: Vec<char> = line.chars().collect();
    let mut tokens = Vec::new();
    let mut pos = 0usize;
    while pos < chars.len() {
        while pos < chars.len() && WHITESPACE.contains(&chars[pos]) {
            pos += 1;
        }
        if pos == chars.len() {
            break;
        }
        let start = pos;
        if chars[pos] == '"' {
            let mut value = String::new();
            let mut escaping = false;
            let mut closed = false;
            let mut i = pos + 1;
            while i < chars.len() {
                let c = chars[i];
                if escaping {
                    value.push(match c {
                        'n' => '\n',
                        'f' => '\u{c}',
                        'r' => '\r',
                        't' => '\t',
                        'v' => '\u{b}',
                        other => other,
                    });
                    escaping = false;
                } else if c == '\\' {
                    escaping = true;
                } else if c == '"' {
                    closed = true;
                    i += 1;
                    break;
                } else {
                    value.push(c);
                }
                i += 1;
            }
            if closed {
                tokens.push(value);
                pos = i;
                continue;
            }
        }
        // 未加引号或引号未闭合：读到下一个空白。
        while pos < chars.len() && !WHITESPACE.contains(&chars[pos]) {
            pos += 1;
        }
        tokens.push(chars[start..pos].iter().collect());
    }
    tokens
}

/// libime 文本词库：`word pinyin [weight]`，权重为对数尺度浮点。
pub fn parse_libimetxt(input: &[u8], options: &ImportOptions) -> Result<Vec<WordEntry>> {
    let text = decode_text(input, options)?;
    let mut entries = Vec::new();
    for line in lines(&text) {
        let parts = tokenize_libime(line);
        if parts.len() != 2 && parts.len() != 3 {
            continue;
        }
        let segments: Vec<String> = parts[1]
            .split('\'')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        if segments.is_empty() {
            continue;
        }
        let rank = if let Some(weight_text) = parts.get(2) {
            match weight_text.parse::<f32>() {
                Ok(weight) if weight.is_finite() => libime_rank_from_weight(weight),
                _ => continue,
            }
        } else {
            0
        };
        entries.push(
            WordEntry::new(&parts[0])
                .with_rank(rank)
                .with_code(WordCode::from_single(segments))
                .with_code_type(CodeType::Pinyin),
        );
    }
    Ok(entries)
}

/// libime 权重 → 正整数词频；基准词频 10。
pub fn libime_rank_from_weight(weight: f32) -> i32 {
    let rank = 10f64.powf(f64::from(weight) + 1.0);
    rank.round().clamp(1.0, i32::MAX as f64) as i32
}

/// 正整数词频 → libime 权重（限制在 [-6, 6]）。
pub fn libime_weight_from_rank(rank: i32) -> f32 {
    let weight = (f64::from(rank.max(1)).log10() - 1.0) as f32;
    if weight.is_finite() {
        weight.clamp(-6.0, 6.0)
    } else {
        0.0
    }
}

fn format_weight(weight: f32) -> String {
    // Rust 的 Display 对 f32 输出最短可往返表示，与 C# "R" 格式语义一致。
    format!("{weight}")
}

// ---------------------------------------------------------------------------
// 导出
// ---------------------------------------------------------------------------

fn outcome(entry_count: usize, text: &str, bom: bool) -> Result<ExportResult> {
    Ok(ExportResult {
        entry_count,
        bytes: utf8_bytes(text, bom),
    })
}

/// 生成 `word\tcode\trank` 行；code 用空格连接各音节。
fn yaml_entry_lines(entries: &[WordEntry], options: &ExportOptions) -> (usize, String) {
    // An explicit order has already been applied by the conversion pipeline.
    let sorted = (options.sort_type == SortType::Default).then(|| sort_by_rank_descending(entries));
    let mut text = String::new();
    let mut count = 0usize;
    for entry in sorted.as_deref().unwrap_or(entries) {
        let code = entry
            .code
            .as_ref()
            .map(|c| c.get_primary_code_with(" "))
            .unwrap_or_default();
        if code.is_empty() {
            continue;
        }
        text.push_str(&entry.word);
        text.push('\t');
        text.push_str(&code);
        text.push('\t');
        text.push_str(&entry.rank.to_string());
        text.push('\n');
        count += 1;
    }
    (count, text)
}

pub fn export_rime(entries: &[WordEntry], options: &ExportOptions) -> Result<ExportResult> {
    let (count, text) = yaml_entry_lines(entries, options);
    outcome(count, &text, false)
}

const WANXIANG_HEADER: &str = concat!(
    "# Rime dictionary\n",
    "# encoding: utf-8\n",
    "\n",
    "---\n",
    "name: wanxiang\n",
    "version: \"LTS\"\n",
    "sort: by_weight\n",
    "..."
);

pub fn export_wanxiang(entries: &[WordEntry], options: &ExportOptions) -> Result<ExportResult> {
    let (count, body) = yaml_entry_lines(entries, options);
    let mut text = String::from(WANXIANG_HEADER);
    text.push('\n');
    text.push_str(&body);
    outcome(count, &text, false)
}

pub fn export_gboard(entries: &[WordEntry], _options: &ExportOptions) -> Result<ExportResult> {
    let mut text = String::from("# Gboard Dictionary version:1\n");
    let mut count = 0usize;
    for entry in entries {
        let pinyin = entry
            .code
            .as_ref()
            .map(|c| c.get_primary_code_with(""))
            .unwrap_or_default();
        if pinyin.trim().is_empty() || entry.word.trim().is_empty() {
            continue;
        }
        text.push_str(&pinyin);
        text.push('\t');
        text.push_str(&entry.word);
        text.push_str("\tzh-CN\n");
        count += 1;
    }
    outcome(count, &text, false)
}

pub fn export_libimetxt(entries: &[WordEntry], _options: &ExportOptions) -> Result<ExportResult> {
    let mut text = String::new();
    let mut count = 0usize;
    for entry in entries {
        let pinyin = entry
            .code
            .as_ref()
            .map(|c| c.get_primary_code_with("'"))
            .unwrap_or_default();
        if pinyin.is_empty() {
            continue;
        }
        let pinyin = pinyin.replace("lue", "lve").replace("nue", "nve");
        let weight = libime_weight_from_rank(entry.rank);
        text.push_str(&escape_libime_value(&entry.word));
        text.push(' ');
        text.push_str(&pinyin);
        text.push(' ');
        text.push_str(&format_weight(weight));
        text.push('\n');
        count += 1;
    }
    outcome(count, &text, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rimedb_parses_third_column_rank() {
        let input = b"ni hao\t\xe4\xbd\xa0\xe5\xa5\xbd\t12345\nhao\t\xe5\xa5\xbd\t88\n";
        let entries = parse_rimedb(input, &ImportOptions::default()).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].rank, 12345);
        assert_eq!(entries[1].rank, 88);
    }

    #[test]
    fn rimedb_rank_fallback_for_missing_or_invalid_column() {
        let input = "ni hao\t你好\nhao\t好\tabc\nshi\t是\t 42 \n";
        let entries = parse_rimedb(input.as_bytes(), &ImportOptions::default()).unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].rank, 0);
        assert_eq!(entries[1].rank, 0);
        assert_eq!(entries[2].rank, 42);
    }
}
