// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 补齐的二进制方向：`bdpybin`、`sgpybin`、`jdmb` 导入与 `sgpybin` 导出。
//!
//! 字节布局结论（依据保留夹具与格式行为基线独立实现）：
//! - `bdpybin`：`FF FE` BOM + 逐行 UTF-16LE 存储的自定义 base64 文本；每行末 2 字节为
//!   补齐数标记（`'A'..'C'`），4 个 6-bit 值还原 3 字节，随后按 4 字节分组与
//!   `0x2D382324` 异或并循环左移 3 位还原。文本含 `<cnword>` / `<enword>` 段，
//!   词条行形如 `曾毅(zeng|yi) 2 ...`。
//! - `sgpybin`（新版 SGPU）：`0x55504753` 魔数，`0x38` 起依次为索引区起点、索引区字节数、
//!   词条数、词典区起点、词典容量、已用字节数；索引区每小时条一个 u32 偏移量（按拼音索引
//!   排序），记录为 `u16 词频 | u16 id | 4 字节标志 | u8 拼音数 | u16 拼音字节数 |
//!   拼音索引 | u16 词信息长度 | u16 词字节数 | UTF-16LE 词 | 4 字节尾标`。
//! - `jdmb`：`Freeime Dictionary` 头，`0x23` 处 4 字节 UTF-16LE 标明编码类型
//!   （`拼音` / `五笔` / 其它），`0x1B620` 起为 `码长 词长 分隔标志 + ASCII 码 +
//!   UTF-16LE 词` 的连续记录。
//! - 旧版搜狗备份（非 SGPU 魔数）结构不同，本模块明确拒绝并给出可读原因。
//!
//! 输入损坏时返回 `CoreError::Import` 并给出可读原因，不静默丢弃错误。

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use encoding_rs::UTF_16LE;
use imewl_core::error::{CoreError, Result};
use imewl_core::model::{CodeType, WordCode, WordEntry};
use imewl_core::options::{ExportOptions, ImportOptions};

use crate::traits::{ExportOutcome, FormatExporter, FormatImporter, ImportOutcome};

/// 本模块覆盖的导入器（供 `lib.rs` 接线）。
pub fn importers() -> Vec<Box<dyn FormatImporter>> {
    vec![
        Box::new(BdpybinImporter),
        Box::new(SgpybinImporter),
        Box::new(JdmbImporter),
    ]
}

/// 本模块覆盖的导出器（供 `lib.rs` 接线）。
pub fn exporters() -> Vec<Box<dyn FormatExporter>> {
    vec![Box::new(SgpybinExporter)]
}

/// 按格式 ID 获取导入器；非本模块覆盖的 ID 返回 `None`。
pub fn importer(id: &str) -> Option<Box<dyn FormatImporter>> {
    importers().into_iter().find(|item| item.id() == id)
}

/// 按格式 ID 获取导出器；非本模块覆盖的 ID 返回 `None`。
pub fn exporter(id: &str) -> Option<Box<dyn FormatExporter>> {
    exporters().into_iter().find(|item| item.id() == id)
}

pub struct BdpybinImporter;
pub struct SgpybinImporter;
pub struct JdmbImporter;
pub struct SgpybinExporter;

impl FormatImporter for BdpybinImporter {
    fn id(&self) -> &'static str {
        "bdpybin"
    }

    fn import(&self, input: &[u8], _options: &ImportOptions) -> Result<ImportOutcome> {
        Ok(ImportOutcome {
            entries: import_bdpybin(input)?,
        })
    }
}

impl FormatImporter for SgpybinImporter {
    fn id(&self) -> &'static str {
        "sgpybin"
    }

    fn import(&self, input: &[u8], _options: &ImportOptions) -> Result<ImportOutcome> {
        Ok(ImportOutcome {
            entries: import_sgpybin(input)?,
        })
    }
}

impl FormatImporter for JdmbImporter {
    fn id(&self) -> &'static str {
        "jdmb"
    }

    fn import(&self, input: &[u8], _options: &ImportOptions) -> Result<ImportOutcome> {
        Ok(ImportOutcome {
            entries: import_jdmb(input)?,
        })
    }
}

impl FormatExporter for SgpybinExporter {
    fn id(&self) -> &'static str {
        "sgpybin"
    }

    fn export(&self, entries: &[WordEntry], _options: &ExportOptions) -> Result<ExportOutcome> {
        export_sgpybin(entries)
    }
}

// ---------------------------------------------------------------------------
// 公共小工具
// ---------------------------------------------------------------------------

fn import_error(label: &'static str, message: impl Into<String>) -> CoreError {
    CoreError::Import {
        file: String::new(),
        message: format!("{label} 词库解析失败: {}", message.into()),
        exception_type: None,
    }
}

fn export_error(label: &'static str, message: impl Into<String>) -> CoreError {
    CoreError::Export {
        file: String::new(),
        message: format!("{label} 词库导出失败: {}", message.into()),
        exception_type: None,
    }
}

fn from_utf16le(bytes: &[u8]) -> String {
    let (text, _) = UTF_16LE.decode_without_bom_handling(bytes);
    text.into_owned()
}

fn utf16le(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out
}

/// `Encoding.ASCII.GetString` 等价：高字节替换为 `?`。
fn from_ascii(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&byte| if byte < 128 { byte as char } else { '?' })
        .collect()
}

fn entry(word: String, codes: Vec<String>, rank: i32, code_type: CodeType) -> WordEntry {
    WordEntry::new(word)
        .with_rank(rank)
        .with_code(WordCode::from_single(codes))
        .with_code_type(code_type)
}

fn put_u16_at(data: &mut [u8], offset: usize, value: u16) {
    data[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn put_u32_at(data: &mut [u8], offset: usize, value: u32) {
    data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

/// 有界读取：任何越界或溢出都变成带格式标签的明确错误。
fn bytes_at<'a>(data: &'a [u8], start: usize, len: usize, label: &'static str) -> Result<&'a [u8]> {
    let end = start
        .checked_add(len)
        .ok_or_else(|| import_error(label, format!("偏移 {start} 长度 {len} 溢出")))?;
    data.get(start..end).ok_or_else(|| {
        import_error(
            label,
            format!(
                "在偏移 {start} 读取 {len} 字节越界（文件 {size} 字节）",
                size = data.len()
            ),
        )
    })
}

fn u16_at(data: &[u8], offset: usize, label: &'static str) -> Result<u16> {
    let bytes = bytes_at(data, offset, 2, label)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn u32_at(data: &[u8], offset: usize, label: &'static str) -> Result<u32> {
    let bytes = bytes_at(data, offset, 4, label)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

// ---------------------------------------------------------------------------
// bdpybin：百度拼音备份
// ---------------------------------------------------------------------------

const BDPY_TABLE: &[u8] = b"qogjOuCRNkfil5p4SQ3LAmxGKZTdesvB6z_YPahMI9t80rJyHW1DEwFbc7nUVX2-";
const BDPY_MASK: u32 = 0x2D38_2324;

/// 自定义 base64 表的逆查；未在表中的字节按参考行为当作索引 0。
fn bdpy_index(byte: u8) -> u8 {
    BDPY_TABLE
        .iter()
        .position(|&item| item == byte)
        .unwrap_or(0) as u8
}

/// 解码一行：6-bit 表还原 → 4→3 字节展开 → 去补齐 → 4 字节分组异或/循环左移。
fn bdpy_decode(line: &[u8]) -> Option<Vec<u8>> {
    let len = line.len();
    if len % 4 != 2 {
        return None;
    }
    let remainder = line[len - 2].checked_sub(b'A')?;
    if remainder > 2 || line[len - 1] != 0 {
        return None;
    }
    let values: Vec<u8> = line[..len - 2]
        .iter()
        .map(|&byte| bdpy_index(byte))
        .collect();
    let mut out = Vec::with_capacity(values.len() / 4 * 3);
    for chunk in values.as_chunks::<4>().0 {
        let high = chunk[3];
        out.push(chunk[0] | ((high & 0b11_0000) << 2));
        out.push(chunk[1] | ((high & 0b1100) << 4));
        out.push(chunk[2] | ((high & 0b11) << 6));
    }
    for _ in 0..(3 - remainder) {
        if out.pop()? != 0 {
            return None;
        }
    }
    let mut pos = 0;
    while pos < out.len() {
        let end = (pos + 4).min(out.len());
        let mut chunk = [0u8; 4];
        chunk[..end - pos].copy_from_slice(&out[pos..end]);
        let mut value = u32::from_le_bytes(chunk) ^ BDPY_MASK;
        value = ((value & 0x1FFF_FFFF) << 3) | (value >> 29);
        out[pos..end].copy_from_slice(&value.to_le_bytes()[..end - pos]);
        pos += 4;
    }
    Some(out)
}

/// `词(py|py) rank ...` 行 → 词条；无法解析的行跳过。
fn bdpy_entry(line: &str) -> Option<WordEntry> {
    let mut parts = line.split(' ');
    let first = parts.next()?;
    let rank: i32 = parts.next()?.parse().ok()?;
    let open = first.find('(')?;
    let close = first.rfind(')')?;
    if close <= open + 1 {
        return None;
    }
    let word = &first[..open];
    let pinyin = &first[open + 1..close];
    if word.is_empty() || pinyin.is_empty() {
        return None;
    }
    Some(entry(
        word.to_string(),
        pinyin.split('|').map(str::to_string).collect(),
        rank,
        CodeType::Pinyin,
    ))
}

fn import_bdpybin(input: &[u8]) -> Result<Vec<WordEntry>> {
    const LABEL: &str = "百度拼音备份";
    if input.len() < 6 || !input.starts_with(&[0xFF, 0xFE]) {
        return Err(import_error(LABEL, "缺少 UTF-16LE BOM 或文件过短"));
    }
    let mut pos = 2;
    let mut in_cnword = false;
    let mut saw_cnword = false;
    let mut entries = Vec::new();
    while pos + 4 < input.len() {
        let mut line = Vec::new();
        while pos + 2 <= input.len() {
            let low = input[pos];
            let high = input[pos + 1];
            pos += 2;
            if low == 0x0A && high == 0x00 {
                break;
            }
            line.push(low);
            line.push(high);
        }
        let Some(bytes) = bdpy_decode(&line) else {
            continue;
        };
        let text = from_utf16le(&bytes);
        if in_cnword && (text == "<enword>" || text == "<sysusrword>") {
            break;
        }
        if text == "<cnword>" {
            in_cnword = true;
            saw_cnword = true;
            continue;
        }
        if in_cnword && let Some(item) = bdpy_entry(&text) {
            entries.push(item);
        }
    }
    if !saw_cnword {
        return Err(import_error(LABEL, "缺少 <cnword> 段标记"));
    }
    if entries.is_empty() {
        return Err(import_error(LABEL, "未解析出有效词条，编码行可能已损坏"));
    }
    Ok(entries)
}

// ---------------------------------------------------------------------------
// jdmb：极点五笔 .mb 文件
// ---------------------------------------------------------------------------

const JDMB_HEADER: &[u8] = b"Freeime Dictionary";
const JDMB_PHRASE_START: usize = 0x1B620;

fn import_jdmb(input: &[u8]) -> Result<Vec<WordEntry>> {
    const LABEL: &str = "极点五笔.mb";
    if !input.starts_with(JDMB_HEADER) || input.len() <= JDMB_PHRASE_START {
        return Err(import_error(
            LABEL,
            "缺少 Freeime Dictionary 文件头或文件过短",
        ));
    }
    let code_type = match from_utf16le(&input[0x23..0x27]).as_str() {
        "拼音" => CodeType::Pinyin,
        "五笔" => CodeType::Wubi98,
        _ => CodeType::UserDefine,
    };
    let mut pos = JDMB_PHRASE_START;
    let mut entries = Vec::new();
    while pos < input.len() {
        let header = bytes_at(input, pos, 3, LABEL)?;
        let code_len = header[0] as usize;
        let word_len = header[1] as usize;
        let split = header[2];
        pos += 3;
        let record = bytes_at(input, pos, code_len + word_len, LABEL)?;
        let code = from_ascii(&record[..code_len]);
        let mut word = from_utf16le(&record[code_len..]);
        pos += code_len + word_len;
        // 0x32 表示简繁成对词条（如「醃(腌)」），只取首个字。
        if split == 0x32 {
            word = word.chars().next().map(String::from).unwrap_or_default();
        }
        entries.push(entry(word, vec![code], 0, code_type));
    }
    if entries.is_empty() {
        return Err(import_error(LABEL, "词条区为空"));
    }
    Ok(entries)
}

// ---------------------------------------------------------------------------
// sgpybin：新版 SGPU 备份（导入 / 导出共用音节索引表）
// ---------------------------------------------------------------------------

const SGPU_MAGIC: u32 = 0x5550_4753;
const SGPU_HEADER_SIZE: usize = 0x8C;
const SGPU_DEFAULT_INDEX_CAPACITY: usize = 10_000;
const SGPU_DEFAULT_DICT_CAPACITY: usize = 400_000;
const SGPU_LARGE_CAPACITY_UNIT: usize = 10_000;
const SGPU_NON_DUPLICATE_TAIL: [u8; 4] = [0x02, 0x00, 0xA0, 0x03];

/// 搜狗备份的音节索引表：411 个音节 + 26 个单字母 + 10 个数字 + `#`。
pub const PINYIN_DATA: &[&str] = &[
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
    "lo", "long", "lou", "lu", "luan", "lve", "lun", "luo", "lv", "ma", "mai", "man", "mang",
    "mao", "me", "mei", "men", "meng", "mi", "mian", "miao", "mie", "min", "ming", "miu", "mo",
    "mou", "mu", "na", "nai", "nan", "nang", "nao", "ne", "nei", "nen", "neng", "ni", "nian",
    "niang", "niao", "nie", "nin", "ning", "niu", "nong", "nou", "nu", "nuan", "nve", "nun", "nuo",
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
    "zun", "zuo", "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p",
    "q", "r", "s", "t", "u", "v", "w", "x", "y", "z", "0", "1", "2", "3", "4", "5", "6", "7", "8",
    "9", "#",
];

fn import_sgpybin(input: &[u8]) -> Result<Vec<WordEntry>> {
    const LABEL: &str = "搜狗拼音备份";
    if input.len() < SGPU_HEADER_SIZE || u32_at(input, 0, LABEL)? != SGPU_MAGIC {
        return Err(import_error(
            LABEL,
            "缺少 SGPU 文件头，旧版搜狗备份格式不受支持",
        ));
    }
    let idx_begin = u32_at(input, 0x38, LABEL)? as usize;
    let idx_size = u32_at(input, 0x3C, LABEL)? as usize;
    let count = u32_at(input, 0x40, LABEL)? as usize;
    let dict_begin = u32_at(input, 0x44, LABEL)? as usize;
    let dict_used = u32_at(input, 0x4C, LABEL)? as usize;
    if idx_size < count.saturating_mul(4) {
        return Err(import_error(LABEL, "索引区长度小于词条数所需空间"));
    }
    bytes_at(input, idx_begin, count.saturating_mul(4), LABEL)?;
    bytes_at(input, dict_begin, dict_used, LABEL)?;

    let mut entries = Vec::with_capacity(count);
    for i in 0..count {
        let offset = u32_at(input, idx_begin + 4 * i, LABEL)? as usize;
        let pos = dict_begin
            .checked_add(offset)
            .ok_or_else(|| import_error(LABEL, format!("第 {i} 条词条偏移溢出")))?;
        let rank = u16_at(input, pos, LABEL)?;
        let pinyin_bytes = u16_at(input, pos + 9, LABEL)? as usize;
        let pinyin_count = pinyin_bytes / 2;
        let mut codes = Vec::with_capacity(pinyin_count);
        for j in 0..pinyin_count {
            let index = u16_at(input, pos + 11 + 2 * j, LABEL)? as usize;
            if index < PINYIN_DATA.len() {
                codes.push(PINYIN_DATA[index].to_string());
            }
        }
        let word_size_pos = pos + 13 + 2 * pinyin_count;
        let word_size = u16_at(input, word_size_pos, LABEL)? as usize;
        let word_bytes = bytes_at(input, word_size_pos + 2, word_size, LABEL)?;
        entries.push(entry(
            from_utf16le(word_bytes),
            codes,
            i32::from(rank),
            CodeType::Pinyin,
        ));
    }
    Ok(entries)
}

fn pinyin_map() -> HashMap<String, u16> {
    let mut map = HashMap::with_capacity(PINYIN_DATA.len() * 2);
    for (index, &pinyin) in PINYIN_DATA.iter().enumerate() {
        map.entry(pinyin.to_string()).or_insert(index as u16);
    }
    map
}

fn normalize_pinyin(value: &str) -> String {
    let lowered = value.trim().to_lowercase();
    let without_tone = lowered.trim_end_matches(|c: char| ('0'..='5').contains(&c));
    let replaced = without_tone.replace("u:", "v").replace('ü', "v");
    match replaced.as_str() {
        "lue" => "lve".to_string(),
        "nue" => "nve".to_string(),
        _ => replaced,
    }
}

struct PendingRecord {
    word: String,
    indices: Vec<u16>,
    word_bytes: Vec<u8>,
    rank: i32,
}

struct Record {
    word: String,
    indices: Vec<u16>,
    id: u16,
    rank: i32,
    data: Vec<u8>,
    offset: usize,
}

fn pending_record(
    item: &WordEntry,
    pinyin_to_index: &HashMap<String, u16>,
) -> Option<PendingRecord> {
    if item.word.trim().is_empty() {
        return None;
    }
    let code = item.code.as_ref()?;
    if code.segments().is_empty() {
        return None;
    }
    let mut indices = Vec::with_capacity(code.segments().len());
    for segment in code.segments() {
        let value = segment.first()?;
        indices.push(*pinyin_to_index.get(&normalize_pinyin(value))?);
    }
    let word_bytes = utf16le(&item.word);
    if word_bytes.len() > u16::MAX as usize || indices.len() * 2 > u16::MAX as usize {
        return None;
    }
    Some(PendingRecord {
        word: item.word.clone(),
        indices,
        word_bytes,
        rank: item.rank.clamp(0, i32::from(u16::MAX)),
    })
}

fn pinyin_tail(indices: &[u16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(2 + 2 * indices.len());
    out.extend_from_slice(&(indices.len() as u16 * 2).to_le_bytes());
    for &index in indices {
        out.extend_from_slice(&index.to_le_bytes());
    }
    out
}

fn build_record(pending: &PendingRecord, id: u16, duplicate: bool) -> Vec<u8> {
    let pinyin_bytes = pending.indices.len() * 2;
    let tail = if duplicate {
        pinyin_tail(&pending.indices)
    } else {
        SGPU_NON_DUPLICATE_TAIL.to_vec()
    };
    let mut data = vec![0u8; 15 + pinyin_bytes + pending.word_bytes.len() + tail.len()];
    put_u16_at(&mut data, 0, pending.rank as u16);
    put_u16_at(&mut data, 2, id);
    data[6] = 1;
    data[8] = pending.indices.len().min(u8::MAX as usize) as u8;
    put_u16_at(&mut data, 9, pinyin_bytes as u16);
    for (i, &index) in pending.indices.iter().enumerate() {
        put_u16_at(&mut data, 11 + 2 * i, index);
    }
    let word_info = 11 + pinyin_bytes;
    put_u16_at(
        &mut data,
        word_info,
        (2 + pending.word_bytes.len() + tail.len()) as u16,
    );
    put_u16_at(&mut data, word_info + 2, pending.word_bytes.len() as u16);
    let word_pos = word_info + 4;
    data[word_pos..word_pos + pending.word_bytes.len()].copy_from_slice(&pending.word_bytes);
    data[word_pos + pending.word_bytes.len()..].copy_from_slice(&tail);
    data
}

fn round_up(value: usize, unit: usize) -> usize {
    value.div_ceil(unit) * unit
}

fn large_dictionary_capacity(index_capacity: usize) -> usize {
    // 每个索引槽 31 字节 + 90 KB 保留区；每 4 个万条块再增长 10 KB。
    let blocks = index_capacity / SGPU_DEFAULT_INDEX_CAPACITY;
    let growth = (blocks - 1) / 4;
    index_capacity * 31 + 90_000 + growth * SGPU_LARGE_CAPACITY_UNIT
}

/// 与 `StringComparer.Ordinal` 一致：按 UTF-16 码元序列比较。
fn cmp_utf16(a: &str, b: &str) -> Ordering {
    let mut left = a.encode_utf16();
    let mut right = b.encode_utf16();
    loop {
        match (left.next(), right.next()) {
            (Some(x), Some(y)) if x != y => return x.cmp(&y),
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            _ => {}
        }
    }
}

/// 索引区排序：拼音索引 → 索引个数 → 词（UTF-16 序）→ id 降序。
fn compare_records(a: &Record, b: &Record) -> Ordering {
    for (x, y) in a.indices.iter().zip(&b.indices) {
        let order = x.cmp(y);
        if order != Ordering::Equal {
            return order;
        }
    }
    a.indices
        .len()
        .cmp(&b.indices.len())
        .then_with(|| cmp_utf16(&a.word, &b.word))
        .then_with(|| b.id.cmp(&a.id))
}

fn export_sgpybin(entries: &[WordEntry]) -> Result<ExportOutcome> {
    const LABEL: &str = "搜狗拼音备份";
    let pinyin_to_index = pinyin_map();
    let pending: Vec<PendingRecord> = entries
        .iter()
        .filter_map(|item| pending_record(item, &pinyin_to_index))
        .collect();
    let is_large = pending.len() > SGPU_DEFAULT_INDEX_CAPACITY;
    let mut seen = HashSet::with_capacity(pending.len());
    let mut records = Vec::with_capacity(pending.len());
    for (i, item) in pending.iter().enumerate() {
        let key = format!(
            "{}\0{}",
            item.word,
            item.indices
                .iter()
                .map(u16::to_string)
                .collect::<Vec<_>>()
                .join(",")
        );
        let duplicate = !seen.insert(key);
        let id = if is_large { 0 } else { (i + 2) as u16 };
        records.push(Record {
            word: item.word.clone(),
            indices: item.indices.clone(),
            id,
            rank: item.rank,
            data: build_record(item, id, duplicate),
            offset: 0,
        });
    }

    let dictionary_used: usize = records.iter().map(|record| record.data.len()).sum();
    let index_capacity = round_up(
        records.len().max(SGPU_DEFAULT_INDEX_CAPACITY),
        SGPU_DEFAULT_INDEX_CAPACITY,
    );
    let dictionary_capacity = if is_large {
        large_dictionary_capacity(index_capacity)
            .max(round_up(dictionary_used, SGPU_LARGE_CAPACITY_UNIT))
    } else {
        round_up(
            dictionary_used.max(SGPU_DEFAULT_DICT_CAPACITY),
            SGPU_DEFAULT_DICT_CAPACITY,
        )
    };
    let dictionary_begin = SGPU_HEADER_SIZE
        .checked_add(
            index_capacity
                .checked_mul(4)
                .ok_or_else(|| export_error(LABEL, "索引区容量溢出"))?,
        )
        .ok_or_else(|| export_error(LABEL, "词典区起点溢出"))?;
    let total = dictionary_begin
        .checked_add(dictionary_capacity)
        .ok_or_else(|| export_error(LABEL, "输出大小溢出"))?;
    let mut data = vec![0u8; total];

    let mut offset = 0;
    for record in &mut records {
        record.offset = offset;
        let start = dictionary_begin + offset;
        data[start..start + record.data.len()].copy_from_slice(&record.data);
        offset += record.data.len();
    }

    let mut logical_index: Vec<&Record> = records.iter().collect();
    logical_index.sort_by(|a, b| compare_records(a, b));
    for (i, record) in logical_index.iter().enumerate() {
        put_u32_at(&mut data, SGPU_HEADER_SIZE + 4 * i, record.offset as u32);
    }

    let count = records.len() as u32;
    let zero_rank = records.iter().filter(|record| record.rank == 0).count() as u32;
    let nonzero_count = records.iter().filter(|record| record.rank > 0).count() as u32;
    let id_sum: u32 = records
        .iter()
        .filter(|record| record.rank > 0)
        .map(|record| u32::from(record.id))
        .sum();
    let allocation_marker = if is_large {
        2 * (dictionary_capacity as i64 - SGPU_DEFAULT_DICT_CAPACITY as i64)
            + 3 * ((index_capacity * 4) as i64 - 40_000)
    } else {
        0
    };
    let marker = 0x5691_F359u64
        .wrapping_add(dictionary_used as u64)
        .wrapping_add(count.saturating_sub(1) as u64)
        .wrapping_add(zero_rank as u64)
        .wrapping_add(allocation_marker as u64) as u32;

    let total_size = data.len() as u32;
    put_u32_at(&mut data, 0x00, SGPU_MAGIC);
    put_u32_at(&mut data, 0x04, 0x28);
    put_u32_at(&mut data, 0x08, 0x0133_A009);
    put_u32_at(&mut data, 0x10, total_size);
    put_u32_at(&mut data, 0x14, 1);
    put_u32_at(&mut data, 0x18, 16);
    put_u32_at(&mut data, 0x20, marker);
    put_u32_at(&mut data, 0x24, 84);
    put_u32_at(&mut data, 0x28, if is_large { 1 } else { count + 1 });
    put_u32_at(&mut data, 0x30, if is_large { 0 } else { nonzero_count });
    put_u32_at(&mut data, 0x34, if is_large { 0 } else { id_sum });
    put_u32_at(&mut data, 0x38, SGPU_HEADER_SIZE as u32);
    put_u32_at(&mut data, 0x3C, (index_capacity * 4) as u32);
    put_u32_at(&mut data, 0x40, count);
    put_u32_at(&mut data, 0x44, dictionary_begin as u32);
    put_u32_at(&mut data, 0x48, dictionary_capacity as u32);
    put_u32_at(&mut data, 0x4C, dictionary_used as u32);
    put_u32_at(&mut data, 0x50, 9);
    put_u32_at(&mut data, 0x54, zero_rank);
    put_u32_at(&mut data, 0x64, u32::MAX);
    put_u32_at(&mut data, 0x68, 4);
    put_u32_at(&mut data, 0x6C, u32::MAX);

    Ok(ExportOutcome {
        entry_count: records.len(),
        bytes: data,
    })
}
