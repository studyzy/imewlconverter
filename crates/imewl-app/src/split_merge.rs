// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 词库拆分 / 合并共享服务：纯逻辑 + 文件 IO，不依赖 GUI 框架与转换管道。
//!
//! 约定（净室实现的可观察行为）：
//! - 拆分以「行」为最小单位，保证分片内词条完整；分片与源文件同目录，命名为
//!   `原名NN.扩展名`（NN 从 01 起、至少两位），并逐字节沿用源文件编码与 BOM。
//! - 合并输入每行是一个 `编码<分隔符>词条`（分隔符为制表符/逗号/空白；
//!   含 CJK 的字段视为词条，另一个字段为编码）；按 `(编码, 词条)` 去重，
//!   可选按编码排序；输出为 Unicode（UTF-16LE + BOM）编码、CRLF 行尾、
//!   `编码\t词条` 格式。

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// 拆分模式。
#[allow(clippy::enum_variant_names)] // 名称对应规格中的 ByLine/BySize/ByLength
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitMode {
    /// 每片行数。
    ByLine(usize),
    /// 每片大小（KB，1 KB = 1024 字节）。
    BySize(usize),
    /// 每片字符数。
    ByLength(usize),
}

impl SplitMode {
    /// 校验参数有效性。
    pub fn validate(self) -> Result<(), SplitError> {
        match self {
            Self::ByLine(0) => Err(SplitError::InvalidParameter("每片行数")),
            Self::BySize(0) => Err(SplitError::InvalidParameter("每片大小（KB）")),
            Self::ByLength(0) => Err(SplitError::InvalidParameter("每片字符数")),
            _ => Ok(()),
        }
    }
}

/// 拆分错误（消息可直接展示给 GUI 用户）。
#[derive(Debug, Error)]
pub enum SplitError {
    #[error("文件内容为空，无需分割")]
    EmptyFile,
    #[error("文件只有 1 行，无需分割")]
    SingleLine,
    #[error("当前参数只生成一个分片，无需分割")]
    SingleShard,
    #[error("分割参数必须大于 0：{0}")]
    InvalidParameter(&'static str),
    #[error("文件 IO 失败：{0}")]
    Io(#[from] std::io::Error),
}

/// 拆分结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SplitResult {
    /// 生成的分片路径（顺序即编号顺序）。
    pub shards: Vec<PathBuf>,
    /// 每个分片的行数。
    pub line_counts: Vec<usize>,
    /// 源文件编码（分片沿用）。
    pub encoding: TextEncoding,
}

/// 文本编码（按 BOM / UTF-8 合法性判定，未知编码按字节透传）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEncoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    /// 未知 / 本地多字节编码（ASCII 兼容），按字节透传。
    Ansi,
}

impl TextEncoding {
    /// 返回编码与 BOM 长度。
    pub fn detect(bytes: &[u8]) -> (Self, usize) {
        if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
            return (Self::Utf8Bom, 3);
        }
        if bytes.starts_with(&[0xFF, 0xFE]) {
            return (Self::Utf16Le, 2);
        }
        if bytes.starts_with(&[0xFE, 0xFF]) {
            return (Self::Utf16Be, 2);
        }
        if std::str::from_utf8(bytes).is_ok() {
            return (Self::Utf8, 0);
        }
        (Self::Ansi, 0)
    }

    /// 一个码元的字节宽度。
    fn unit_size(self) -> usize {
        match self {
            Self::Utf16Le | Self::Utf16Be => 2,
            _ => 1,
        }
    }

    /// 换行符在本编码下的字节形式。
    fn lf(self) -> &'static [u8] {
        match self {
            Self::Utf16Le => &[0x0A, 0x00],
            Self::Utf16Be => &[0x00, 0x0A],
            _ => b"\n",
        }
    }

    /// 回车符在本编码下的字节形式。
    fn cr(self) -> &'static [u8] {
        match self {
            Self::Utf16Le => &[0x0D, 0x00],
            Self::Utf16Be => &[0x00, 0x0D],
            _ => b"\r",
        }
    }

    /// 字节切片中的字符数（用于 ByLength）。
    pub fn char_count(self, bytes: &[u8]) -> usize {
        match self {
            Self::Utf8 | Self::Utf8Bom => std::str::from_utf8(bytes)
                .map(|s| s.chars().count())
                .unwrap_or(bytes.len()),
            Self::Utf16Le | Self::Utf16Be => {
                let le = self == Self::Utf16Le;
                let units: Vec<u16> = bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| {
                        if le {
                            u16::from_le_bytes(*c)
                        } else {
                            u16::from_be_bytes(*c)
                        }
                    })
                    .collect();
                let mut count = units.len();
                let mut i = 0;
                while i + 1 < units.len() {
                    if (0xD800..=0xDBFF).contains(&units[i])
                        && (0xDC00..=0xDFFF).contains(&units[i + 1])
                    {
                        count -= 1; // 代理对是一个字符
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                count
            }
            Self::Ansi => {
                // ASCII 兼容多字节编码：>=0x81 的前导字节与后随字节构成一个字符。
                let mut count = 0;
                let mut i = 0;
                while i < bytes.len() {
                    if bytes[i] >= 0x81 && i + 1 < bytes.len() && bytes[i + 1] >= 0x40 {
                        i += 2;
                    } else {
                        i += 1;
                    }
                    count += 1;
                }
                count
            }
        }
    }

    /// 解码为 Unicode 文本；`bytes` 不含 BOM。
    /// `Ansi` 使用 Latin-1 可逆映射（字节与字符一一对应，保证去重/透传不丢字节）。
    pub fn decode(self, bytes: &[u8]) -> String {
        match self {
            Self::Utf8 | Self::Utf8Bom => String::from_utf8_lossy(bytes).into_owned(),
            Self::Utf16Le | Self::Utf16Be => {
                let le = self == Self::Utf16Le;
                let units = bytes.as_chunks::<2>().0.iter().map(|c| {
                    if le {
                        u16::from_le_bytes(*c)
                    } else {
                        u16::from_be_bytes(*c)
                    }
                });
                char::decode_utf16(units)
                    .map(|r| r.unwrap_or('\u{FFFD}'))
                    .collect()
            }
            Self::Ansi => bytes.iter().map(|&b| b as char).collect(),
        }
    }
}

/// 把任意文件字节解码为文本（自动识别 BOM / UTF-8 / UTF-16）。
pub fn decode_text(bytes: &[u8]) -> String {
    let (enc, bom_len) = TextEncoding::detect(bytes);
    enc.decode(&bytes[bom_len..])
}

/// 一行文本（内容不含行尾符，行尾符原样保留以便逐字节重建）。
struct EncodedLine {
    content: Vec<u8>,
    ending: Vec<u8>,
}

/// 按编码的码元切分行，逐字节保留内容与行尾符。
fn split_lines(enc: TextEncoding, bytes: &[u8]) -> Vec<EncodedLine> {
    let unit = enc.unit_size();
    let lf = enc.lf();
    let cr = enc.cr();
    let mut lines = Vec::new();
    let mut start = 0;
    let mut pos = 0;
    while pos + unit <= bytes.len() {
        if &bytes[pos..pos + unit] == lf {
            let mut content_end = pos;
            let mut ending = Vec::with_capacity(2 * unit);
            if content_end >= start + unit && &bytes[content_end - unit..content_end] == cr {
                content_end -= unit;
                ending.extend_from_slice(cr);
            }
            ending.extend_from_slice(lf);
            lines.push(EncodedLine {
                content: bytes[start..content_end].to_vec(),
                ending,
            });
            start = pos + unit;
            pos = start;
        } else {
            pos += unit;
        }
    }
    if start < bytes.len() {
        lines.push(EncodedLine {
            content: bytes[start..].to_vec(),
            ending: Vec::new(),
        });
    }
    lines
}

/// 按模式把行分组成分片；行是最小单位，单行超限则独占一片。
fn build_shards(
    mode: SplitMode,
    enc: TextEncoding,
    lines: Vec<EncodedLine>,
) -> Vec<Vec<EncodedLine>> {
    let limit = match mode {
        SplitMode::ByLine(n) => n,
        SplitMode::BySize(kb) => kb.saturating_mul(1024),
        SplitMode::ByLength(n) => n,
    };
    let mut shards = Vec::new();
    let mut current = Vec::new();
    let mut usage = 0usize;
    for line in lines {
        let cost = match mode {
            SplitMode::ByLine(_) => 1,
            SplitMode::BySize(_) => line.content.len() + line.ending.len(),
            SplitMode::ByLength(_) => enc.char_count(&line.content),
        };
        if !current.is_empty() && usage + cost > limit {
            shards.push(std::mem::take(&mut current));
            usage = 0;
        }
        usage += cost;
        current.push(line);
    }
    if !current.is_empty() {
        shards.push(current);
    }
    shards
}

/// 拆分文件：分片写入源文件同目录，命名 `原名NN.扩展名`，逐字节沿用源编码与 BOM。
pub fn split_file(path: &Path, mode: SplitMode) -> Result<SplitResult, SplitError> {
    mode.validate()?;
    let bytes = std::fs::read(path)?;
    let (enc, bom_len) = TextEncoding::detect(&bytes);
    if bytes.len() <= bom_len {
        return Err(SplitError::EmptyFile);
    }
    let bom = &bytes[..bom_len];
    let lines = split_lines(enc, &bytes[bom_len..]);
    if lines.is_empty() || lines.iter().all(|l| l.content.is_empty()) {
        return Err(SplitError::EmptyFile);
    }
    if lines.len() == 1 {
        return Err(SplitError::SingleLine);
    }
    let shards = build_shards(mode, enc, lines);
    if shards.len() <= 1 {
        return Err(SplitError::SingleShard);
    }

    let dir = path.parent().unwrap_or_else(|| Path::new(""));
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or(SplitError::InvalidParameter("文件名"))?;
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    let mut outputs = Vec::with_capacity(shards.len());
    let mut line_counts = Vec::with_capacity(shards.len());
    for (i, shard) in shards.iter().enumerate() {
        let name = if ext.is_empty() {
            format!("{stem}{:02}", i + 1)
        } else {
            format!("{stem}{:02}.{ext}", i + 1)
        };
        let out = dir.join(name);
        let mut buf = Vec::new();
        buf.extend_from_slice(bom);
        for line in shard {
            buf.extend_from_slice(&line.content);
            buf.extend_from_slice(&line.ending);
        }
        std::fs::write(&out, buf)?;
        line_counts.push(shard.len());
        outputs.push(out);
    }
    Ok(SplitResult {
        shards: outputs,
        line_counts,
        encoding: enc,
    })
}

/// 合并的最小单位。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MergeEntry {
    pub code: String,
    pub word: String,
}

/// 合并输出行尾（CRLF）。
pub const MERGE_LINE_ENDING: &str = "\r\n";

/// 解析一行词条；空行与 `#` 注释行忽略。
/// 含 CJK 的字段视为词条，另一字段为编码；均不含 CJK 时第一个字段为编码。
pub fn parse_entry_line(line: &str) -> Option<MergeEntry> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let mut fields = line
        .split(|c: char| c == '\t' || c == ',' || c.is_whitespace())
        .filter(|s| !s.is_empty());
    let a = fields.next()?;
    let b = fields.next()?;
    let (code, word) = if contains_cjk(a) && !contains_cjk(b) {
        (b, a)
    } else {
        (a, b)
    };
    Some(MergeEntry {
        code: code.to_owned(),
        word: word.to_owned(),
    })
}

fn contains_cjk(s: &str) -> bool {
    s.chars().any(|c| ('\u{3400}'..='\u{9FFF}').contains(&c))
}

/// 按 `(编码, 词条)` 去重；`sort_by_code` 时按编码再按词条排序，否则保持输入顺序。
pub fn merge_entries(
    entries: impl IntoIterator<Item = MergeEntry>,
    sort_by_code: bool,
) -> Vec<MergeEntry> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for entry in entries {
        if seen.insert(entry.clone()) {
            out.push(entry);
        }
    }
    if sort_by_code {
        out.sort();
    }
    out
}

/// 纯逻辑合并：主词库文本 + 若干附加词库文本。
pub fn merge_texts(main: &str, additional: &[&str], sort_by_code: bool) -> Vec<MergeEntry> {
    let mut entries = Vec::new();
    for text in std::iter::once(main).chain(additional.iter().copied()) {
        for line in text.lines() {
            if let Some(entry) = parse_entry_line(line) {
                entries.push(entry);
            }
        }
    }
    merge_entries(entries, sort_by_code)
}

/// 序列化合并结果：Unicode（UTF-16LE + BOM）编码、CRLF 行尾、`编码\t词条`。
pub fn render_entries(entries: &[MergeEntry]) -> Vec<u8> {
    let mut buf = vec![0xFF, 0xFE];
    for entry in entries {
        let line = format!("{}\t{}{}", entry.code, entry.word, MERGE_LINE_ENDING);
        for unit in line.encode_utf16() {
            buf.extend_from_slice(&unit.to_le_bytes());
        }
    }
    buf
}

/// 合并错误。
#[derive(Debug, Error)]
pub enum MergeError {
    #[error("文件 IO 失败：{0}")]
    Io(#[from] std::io::Error),
}

/// 合并结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeResult {
    pub output: PathBuf,
    pub entry_count: usize,
}

/// 合并文件：主词库 + 附加词库去重（可选按编码排序），写出 Unicode/CRLF 文件。
pub fn merge_files(
    main: &Path,
    additional: &[PathBuf],
    output: &Path,
    sort_by_code: bool,
) -> Result<MergeResult, MergeError> {
    let main_text = decode_text(&std::fs::read(main)?);
    let mut texts = Vec::with_capacity(additional.len());
    for path in additional {
        texts.push(decode_text(&std::fs::read(path)?));
    }
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let entries = merge_texts(&main_text, &refs, sort_by_code);
    std::fs::write(output, render_entries(&entries))?;
    Ok(MergeResult {
        output: output.to_path_buf(),
        entry_count: entries.len(),
    })
}
