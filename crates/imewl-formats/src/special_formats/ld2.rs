// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 灵格斯 ld2：deflate/zlib 压缩块 + 词条索引与 XML 释义区。

use std::io::Read;

use imewl_core::error::Result;
use imewl_core::model::{CodeType, WordEntry};
use imewl_core::options::ImportOptions;

use crate::special_formats::import_error;

fn i32_le(data: &[u8], offset: usize) -> Result<i32> {
    let bytes = data
        .get(offset..offset.saturating_add(4))
        .ok_or_else(|| import_error("ld2", format!("ld2 数据截断于偏移 {offset}")))?;
    Ok(i32::from_le_bytes(bytes.try_into().expect("4 bytes")))
}

fn inflate_block(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    // 0x78 开头为 zlib 头，跳过 2 字节后按 deflate 解压；与参考的 DeflateStream 行为一致。
    let start = usize::from(data.first() == Some(&0x78)) * 2;
    let mut decoder = flate2::read::DeflateDecoder::new(&data[start..]);
    // 坏块只保留已解压的部分，其余块继续处理（参考行为）。
    let _ = decoder.read_to_end(&mut out);
    out
}

fn read_dictionary(data: &[u8], offset_with_index: usize) -> Result<Vec<String>> {
    let limit = usize::try_from(i32_le(data, offset_with_index + 4)?)
        .ok()
        .and_then(|v| v.checked_add(offset_with_index + 8))
        .ok_or_else(|| import_error("ld2", "ld2 词典长度字段无效"))?;
    let offset_index = offset_with_index + 0x1C;
    let offset_compressed_header = usize::try_from(i32_le(data, offset_with_index + 8)?)
        .ok()
        .and_then(|v| v.checked_add(offset_index))
        .ok_or_else(|| import_error("ld2", "ld2 压缩数据头偏移无效"))?;
    let inflated_words_index_length =
        usize::try_from(i32_le(data, offset_with_index + 12)?).unwrap_or(0);
    let inflated_words_length = usize::try_from(i32_le(data, offset_with_index + 16)?).unwrap_or(0);

    // 收集各 deflate 流的相对结束偏移。
    let mut deflate_ends = Vec::new();
    let mut pos = offset_compressed_header + 8;
    let mut offset = i32_le(data, pos)?;
    pos += 4;
    while let Some(sum) = usize::try_from(offset)
        .ok()
        .and_then(|v| v.checked_add(pos))
    {
        if sum >= limit {
            break;
        }
        offset = i32_le(data, pos)?;
        pos += 4;
        deflate_ends.push(offset);
    }
    let offset_compressed_data = pos;

    let mut inflated = Vec::new();
    let mut last_offset = offset_compressed_data;
    for relative in deflate_ends {
        let end = usize::try_from(relative)
            .ok()
            .and_then(|v| v.checked_add(offset_compressed_data))
            .ok_or_else(|| import_error("ld2", "ld2 压缩块偏移无效"))?;
        if end < last_offset || end > data.len() {
            return Err(import_error("ld2", "ld2 压缩块偏移越界"));
        }
        inflated.extend_from_slice(&inflate_block(&data[last_offset..end]));
        last_offset = end;
    }
    extract_words(
        &inflated,
        inflated_words_index_length,
        inflated_words_index_length.saturating_add(inflated_words_length),
    )
}

/// 索引记录步长 10 字节；按参考行为读取 6 个字段（部分字段与下一记录重叠）。
fn idx_data(data: &[u8], offset: usize) -> Result<[i32; 6]> {
    Ok([
        i32_le(data, offset)?,
        i32_le(data, offset + 4)?,
        i32::from(
            *data
                .get(offset + 8)
                .ok_or_else(|| import_error("ld2", "ld2 索引截断"))?,
        ),
        i32::from(
            *data
                .get(offset + 9)
                .ok_or_else(|| import_error("ld2", "ld2 索引截断"))?,
        ),
        i32_le(data, offset + 10)?,
        i32_le(data, offset + 14)?,
    ])
}

fn extract_words(data: &[u8], offset_words: usize, offset_xml: usize) -> Result<Vec<String>> {
    let def_total = offset_words / 10;
    let mut words = Vec::with_capacity(def_total.saturating_sub(1));
    for i in 0..def_total.saturating_sub(1) {
        let idx = idx_data(data, 10 * i)?;
        let last_word_pos = usize::try_from(idx[0]).unwrap_or(0);
        let refs = idx[3].max(0) as usize;
        let current_word_offset = usize::try_from(idx[4]).unwrap_or(0);
        let mut word_pos = offset_words.saturating_add(last_word_pos);

        // XML 释义与引用链按参考行为遍历；只用于推进词面偏移，不进入词条。
        let xml_start = offset_xml.saturating_add(usize::try_from(idx[1]).unwrap_or(0));
        let xml_end = offset_xml.saturating_add(usize::try_from(idx[5]).unwrap_or(0));
        let _ = data
            .get(xml_start.min(xml_end)..xml_end.max(xml_start))
            .unwrap_or(&[]);
        for _ in 0..refs {
            let ref1 = i32_le(data, word_pos)?;
            let ref_idx = idx_data(
                data,
                10usize.saturating_mul(usize::try_from(ref1).unwrap_or(0)),
            )?;
            let start = offset_xml.saturating_add(usize::try_from(ref_idx[1]).unwrap_or(0));
            let end = offset_xml.saturating_add(usize::try_from(ref_idx[5]).unwrap_or(0));
            let _ = data.get(start.min(end)..end.max(start)).unwrap_or(&[]);
            word_pos = word_pos.saturating_add(4);
        }
        let end = offset_words.saturating_add(current_word_offset);
        let word_bytes = data
            .get(word_pos.min(end)..end.max(word_pos))
            .ok_or_else(|| import_error("ld2", "ld2 词面数据越界"))?;
        words.push(String::from_utf8_lossy(word_bytes).into_owned());
    }
    Ok(words)
}

/// ld2 只导入词面（英文词库），编码类型与参考行为一致为 English。
pub fn parse_ld2(input: &[u8], _options: &ImportOptions) -> Result<Vec<WordEntry>> {
    if input.len() < 0x60 {
        return Err(import_error("ld2", "ld2 文件过短，缺少文件头"));
    }
    let offset_data = usize::try_from(i32_le(input, 0x5c)?)
        .ok()
        .and_then(|v| v.checked_add(0x60))
        .ok_or_else(|| import_error("ld2", "ld2 数据区偏移无效"))?;
    if offset_data >= input.len() {
        return Ok(Vec::new());
    }
    let dict_type = i32_le(input, offset_data)?;
    let offset_with_info = usize::try_from(i32_le(input, offset_data + 4)?)
        .ok()
        .and_then(|v| v.checked_add(offset_data + 12))
        .ok_or_else(|| import_error("ld2", "ld2 词典信息偏移无效"))?;
    let target = if dict_type == 3 {
        offset_data
    } else if offset_with_info >= 0x1C && input.len() > offset_with_info - 0x1C {
        offset_with_info
    } else {
        return Ok(Vec::new());
    };
    Ok(read_dictionary(input, target)?
        .into_iter()
        .filter(|word| !word.is_empty())
        .map(|word| WordEntry {
            word,
            code: None,
            rank: 0,
            code_type: CodeType::English,
            is_english: true,
        })
        .collect())
}
