// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! Gboard 二进制用户词典 `user_dict_3_3`：DA-trie + FixedPhraseTable 反向解析。

use imewl_core::error::Result;
use imewl_core::model::{CodeType, WordCode, WordEntry};
use imewl_core::options::ImportOptions;

use crate::special_formats::import_error;

const INITIALS: &[(u8, &str)] = &[
    (0x81, ""),
    (0x82, "b"),
    (0x83, "c"),
    (0x84, "ch"),
    (0x85, "d"),
    (0x86, "f"),
    (0x87, "g"),
    (0x88, "h"),
    (0x89, "j"),
    (0x8A, "k"),
    (0x8B, "l"),
    (0x8C, "m"),
    (0x8D, "n"),
    (0x8E, "p"),
    (0x8F, "q"),
    (0x90, "r"),
    (0x91, "s"),
    (0x92, "sh"),
    (0x93, "t"),
    (0x94, "w"),
    (0x95, "x"),
    (0x96, "y"),
    (0x97, "z"),
    (0x98, "zh"),
];

const FINALS: &[(u8, &str)] = &[
    (0x82, "ang"),
    (0x83, "ei"),
    (0x85, "ai"),
    (0x86, "in"),
    (0x87, "iu"),
    (0x88, "ong"),
    (0x89, "ao"),
    (0x8A, "an"),
    (0x8B, "uai"),
    (0x8C, "en"),
    (0x8D, "iong"),
    (0x8E, "uan"),
    (0x8F, "ia"),
    (0x90, "ing"),
    (0x91, "ie"),
    (0x92, "er"),
    (0x93, "iao"),
    (0x94, "ian"),
    (0x96, "eng"),
    (0x97, "iang"),
    (0x98, "ui"),
    (0x9A, "uang"),
    (0x9B, "a"),
    (0x9C, "e"),
    (0x9D, "i"),
    (0x9E, "o"),
    (0x9F, "uo"),
    (0xA0, "un"),
    (0xA1, "u"),
    (0xA2, "v"),
    (0xA3, "ve"),
    (0xA4, "ou"),
    (0xA5, "ua"),
];

fn u32_le(data: &[u8], offset: usize) -> Result<u32> {
    let bytes = data
        .get(offset..offset.saturating_add(4))
        .ok_or_else(|| import_error("gboardbin", format!("Gboard 词典数据截断于偏移 {offset}")))?;
    Ok(u32::from_le_bytes(bytes.try_into().expect("4 bytes")))
}

fn find_block(data: &[u8], needle: &[u8], start: usize) -> Option<usize> {
    if start > data.len() || needle.len() > data.len() - start {
        return None;
    }
    (start..=data.len() - needle.len()).find(|&i| &data[i..i + needle.len()] == needle)
}

fn find_required(data: &[u8], needle: &[u8], start: usize, name: &str) -> Result<usize> {
    find_block(data, needle, start)
        .ok_or_else(|| import_error("gboardbin", format!("不是 Gboard 词典: 找不到 {name} 块")))
}

/// 沿 check 指针回到根，还原节点路径。
fn path_of(data: &[u8], node_base: usize, node_count: u32, target: u32) -> Option<Vec<u8>> {
    let mut path = Vec::new();
    let mut i = i64::from(target);
    let mut guard = 0;
    while i != 1 && guard < 4096 {
        guard += 1;
        if i < 0 || i >= i64::from(node_count) {
            return None;
        }
        let parent = i32::from_le_bytes(
            data.get(node_base + i as usize * 8 + 4..node_base + i as usize * 8 + 8)?
                .try_into()
                .ok()?,
        );
        if parent < 0 || parent >= node_count as i32 {
            return None;
        }
        let parent_base = i32::from_le_bytes(
            data.get(node_base + parent as usize * 8..node_base + parent as usize * 8 + 4)?
                .try_into()
                .ok()?,
        );
        let ch = i - i64::from(parent_base);
        if !(0..=255).contains(&ch) {
            return None;
        }
        path.push(ch as u8);
        i = i64::from(parent);
    }
    (i == 1).then(|| {
        path.reverse();
        path
    })
}

fn decode_pinyin(path: &[u8]) -> Vec<String> {
    let mut result = Vec::new();
    let mut i = 0;
    while i < path.len() {
        let b = path[i];
        if b == 0 {
            break;
        }
        if b < 128 {
            i += 1;
            continue;
        }
        if b != 0xEE || i + 2 >= path.len() {
            return result;
        }
        if path[i + 2] == 0x80 {
            i += 3; // c0 缩写形式，只标声母
            continue;
        }
        let initial = INITIALS
            .iter()
            .find(|(k, _)| *k == path[i + 1])
            .map(|(_, v)| *v);
        let final_part = FINALS
            .iter()
            .find(|(k, _)| *k == path[i + 2])
            .map(|(_, v)| *v);
        let (Some(initial), Some(final_part)) = (initial, final_part) else {
            return result;
        };
        let mut syllable = format!("{initial}{final_part}");
        if let Some(stem) = syllable.strip_suffix("ve") {
            syllable = format!("{stem}ue");
        }
        result.push(syllable);
        i += 3;
    }
    result
}

/// 从 `user_dict_3_3` 还原词面、拼音与词频。
pub fn parse_gboardbin(input: &[u8], _options: &ImportOptions) -> Result<Vec<WordEntry>> {
    let da = find_required(input, b"DA-TRIE\0", 0, "DA-TRIE")?;
    let node_count = u32_le(input, da + 28)?;
    let node_base = da + 16 + 536;
    let f1 = find_required(input, b"FixedPhraseTable", 0, "FPT1")?;
    let pt = find_required(input, b"P-TABLE\0", 0, "P-TABLE")?;
    let _slot_count = u32_le(input, pt + 20)?;
    let f2 = find_required(input, b"FixedPhraseTable", f1 + 1, "FPT2")?;
    let f2_count = u32_le(input, f2 + 20)?;
    let f2_base = f2 + 28;

    let mut pinyins: Vec<Vec<String>> = Vec::new();
    let mut ranks: Vec<i32> = Vec::new();
    let mut words: Vec<String> = Vec::new();

    for e in 0..f2_count {
        let off = f2_base + e as usize * 14;
        let key_node = u32_le(input, off)?;
        let val_node = u32_le(input, off + 4)?;
        let raw = u32_le(input, off + 8)?;
        let flags = raw >> 24;
        if flags & 0x08 != 0 {
            continue; // VAL 条目不是词
        }
        let Some(val_path) = path_of(input, node_base, node_count, val_node) else {
            continue;
        };
        let text = val_path.strip_suffix(&[0]).unwrap_or(&val_path);
        let word = String::from_utf8_lossy(text).into_owned();
        if word.is_empty() {
            continue;
        }
        let index = match words.iter().position(|w| *w == word) {
            Some(i) => i,
            None => {
                words.push(word);
                pinyins.push(Vec::new());
                ranks.push(0);
                words.len() - 1
            }
        };
        if flags & 0x40 != 0 {
            if let Some(key_path) = path_of(input, node_base, node_count, key_node) {
                pinyins[index] = decode_pinyin(&key_path);
            }
            let freq = (raw & 0x00FF_FFFF) as i32;
            if freq > ranks[index] {
                ranks[index] = freq;
            }
        }
    }

    Ok(words
        .into_iter()
        .zip(pinyins)
        .zip(ranks)
        .map(|((word, syllables), rank)| WordEntry {
            word,
            code: (!syllables.is_empty()).then(|| WordCode::from_single(syllables)),
            rank,
            code_type: CodeType::Pinyin,
            is_english: false,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_block_handles_short_and_empty_inputs() {
        assert_eq!(find_block(b"", b"DA-TRIE\0", 0), None);
        assert_eq!(find_block(b"D", b"DA-TRIE\0", 0), None);
        assert_eq!(find_block(b"DA-TRIE", b"DA-TRIE\0", 0), None);
        assert_eq!(find_block(b"xDA-TRIE\0", b"DA-TRIE\0", 1), Some(1));
        assert_eq!(find_block(b"abc", b"", 1), Some(1));
        assert_eq!(find_block(b"abc", b"", 4), None);
    }

    #[test]
    fn parse_gboardbin_short_inputs_return_err() {
        for len in 0..8 {
            let data = vec![b'D'; len];
            assert!(parse_gboardbin(&data, &ImportOptions::default()).is_err());
        }
        assert!(parse_gboardbin(b"DA-TRIE\0", &ImportOptions::default()).is_err());
    }
}
