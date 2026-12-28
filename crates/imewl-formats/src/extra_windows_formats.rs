// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 补齐 Windows 自学习/特殊方向的 7 个导入导出方向。
//!
//! 覆盖 `win10mspy`/`win10mswb`（mschxudp 用户自定义短语）、`win10mspyss`
//! （ChsPinyinUDL 自学习词汇）的导入与导出，以及 `gboardbin`（user_dict_3_3）的导出。
//! 导入侧 gboardbin 由 `special_formats::gboardbin` 提供，本模块只补导出。
//!
//! 字节布局（从数据夹具与参考 CLI 产物推导）：
//! - mschxudp：0x40 头（`mschxudp` + 6 个 u32 字段 + 时间戳 + 28 字节 0）、
//!   u32 相对偏移表、记录区；记录 = `10 00 10 00` + u16 词区偏移 + u8 候选序号 +
//!   0x06 + 4 字节 0 + 2000 纪元秒 + UTF-16LE 编码 + NUL + UTF-16LE 词 + NUL。
//! - ChsPinyinUDL：12 字节魔数 + i64 词条数 + 4 字节时间戳 + 补零至 0x2400，
//!   之后每条固定 60 字节（12 字节头 + 词 UTF-16LE + 每字 2 字节拼音索引），
//!   文件末尾对齐 1KB。
//! - user_dict_3_3：16 字节头 + 两个 protobuf 小段 + 名称段 +
//!   DA-TRIE 块（536 字节结构 + 8×N 节点）/ FPT1 / P-TABLE / FPT2，
//!   DA-TRIE 与 P-TABLE 前各有 CRC64。
//!
//! 非确定性字段处理：mschxudp 头/记录时间戳用当前 Unix 秒（与参考实现一致，
//! 比对时需掩码）；ChsPinyinUDL 头时间戳固定为 0；gboardbin 的 FPT2 D 字段
//! 用当前 UTC 日期距 1970 的天数（与参考实现「当天」行为一致，比对时需规范化）。

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use imewl_core::error::{CoreError, Result};
use imewl_core::formats::{ExportOutcome, FormatExporter, FormatImporter, ImportOutcome};
use imewl_core::model::{CodeType, WordCode, WordEntry};
use imewl_core::options::{ExportOptions, ImportOptions};

/// 本模块实现的全部可导入格式 ID。
pub const IMPORT_IDS: &[&str] = &["win10mspy", "win10mspyss", "win10mswb"];

/// 本模块实现的全部可导出格式 ID。
pub const EXPORT_IDS: &[&str] = &["win10mspy", "win10mspyss", "win10mswb", "gboardbin"];

fn import_error(id: &str, message: impl Into<String>) -> CoreError {
    CoreError::Import {
        file: id.to_string(),
        message: message.into(),
        exception_type: None,
    }
}

fn export_error(id: &str, message: impl Into<String>) -> CoreError {
    CoreError::Export {
        file: id.to_string(),
        message: message.into(),
        exception_type: None,
    }
}

fn get_u16(data: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        data.get(off..off + 4)?[..2].try_into().ok()?,
    ))
}

fn get_u32(data: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(off..off + 4)?.try_into().ok()?))
}

fn get_i32(data: &[u8], off: usize) -> Option<i32> {
    Some(i32::from_le_bytes(data.get(off..off + 4)?.try_into().ok()?))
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

fn set_u32(out: &mut [u8], off: usize, value: u32) {
    out[off..off + 4].copy_from_slice(&value.to_le_bytes());
}

fn align8(out: &mut Vec<u8>) {
    while !out.len().is_multiple_of(8) {
        out.push(0);
    }
}

fn u32_prefix(name: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + name.len());
    put_u32(&mut out, name.len() as u32);
    out.extend_from_slice(name.as_bytes());
    out
}

fn utf16le_encode(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn utf16le_decode(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|chunk| u16::from_le_bytes(*chunk))
        .collect();
    char::decode_utf16(units)
        .map(|r| r.unwrap_or('\u{FFFD}'))
        .collect()
}

fn new_entry(word: String, segments: Vec<String>, rank: i32, code_type: CodeType) -> WordEntry {
    WordEntry {
        word,
        code: Some(WordCode::from_single(segments)),
        rank,
        code_type,
        is_english: false,
    }
}

// ======================================================================
// mschxudp（win10mspy / win10mswb）
// ======================================================================

const MS_MAGIC: &[u8; 8] = b"mschxudp";
const MS_HEADER: usize = 0x40;
const MS_RECORD_HEADER: usize = 16;
const MS_RECORD_MAGIC: u32 = 0x0010_0010;
const MS_MAX_ENTRIES: usize = 20000;
const MS_MAX_WORD: usize = 64;
const MS_MAX_CODE: usize = 32;
/// 记录时间戳以 2000-01-01 00:00:00 UTC 为纪元。
const MS_RECORD_EPOCH: u64 = 946_684_800;

/// 头部 0x20 写当前 Unix 秒；记录 +0x0C 写当前 Unix 秒减去 2000 纪元。
fn ms_timestamps() -> (u32, u32) {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    (
        seconds as u32,
        seconds.saturating_sub(MS_RECORD_EPOCH) as u32,
    )
}

fn parse_mschxudp(
    input: &[u8],
    separator: Option<char>,
    code_type: CodeType,
    id: &str,
) -> Result<Vec<WordEntry>> {
    if input.len() < MS_HEADER {
        return Err(import_error(
            id,
            "文件太小，不是有效的 Win10 微软用户词库（mschxudp）文件",
        ));
    }
    if &input[..8] != MS_MAGIC {
        return Err(import_error(
            id,
            "文件头不是 mschxudp，不是有效的 Win10 微软用户词库文件",
        ));
    }
    let (offset_start, record_start, file_size, count) = (
        get_i32(input, 0x10).unwrap_or(0),
        get_i32(input, 0x14).unwrap_or(0),
        get_i32(input, 0x18).unwrap_or(0),
        get_i32(input, 0x1C).unwrap_or(0),
    );
    let len = input.len() as i64;
    if offset_start < MS_HEADER as i32
        || count < 0
        || i64::from(count) > (len - MS_HEADER as i64) / 4
        || i64::from(record_start) < i64::from(offset_start) + 4 * i64::from(count)
        || file_size < record_start
        || i64::from(file_size) > len
    {
        return Err(import_error(
            id,
            "文件结构损坏或不受支持，无法解析 Win10 微软用户词库",
        ));
    }
    let mut offsets = Vec::with_capacity(count as usize + 1);
    for i in 0..count as usize {
        offsets.push(
            get_i32(input, offset_start as usize + 4 * i)
                .ok_or_else(|| import_error(id, "偏移表截断，Win10 微软用户词库已损坏"))?,
        );
    }
    offsets.push(file_size - record_start);

    let mut entries = Vec::new();
    for i in 0..count as usize {
        let start = i64::from(record_start) + i64::from(offsets[i]);
        let end = i64::from(record_start) + i64::from(offsets[i + 1]);
        if start < 0 || end > len || end <= start {
            continue;
        }
        let (start, end) = (start as usize, end as usize);
        if end - start < MS_RECORD_HEADER + 4 || get_u32(input, start) != Some(MS_RECORD_MAGIC) {
            continue;
        }
        let word_offset = get_u16(input, start + 4).unwrap_or(0) as usize;
        let position = i32::from(input[start + 6]);
        let Some(code_len) = word_offset.checked_sub(MS_RECORD_HEADER + 2) else {
            continue;
        };
        if code_len == 0 || code_len % 2 != 0 {
            continue;
        }
        let code_end = start + MS_RECORD_HEADER + code_len;
        let word_start = code_end + 2;
        if word_start > end {
            continue;
        }
        let Some(word_len) = end.checked_sub(word_start + 2) else {
            continue;
        };
        if word_len == 0 || word_len % 2 != 0 {
            continue;
        }
        let code = utf16le_decode(&input[start + MS_RECORD_HEADER..code_end]);
        let word = utf16le_decode(&input[word_start..word_start + word_len]);
        if word.is_empty() {
            continue;
        }
        let segments: Vec<String> = match separator {
            Some(sep) => code
                .split(sep)
                .filter(|part| !part.is_empty())
                .map(str::to_string)
                .collect(),
            None if !code.is_empty() => vec![code],
            None => continue,
        };
        if segments.is_empty() {
            continue;
        }
        entries.push(new_entry(word, segments, position, code_type));
    }
    Ok(entries)
}

fn parse_win10mspy(input: &[u8], _options: &ImportOptions) -> Result<Vec<WordEntry>> {
    parse_mschxudp(input, Some('\''), CodeType::Pinyin, "win10mspy")
}

fn parse_win10mswb(input: &[u8], _options: &ImportOptions) -> Result<Vec<WordEntry>> {
    parse_mschxudp(input, None, CodeType::Wubi98, "win10mswb")
}

fn render_mschxudp(
    entries: &[WordEntry],
    separator: &str,
    valid_char: fn(char) -> bool,
) -> Result<ExportOutcome> {
    let mut seen = HashSet::new();
    let mut valid: Vec<(&WordEntry, String)> = Vec::new();
    for entry in entries {
        let code = entry
            .code
            .as_ref()
            .filter(|code| !code.segments().iter().any(Vec::is_empty))
            .map(|code| code.get_primary_code_with(separator))
            .unwrap_or_default();
        let word_units = entry.word.encode_utf16().count();
        if word_units == 0
            || word_units > MS_MAX_WORD
            || code.is_empty()
            || code.len() > MS_MAX_CODE
            || !code.chars().all(valid_char)
        {
            continue;
        }
        if !seen.insert((code.clone(), entry.word.clone())) {
            continue;
        }
        valid.push((entry, code));
    }
    valid.truncate(MS_MAX_ENTRIES);

    let mut counters: HashMap<String, u32> = HashMap::new();
    let mut accepted: Vec<(&WordEntry, String, u8)> = Vec::new();
    for (entry, code) in valid {
        let position = counters.entry(code.clone()).or_insert(0);
        *position += 1;
        if *position > 255 {
            continue;
        }
        accepted.push((entry, code, *position as u8));
    }
    let count = accepted.len();
    let (header_timestamp, record_timestamp) = ms_timestamps();

    let mut out = Vec::new();
    out.extend_from_slice(MS_MAGIC);
    put_u32(&mut out, 0x0060_0002);
    put_u32(&mut out, 1);
    put_u32(&mut out, MS_HEADER as u32);
    put_u32(&mut out, MS_HEADER as u32 + 4 * count as u32);
    put_u32(&mut out, 0); // 文件大小，写完记录区后回填
    put_u32(&mut out, count as u32);
    put_u32(&mut out, header_timestamp);
    out.extend_from_slice(&[0u8; 28]);

    let mut offset = 0usize;
    for (entry, code, _) in &accepted {
        put_u32(&mut out, offset as u32);
        offset += MS_RECORD_HEADER + code.len() * 2 + 2 + entry.word.encode_utf16().count() * 2 + 2;
    }
    for (entry, code, position) in &accepted {
        put_u32(&mut out, MS_RECORD_MAGIC);
        put_u16(&mut out, (MS_RECORD_HEADER + code.len() * 2 + 2) as u16);
        out.push(*position);
        out.push(0x06);
        put_u32(&mut out, 0);
        put_u32(&mut out, record_timestamp);
        out.extend_from_slice(&utf16le_encode(code));
        put_u16(&mut out, 0);
        out.extend_from_slice(&utf16le_encode(&entry.word));
        put_u16(&mut out, 0);
    }
    let file_size = out.len() as u32;
    set_u32(&mut out, 0x18, file_size);
    Ok(ExportOutcome {
        entry_count: count,
        bytes: out,
    })
}

fn render_win10mspy(entries: &[WordEntry], _options: &ExportOptions) -> Result<ExportOutcome> {
    render_mschxudp(entries, "'", |c| c == '\'' || c.is_ascii_lowercase())
}

fn render_win10mswb(entries: &[WordEntry], _options: &ExportOptions) -> Result<ExportOutcome> {
    render_mschxudp(entries, "", |c| c.is_ascii_lowercase())
}

// ======================================================================
// ChsPinyinUDL（win10mspyss）
// ======================================================================

const SS_MAGIC: &[u8; 12] = &[
    0x55, 0xAA, 0x88, 0x81, 0x02, 0x00, 0x60, 0x00, 0x55, 0xAA, 0x55, 0xAA,
];
const SS_BASE: usize = 0x2400;
const SS_ENTRY: usize = 60;
const SS_MAX_WORD: usize = 12;
const SS_MAX_ENTRIES: usize = 20000;

/// 自学习词库拼音索引表（413 个音节，顺序即索引）。
const PINYIN_TABLE: &str = "a ai an ang ao ba bai ban bang bao bei ben beng bi bian biao bie bin bing bo bu ca cai can cang cao ce cen ceng cha chai chan chang chao che chen cheng chi chong chou chu chua chuai chuan chuang chui chun chuo ci cong cou cu cuan cui cun cuo da dai dan dang dao de dei den deng di dia dian diao die ding diu dong dou du duan dui dun duo e ei en eng er fa fan fang fei fen feng fiao fo fou fu ga gai gan gang gao ge gei gen geng gong gou gu gua guai guan guang gui gun guo ha hai han hang hao he hei hen heng hong hou hu hua huai huan huang hui hun huo ji jia jian jiang jiao jie jin jing jiong jiu ju juan jue jun ka kai kan kang kao ke kei ken keng kong kou ku kua kuai kuan kuang kui kun kuo la lai lan lang lao le lei leng li lia lian liang liao lie lin ling liu lo long lou lu luan lue lun luo lv ma mai man mang mao me mei men meng mi mian miao mie min ming miu mo mou mu na nai nan nang nao ne nei nen neng ni nian niang niao nie nin ning niu nong nou nu nuan nue nun nuo nv o ou pa pai pan pang pao pei pen peng pi pian piao pie pin ping po pou pu qi qia qian qiang qiao qie qin qing qiong qiu qu quan que qun ran rang rao re ren reng ri rong rou ru rua ruan rui run ruo sa sai san sang sao se sen seng sha shai shan shang shao she shei shen sheng shi shou shu shua shuai shuan shuang shui shun shuo si song sou su suan sui sun suo ta tai tan tang tao te tei teng ti tian tiao tie ting tong tou tu tuan tui tun tuo wa wai wan wang wei wen weng wo wu xi xia xian xiang xiao xie xin xing xiong xiu xu xuan xue xun ya yan yang yao ye yi yin ying yo yong you yu yuan yue yun za zai zan zang zao ze zei zen zeng zha zhai zhan zhang zhao zhe zhei zhen zheng zhi zhong zhou zhu zhua zhuai zhuan zhuang zhui zhun zhuo zi zong zou zu zuan zui zun zuo";

fn pinyin_table() -> Vec<&'static str> {
    PINYIN_TABLE.split_whitespace().collect()
}

/// 表只收 lue/nue；Rime、搜狗备份里的 lve/nve 需归一。
fn normalize_syllable(syllable: &str) -> String {
    let lower = syllable.to_ascii_lowercase();
    match lower.as_str() {
        "lve" => "lue".to_string(),
        "nve" => "nue".to_string(),
        _ => lower,
    }
}

fn pinyin_index(syllable: &str, table: &[&str]) -> Option<u16> {
    let normalized = normalize_syllable(syllable);
    table
        .iter()
        .position(|item| *item == normalized)
        .map(|index| index as u16)
}

fn parse_win10mspyss(input: &[u8], _options: &ImportOptions) -> Result<Vec<WordEntry>> {
    let id = "win10mspyss";
    if input.len() < SS_BASE {
        return Err(import_error(
            id,
            format!(
                "词库文件格式不正确，文件大小至少需要 {SS_BASE} 字节，当前为 {} 字节",
                input.len()
            ),
        ));
    }
    if &input[..12] != SS_MAGIC {
        return Err(import_error(
            id,
            "文件头不是 55 AA 88 81，不是有效的 Win10 微软拼音自学习词库文件",
        ));
    }
    let count =
        get_i32(input, 12).ok_or_else(|| import_error(id, "词条数字段截断，自学习词库已损坏"))?;
    if !(0..=100000).contains(&count) {
        return Err(import_error(
            id,
            format!("词条数量异常: {count}，可能是文件格式不兼容"),
        ));
    }
    let table = pinyin_table();
    let mut entries = Vec::new();
    for i in 0..count as usize {
        let cur = SS_BASE + i * SS_ENTRY;
        if cur + SS_ENTRY > input.len() {
            break;
        }
        let word_len = input[cur + 10] as usize;
        if word_len == 0 || word_len > SS_MAX_WORD {
            continue;
        }
        let word_start = cur + 12;
        let pinyin_start = word_start + word_len * 2;
        if pinyin_start + word_len * 2 > cur + SS_ENTRY {
            continue;
        }
        let word = utf16le_decode(&input[word_start..pinyin_start]);
        let mut syllables = Vec::with_capacity(word_len);
        for j in 0..word_len {
            let off = pinyin_start + j * 2;
            let index = i16::from_le_bytes([input[off], input[off + 1]]);
            let syllable = usize::try_from(index)
                .ok()
                .and_then(|index| table.get(index))
                .copied()
                .unwrap_or("a");
            syllables.push(syllable.to_string());
        }
        entries.push(new_entry(word, syllables, 0, CodeType::Pinyin));
    }
    if entries.is_empty() {
        return Err(import_error(
            id,
            "未能成功解析任何词条，可能是文件格式不兼容或文件已损坏",
        ));
    }
    Ok(entries)
}

fn render_win10mspyss(entries: &[WordEntry], _options: &ExportOptions) -> Result<ExportOutcome> {
    let table = pinyin_table();
    let mut accepted: Vec<(&WordEntry, Vec<u16>)> = Vec::new();
    for entry in entries {
        let units = entry.word.encode_utf16().count();
        if !(2..=SS_MAX_WORD).contains(&units) {
            continue;
        }
        let Some(segments) = entry.code.as_ref().map(WordCode::segments) else {
            continue;
        };
        if segments.len() != units {
            continue;
        }
        let mut indices = Vec::with_capacity(units);
        let mut valid = true;
        for segment in segments {
            match segment.first().and_then(|code| pinyin_index(code, &table)) {
                Some(index) => indices.push(index),
                None => {
                    valid = false;
                    break;
                }
            }
        }
        if valid {
            accepted.push((entry, indices));
        }
    }
    accepted.truncate(SS_MAX_ENTRIES);
    let count = accepted.len();

    let mut out = Vec::with_capacity(SS_BASE + count * SS_ENTRY);
    out.extend_from_slice(SS_MAGIC);
    put_u64(&mut out, count as u64);
    put_u32(&mut out, 0); // 头部时间戳固定为 0（与差分脚本的规范化一致）
    out.resize(SS_BASE, 0);

    for (index, (entry, indices)) in accepted.iter().enumerate() {
        let start = out.len();
        let word_units = entry.word.encode_utf16().count();
        put_u16(&mut out, (index as u16).wrapping_add(0x6D1B));
        out.extend_from_slice(&[0x1A, 0x26, 0, 0, 0, 0, 0, 0x04, word_units as u8, 0x5A]);
        out.extend_from_slice(&utf16le_encode(&entry.word));
        for value in indices {
            put_u16(&mut out, *value);
        }
        out.resize(start + SS_ENTRY, 0);
    }
    let aligned = out.len().div_ceil(1024) * 1024;
    out.resize(aligned, 0);
    Ok(ExportOutcome {
        entry_count: count,
        bytes: out,
    })
}

// ======================================================================
// user_dict_3_3（gboardbin）导出
// ======================================================================

const GB_MAGIC: &[u8; 4] = &[0x96, 0xA4, 0xCB, 0xA7];
const GB_FLAG_VARIANT: u32 = 0xA0;
const GB_FLAG_KEY: u32 = 0xC0;
const GB_FLAG_VALUE: u32 = 0xA8;
const GB_FPT1_ROW: usize = 6;
const GB_FPT2_ROW: usize = 14;
const GB_EXTRA_FREE_SLOTS: usize = 13;
const GB_MAX_CHAIN: usize = 255;
const GB_CRC64_POLY: u64 = 0xAB05_4758_0DAA_C74E;
const GB_HASH_POLY: u32 = 0x9F18;

/// Gboard 拼音 PUA 码：0xEE + 声母索引 + 韵母索引（0x80 为缩写形式）。
const GB_INITIALS: &[(&str, u8)] = &[
    ("", 0x81),
    ("b", 0x82),
    ("c", 0x83),
    ("ch", 0x84),
    ("d", 0x85),
    ("f", 0x86),
    ("g", 0x87),
    ("h", 0x88),
    ("j", 0x89),
    ("k", 0x8A),
    ("l", 0x8B),
    ("m", 0x8C),
    ("n", 0x8D),
    ("p", 0x8E),
    ("q", 0x8F),
    ("r", 0x90),
    ("s", 0x91),
    ("sh", 0x92),
    ("t", 0x93),
    ("w", 0x94),
    ("x", 0x95),
    ("y", 0x96),
    ("z", 0x97),
    ("zh", 0x98),
];

const GB_FINALS: &[(&str, u8)] = &[
    ("ang", 0x82),
    ("ei", 0x83),
    ("ai", 0x85),
    ("in", 0x86),
    ("iu", 0x87),
    ("ong", 0x88),
    ("ao", 0x89),
    ("an", 0x8A),
    ("uai", 0x8B),
    ("en", 0x8C),
    ("iong", 0x8D),
    ("uan", 0x8E),
    ("ia", 0x8F),
    ("ing", 0x90),
    ("ie", 0x91),
    ("er", 0x92),
    ("iao", 0x93),
    ("ian", 0x94),
    ("eng", 0x96),
    ("iang", 0x97),
    ("ui", 0x98),
    ("uang", 0x9A),
    ("a", 0x9B),
    ("e", 0x9C),
    ("i", 0x9D),
    ("o", 0x9E),
    ("uo", 0x9F),
    ("un", 0xA0),
    ("u", 0xA1),
    ("v", 0xA2),
    ("ve", 0xA3),
    ("ou", 0xA4),
    ("ua", 0xA5),
];

const GB_TONES: &[(char, char)] = &[
    ('ā', 'a'),
    ('á', 'a'),
    ('ǎ', 'a'),
    ('à', 'a'),
    ('ē', 'e'),
    ('é', 'e'),
    ('ě', 'e'),
    ('è', 'e'),
    ('ī', 'i'),
    ('í', 'i'),
    ('ǐ', 'i'),
    ('ì', 'i'),
    ('ō', 'o'),
    ('ó', 'o'),
    ('ǒ', 'o'),
    ('ò', 'o'),
    ('ū', 'u'),
    ('ú', 'u'),
    ('ǔ', 'u'),
    ('ù', 'u'),
    ('ǖ', 'v'),
    ('ǘ', 'v'),
    ('ǚ', 'v'),
    ('ǜ', 'v'),
    ('ü', 'v'),
];

/// 切分音节表（连写拼音串时使用）。
const GB_SYLLABLES: &str = "a ai an ao ba bai ban bang bao bei ben beng bi bian biao bie bin bing bo bu ca cai can cang cao ce ceng cha chai chan chang chao che chen cheng chi chong chou chu chuan chuang chui chun ci cong cou cu cui cun cuo da dai dan dang dao de deng di dian diao die ding diu dong dou du duan dui dun duo e ei en er fa fan fang fei fen feng fo fou fu ga gai gan gang gao ge gei gen geng gong gou gu gua guai guan guang gui gun guo ha hai han hang hao he hei hen heng hong hou hu hua huai huan huang hui hun huo ji jia jian jiang jiao jie jin jing jiong jiu ju juan jun jve ka kai kan kang kao ke ken keng kong kou ku kua kuai kuan kuang kui kun kuo la lai lan lang lao le lei leng li lian liang liao lie lin ling liu long lou lu luan lun luo lv lve ma mai man mang mao me mei men meng mi mian miao mie min ming miu mo mou mu na nai nan nang nao ne nei nen neng ni nian niang niao nie nin ning niu nong nou nu nuan nuo nv o ou pa pai pan pang pao pei pen peng pi pian piao pie pin ping po pou pu qi qian qiang qiao qie qin qing qiong qiu qu quan qun qve ran rang rao re ren reng ri rong rou ru ruan rui run ruo sa sai san sang sao se sen sha shai shan shang shao she shei shen sheng shi shou shu shua shuai shuang shui shun shuo si song sou su suan sui sun suo ta tai tan tang tao te teng ti tian tiao tie ting tong tou tu tuan tui tun tuo wa wai wan wang wei wen wo wu xi xia xian xiang xiao xie xin xing xiong xiu xu xuan xun xve ya yan yang yao ye yi yin ying yo yong you yu yuan yun yve za zai zan zang zao ze zen zeng zha zhai zhan zhang zhao zhe zhen zheng zhi zhong zhou zhu zhua zhuan zhuang zhui zhun zhuo zi zong zou zu zuan zui zun zuo";

fn gb_crc64(data: &[u8]) -> u64 {
    let mut table = [0u64; 256];
    for (index, slot) in table.iter_mut().enumerate() {
        let mut value = index as u64;
        for _ in 0..8 {
            value = (value >> 1) ^ if value & 1 != 0 { GB_CRC64_POLY } else { 0 };
        }
        *slot = value;
    }
    let mut crc = GB_CRC64_POLY;
    for &byte in data {
        crc = table[((crc ^ u64::from(byte)) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc
}

fn gb_key_hash(data: &[u8]) -> u16 {
    let mut table = [0u32; 256];
    for (index, slot) in table.iter_mut().enumerate() {
        let mut value = index as u32;
        for _ in 0..8 {
            value = (value >> 1) ^ if value & 1 != 0 { GB_HASH_POLY } else { 0 };
        }
        *slot = value;
    }
    let mut hash = GB_HASH_POLY;
    for &byte in data {
        hash = table[((hash ^ u32::from(byte)) & 0xFF) as usize] ^ (hash >> 8);
    }
    (hash & 0xFFFF) as u16
}

fn gb_split_pinyin(pinyin: &str) -> Option<(&'static str, &'static str)> {
    let mut plain = String::new();
    for ch in pinyin.trim().chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_digit() {
            continue;
        }
        plain.push(
            GB_TONES
                .iter()
                .find(|(toned, _)| *toned == ch)
                .map(|(_, base)| *base)
                .unwrap_or(ch),
        );
    }
    if plain.is_empty() {
        return None;
    }
    // 声母按长度降序（zh/ch/sh 先于 z/c/s）。
    let mut initial = "";
    for &(candidate, _) in GB_INITIALS {
        if candidate.len() > initial.len() && plain.starts_with(candidate) {
            initial = candidate;
        }
    }
    let mut final_part = &plain[initial.len()..];
    if final_part == "ue" {
        final_part = "ve";
    }
    GB_FINALS
        .iter()
        .find(|(name, _)| *name == final_part)
        .and_then(|(name, _)| {
            GB_INITIALS
                .iter()
                .find(|(ini, _)| *ini == initial)
                .map(|_| (initial, *name))
        })
}

fn gb_pua_code(syllable: &str, full: bool) -> Option<[u8; 3]> {
    let (initial, final_part) = gb_split_pinyin(syllable)?;
    let initial_code = GB_INITIALS
        .iter()
        .find(|(name, _)| *name == initial)
        .map(|(_, code)| *code)?;
    let final_code = if full {
        GB_FINALS
            .iter()
            .find(|(name, _)| *name == final_part)
            .map(|(_, code)| *code)?
    } else {
        0x80
    };
    Some([0xEE, initial_code, final_code])
}

/// 已知目标音节数时把连写拼音串切成音节（动态规划，长音节优先）。
fn gb_split_syllables(joined: &str, count: usize) -> Option<Vec<String>> {
    if count == 0 || joined.is_empty() {
        return None;
    }
    let text = joined.to_ascii_lowercase();
    let syllables: Vec<&str> = GB_SYLLABLES.split_whitespace().collect();
    let mut by_length = syllables.clone();
    by_length.sort_by_key(|s| std::cmp::Reverse(s.len()));
    let n = text.len();
    let mut reachable = vec![vec![false; count + 1]; n + 1];
    reachable[0][0] = true;
    for i in 0..n {
        for k in 0..count {
            if !reachable[i][k] {
                continue;
            }
            for syllable in &by_length {
                if i + syllable.len() <= n && syllables.contains(&&text[i..i + syllable.len()]) {
                    reachable[i + syllable.len()][k + 1] = true;
                }
            }
        }
    }
    if !reachable[n][count] {
        return None;
    }
    let mut result = Vec::with_capacity(count);
    let (mut pos, mut left) = (n, count);
    while pos > 0 && left > 0 {
        let mut matched = false;
        for syllable in &by_length {
            let Some(start) = pos.checked_sub(syllable.len()) else {
                continue;
            };
            if syllables.contains(&&text[start..pos]) && reachable[start][left - 1] {
                result.push(text[start..pos].to_string());
                pos = start;
                left -= 1;
                matched = true;
                break;
            }
        }
        if !matched {
            return None;
        }
    }
    result.reverse();
    Some(result)
}

/// 词面单元：ASCII 字面量或非 ASCII 码点的主读音（音节序列）。
enum GbChar {
    Ascii(u8),
    Han(Vec<String>),
}

struct GbWord {
    word: String,
    chars: Vec<GbChar>,
    rank: i32,
}

/// WordEntry → 构建器输入；编码段语义与参考行为一致（对齐、整串、扁平音节表）。
fn gb_convert(entry: &WordEntry) -> Option<GbWord> {
    let text = entry.word.as_str();
    if text.trim().is_empty() {
        return None;
    }
    let code_points: Vec<char> = text.chars().collect();
    let han_count = code_points.iter().filter(|ch| !ch.is_ascii()).count();
    if han_count == 0 {
        return None;
    }
    if !matches!(
        entry.code_type,
        CodeType::Pinyin | CodeType::UserDefine | CodeType::TerraPinyin
    ) {
        return None;
    }
    let segments = entry.code.as_ref()?.segments();
    if segments.is_empty() {
        return None;
    }
    let mut pronunciations: Vec<Vec<String>> = Vec::with_capacity(han_count);
    if segments.len() == code_points.len() || segments.len() == han_count {
        let mut index = 0;
        for (i, segment) in segments.iter().enumerate() {
            if segments.len() == code_points.len() && code_points[i].is_ascii() {
                continue;
            }
            let primary = segment.first()?;
            if primary.trim().is_empty() {
                return None;
            }
            pronunciations.push(vec![primary.clone()]);
            index += 1;
        }
        if index != han_count {
            return None;
        }
    } else if segments.len() == 1 {
        let joined = segments[0].first()?.as_str();
        pronunciations = gb_split_syllables(joined, han_count)?
            .into_iter()
            .map(|syllable| vec![syllable])
            .collect();
    } else if segments.len() > han_count {
        let mut index = 0;
        for i in 0..han_count {
            let remaining = segments.len() - index;
            let take = remaining.saturating_sub(han_count - i - 1).max(1);
            let mut sequence = Vec::with_capacity(take);
            for _ in 0..take {
                let primary = segments.get(index)?.first()?;
                if primary.trim().is_empty() {
                    return None;
                }
                sequence.push(primary.clone());
                index += 1;
            }
            pronunciations.push(sequence);
        }
    } else {
        return None;
    }

    let mut chars = Vec::with_capacity(code_points.len());
    let mut index = 0;
    for ch in code_points {
        if ch.is_ascii() {
            if ch.is_ascii_alphanumeric() {
                chars.push(GbChar::Ascii(ch as u8));
            }
        } else {
            let sequence = pronunciations.get(index)?.clone();
            if sequence.is_empty() {
                return None;
            }
            index += 1;
            chars.push(GbChar::Han(sequence));
        }
    }
    Some(GbWord {
        word: entry.word.clone(),
        chars,
        rank: entry.rank,
    })
}

/// 路径：ASCII 转小写，汉字按 pattern 选 c1 全拼 / c0 缩写码，末尾补 0。
fn gb_build_path(chars: &[GbChar], pattern: Option<&[u8]>) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut han_index = 0;
    for ch in chars {
        match ch {
            GbChar::Ascii(byte) => out.push(byte.to_ascii_lowercase()),
            GbChar::Han(syllables) => {
                let full = pattern.map(|p| p[han_index] != 0).unwrap_or(true);
                for syllable in syllables {
                    out.extend_from_slice(&gb_pua_code(syllable, full)?);
                }
                han_index += 1;
            }
        }
    }
    out.push(0);
    Some(out)
}

fn gb_variant_patterns(n: usize) -> Vec<Vec<u8>> {
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![vec![0]];
    }
    if n == 2 {
        return vec![vec![0, 0], vec![1, 0], vec![0, 1]];
    }
    let mut all_zero = vec![0u8; n];
    let mut all_but_last_two = vec![1u8; n];
    all_but_last_two[n - 2..].fill(0);
    let mut all_but_last = vec![1u8; n];
    all_but_last[n - 1] = 0;
    let mut last_only = vec![0u8; n];
    last_only[n - 1] = 1;
    vec![
        std::mem::take(&mut all_zero),
        all_but_last_two,
        all_but_last,
        last_only,
    ]
}

struct GbItem {
    word: String,
    key_path: Vec<u8>,
    val_path: Vec<u8>,
    variants: Vec<Vec<u8>>,
    rank: i32,
    f1: u32,
}

fn gb_make_item(word: &GbWord) -> Option<GbItem> {
    let key_path = gb_build_path(&word.chars, None)?;
    let han_count = word
        .chars
        .iter()
        .filter(|ch| matches!(ch, GbChar::Han(_)))
        .count();
    let mut variants = Vec::new();
    if han_count == word.chars.len() {
        let mut seen = HashSet::new();
        for pattern in gb_variant_patterns(han_count) {
            if let Some(path) = gb_build_path(&word.chars, Some(&pattern))
                && seen.insert(path.clone())
            {
                variants.push(path);
            }
        }
    }
    let mut val_path = word.word.as_bytes().to_vec();
    val_path.push(0);
    Some(GbItem {
        word: word.word.clone(),
        key_path,
        val_path,
        variants,
        rank: word.rank,
        f1: 0,
    })
}

// ---- 双数组 Trie（与 user_dict_3_3 的 DA-TRIE 节点布局一致） ----

struct DaTrie {
    base: Vec<u32>,
    check: Vec<u32>,
    n: usize,
    alphabet: Vec<u8>,
}

impl DaTrie {
    fn new() -> Self {
        Self {
            base: vec![0; 256],
            check: vec![0; 256],
            n: 256,
            alphabet: Vec::new(),
        }
    }

    fn neg(value: u32) -> u32 {
        value.wrapping_neg()
    }

    fn trie_error(message: &str) -> CoreError {
        export_error("gboardbin", format!("DA-trie 构造失败: {message}"))
    }

    fn set_alphabet(&mut self, bytes: impl Iterator<Item = u8>) {
        let mut set: Vec<u8> = bytes.collect();
        set.sort_unstable();
        set.dedup();
        self.alphabet = set;
    }

    fn grow(&mut self) {
        let old = self.n;
        self.n += 256;
        self.base.resize(self.n, 0);
        self.check.resize(self.n, 0);
        let last = Self::neg(self.base[0]) as usize;
        self.check[last] = (-(old as i64)) as u32;
        for i in old..self.n - 1 {
            self.check[i] = !(i as u32);
        }
        self.check[self.n - 1] = 0;
        let mut previous = last;
        for i in old..self.n {
            self.base[i] = Self::neg(previous as u32);
            previous = i;
        }
        self.base[0] = Self::neg(previous as u32);
    }

    fn init_free(&mut self) {
        for i in 0..self.n - 1 {
            self.check[i] = !(i as u32);
        }
        for j in 1..self.n {
            self.base[j] = (1i64 - j as i64) as u32;
        }
        self.check[self.n - 1] = 0;
        self.base[0] = (1i64 - self.n as i64) as u32;
        self.remove_free(1);
        self.base[1] = 1;
        self.check[1] = 1;
    }

    fn remove_free(&mut self, index: usize) {
        let (b, c) = (self.base[index], self.check[index]);
        let previous = Self::neg(b) as usize;
        let next = Self::neg(c) as usize;
        self.check[previous] = c;
        self.base[next] = b;
    }

    fn add_free(&mut self, mut a2: usize, a3: usize) {
        while a2 < a3 {
            let v4 = self.check[a2];
            if v4 == 0 {
                break;
            }
            a2 = Self::neg(v4) as usize;
        }
        let v8 = self.base[a2];
        self.base[a3] = v8;
        self.check[a3] = Self::neg(a2 as u32);
        self.check[Self::neg(v8) as usize] = Self::neg(a3 as u32);
        self.base[a2] = Self::neg(a3 as u32);
    }

    fn find_base(&mut self, children: &[u8], a4: u64) -> Result<u32> {
        let mut v13 = u64::from(Self::neg(self.check[0]));
        let mut guard = 0;
        while v13 <= a4 {
            guard += 1;
            if guard > self.n * 5 {
                return Err(Self::trie_error("空闲链表异常"));
            }
            v13 = u64::from(Self::neg(self.check[v13 as usize]));
        }
        while v13 + 256 - a4 >= (self.n - 1) as u64 {
            self.grow();
        }
        loop {
            guard += 1;
            if guard > self.n * 5 {
                return Err(Self::trie_error("空闲链表异常"));
            }
            let mut ok = true;
            for &ch in children {
                let index = v13 - a4 + u64::from(ch);
                while index >= self.n as u64 {
                    self.grow();
                }
                let ck = self.check[index as usize];
                if ck & 0x8000_0000 == 0 && ck != 0 {
                    ok = false;
                    break;
                }
            }
            if ok {
                return Ok((v13 - a4) as u32);
            }
            v13 = u64::from(Self::neg(self.check[v13 as usize]));
            while v13 + 256 - a4 >= (self.n - 1) as u64 {
                self.grow();
            }
        }
    }

    fn collect_children(&self, node: usize) -> Vec<u8> {
        let node_base = u64::from(self.base[node]);
        self.alphabet
            .iter()
            .copied()
            .filter(|&ch| {
                let index = u64::from(ch) + node_base;
                index < self.n as u64 && u64::from(self.check[index as usize]) == node as u64
            })
            .collect()
    }

    fn relocate(&mut self, a2: usize, a3: usize, a4: usize, children: &[u8]) -> Result<usize> {
        let old_base = u64::from(self.base[a3]);
        let mut saved = vec![0u32; children.len()];
        let (mut v20, mut v18) = (0u64, a2);
        for (v17, &v21) in children.iter().enumerate() {
            let v21 = u64::from(v21);
            let v22 = a4 as u64 + v21;
            let v23 = v21 + old_base;
            if v22 == v20 {
                v20 = u64::from(Self::neg(self.base[v20 as usize]));
            }
            while v22 >= self.n as u64 {
                self.grow();
            }
            self.remove_free(v22 as usize);
            self.check[v22 as usize] = a3 as u32;
            saved[v17] = if v23 < self.n as u64 {
                self.base[v23 as usize]
            } else {
                0
            };
            if v21 > 0 {
                let bb = if v23 < self.n as u64 {
                    u64::from(self.base[v23 as usize])
                } else {
                    0
                };
                if bb & 0x7FFF_FFFF > 0 {
                    for &ch in &self.alphabet {
                        let v27 = u64::from(ch) + bb;
                        if v27 < self.n as u64 && u64::from(self.check[v27 as usize]) == v23 {
                            self.check[v27 as usize] = v22 as u32;
                        }
                    }
                }
                if v23 == a2 as u64 {
                    v18 = v22 as usize;
                }
            }
            if v23 == 1 {
                self.base[3] = 1;
            } else {
                let v25 = v20 as usize;
                v20 = v23;
                self.add_free(v25, v23 as usize);
            }
        }
        self.base[a3] = a4 as u32;
        for (v30, &ch) in children.iter().enumerate() {
            self.base[a4 + ch as usize] = saved[v30];
        }
        Ok(v18)
    }

    fn lookup(&self, path: &[u8]) -> Option<usize> {
        let mut node = 1usize;
        for &byte in path {
            let index = u64::from(byte) + u64::from(self.base[node]);
            if index >= self.n as u64 || u64::from(self.check[index as usize]) != node as u64 {
                return None;
            }
            node = index as usize;
        }
        Some(node)
    }

    fn insert(&mut self, path: &[u8], value: u32) -> Result<usize> {
        let mut node = 1usize;
        for (pi, _) in path.iter().enumerate() {
            node = self.step(node, path[pi], pi, path)?;
        }
        self.base[node] = value;
        Ok(node)
    }

    fn step(&mut self, mut a2: usize, a3: u8, pi: usize, path: &[u8]) -> Result<usize> {
        let mut v10 = u64::from(a3) + u64::from(self.base[a2]);
        while v10 >= self.n as u64 {
            self.grow();
        }
        let v11 = u64::from(self.check[v10 as usize]);
        if v11 & 0x8000_0000 != 0 || v11 == 0 {
            self.remove_free(v10 as usize);
            self.check[v10 as usize] = a2 as u32;
            if pi + 1 < path.len() {
                self.base[v10 as usize] = self.find_base(&[], u64::from(path[pi + 1]))?;
            }
            return Ok(v10 as usize);
        }
        if v11 != a2 as u64 {
            let s = self.collect_children(a2);
            let s2 = self.collect_children(v11 as usize);
            let (new_a2, new_v10) = if v11 != 1 && (a2 == 1 || s.len() + 1 >= s2.len()) {
                let a4 = self.find_base(&s2, u64::from(*s2.last().unwrap_or(&0)))?;
                let a2n = self.relocate(a2, v11 as usize, a4 as usize, &s2)?;
                (a2n, u64::from(a3) + u64::from(self.base[a2n]))
            } else {
                let a4 = self.find_base(&s, u64::from(a3))?;
                self.relocate(a2, a2, a4 as usize, &s)?;
                (a2, u64::from(a4) + u64::from(a3))
            };
            a2 = new_a2;
            v10 = new_v10;
            while v10 >= self.n as u64 {
                self.grow();
            }
            self.remove_free(v10 as usize);
            self.check[v10 as usize] = a2 as u32;
            if pi + 1 < path.len() {
                self.base[v10 as usize] = self.find_base(&[], u64::from(path[pi + 1]))?;
            }
            return Ok(v10 as usize);
        }
        Ok(v10 as usize)
    }
}

fn gb_trie_struct(rows: usize, nodes: usize) -> Vec<u8> {
    let mut out = vec![0u8; 536];
    out[4] = 0xFF;
    set_u32(&mut out, 8, rows as u32);
    set_u32(&mut out, 12, nodes as u32);
    out[16] = 0xFF;
    for k in 1..=254u8 {
        out[20 + k as usize] = k;
        out[276 + k as usize] = k;
    }
    out
}

fn gb_varint(value: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = value;
    loop {
        let byte = (rest & 0x7F) as u8;
        rest >>= 7;
        if rest == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
    out
}

fn gb_proto0(f1_sum: u32) -> Vec<u8> {
    let mut out = vec![0x08];
    out.extend_from_slice(&gb_varint(f1_sum));
    out.extend_from_slice(&[0x10, 0x00, 0x20, 0x00]);
    out
}

fn gb_proto1(entry_count: u32) -> Vec<u8> {
    let mut out = vec![0x08, 0x06, 0x10, 0x00, 0x18, 0x00, 0x20, 0x01, 0x28];
    out.extend_from_slice(&gb_varint(entry_count));
    out.extend_from_slice(&[0x30, 0x00]);
    out
}

/// 1970-01-01 起的 UTC 天数（参考实现用本地日期，UTC 环境下相同）。
fn gb_default_d() -> u16 {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    (seconds / 86400) as u16
}

/// 节点 → 引用它的 FPT2 条目（P-TABLE 双索引）。
type NodeEntries = HashMap<usize, Vec<usize>>;
type Fpt2 = Vec<(u32, u32, u32, u16)>;

fn gb_add_entry(map: &mut NodeEntries, node: usize, entry: usize) {
    map.entry(node).or_default().push(entry);
}

fn gb_node_entries(fpt2: &Fpt2) -> NodeEntries {
    let mut map = NodeEntries::new();
    for (entry, &(key_node, val_node, _, _)) in fpt2.iter().enumerate() {
        gb_add_entry(&mut map, key_node as usize, entry);
        if val_node != key_node {
            gb_add_entry(&mut map, val_node as usize, entry);
        }
    }
    map
}

fn gb_is_variant(flag: u32) -> bool {
    let kind = flag >> 24;
    kind & 0x40 == 0 && kind & 0x08 == 0
}

fn render_gboardbin(entries: &[WordEntry], _options: &ExportOptions) -> Result<ExportOutcome> {
    let mut items: Vec<GbItem> = entries
        .iter()
        .filter_map(gb_convert)
        .filter_map(|word| gb_make_item(&word))
        .collect();
    if items.is_empty() {
        return Err(export_error(
            "gboardbin",
            "没有可导出的词条: 全部缺少拼音或无法编码。请确认使用了拼音编码生成器",
        ));
    }

    // KEY 的 F1 = 词频（用户选中次数量级），超过 255 时按比例缩放。
    let max_rank = items.iter().map(|item| item.rank).max().unwrap_or(0);
    for item in &mut items {
        item.f1 = if item.rank <= 0 {
            1
        } else if max_rank <= 255 {
            item.rank as u32
        } else {
            (255.0 * f64::from(item.rank) / f64::from(max_rank))
                .round()
                .max(1.0) as u32
        };
    }
    items.sort_by(|a, b| a.key_path.cmp(&b.key_path));

    // 插入顺序 [var1, val, var2.., key]，先全部插入再解析终端节点号。
    let mut insert_order: Vec<(usize, String, Vec<u8>)> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        if !item.variants.is_empty() {
            insert_order.push((i, "var1".to_string(), item.variants[0].clone()));
            insert_order.push((i, "val".to_string(), item.val_path.clone()));
            for (v, path) in item.variants.iter().enumerate().skip(1) {
                insert_order.push((i, format!("var{}", v + 1), path.clone()));
            }
        } else {
            insert_order.push((i, "val".to_string(), item.val_path.clone()));
        }
        insert_order.push((i, "key".to_string(), item.key_path.clone()));
    }
    let mut trie = DaTrie::new();
    trie.init_free();
    trie.set_alphabet(
        insert_order
            .iter()
            .flat_map(|(_, _, path)| path.iter().copied()),
    );
    for (_, _, path) in &insert_order {
        if trie.lookup(path).is_none() {
            trie.insert(path, 0)?;
        }
    }
    let mut terminal: HashMap<(usize, String), usize> = HashMap::new();
    for (item, name, path) in &insert_order {
        let node = trie
            .lookup(path)
            .ok_or_else(|| DaTrie::trie_error("trie 查找失败"))?;
        terminal.insert((*item, name.clone()), node);
    }

    let d = gb_default_d();
    let mut fpt2: Fpt2 = Vec::new();
    let mut owner: Vec<usize> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let val_node = terminal[&(i, "val".to_string())];
        let mut names: Vec<String> = (0..item.variants.len())
            .map(|v| format!("var{}", v + 1))
            .collect();
        names.push("key".to_string());
        names.push("val".to_string());
        let secondary = u32::from(item.f1 != 0);
        for name in names {
            let flag = if name.starts_with("key") {
                (GB_FLAG_KEY << 24) | item.f1
            } else if name == "val" {
                (GB_FLAG_VALUE << 24) | secondary
            } else {
                (GB_FLAG_VARIANT << 24) | secondary
            };
            fpt2.push((terminal[&(i, name)] as u32, val_node as u32, flag, d));
            owner.push(i);
        }
    }

    // 节点链长上限 255：先丢超限变体；KEY 节点仍超限时给出明确错误。
    let mut node_entries = gb_node_entries(&fpt2);
    for _ in 0..64 {
        let over: Vec<usize> = node_entries
            .iter()
            .filter(|(_, chain)| chain.len() > GB_MAX_CHAIN)
            .map(|(node, _)| *node)
            .collect();
        if over.is_empty() {
            break;
        }
        let mut drop: HashSet<usize> = HashSet::new();
        for node in over {
            let chain = &node_entries[&node];
            let variants: Vec<usize> = chain
                .iter()
                .copied()
                .filter(|&entry| gb_is_variant(fpt2[entry].2))
                .collect();
            if variants.len() >= chain.len() - GB_MAX_CHAIN {
                drop.extend(variants);
            }
        }
        if drop.is_empty() {
            break;
        }
        let mut kept: Fpt2 = Vec::new();
        let mut kept_owner = Vec::new();
        for (entry, row) in fpt2.iter().enumerate() {
            if !drop.contains(&entry) {
                kept.push(*row);
                kept_owner.push(owner[entry]);
            }
        }
        fpt2 = kept;
        owner = kept_owner;
        node_entries = gb_node_entries(&fpt2);
    }
    if node_entries
        .values()
        .any(|chain| chain.len() > GB_MAX_CHAIN)
    {
        return Err(export_error(
            "gboardbin",
            "节点链长超过 F1.kind 上限 255（同音字过多），无法编码",
        ));
    }

    let mut val_hash: HashMap<usize, u16> = HashMap::new();
    for (i, item) in items.iter().enumerate() {
        val_hash.insert(
            terminal[&(i, "val".to_string())],
            gb_key_hash(item.word.as_bytes()),
        );
    }

    // F1 行号 = 节点在 FPT2 中首次出现顺序（key 后 val）。
    let mut row_index: HashMap<usize, usize> = HashMap::new();
    let mut row_order: Vec<usize> = Vec::new();
    for &(key_node, val_node, _, _) in &fpt2 {
        for node in [key_node as usize, val_node as usize] {
            if let std::collections::hash_map::Entry::Vacant(slot) = row_index.entry(node) {
                slot.insert(row_order.len());
                row_order.push(node);
            }
        }
    }

    // 链分配：按节点号升序，从槽 2 起紧凑排列。
    let mut chain_start: HashMap<usize, usize> = HashMap::new();
    let mut cursor = 2usize;
    let mut ordered_nodes: Vec<usize> = node_entries.keys().copied().collect();
    ordered_nodes.sort_unstable();
    for node in ordered_nodes {
        chain_start.insert(node, cursor);
        cursor += node_entries[&node].len();
    }
    let slot_count = cursor + GB_EXTRA_FREE_SLOTS;

    let mut f1_rows = vec![0u8; row_order.len() * GB_FPT1_ROW];
    for (&node, chain) in &node_entries {
        let row = row_index[&node];
        let slot = chain_start[&node];
        let hash = val_hash.get(&node).copied().unwrap_or(0);
        let low = ((slot & 0x7FFF) << 1) as u16;
        let off = row * GB_FPT1_ROW;
        f1_rows[off] = chain.len() as u8;
        f1_rows[off + 1] = low as u8;
        f1_rows[off + 2] = (low >> 8) as u8;
        f1_rows[off + 3] = (slot >> 15) as u8;
        f1_rows[off + 4] = hash as u8;
        f1_rows[off + 5] = (hash >> 8) as u8;
    }
    for (&node, &row) in &row_index {
        trie.base[node] = (GB_FPT1_ROW * row) as u32;
    }

    let mut pt = vec![0u32; slot_count];
    for (&node, chain) in &node_entries {
        let start = chain_start[&node];
        for (j, &entry) in chain.iter().enumerate() {
            pt[start + j] = 0x8000_0000 | (entry * GB_FPT2_ROW) as u32;
        }
    }
    // 空闲链表：每个空闲区域 [st, st+sz) 的头三格记录下一区域/上一区域/真实长度。
    let mut regions: Vec<(usize, usize)> = Vec::new();
    for (slot, &value) in pt.iter().enumerate() {
        if value != 0 {
            continue;
        }
        if let Some(last) = regions.last_mut()
            && slot == last.0 + last.1
        {
            last.1 += 1;
            continue;
        }
        regions.push((slot, 1));
    }
    if regions.is_empty() {
        regions.push((slot_count, 2));
        pt.resize(slot_count + 2, 0);
    }
    let region_count = regions.len();
    for i in 0..region_count {
        let (start, size) = regions[i];
        let next = regions[(i + 1) % region_count].0;
        let previous = regions[(i + region_count - 1) % region_count].0;
        pt[start] = ((next << 2) | size.min(3)) as u32;
        if size >= 2 {
            pt[start + 1] = previous as u32;
        }
        if size >= 3 {
            pt[start + 2] = size as u32;
        }
    }

    let mut out = Vec::new();
    out.extend_from_slice(GB_MAGIC);
    put_u32(&mut out, 0);
    put_u32(&mut out, 3);
    put_u32(&mut out, 1);
    let f1_sum: u32 = fpt2
        .iter()
        .filter(|row| (row.2 >> 24) & 0x40 != 0)
        .map(|row| row.2 & 0x00FF_FFFF)
        .sum();
    for proto in [gb_proto0(f1_sum), gb_proto1(fpt2.len() as u32)] {
        put_u32(&mut out, proto.len() as u32);
        out.extend_from_slice(&proto);
        align8(&mut out);
    }
    out.extend_from_slice(&u32_prefix("VariableValueLengthTrie"));
    align8(&mut out);
    out.extend_from_slice(&u32_prefix("DATrie"));
    align8(&mut out);

    let mut trie_body = gb_trie_struct(row_order.len(), trie.n);
    for i in 0..trie.n {
        put_u32(&mut trie_body, trie.base[i]);
        put_u32(&mut trie_body, trie.check[i]);
    }
    out.extend_from_slice(b"DA-TRIE\0");
    put_u64(&mut out, gb_crc64(&trie_body));
    out.extend_from_slice(&trie_body);
    align8(&mut out);

    out.extend_from_slice(&u32_prefix("FixedPhraseTable"));
    align8(&mut out);
    put_u32(&mut out, row_order.len() as u32);
    put_u32(&mut out, GB_FPT1_ROW as u32);
    out.extend_from_slice(&f1_rows);
    align8(&mut out);

    let mut pt_body = Vec::with_capacity(8 + pt.len() * 4);
    put_u32(&mut pt_body, 0);
    put_u32(&mut pt_body, pt.len() as u32);
    for slot in pt {
        put_u32(&mut pt_body, slot);
    }
    out.extend_from_slice(b"P-TABLE\0");
    put_u64(&mut out, gb_crc64(&pt_body));
    out.extend_from_slice(&pt_body);
    align8(&mut out);

    out.extend_from_slice(&u32_prefix("FixedPhraseTable"));
    align8(&mut out);
    put_u32(&mut out, fpt2.len() as u32);
    put_u32(&mut out, GB_FPT2_ROW as u32);
    for (key_node, val_node, flag, day) in fpt2 {
        put_u32(&mut out, key_node);
        put_u32(&mut out, val_node);
        put_u32(&mut out, flag);
        put_u16(&mut out, day);
    }
    align8(&mut out);

    Ok(ExportOutcome {
        entry_count: items.len(),
        bytes: out,
    })
}

// ======================================================================
// trait 实现与接线入口
// ======================================================================

macro_rules! define_importer {
    ($name:ident, $id:literal, $parse:path) => {
        #[derive(Clone, Copy, Debug, Default)]
        pub struct $name;

        impl FormatImporter for $name {
            fn id(&self) -> &'static str {
                $id
            }

            fn import(&self, input: &[u8], options: &ImportOptions) -> Result<ImportOutcome> {
                Ok(ImportOutcome {
                    entries: $parse(input, options)?,
                })
            }
        }
    };
}

macro_rules! define_exporter {
    ($name:ident, $id:literal, $render:path) => {
        #[derive(Clone, Copy, Debug, Default)]
        pub struct $name;

        impl FormatExporter for $name {
            fn id(&self) -> &'static str {
                $id
            }

            fn export(
                &self,
                entries: &[WordEntry],
                options: &ExportOptions,
            ) -> Result<ExportOutcome> {
                $render(entries, options)
            }
        }
    };
}

define_importer!(Win10MsPinyinImporter, "win10mspy", parse_win10mspy);
define_importer!(
    Win10MsPinyinSelfStudyImporter,
    "win10mspyss",
    parse_win10mspyss
);
define_importer!(Win10MsWubiImporter, "win10mswb", parse_win10mswb);

define_exporter!(Win10MsPinyinExporter, "win10mspy", render_win10mspy);
define_exporter!(
    Win10MsPinyinSelfStudyExporter,
    "win10mspyss",
    render_win10mspyss
);
define_exporter!(Win10MsWubiExporter, "win10mswb", render_win10mswb);
define_exporter!(GboardBinExporter, "gboardbin", render_gboardbin);

/// 按格式 ID 取得 importer；`None` 表示该格式不由本模块实现。
pub fn importer(id: &str) -> Option<Box<dyn FormatImporter>> {
    match id {
        "win10mspy" => Some(Box::new(Win10MsPinyinImporter)),
        "win10mspyss" => Some(Box::new(Win10MsPinyinSelfStudyImporter)),
        "win10mswb" => Some(Box::new(Win10MsWubiImporter)),
        _ => None,
    }
}

/// 按格式 ID 取得 exporter；`None` 表示该格式不由本模块实现。
pub fn exporter(id: &str) -> Option<Box<dyn FormatExporter>> {
    match id {
        "win10mspy" => Some(Box::new(Win10MsPinyinExporter)),
        "win10mspyss" => Some(Box::new(Win10MsPinyinSelfStudyExporter)),
        "win10mswb" => Some(Box::new(Win10MsWubiExporter)),
        "gboardbin" => Some(Box::new(GboardBinExporter)),
        _ => None,
    }
}

/// 全部 importer（顺序与 `IMPORT_IDS` 一致），供注册表接线。
pub fn importers() -> Vec<Box<dyn FormatImporter>> {
    IMPORT_IDS.iter().filter_map(|id| importer(id)).collect()
}

/// 全部 exporter（顺序与 `EXPORT_IDS` 一致），供注册表接线。
pub fn exporters() -> Vec<Box<dyn FormatExporter>> {
    EXPORT_IDS.iter().filter_map(|id| exporter(id)).collect()
}
