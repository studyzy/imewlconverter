// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 常见单文件二进制格式与 scel/qcel 容器的导入/导出。
//!
//! 覆盖格式 ID：`scel`、`qcel`、`qpyd`、`bdict`、`bcd`、`uwl`、`qj`。
//! 布局依据格式行为基线与保留的数据夹具独立实现：
//! - scel/qcel：固定偏移头 + UTF-16LE 元数据 + 413 项拼音表 + 同音词组；可用 zip 容器封装。
//! - qpyd：0x38 处的 zlib(deflate) 压缩段 + 10 字节索引项。
//! - bdict/bcd：百度声母/韵母索引编码，0x350 起为词条区。
//! - uwl：0x02 编码标志 + 1024 字节分节。
//! - qj：`QINGJIAN` 头 + 24 字节分节表 + 8 字节对齐的 TEXT/KEYS/INDX/SLOT 分节。
//!
//! 输入损坏时返回 `CoreError::Import`（或 `CoreError::Export`）并给出可读原因，
//! 不静默丢弃错误；导出元数据由 `ExportOptions` 的 dictionary_* 字段驱动。

use std::collections::HashMap;
use std::io::{Cursor, Read};

use encoding_rs::{GB18030, UTF_16LE};
use imewl_core::error::{CoreError, Result};
use imewl_core::model::{CodeType, WordCode, WordEntry};
use imewl_core::options::{ExportOptions, ImportOptions};

use crate::traits::{ExportOutcome, FormatExporter, FormatImporter, ImportOutcome};

/// 全部二进制格式导入器（供 `lib.rs` 接线）。
pub fn importers() -> Vec<Box<dyn FormatImporter>> {
    vec![
        Box::new(ScelImporter),
        Box::new(QcelImporter),
        Box::new(QpydImporter),
        Box::new(BdictImporter),
        Box::new(BcdImporter),
        Box::new(UwlImporter),
        Box::new(QjImporter),
    ]
}

/// 全部二进制格式导出器（供 `lib.rs` 接线）。
pub fn exporters() -> Vec<Box<dyn FormatExporter>> {
    vec![
        Box::new(ScelExporter),
        Box::new(BcdExporter),
        Box::new(QjExporter),
    ]
}

/// 按格式 ID 获取导入器；非本模块覆盖的 ID 返回 `None`。
pub fn importer(id: &str) -> Option<Box<dyn FormatImporter>> {
    importers().into_iter().find(|item| item.id() == id)
}

/// 按格式 ID 获取导出器；非本模块覆盖的 ID 返回 `None`。
pub fn exporter(id: &str) -> Option<Box<dyn FormatExporter>> {
    exporters().into_iter().find(|item| item.id() == id)
}

// ---------------------------------------------------------------------------
// 公共小工具
// ---------------------------------------------------------------------------

fn import_error(label: &str, message: impl Into<String>) -> CoreError {
    CoreError::Import {
        file: String::new(),
        message: format!("{label} 词库解析失败: {}", message.into()),
        exception_type: None,
    }
}

fn export_error(label: &str, message: impl Into<String>) -> CoreError {
    CoreError::Export {
        file: String::new(),
        message: format!("{label} 词库导出失败: {}", message.into()),
        exception_type: None,
    }
}

/// UTF-16LE 编码（不写 BOM）；`encoding_rs::Encoding::encode` 对 UTF-16LE
/// 按 WHATWG output encoding 返回 UTF-8，故此处直接展开 UTF-16 码元。
fn utf16le(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out
}

/// UTF-16LE 解码；行为与参考实现的 `Encoding.Unicode.GetString` 一致（非法序列替换）。
fn from_utf16le(bytes: &[u8]) -> String {
    let (text, _) = UTF_16LE.decode_without_bom_handling(bytes);
    text.into_owned()
}

fn from_gb18030(bytes: &[u8]) -> String {
    let (text, _) = GB18030.decode_without_bom_handling(bytes);
    text.into_owned()
}

fn entry(word: String, codes: Vec<String>, rank: i32) -> WordEntry {
    WordEntry::new(word)
        .with_rank(rank)
        .with_code(WordCode::from_single(codes))
        .with_code_type(CodeType::Pinyin)
}

/// 词条的主编码（每段首个候选码），供导出器使用。
fn primary_codes(word: &WordEntry) -> Vec<String> {
    word.code
        .as_ref()
        .map(|code| {
            code.segments()
                .iter()
                .filter_map(|segment| segment.first().cloned())
                .collect()
        })
        .unwrap_or_default()
}

fn u16le(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([data[offset], data[offset + 1]])
}

fn u32le(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ])
}

fn put_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// 有界读取器：任何越界都变成带格式标签与偏移的明确错误。
struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    label: &'static str,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8], label: &'static str) -> Self {
        Self {
            data,
            pos: 0,
            label,
        }
    }

    fn len(&self) -> usize {
        self.data.len()
    }

    fn pos(&self) -> usize {
        self.pos
    }

    fn seek(&mut self, pos: usize) -> Result<()> {
        if pos > self.data.len() {
            return Err(self.err(format!(
                "数据被截断：需要定位到 {pos}，文件仅 {} 字节",
                self.data.len()
            )));
        }
        self.pos = pos;
        Ok(())
    }

    fn err(&self, message: impl Into<String>) -> CoreError {
        import_error(
            self.label,
            format!("偏移 0x{:X}: {}", self.pos, message.into()),
        )
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(count)
            .filter(|end| *end <= self.data.len())
            .ok_or_else(|| {
                self.err(format!(
                    "数据被截断：需要 {count} 字节，剩余 {} 字节",
                    self.data.len().saturating_sub(self.pos)
                ))
            })?;
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16> {
        let bytes = self.take(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn skip(&mut self, count: usize) -> Result<()> {
        self.take(count).map(|_| ())
    }
}

/// zip 容器解包：部分来源把 scel/qcel/qpyd 作为 zip 内的单个文件分发。
/// 非 zip 输入返回 `None`，由各格式解析器直接处理原始字节。
fn unwrap_zip_container(data: &[u8], label: &'static str) -> Result<Option<Vec<u8>>> {
    if !data.starts_with(b"PK\x03\x04") {
        return Ok(None);
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(data))
        .map_err(|err| import_error(label, format!("zip 容器损坏: {err}")))?;
    // 优先取带已知词库扩展名的条目，否则取最大的非目录条目。
    let mut best: Option<(usize, bool, u64)> = None;
    for index in 0..archive.len() {
        let file = archive
            .by_index(index)
            .map_err(|err| import_error(label, format!("zip 容器条目损坏: {err}")))?;
        if file.is_dir() {
            continue;
        }
        let name = file.name().unwrap_or_default().to_ascii_lowercase();
        let is_dict = [".scel", ".qcel", ".qpyd", ".bdict", ".bcd", ".qj"]
            .iter()
            .any(|ext| name.ends_with(ext));
        let size = file.size();
        let better = best.is_none_or(|(_, current_is_dict, current_size)| {
            (is_dict && !current_is_dict) || (is_dict == current_is_dict && size > current_size)
        });
        if better {
            best = Some((index, is_dict, size));
        }
    }
    let (index, _, _) = best.ok_or_else(|| import_error(label, "zip 容器内没有词库文件"))?;
    let mut file = archive
        .by_index(index)
        .map_err(|err| import_error(label, format!("zip 容器条目损坏: {err}")))?;
    let mut out = Vec::with_capacity(file.size() as usize);
    file.read_to_end(&mut out)
        .map_err(|err| import_error(label, format!("zip 条目解压失败: {err}")))?;
    Ok(Some(out))
}

// ---------------------------------------------------------------------------
// scel / qcel 共用容器
// ---------------------------------------------------------------------------

const SCEL_MAGIC: [u8; 4] = [0x40, 0x15, 0x00, 0x00];
const PINYIN_TABLE_OFFSET: usize = 0x1540;
const MAX_PINYIN_TABLE_ENTRIES: u32 = 4096;

/// scel 元数据（UTF-16LE 定长字段，以 NUL 结束）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScelMetadata {
    pub dictionary_id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub sample: String,
}

fn fixed_utf16_field(data: &[u8], offset: usize, size: usize) -> Result<String> {
    let end = offset
        .checked_add(size)
        .filter(|end| *end <= data.len())
        .ok_or_else(|| import_error("scel", "元数据字段越界，文件被截断"))?;
    let text = from_utf16le(&data[offset..end]);
    Ok(text.split('\0').next().unwrap_or("").to_string())
}

/// 读取 scel 头部的编号/名称/类别/描述/示例词，供元数据往返校验。
pub fn read_scel_metadata(data: &[u8]) -> Result<ScelMetadata> {
    if data.len() < PINYIN_TABLE_OFFSET || !data.starts_with(&SCEL_MAGIC) {
        return Err(import_error("scel", "文件头无效，不是有效的 scel 文件"));
    }
    Ok(ScelMetadata {
        dictionary_id: fixed_utf16_field(data, 0x1C, 12)?,
        name: fixed_utf16_field(data, 0x130, 520)?,
        category: fixed_utf16_field(data, 0x338, 520)?,
        description: fixed_utf16_field(data, 0x540, 2048)?,
        sample: fixed_utf16_field(data, 0xD40, 2048)?,
    })
}

fn read_pinyin_table(reader: &mut Reader<'_>) -> Result<(HashMap<u16, String>, usize)> {
    reader.seek(PINYIN_TABLE_OFFSET)?;
    let count = reader.u32()?;
    if count > MAX_PINYIN_TABLE_ENTRIES {
        return Err(reader.err(format!("拼音表长度异常: {count}（文件可能损坏）")));
    }
    let mut table = HashMap::with_capacity(count as usize);
    for _ in 0..count {
        let index = reader.u16()?;
        let size = reader.u16()? as usize;
        let bytes = reader.take(size)?;
        table.insert(index, from_utf16le(bytes));
    }
    Ok((table, count as usize))
}

fn pinyin_from_index(table: &HashMap<u16, String>, table_len: usize, key: u16) -> String {
    table.get(&key).cloned().unwrap_or_else(|| {
        let letter = (key as usize + 97).saturating_sub(table_len);
        char::from_u32(letter as u32)
            .unwrap_or('\u{FFFD}')
            .to_string()
    })
}

/// 读一组同音词：`[同音词数 u16][拼音字节长 u16][拼音索引...][词...]`。
/// 返回 `None` 表示到达数据末尾（qcel 用它结束循环）。
fn read_word_group(
    reader: &mut Reader<'_>,
    table: &HashMap<u16, String>,
    table_len: usize,
    allow_eof: bool,
) -> Result<Option<Vec<WordEntry>>> {
    if allow_eof && reader.pos() >= reader.len() {
        return Ok(None);
    }
    let same_count = reader.u16()?;
    let pinyin_len = reader.u16()? as usize;
    if allow_eof && same_count == 0 && pinyin_len == 0 {
        return Ok(None);
    }
    let pinyin_bytes = reader.take(pinyin_len)?.to_vec();
    let mut codes = Vec::with_capacity(pinyin_len / 2);
    for pair in pinyin_bytes.as_chunks::<2>().0 {
        let key = u16::from_le_bytes(*pair);
        codes.push(pinyin_from_index(table, table_len, key));
    }
    let mut words = Vec::with_capacity(same_count as usize);
    for _ in 0..same_count {
        let word_len = reader.u16()? as usize;
        let bytes = reader.take(word_len)?;
        let word = from_utf16le(bytes);
        // 每词固定 12 字节附加信息（2 + 4 + 6）。
        reader.skip(12)?;
        words.push(entry(word, codes.clone(), 0));
    }
    Ok(Some(words))
}

/// scel/qcel 共用的固定偏移容器解析。
/// `group_count_offset` 为组数（scel 0x120）或词数（qcel 0x124）所在偏移；
/// `count_is_words` 表示计数单位是词条数而非组数。
fn parse_scel_like(
    data: &[u8],
    label: &'static str,
    group_count_offset: usize,
    count_is_words: bool,
) -> Result<Vec<WordEntry>> {
    if data.len() < PINYIN_TABLE_OFFSET + 4 || !data.starts_with(&SCEL_MAGIC) {
        return Err(import_error(
            label,
            "文件头无效或长度不足，不是有效的细胞词库文件",
        ));
    }
    let count = u32le(data, group_count_offset) as usize;
    // 每词条至少 4 字节头 + 2 字节词面 + 12 字节附加信息；用文件长度给出上界。
    let max_count = data.len() / 4 + 1;
    if count > max_count {
        return Err(import_error(
            label,
            format!("文件头词条数异常: {count}（文件可能损坏）"),
        ));
    }
    let mut reader = Reader::new(data, label);
    let (table, table_len) = read_pinyin_table(&mut reader)?;
    let mut entries = Vec::new();
    let mut groups = 0usize;
    loop {
        if count_is_words {
            if entries.len() >= count || reader.pos() >= reader.len() {
                break;
            }
        } else if groups >= count || reader.pos() >= reader.len() {
            break;
        }
        let words = read_word_group(&mut reader, &table, table_len, count_is_words)?
            .ok_or_else(|| reader.err("词组数据不完整"))?;
        groups += 1;
        entries.extend(words);
        if groups >= max_count {
            return Err(reader.err("词组数量超过文件容量，数据已损坏"));
        }
    }
    Ok(entries)
}

/// 搜狗细胞词库导入器。
pub struct ScelImporter;

impl FormatImporter for ScelImporter {
    fn id(&self) -> &'static str {
        "scel"
    }

    fn import(&self, input: &[u8], _options: &ImportOptions) -> Result<ImportOutcome> {
        let bytes = unwrap_zip_container(input, "scel")?;
        let data = bytes.as_deref().unwrap_or(input);
        Ok(ImportOutcome {
            entries: parse_scel_like(data, "scel", 0x120, false)?,
        })
    }
}

/// QQ 分类词库 qcel 导入器（与 scel 共用容器，计数与结束条件不同）。
pub struct QcelImporter;

impl FormatImporter for QcelImporter {
    fn id(&self) -> &'static str {
        "qcel"
    }

    fn import(&self, input: &[u8], _options: &ImportOptions) -> Result<ImportOutcome> {
        let bytes = unwrap_zip_container(input, "qcel")?;
        let data = bytes.as_deref().unwrap_or(input);
        Ok(ImportOutcome {
            entries: parse_scel_like(data, "qcel", 0x124, true)?,
        })
    }
}

// ---------------------------------------------------------------------------
// scel 导出器：固定头、元数据、拼音表、词组与搜狗校验和
// ---------------------------------------------------------------------------

/// 搜狗 scel 标准拼音表（413 个音节），顺序即拼音索引。
const STANDARD_PINYIN_TABLE: &[&str] = &[
    "a", "ai", "an", "ang", "ao", "ba", "bai", "ban", "bang", "bao", "bei", "ben", "beng", "bi",
    "bian", "biao", "bie", "bin", "bing", "bo", "bu", "ca", "cai", "can", "cang", "cao", "ce",
    "cen", "ceng", "cha", "chai", "chan", "chang", "chao", "che", "chen", "cheng", "chi", "chong",
    "chou", "chu", "chua", "chuai", "chuan", "chuang", "chui", "chun", "chuo", "ci", "cong", "cou",
    "cu", "cuan", "cui", "cun", "cuo", "da", "dai", "dan", "dang", "dao", "de", "dei", "den",
    "deng", "di", "dia", "dian", "diao", "die", "ding", "diu", "dong", "dou", "du", "duan", "dui",
    "dun", "duo", "e", "ei", "en", "eng", "er", "fa", "fan", "fang", "fei", "fen", "feng", "fiao",
    "fo", "fou", "fu", "ga", "gai", "gan", "gang", "gao", "ge", "gei", "gen", "geng", "gong",
    "gou", "gu", "gua", "guai", "guan", "guang", "gui", "gun", "guo", "ha", "hai", "han", "hang",
    "hao", "he", "hei", "hen", "heng", "hong", "hou", "hu", "hua", "huai", "huan", "huang", "hui",
    "hun", "huo", "ji", "jia", "jian", "jiang", "jiao", "jie", "jin", "jing", "jiong", "jiu", "ju",
    "juan", "jue", "jun", "ka", "kai", "kan", "kang", "kao", "ke", "kei", "ken", "keng", "kong",
    "kou", "ku", "kua", "kuai", "kuan", "kuang", "kui", "kun", "kuo", "la", "lai", "lan", "lang",
    "lao", "le", "lei", "leng", "li", "lia", "lian", "liang", "liao", "lie", "lin", "ling", "liu",
    "lo", "long", "lou", "lu", "luan", "lue", "lun", "luo", "lv", "ma", "mai", "man", "mang",
    "mao", "me", "mei", "men", "meng", "mi", "mian", "miao", "mie", "min", "ming", "miu", "mo",
    "mou", "mu", "na", "nai", "nan", "nang", "nao", "ne", "nei", "nen", "neng", "ni", "nian",
    "niang", "niao", "nie", "nin", "ning", "niu", "nong", "nou", "nu", "nuan", "nue", "nun", "nuo",
    "nv", "o", "ou", "pa", "pai", "pan", "pang", "pao", "pei", "pen", "peng", "pi", "pian", "piao",
    "pie", "pin", "ping", "po", "pou", "pu", "qi", "qia", "qian", "qiang", "qiao", "qie", "qin",
    "qing", "qiong", "qiu", "qu", "quan", "que", "qun", "ran", "rang", "rao", "re", "ren", "reng",
    "ri", "rong", "rou", "ru", "rua", "ruan", "rui", "run", "ruo", "sa", "sai", "san", "sang",
    "sao", "se", "sen", "seng", "sha", "shai", "shan", "shang", "shao", "she", "shei", "shen",
    "sheng", "shi", "shou", "shu", "shua", "shuai", "shuan", "shuang", "shui", "shun", "shuo",
    "si", "song", "sou", "su", "suan", "sui", "sun", "suo", "ta", "tai", "tan", "tang", "tao",
    "te", "tei", "teng", "ti", "tian", "tiao", "tie", "ting", "tong", "tou", "tu", "tuan", "tui",
    "tun", "tuo", "wa", "wai", "wan", "wang", "wei", "wen", "weng", "wo", "wu", "xi", "xia",
    "xian", "xiang", "xiao", "xie", "xin", "xing", "xiong", "xiu", "xu", "xuan", "xue", "xun",
    "ya", "yan", "yang", "yao", "ye", "yi", "yin", "ying", "yo", "yong", "you", "yu", "yuan",
    "yue", "yun", "za", "zai", "zan", "zang", "zao", "ze", "zei", "zen", "zeng", "zha", "zhai",
    "zhan", "zhang", "zhao", "zhe", "zhei", "zhen", "zheng", "zhi", "zhong", "zhou", "zhu", "zhua",
    "zhuai", "zhuan", "zhuang", "zhui", "zhun", "zhuo", "zi", "zong", "zou", "zu", "zuan", "zui",
    "zun", "zuo",
];

struct PinyinGroup {
    indices: Vec<u16>,
    words: Vec<String>,
}

fn random_dict_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0);
    let mut state = nanos ^ (u64::from(std::process::id()) << 32) ^ 0x9E37_79B9_7F4A_7C15;
    state ^= state >> 12;
    state ^= state << 25;
    state ^= state >> 27;
    format!(
        "{}",
        100_000 + (state.wrapping_mul(2_636_354_613) % 900_000)
    )
}

fn configured<'a>(value: &'a Option<String>, fallback: &'a str) -> &'a str {
    match value {
        Some(text) if !text.trim().is_empty() => text.as_str(),
        _ => fallback,
    }
}

fn write_fixed_utf16(out: &mut Vec<u8>, text: &str, size: usize) {
    let mut bytes = utf16le(text);
    bytes.extend_from_slice(&[0, 0]);
    if bytes.len() > size {
        bytes.truncate(size);
        let len = bytes.len();
        bytes[len - 2] = 0;
        bytes[len - 1] = 0;
    }
    let padding = size - bytes.len();
    out.extend_from_slice(&bytes);
    out.resize(out.len() + padding, 0);
}

fn normalize_scel_pinyin(raw: &str) -> String {
    let lower = raw.to_lowercase();
    let trimmed = lower.trim_end_matches(['0', '1', '2', '3', '4', '5']);
    match trimmed {
        "lve" => "lue".to_string(),
        "nve" => "nue".to_string(),
        other => other.to_string(),
    }
}

fn group_entries(entries: &[WordEntry]) -> Vec<PinyinGroup> {
    let mut index: HashMap<&str, u16> = HashMap::with_capacity(STANDARD_PINYIN_TABLE.len());
    for (position, py) in STANDARD_PINYIN_TABLE.iter().enumerate() {
        index.insert(*py, position as u16);
    }
    let mut groups: HashMap<String, PinyinGroup> = HashMap::new();
    for word in entries {
        let codes: Vec<String> = primary_codes(word)
            .iter()
            .map(|raw| normalize_scel_pinyin(raw))
            .collect();
        if codes.is_empty() || codes.iter().any(|py| !index.contains_key(py.as_str())) {
            continue;
        }
        let key = codes.join("'");
        let group = groups.entry(key).or_insert_with(|| PinyinGroup {
            indices: codes.iter().map(|py| index[py.as_str()]).collect(),
            words: Vec::new(),
        });
        group.words.push(word.word.clone());
    }
    let mut result: Vec<PinyinGroup> = groups.into_values().collect();
    result.sort_by(|left, right| left.indices.cmp(&right.indices));
    result
}

/// 搜狗 scel 校验和：标准 MD5（输入为 0x1540 起的全部字节）。
/// 用保留夹具的文件头校验和验证过：0x0C 起 16 字节 = MD5(data[0x1540..])。
pub fn sougou_checksum(data: &[u8]) -> [u32; 4] {
    const K: [[u32; 16]; 4] = [
        [
            0xD76A_A478,
            0xE8C7_B756,
            0x2420_70DB,
            0xC1BD_CEEE,
            0xF57C_0FAF,
            0x4787_C62A,
            0xA830_4613,
            0xFD46_9501,
            0x6980_98D8,
            0x8B44_F7AF,
            0xFFFF_5BB1,
            0x895C_D7BE,
            0x6B90_1122,
            0xFD98_7193,
            0xA679_438E,
            0x49B4_0821,
        ],
        [
            0xF61E_2562,
            0xC040_B340,
            0x265E_5A51,
            0xE9B6_C7AA,
            0xD62F_105D,
            0x0244_1453,
            0xD8A1_E681,
            0xE7D3_FBC8,
            0x21E1_CDE6,
            0xC337_07D6,
            0xF4D5_0D87,
            0x455A_14ED,
            0xA9E3_E905,
            0xFCEF_A3F8,
            0x676F_02D9,
            0x8D2A_4C8A,
        ],
        [
            0xFFFA_3942,
            0x8771_F681,
            0x6D9D_6122,
            0xFDE5_380C,
            0xA4BE_EA44,
            0x4BDE_CFA9,
            0xF6BB_4B60,
            0xBEBF_BC70,
            0x289B_7EC6,
            0xEAA1_27FA,
            0xD4EF_3085,
            0x0488_1D05,
            0xD9D4_D039,
            0xE6DB_99E5,
            0x1FA2_7CF8,
            0xC4AC_5665,
        ],
        [
            0xF429_2244,
            0x432A_FF97,
            0xAB94_23A7,
            0xFC93_A039,
            0x655B_59C3,
            0x8F0C_CC92,
            0xFFEF_F47D,
            0x8584_5DD1,
            0x6FA8_7E4F,
            0xFE2C_E6E0,
            0xA301_4314,
            0x4E08_11A1,
            0xF753_7E82,
            0xBD3A_F235,
            0x2AD7_D2BB,
            0xEB86_D391,
        ],
    ];
    const SHIFTS: [[u32; 4]; 4] = [
        [7, 12, 17, 22],
        [5, 9, 14, 20],
        [4, 11, 16, 23],
        [6, 10, 15, 21],
    ];
    // RFC 1321 的宏参数轮转：目标变量与三个非目标变量的位置。
    const TARGET: [usize; 4] = [0, 3, 2, 1];
    const ARGS: [[usize; 3]; 4] = [[1, 2, 3], [0, 1, 2], [3, 0, 1], [2, 3, 0]];

    let mut message = Vec::with_capacity(data.len() + 72);
    message.extend_from_slice(data);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&((data.len() as u64) * 8).to_le_bytes());

    let mut state = [0x6745_2301u32, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476];
    for block in message.as_chunks::<64>().0 {
        let mut x = [0u32; 16];
        for (index, chunk) in block.as_chunks::<4>().0.iter().enumerate() {
            x[index] = u32::from_le_bytes(*chunk);
        }
        let mut s = state;
        for (round, round_constants) in K.iter().enumerate() {
            for (step, &constant) in round_constants.iter().enumerate() {
                let slot = step % 4;
                let (v, p, q, r) = (TARGET[slot], ARGS[slot][0], ARGS[slot][1], ARGS[slot][2]);
                let f = match round {
                    0 => (s[p] & s[q]) | (!s[p] & s[r]),
                    1 => (s[p] & s[r]) | (s[q] & !s[r]),
                    2 => s[p] ^ s[q] ^ s[r],
                    _ => s[q] ^ (s[p] | !s[r]),
                };
                let word_index = match round {
                    0 => step,
                    1 => (1 + 5 * step) % 16,
                    2 => (5 + 3 * step) % 16,
                    _ => (7 * step) % 16,
                };
                s[v] = s[v]
                    .wrapping_add(f)
                    .wrapping_add(x[word_index])
                    .wrapping_add(constant)
                    .rotate_left(SHIFTS[round][slot])
                    .wrapping_add(s[p]);
            }
        }
        for index in 0..4 {
            state[index] = state[index].wrapping_add(s[index]);
        }
    }
    state
}

/// 搜狗细胞词库导出器。
pub struct ScelExporter;

impl FormatExporter for ScelExporter {
    fn id(&self) -> &'static str {
        "scel"
    }

    fn export(&self, entries: &[WordEntry], options: &ExportOptions) -> Result<ExportOutcome> {
        let groups = group_entries(entries);
        let group_count = groups.len();
        let word_count: usize = groups.iter().map(|group| group.words.len()).sum();
        let pinyin_bytes: usize = groups
            .iter()
            .map(|group| group.indices.len() * 2)
            .sum::<usize>()
            + group_count * 2;
        let word_bytes: usize = groups
            .iter()
            .flat_map(|group| group.words.iter())
            .map(|word| utf16le(word).len() + 2)
            .sum();

        let mut out = Vec::new();
        out.extend_from_slice(&[0x40, 0x15, 0x00, 0x00, 0x44, 0x43, 0x53, 0x01]);
        put_u32(&mut out, 1);
        out.resize(0x1C, 0); // 校验和占位（16 字节）
        let generated_id = random_dict_id();
        let id = configured(&options.dictionary_id, generated_id.as_str());
        let short_id: String = id.chars().take(6).collect();
        let id_bytes = utf16le(&short_id);
        out.extend_from_slice(&id_bytes);
        out.resize(0x11C, 0);
        // 0x11C: Unix 时间戳（秒）
        use std::time::{SystemTime, UNIX_EPOCH};
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs() as u32)
            .unwrap_or(0);
        put_u32(&mut out, timestamp);
        put_u32(&mut out, group_count as u32);
        put_u32(&mut out, word_count as u32);
        put_u32(&mut out, pinyin_bytes as u32);
        put_u32(&mut out, word_bytes as u32);
        write_fixed_utf16(
            &mut out,
            configured(&options.dictionary_name, "深蓝词库转换"),
            520,
        );
        write_fixed_utf16(
            &mut out,
            configured(&options.dictionary_category, "自定义"),
            520,
        );
        write_fixed_utf16(
            &mut out,
            configured(&options.dictionary_description, "由深蓝词库转换工具生成"),
            2048,
        );
        let sample = entries
            .iter()
            .take(5)
            .map(|word| word.word.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        write_fixed_utf16(&mut out, &sample, 2048);

        put_u32(&mut out, STANDARD_PINYIN_TABLE.len() as u32);
        for (index, py) in STANDARD_PINYIN_TABLE.iter().enumerate() {
            let bytes = utf16le(py);
            put_u16(&mut out, index as u16);
            put_u16(&mut out, bytes.len() as u16);
            out.extend_from_slice(&bytes);
        }
        for group in &groups {
            put_u16(&mut out, group.words.len() as u16);
            put_u16(&mut out, (group.indices.len() * 2) as u16);
            for index in &group.indices {
                put_u16(&mut out, *index);
            }
            for word in &group.words {
                let bytes = utf16le(word);
                put_u16(&mut out, bytes.len() as u16);
                out.extend_from_slice(&bytes);
                out.extend_from_slice(&[
                    0x0A, 0x00, 0x2D, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
                ]);
            }
        }
        let checksum = sougou_checksum(&out[PINYIN_TABLE_OFFSET..]);
        for (index, word) in checksum.iter().enumerate() {
            out[0x0C + index * 4..0x10 + index * 4].copy_from_slice(&word.to_le_bytes());
        }
        Ok(ExportOutcome {
            entry_count: word_count,
            bytes: out,
        })
    }
}

// ---------------------------------------------------------------------------
// qpyd：zlib 压缩段
// ---------------------------------------------------------------------------

/// QQ 分类词库 qpyd 导入器。
pub struct QpydImporter;

impl FormatImporter for QpydImporter {
    fn id(&self) -> &'static str {
        "qpyd"
    }

    fn import(&self, input: &[u8], _options: &ImportOptions) -> Result<ImportOutcome> {
        let bytes = unwrap_zip_container(input, "qpyd")?;
        let data = bytes.as_deref().unwrap_or(input);
        if data.len() < 0x3C {
            return Err(import_error("qpyd", "文件头不足 0x3C 字节，文件被截断"));
        }
        let start = u32le(data, 0x38) as usize;
        if start >= data.len() {
            return Err(import_error(
                "qpyd",
                format!("压缩段起始地址 {start} 超出文件长度 {}", data.len()),
            ));
        }
        let mut decoder = flate2::read::ZlibDecoder::new(&data[start..]);
        let mut raw = Vec::new();
        decoder
            .read_to_end(&mut raw)
            .map_err(|err| import_error("qpyd", format!("zlib 压缩流损坏: {err}")))?;
        if raw.is_empty() {
            return Err(import_error("qpyd", "zlib 解压结果为空，压缩流损坏"));
        }

        let mut entries = Vec::new();
        let mut index = 0usize;
        let mut dict_start: Option<usize> = None;
        while dict_start.is_none_or(|start| index < start) {
            if index + 10 > raw.len() {
                return Err(import_error("qpyd", "索引表越界，解压数据已损坏"));
            }
            let pinyin_start = u32le(&raw, index + 6) as usize;
            let pinyin_len = raw[index] as usize;
            let word_len = raw[index + 1] as usize;
            if dict_start.is_none() {
                dict_start = Some(pinyin_start);
            }
            let pinyin_end = pinyin_start
                .checked_add(pinyin_len)
                .filter(|end| *end <= raw.len())
                .ok_or_else(|| import_error("qpyd", "拼音数据地址越界，解压数据已损坏"))?;
            let word_end = pinyin_end
                .checked_add(word_len)
                .filter(|end| *end <= raw.len())
                .ok_or_else(|| import_error("qpyd", "词面数据地址越界，解压数据已损坏"))?;
            let pinyin = String::from_utf8_lossy(&raw[pinyin_start..pinyin_end]).into_owned();
            if !pinyin.is_empty() {
                let codes = pinyin
                    .split('\'')
                    .filter(|part| !part.is_empty())
                    .map(str::to_string)
                    .collect();
                entries.push(entry(from_utf16le(&raw[pinyin_end..word_end]), codes, 1));
            }
            index += 10;
        }
        Ok(ImportOutcome { entries })
    }
}

// ---------------------------------------------------------------------------
// 百度声母/韵母索引表（bdict / bcd 共用）
// ---------------------------------------------------------------------------

const BAIDU_SHENGMU: &[&str] = &[
    "c", "d", "b", "f", "g", "h", "ch", "j", "k", "l", "m", "n", "", "p", "q", "r", "s", "t", "sh",
    "zh", "w", "x", "y", "z",
];

const BAIDU_YUNMU: &[&str] = &[
    "uang", "iang", "iong", "ang", "eng", "ian", "iao", "ing", "ong", "uai", "uan", "ai", "an",
    "ao", "ei", "en", "er", "ua", "ie", "in", "iu", "ou", "ia", "ue", "ui", "un", "uo", "a", "e",
    "i", "o", "u", "v",
];

fn baidu_syllable(sm: u8, ym: u8) -> String {
    if sm == 0xFF {
        return (ym as char).to_string();
    }
    match (BAIDU_SHENGMU.get(sm as usize), BAIDU_YUNMU.get(ym as usize)) {
        (Some(initial), Some(final_)) => format!("{initial}{final_}"),
        _ => String::new(),
    }
}

fn baidu_syllable_index() -> HashMap<String, (u8, u8)> {
    let mut map = HashMap::new();
    for (sm, initial) in BAIDU_SHENGMU.iter().enumerate() {
        for (ym, final_) in BAIDU_YUNMU.iter().enumerate() {
            map.insert(format!("{initial}{final_}"), (sm as u8, ym as u8));
        }
    }
    map
}

fn normalize_baidu_syllable(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ('1'..='5').contains(&ch) || matches!(ch, '\'' | ' ' | '\t' | '\r' | '\n') {
            continue;
        }
        let mapped = match ch {
            'ā' | 'á' | 'ǎ' | 'à' => 'a',
            'ē' | 'é' | 'ě' | 'è' => 'e',
            'ī' | 'í' | 'ǐ' | 'ì' => 'i',
            'ō' | 'ó' | 'ǒ' | 'ò' => 'o',
            'ū' | 'ú' | 'ǔ' | 'ù' => 'u',
            'ü' | 'ǖ' | 'ǘ' | 'ǚ' | 'ǜ' => 'v',
            'ń' | 'ň' | 'ǹ' => 'n',
            'ḿ' => 'm',
            other => other.to_ascii_lowercase(),
        };
        out.push(mapped);
    }
    let replaced = out.replace("u:", "v");
    match replaced.as_str() {
        "lve" => "lue".to_string(),
        "nve" => "nue".to_string(),
        _ => replaced,
    }
}

// ---------------------------------------------------------------------------
// bdict
// ---------------------------------------------------------------------------

/// 百度分类词库 bdict 导入器。
pub struct BdictImporter;

const BDICT_DATA_START: usize = 0x350;

fn bdict_data_end(data: &[u8]) -> Result<usize> {
    let mut end = BDICT_DATA_START;
    let mut declared = false;
    for (offset_pos, size_pos) in [(0x40, 0x44), (0x50, 0x54), (0x60, 0x64)] {
        if size_pos + 4 > data.len() {
            continue;
        }
        let offset = u32le(data, offset_pos) as usize;
        let size = u32le(data, size_pos) as usize;
        if offset < BDICT_DATA_START || size == 0 {
            continue;
        }
        let section_end = offset
            .checked_add(size)
            .ok_or_else(|| import_error("bdict", format!("分区末端溢出：{offset}+{size}")))?;
        if section_end > data.len() {
            return Err(import_error(
                "bdict",
                format!(
                    "文件被截断：声明的词条区末端 {section_end} 超过文件长度 {}",
                    data.len()
                ),
            ));
        }
        end = end.max(section_end);
        declared = true;
    }
    if data.len() >= 0x48 {
        let regular = u32le(data, 0x44) as usize;
        if regular > 0 && regular < data.len() {
            let section_end = BDICT_DATA_START + regular;
            if section_end > data.len() {
                return Err(import_error(
                    "bdict",
                    format!(
                        "文件被截断：常规词条区末端 {section_end} 超过文件长度 {}",
                        data.len()
                    ),
                ));
            }
            end = end.max(section_end);
            declared = true;
        }
    }
    Ok(if declared {
        end.max(BDICT_DATA_START)
    } else {
        data.len()
    })
}

fn bdict_mixed(reader: &mut Reader<'_>, code_len: usize, word_len: usize) -> Result<WordEntry> {
    let code_bytes = reader.take(code_len * 2)?;
    let word_bytes = reader.take(word_len * 2)?;
    let word = from_utf16le(word_bytes);
    let code_text = from_utf16le(code_bytes);
    let mut codes: Vec<String> = code_text
        .split('\'')
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect();
    if codes.is_empty() {
        codes.push(word.clone());
    }
    Ok(entry(word, codes, 0))
}

fn bdict_word(reader: &mut Reader<'_>, data_end: usize) -> Result<Option<WordEntry>> {
    if reader.pos() + 4 > data_end {
        return Ok(None);
    }
    let py_len = reader.u16()? as usize;
    reader.u16()?; // 词频字段，当前不使用
    if py_len == 0 {
        if reader.pos() + 4 > data_end {
            return Ok(None);
        }
        let code_len = reader.u16()? as usize;
        let word_len = reader.u16()? as usize;
        if code_len == 0 || word_len == 0 {
            return Ok(None);
        }
        return bdict_mixed(reader, code_len, word_len).map(Some);
    }
    if py_len > 1000 {
        return Err(reader.err(format!("词条音节数异常: {py_len}（文件可能损坏或加密）")));
    }
    if reader.pos() + 2 > data_end {
        return Err(reader.err("词条在格式判别处被截断"));
    }
    let b0 = reader.byte()?;
    let b1 = reader.byte()?;
    let peek_pos = reader.pos() - 2;
    reader.seek(peek_pos)?;
    if b0 == 0 && b1 == 0 {
        reader.skip(2)?;
        let word_len = reader.u16()? as usize;
        return bdict_mixed(reader, py_len, word_len).map(Some);
    }
    if b0 as usize >= BAIDU_SHENGMU.len() && b0 != 0xFF {
        let bytes = reader.take(py_len)?;
        let word = String::from_utf8_lossy(bytes).into_owned();
        return Ok(Some(entry(word.clone(), vec![word], 0)));
    }
    let code_bytes = reader.take(py_len * 2)?;
    let mut codes: Vec<String> = code_bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| baidu_syllable(pair[0], pair[1]))
        .collect();
    let word_bytes = reader.take(py_len * 2)?;
    let word = from_utf16le(word_bytes);
    if codes.iter().all(String::is_empty) {
        codes = vec![word.clone()];
    }
    Ok(Some(entry(word, codes, 0)))
}

impl FormatImporter for BdictImporter {
    fn id(&self) -> &'static str {
        "bdict"
    }

    fn import(&self, input: &[u8], _options: &ImportOptions) -> Result<ImportOutcome> {
        let bytes = unwrap_zip_container(input, "bdict")?;
        let data = bytes.as_deref().unwrap_or(input);
        if data.len() < BDICT_DATA_START + 4 {
            return Err(import_error("bdict", "文件头不足 0x354 字节，文件被截断"));
        }
        let data_end = bdict_data_end(data)?;
        let mut reader = Reader::new(data, "bdict");
        reader.seek(BDICT_DATA_START)?;
        let mut entries = Vec::new();
        while reader.pos() + 4 <= data_end {
            match bdict_word(&mut reader, data_end)? {
                Some(word) if !word.word.is_empty() => entries.push(word),
                Some(_) => {}
                None => break,
            }
        }
        Ok(ImportOutcome { entries })
    }
}

// ---------------------------------------------------------------------------
// bcd 导入/导出
// ---------------------------------------------------------------------------

/// 百度手机 bcd 导入器。
pub struct BcdImporter;

impl FormatImporter for BcdImporter {
    fn id(&self) -> &'static str {
        "bcd"
    }

    fn import(&self, input: &[u8], _options: &ImportOptions) -> Result<ImportOutcome> {
        let bytes = unwrap_zip_container(input, "bcd")?;
        let data = bytes.as_deref().unwrap_or(input);
        if data.len() < BDICT_DATA_START + 4 {
            return Err(import_error("bcd", "文件头不足 0x354 字节，文件被截断"));
        }
        let mut reader = Reader::new(data, "bcd");
        reader.seek(BDICT_DATA_START)?;
        let mut entries = Vec::new();
        while reader.pos() < reader.len() {
            let len = reader.u16()? as usize;
            reader.skip(2)?;
            let code_bytes = reader.take(len * 2)?;
            let mut codes: Vec<String> = code_bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| baidu_syllable(pair[0], pair[1]))
                .collect();
            let word_bytes = reader.take(len * 2)?;
            let word = from_utf16le(word_bytes);
            if !codes.is_empty() && !word.is_empty() {
                if codes.iter().all(String::is_empty) {
                    codes = vec![word.clone()];
                }
                entries.push(entry(word, codes, 0));
            }
        }
        Ok(ImportOutcome { entries })
    }
}

const BCD_HEADER_SIZE: usize = 0x350;

fn limit_text(value: Option<&str>, fallback: &str, max_chars: usize) -> String {
    let text = match value {
        Some(text) if !text.trim().is_empty() => text,
        _ => fallback,
    };
    let mut chars: Vec<char> = text.chars().take(max_chars).collect();
    if chars
        .last()
        .is_some_and(|ch| (0xD800..=0xDBFF).contains(&(u32::from(*ch))))
    {
        chars.pop();
    }
    chars.into_iter().collect()
}

fn bcd_dictionary_id(options: &ExportOptions, name: &str) -> u32 {
    if let Some(id) = options
        .dictionary_id
        .as_deref()
        .and_then(|text| text.parse::<u32>().ok())
        .filter(|id| *id != 0)
    {
        return id;
    }
    let mut hash = 2_166_136_261u32;
    for ch in name.chars() {
        hash ^= ch as u32;
        hash = hash.wrapping_mul(16_777_619);
    }
    hash % 9_000_000 + 1_000_000
}

fn bcd_default_name(options: &ExportOptions) -> String {
    if let Some(source) = options.source_file_name.as_deref() {
        let stem = std::path::Path::new(source)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("");
        if !stem.trim().is_empty() {
            return stem.to_string();
        }
    }
    "深蓝词库转换".to_string()
}

fn bcd_header(out: &mut Vec<u8>, count: usize, sample: &[String], options: &ExportOptions) {
    let mut header = vec![0u8; BCD_HEADER_SIZE];
    header[..8].copy_from_slice(b"biptbdsw");
    header[0x08..0x0C].copy_from_slice(&1u32.to_le_bytes());
    let name = limit_text(
        options.dictionary_name.as_deref(),
        &bcd_default_name(options),
        0x20,
    );
    header[0x10..0x14].copy_from_slice(&bcd_dictionary_id(options, &name).to_le_bytes());
    header[0x18..0x1C].copy_from_slice(&1u32.to_le_bytes());
    header[0x2C..0x30].copy_from_slice(&1u32.to_le_bytes());
    header[0x70..0x74].copy_from_slice(&(count as u32).to_le_bytes());
    header[0x250..0x254].copy_from_slice(&(count as u32).to_le_bytes());
    let author = limit_text(None, "深蓝词库转换", 0x20);
    let example = limit_text(Some(&sample.join("、")), "", 0x20);
    let description = limit_text(
        options.dictionary_description.as_deref(),
        "由深蓝词库转换工具生成",
        0x100,
    );
    header[0x80..0x84].copy_from_slice(&(name.chars().count() as u32).to_le_bytes());
    header[0x84..0x88].copy_from_slice(&(author.chars().count() as u32).to_le_bytes());
    header[0x88..0x8C].copy_from_slice(&(example.chars().count() as u32).to_le_bytes());
    header[0x8C..0x90].copy_from_slice(&(description.chars().count() as u32).to_le_bytes());
    for (offset, size, text) in [
        (0x90, 0x40, name),
        (0xD0, 0x40, author),
        (0x110, 0x40, example),
        (0x150, 0x200, description),
    ] {
        let bytes = utf16le(&text);
        let length = bytes.len().min(size);
        header[offset..offset + length].copy_from_slice(&bytes[..length]);
    }
    out.extend_from_slice(&header);
}

fn bcd_word(out: &mut Vec<u8>, word: &WordEntry, index: &HashMap<String, (u8, u8)>) -> bool {
    let units: Vec<u16> = word.word.encode_utf16().collect();
    if units.is_empty() || units.len() > u16::MAX as usize {
        return false;
    }
    let segments: &[Vec<String>] = word
        .code
        .as_ref()
        .map_or(&[] as &[Vec<String>], |code| code.segments());
    if segments.len() != units.len() {
        return false;
    }
    let mut pinyin_bytes = Vec::with_capacity(units.len() * 2);
    for (unit, segment) in units.iter().zip(segments.iter()) {
        if *unit <= 0x7F {
            pinyin_bytes.push(0xFF);
            pinyin_bytes.push(*unit as u8);
            continue;
        }
        // UTF-16 代理项不进入常规拼音区（与参考实现 char.IsSurrogate 一致）。
        if (0xD800..=0xDFFF).contains(unit) {
            return false;
        }
        let mut mapped = None;
        for raw in segment {
            let syllable = normalize_baidu_syllable(raw);
            if let Some(&(sm, ym)) = index.get(&syllable) {
                mapped = Some((sm, ym));
                break;
            }
        }
        let Some((sm, ym)) = mapped else {
            return false;
        };
        pinyin_bytes.push(sm);
        pinyin_bytes.push(ym);
    }
    put_u16(out, units.len() as u16);
    put_u16(out, 300);
    out.extend_from_slice(&pinyin_bytes);
    for unit in units {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    true
}

/// 百度手机 bcd 导出器。
pub struct BcdExporter;

impl FormatExporter for BcdExporter {
    fn id(&self) -> &'static str {
        "bcd"
    }

    fn export(&self, entries: &[WordEntry], options: &ExportOptions) -> Result<ExportOutcome> {
        let index = baidu_syllable_index();
        let mut payload = Vec::new();
        let mut sample = Vec::new();
        let mut count = 0usize;
        for word in entries {
            if bcd_word(&mut payload, word, &index) {
                count += 1;
                if sample.len() < 5 {
                    sample.push(word.word.clone());
                }
            }
        }
        let mut out = Vec::with_capacity(BCD_HEADER_SIZE + payload.len());
        bcd_header(&mut out, count, &sample, options);
        out.extend_from_slice(&payload);
        Ok(ExportOutcome {
            entry_count: count,
            bytes: out,
        })
    }
}

// ---------------------------------------------------------------------------
// uwl
// ---------------------------------------------------------------------------

const UWL_SHENGMU: &[&str] = &[
    "", "b", "c", "ch", "d", "f", "g", "h", "j", "k", "l", "m", "n", "p", "q", "r", "s", "sh", "t",
    "w", "x", "y", "z", "zh",
];

const UWL_YUNMU: &[&str] = &[
    "ang", "a", "ai", "an", "ang", "ao", "e", "ei", "en", "eng", "er", "i", "ia", "ian", "iang",
    "iao", "ie", "in", "ing", "iong", "iu", "o", "ong", "ou", "u", "ua", "uai", "uan", "uang",
    "ue", "ui", "un", "uo", "v",
];

/// 紫光拼音词库 uwl 导入器。
pub struct UwlImporter;

impl FormatImporter for UwlImporter {
    fn id(&self) -> &'static str {
        "uwl"
    }

    fn import(&self, input: &[u8], _options: &ImportOptions) -> Result<ImportOutcome> {
        let bytes = unwrap_zip_container(input, "uwl")?;
        let data = bytes.as_deref().unwrap_or(input);
        if data.len() < 0x4C {
            return Err(import_error("uwl", "文件头不足 0x4C 字节，文件被截断"));
        }
        let utf16 = data[2] == 0x09;
        let segment_count = u32le(data, 0x48) as usize;
        if segment_count > (data.len() / 1024) + 1 {
            return Err(import_error(
                "uwl",
                format!("分节数异常: {segment_count}（文件可能损坏）"),
            ));
        }
        let mut reader = Reader::new(data, "uwl");
        let mut entries = Vec::new();
        for segment in 0..segment_count {
            reader.seek(0xC00 + 1024 * segment)?;
            reader.skip(12)?; // indexNumber / ff / wordLenEnums
            let word_byte_len = reader.u32()? as usize;
            let segment_start = reader.pos();
            if segment_start + word_byte_len > data.len() {
                return Err(reader.err(format!("分节 {segment} 的词条区末端越界")));
            }
            let mut read = 0usize;
            while read < word_byte_len {
                let b1 = reader.byte()?;
                let b2 = reader.byte()?;
                let code_len = (b2 % 0x10) as usize * 2 + b1 as usize / 0x80;
                let word_len = ((b1 % 0x80) as usize).saturating_sub(1);
                let entry_len = 4 + word_len + code_len * 2;
                let rank_low = reader.byte()?;
                let rank_high = reader.byte()?;
                let rank = i32::from(rank_low) + (i32::from(rank_high) << 8);
                let mut valid = true;
                let mut codes = Vec::with_capacity(code_len);
                for _ in 0..code_len {
                    let sm_byte = reader.byte()?;
                    let ym_byte = reader.byte()?;
                    let sm = (sm_byte & 31) as usize;
                    let ym = (sm_byte >> 5) as usize + (ym_byte as usize) * 8;
                    match (UWL_SHENGMU.get(sm), UWL_YUNMU.get(ym)) {
                        (Some(initial), Some(final_)) => codes.push(format!("{initial}{final_}")),
                        _ => {
                            valid = false;
                            codes.push(String::new());
                        }
                    }
                }
                let word_bytes = reader.take(word_len)?;
                let word = if utf16 {
                    from_utf16le(word_bytes)
                } else {
                    from_gb18030(word_bytes)
                };
                read += entry_len;
                if valid && !word.is_empty() {
                    entries.push(entry(word, codes, rank));
                }
            }
        }
        Ok(ImportOutcome { entries })
    }
}

// ---------------------------------------------------------------------------
// qj：QINGJIAN 分节容器
// ---------------------------------------------------------------------------

const QJ_MAGIC: &[u8; 8] = b"QINGJIAN";
const QJ_HEADER_SIZE: usize = 32;
const QJ_SECTION_ENTRY_SIZE: usize = 24;
const QJ_ALIGN: usize = 8;
const QJ_KEY_INDEX_SIZE: usize = 16;
const QJ_SLOT_SIZE: usize = 12;

#[derive(Clone, Copy)]
struct Section {
    offset: usize,
    length: usize,
}

fn qj_sections(data: &[u8]) -> Result<HashMap<String, Section>> {
    if data.len() < QJ_HEADER_SIZE || !data.starts_with(QJ_MAGIC) {
        return Err(import_error(
            "qj",
            "文件头不是 QINGJIAN，不是有效的 .qj 文件",
        ));
    }
    let version = u16le(data, 8);
    if version != 1 {
        return Err(import_error(
            "qj",
            format!("不支持的 .qj 格式版本 {version}（当前仅支持版本 1）"),
        ));
    }
    let kind = u16le(data, 10);
    if kind != 1 {
        return Err(import_error(
            "qj",
            format!(".qj 文件数据种类为 {kind}，不是拼音词库"),
        ));
    }
    let count = u32le(data, 12) as usize;
    QJ_HEADER_SIZE
        .checked_add(count.saturating_mul(QJ_SECTION_ENTRY_SIZE))
        .filter(|end| *end <= data.len())
        .ok_or_else(|| import_error("qj", ".qj 分节表越界，文件已损坏"))?;
    let mut sections = HashMap::with_capacity(count);
    for index in 0..count {
        let pos = QJ_HEADER_SIZE + index * QJ_SECTION_ENTRY_SIZE;
        let tag = String::from_utf8_lossy(&data[pos..pos + 4]).into_owned();
        let offset = u64::from(u32le(data, pos + 8)) | (u64::from(u32le(data, pos + 12)) << 32);
        let length = u64::from(u32le(data, pos + 16)) | (u64::from(u32le(data, pos + 20)) << 32);
        let (Ok(offset), Ok(length)) = (usize::try_from(offset), usize::try_from(length)) else {
            return Err(import_error(
                "qj",
                format!(".qj 分节 {tag} 地址超出平台寻址范围"),
            ));
        };
        if offset % QJ_ALIGN != 0
            || offset
                .checked_add(length)
                .is_none_or(|end| end > data.len())
        {
            return Err(import_error(
                "qj",
                format!(".qj 分节 {tag} 越界或未对齐，文件已损坏"),
            ));
        }
        sections.insert(tag, Section { offset, length });
    }
    Ok(sections)
}

fn qj_section(sections: &HashMap<String, Section>, tag: &str) -> Result<Section> {
    sections
        .get(tag)
        .copied()
        .ok_or_else(|| import_error("qj", format!(".qj 文件缺少分节 {tag}，文件已损坏或不完整")))
}

/// 青简词库 .qj 导入器。
pub struct QjImporter;

impl FormatImporter for QjImporter {
    fn id(&self) -> &'static str {
        "qj"
    }

    fn import(&self, input: &[u8], _options: &ImportOptions) -> Result<ImportOutcome> {
        let bytes = unwrap_zip_container(input, "qj")?;
        let data = bytes.as_deref().unwrap_or(input);
        let sections = qj_sections(data)?;
        let text = qj_section(&sections, "TEXT")?;
        let keys = qj_section(&sections, "KEYS")?;
        let index = qj_section(&sections, "INDX")?;
        let slots = qj_section(&sections, "SLOT")?;
        if index.length % QJ_KEY_INDEX_SIZE != 0 || slots.length % QJ_SLOT_SIZE != 0 {
            return Err(import_error(
                "qj",
                ".qj 索引或词目分节长度不是记录大小的整数倍，文件已损坏",
            ));
        }
        let key_count = index.length / QJ_KEY_INDEX_SIZE;
        let slot_count = slots.length / QJ_SLOT_SIZE;
        let mut entries = Vec::with_capacity(slot_count);
        for i in 0..key_count {
            let pos = index.offset + i * QJ_KEY_INDEX_SIZE;
            let key_start = u32le(data, pos) as usize;
            let first_slot = u32le(data, pos + 4) as usize;
            let count = u32le(data, pos + 8) as usize;
            let key_len = u16le(data, pos + 12) as usize;
            if key_start + key_len > keys.length || first_slot + count > slot_count {
                return Err(import_error("qj", ".qj 键索引指向越界，文件已损坏"));
            }
            let key = String::from_utf8_lossy(
                &data[keys.offset + key_start..keys.offset + key_start + key_len],
            )
            .into_owned();
            let codes: Vec<String> = key
                .split(' ')
                .filter(|part| !part.is_empty())
                .map(str::to_string)
                .collect();
            for slot in 0..count {
                let pos = slots.offset + (first_slot + slot) * QJ_SLOT_SIZE;
                let text_start = u32le(data, pos) as usize;
                let frequency = u32le(data, pos + 4);
                let text_len = u16le(data, pos + 8) as usize;
                if text_start + text_len > text.length {
                    return Err(import_error(
                        "qj",
                        ".qj 词目指向文本 arena 之外，文件已损坏",
                    ));
                }
                let word = String::from_utf8_lossy(
                    &data[text.offset + text_start..text.offset + text_start + text_len],
                )
                .into_owned();
                entries.push(entry(
                    word,
                    codes.clone(),
                    frequency.min(i32::MAX as u32) as i32,
                ));
            }
        }
        Ok(ImportOutcome { entries })
    }
}

fn align_up(value: usize) -> usize {
    value.div_ceil(QJ_ALIGN) * QJ_ALIGN
}

fn qj_canonical_pinyin(codes: &[String]) -> String {
    codes
        .iter()
        .map(|raw| match raw.as_str() {
            "lue" => "lve".to_string(),
            "nue" => "nve".to_string(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn escape_toml(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

fn qj_name(options: &ExportOptions) -> String {
    if let Some(name) = options.dictionary_name.as_deref()
        && !name.trim().is_empty()
    {
        return name.to_string();
    }
    if let Some(source) = options.source_file_name.as_deref() {
        let stem = std::path::Path::new(source)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("");
        if !stem.trim().is_empty() {
            return stem.to_string();
        }
    }
    "深蓝词库转换".to_string()
}

/// 青简词库 .qj 导出器。
pub struct QjExporter;

impl FormatExporter for QjExporter {
    fn id(&self) -> &'static str {
        "qj"
    }

    fn export(&self, entries: &[WordEntry], options: &ExportOptions) -> Result<ExportOutcome> {
        let mut rows: Vec<(Vec<u8>, Vec<u8>, u32)> = Vec::new();
        for word in entries {
            let key = qj_canonical_pinyin(&primary_codes(word));
            if word.word.is_empty() || key.is_empty() {
                continue;
            }
            let text = word.word.as_bytes();
            let key = key.as_bytes();
            if text.len() > u16::MAX as usize || key.len() > u16::MAX as usize {
                continue;
            }
            rows.push((
                key.to_vec(),
                text.to_vec(),
                u32::try_from(word.rank).unwrap_or(0),
            ));
        }
        if rows.is_empty() {
            return Err(export_error(
                "qj",
                "没有可导出的词条: 全部缺少拼音或无法编码，请确认使用了拼音编码生成器",
            ));
        }
        rows.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| right.2.cmp(&left.2)));
        let mut text_arena = Vec::new();
        let mut keys_arena = Vec::new();
        let mut index = Vec::new();
        let mut slots = Vec::new();
        let mut position = 0usize;
        while position < rows.len() {
            let key = &rows[position].0;
            let mut group_end = position + 1;
            while group_end < rows.len() && rows[group_end].0 == *key {
                group_end += 1;
            }
            put_u32(&mut index, keys_arena.len() as u32);
            put_u32(&mut index, (slots.len() / QJ_SLOT_SIZE) as u32);
            put_u32(&mut index, (group_end - position) as u32);
            put_u16(&mut index, key.len() as u16);
            put_u16(&mut index, 0);
            keys_arena.extend_from_slice(key);
            for row in &rows[position..group_end] {
                put_u32(&mut slots, text_arena.len() as u32);
                put_u32(&mut slots, row.2);
                put_u16(&mut slots, row.1.len() as u16);
                put_u16(&mut slots, 0);
                text_arena.extend_from_slice(&row.1);
            }
            position = group_end;
        }
        let meta = format!(
            "name = \"{}\"\nlicense = \"\"\nattribution = \"\"\nsource = \"\"\nversion = \"\"\nentries = {}\ngenerator = \"ImeWlConverter\"\n",
            escape_toml(&qj_name(options)),
            rows.len()
        );
        let sections: Vec<(&[u8; 4], Vec<u8>)> = vec![
            (b"META", meta.into_bytes()),
            (b"TEXT", text_arena),
            (b"KEYS", keys_arena),
            (b"INDX", index),
            (b"SLOT", slots),
        ];
        let mut out = vec![0u8; QJ_HEADER_SIZE];
        out[..8].copy_from_slice(QJ_MAGIC);
        out[8..10].copy_from_slice(&1u16.to_le_bytes());
        out[10..12].copy_from_slice(&1u16.to_le_bytes());
        out[12..16].copy_from_slice(&(sections.len() as u32).to_le_bytes());
        let mut offset = align_up(QJ_HEADER_SIZE + sections.len() * QJ_SECTION_ENTRY_SIZE);
        for (tag, body) in &sections {
            out.extend_from_slice(*tag);
            out.extend_from_slice(&[0u8; 4]);
            put_u64(&mut out, offset as u64);
            put_u64(&mut out, body.len() as u64);
            offset = align_up(offset + body.len());
        }
        let pad = align_up(out.len()) - out.len();
        out.resize(out.len() + pad, 0);
        for (_, body) in &sections {
            out.extend_from_slice(body);
            let pad = align_up(out.len()) - out.len();
            out.resize(out.len() + pad, 0);
        }
        Ok(ExportOutcome {
            entry_count: rows.len(),
            bytes: out,
        })
    }
}
