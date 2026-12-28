// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 补齐方向的数据夹具 / 往返 / 损坏输入测试（7 个方向）。
//!
//! 实现文件尚未接入 `lib.rs`，这里通过 `#[path]` 直接编译同一份源码，
//! 主线程接线后可原样保留。

#![allow(dead_code)]

use imewl_core::formats::{FormatExporter, FormatImporter};
use imewl_core::model::{CodeType, WordCode, WordEntry};
use imewl_core::options::{ExportOptions, ImportOptions};
use imewl_formats::special_formats;

#[path = "../src/extra_windows_formats.rs"]
mod extra;

const MSWB_FIXTURE: &[u8] = include_bytes!("../../../data/fixtures/微软五笔UserDefinedPhrase.dat");
const SELF_STUDY_FIXTURE: &[u8] =
    include_bytes!("../../../data/fixtures/Win10拼音自学习_ChsPinyinUDL.dat");
const GBOARD_BIN_FIXTURE: &[u8] = include_bytes!("../../../data/fixtures/gboard_user_dict.dict");

// 参考 CLI 对同一份 7 条源词条的导出产物（zlib + base64 数据夹具）。
// 已掩码非确定字段：mschxudp 头/记录时间戳、自学习头时间戳、gboardbin FPT2 的 D 字段。
const MSPY_BASELINE: &str = concat!(
    "eNrLLU7OqChNKWBiSGBgZGBgcADiGCD+A+SwMxAHooB4DRB/AmItoL4oIG4CYgEg9GJgZIOpK2bIYEhlyGNQZ8hhSATTyQyZ",
    "QDKboRRIVgFlS6HiCFYhUAUDw8fcuy1nuyfH5fQnJWeEQUx2ochkVDMhJlqRYSKyORBT9Ig0BaETok+DoD6YDoh6JTzqISoh",
    "6qSwqAPJMzAAAJ3hVOA=",
);

const SELF_STUDY_BASELINE: &str = concat!(
    "eNrtzr0JwlAYRuEvMcYd/ItVCiuXuRYWItpYmBkkYBFIoWBtLdxdMkKGcAERo35G0MQ2cJ7qbQ68xiaxKwsx1lhfAAAAAAAA",
    "AAAAAAAAADRJL+qGxfA6s0uU77L0ON/sl6v1dOycZSInOThbuX5t+9r6H225/GWgbbvUvsuqz0NtPW1fZZ1A29azfZT/GGnr",
    "Fu29BJrsBgE1N6s=",
);

const MSWB_BASELINE: &str = concat!(
    "eNrLLU7OqChNKWBiSGBgZGBgcADiGCC+BOSwMxAH/IB4GhBfAWI2oD4jII4AYgEgtGNgZIOpK2bIYEhlyGPIYUgEkskMmQzZ",
    "DKUMVUDRUrAIjC4EyjAwfMy923K2e3JcTn9SckYYxDQrMkxDNQlijhEJ5iDrh+jWIKgboQeiQwWvDphqiFoFnGoh6iCqpLCo",
    "AskzMAAA12RQow==",
);

const GBOARDBIN_BASELINE: &str = concat!(
    "eNrt2IdbFVcexvEZqogUK0gTBBGxoWLv2A0aNMQYkxgxomLQKJYYk5grNqxgQ7CCol5776io2HvXxBhTjIkm6hqzuhohvzPz",
    "Xch18+yzf8DyPO/czyn3TLnDnJlJzzm1SpM/e4kucZKU8PPUAjXzr5QqO3lq3lqgHhYaoXlJuUdcUkJc38T4HnGJI+Oj44cM",
    "GDEwNikh3uivvt+2dVFRXDO2e6d2mjZ42NN839w7qq5QEqpgZ1rT7ewdHJ2cS7iUdC3l5u7hWbpM2XLlK3h5V/Tx9fMPqBQY",
    "VDk4pEpo1bBq4dVr1KxVO6JO3XqR9Rs0bNS4SdNmzVu0bNU6qk3bdu07dOzU+bXoLl1fj+nW/Y3YN3u81fPtXu+8+17v9/vE",
    "9f2gX3z/AQMTBn2YOHjIR0OHJQ0fMXLUx6M/GfPpZ5+P/cIyLnn8hImTJqdMmTpt+oyZqWmzZs+ZOy99fkbmgoWLFi9ZmpW9",
    "bHnOipWrrKvXrF23fsPGTZu3bN22fcfOXbv37M3dt/9A3sFDh/OPHD12/MTJU6fPnD13/sLFS5evXL12/caXX938+tY3t7/9",
    "7vsf7vx496ef793/5dcHDx/94/FvT37/59Nn/3r+4o+XBf/ff3UKFBQWXi8sLNQ5D3tJ5nE+beE8TJOUkSRLvCVLJQGS8ZIQ",
    "yXRJuGSGJEIyTtJAMkvSTDJZEiWZIukoWSJZJsmRxEqmcs5PkPSRpEv6SzIkiZK1kiTJbsloyQLJWMl6vrOIMbLYVitjbKBN",
    "raurZCVtq2hbI9km2STZI9klyZNslByl7bRkh+SiJFdynbpbkhts97VC8xhelShfwZfxJXwRX8Dn8Tl8Fp/Bp/EpfBKfwMfx",
    "MXwUH8H5+DA+hA/iPHwA78f7cC7ei/fg3XgX3ol34O14G96Kt+DNeBPeiDfg9XgdXovX4NXYilfhlXgFzsHL8TKcjbPwUrwE",
    "L8aL8EK8AGfiDDwfp+N5eC6eg2fjWTgNp+KZeAaejqfhqXgKTsGT8SQ8EU/A43EyHoctuI2kpJzHEyWOklSJs2SmpLRkDteG",
    "36j/nevCJImL5KnETZIi8ZRMk6jxnqk5jPFcGE/Nd4/NKciYgxwY31WyWVJB8oL6h/S7z+derkOzuQ65ykaVlc/5Eh9JAd/P",
    "lPipbdbNfgslal61l7I7+6mub3MlFSWLJZXVOnXze9ms76XEQ7JcUlXtu7T7s5/q+reC9WZy/XOR9kryuVpSjuNQWx0LqVfz",
    "936J71/Wt47tymZ/H3B89nB8n0iCJVu5nrrp5vV2O9dVDykHsb7yHAf1O91l+x9Jqkh2StRv3Zrr/D2J+s1bUdcSt8DNcTPc",
    "FDfBjXEj3BA3wPVxPUko+6nq6lJXB0fg2rgWrolr4Oo4HFfDYThUUpX9VHVVqAvBwbgyDsKBuBIOwP7YD/tiH+wt+fd9m6rz",
    "oq4cx3cebWr+VG1lafOQ2DF/6n+JmidVn5KMm8bvl8z5lcN5oeZbNYazxJH5Vme+Vd91os1BUoL5VtVpkgrMlzpzpQNzp+pb",
    "UGCuN8O4SSwsfFFgjr+b/w8136o+zwvMtmcSf+ZbVfdEEsSc6s9868Z8q/o+LjDPAzXfqr6PJGHMt6rtIXUP8K/4F3wf38M/",
    "45/wXfwjvoN/wN/j7/C3+Db+Bt/CX+Ob+Cv8Jb6Br+Nr+Cq+gi/jS/givoDP43P4LD6DT+NT+CQ+gY/jY/goPoLz8WF8CB/E",
    "efgA3o/34Vy8F+/Bu/EuvBPvwNvxNrwVb8Gb8Sa8EW/A6/E6vBavwauxFa/CK/EKnIOX42U4G2fhpXgJXowX4YV4Ac7EGXg+",
    "Tsfz8Fw8B8/Gs3AaTsUz8Qw8HU/DU/EUnIIn40l4Ip6Ax+NkPA5b8Bd4LP4cf4Y/xWPwJ3g0/hiPwiPxCDwcJ+FheCj+CA/B",
    "g3Ei/hAPwgl4IB6A++N43A9/gPviONwHv4974/fwu/gd3Au/jXvit3AP/CaOxW/g7rgbjsGv4664C47Gr+HOuBPuiDvg9rgd",
    "bovb4CjcGrfCLXEL3Bw3w01xE9wYN8INcQNcH0fierguroMjcG1cC9fENXB1HI6r4TBcFYfiKjgEB+PKOAgH4ko4APtjP+yL",
    "fXBF7I29cAVcHpfDZXEZXBp7Yg/sjt1wKeyKS2IXXAI7YyfsiB2wPbbDOta4X2+fMDq+X8zApLjh8bHq/ZLGeyJ1j6xHG2+p",
    "pNvLXL2C8cZA3VJrjnJjcriuHmLUGC+V9DBjGW68jaohT8+ReiOjpomxbGYshxjLzkYfuQVJ7al3NWpijGV3YxlrLHsYfXrK",
    "XVSa3s+o6W8sBxrLQcYy0ejTQtO6TNaHGjVJxnKEsRxlLEcbfcbIug7qk4yaFGNpvHTQp/MIr8XUjG0dFd1Oq1dt5YkXkd2e",
    "a7ybCJAbpg7ymS+30BcltyVyn275QyL39RZ1ay3PFBY/PsOJ7LqlvUTGsPR9pTyUjJXIBljk/spilex4pS5Rxh8jSZGkS3Ik",
    "WyRqW7S/2R5v3UyoJFISJYmR9P6bOjW2Wuer4+eRs5KbknuSZxInu/+ss+fYuWn/+99/O9/ced7k3jrLvEu1N58680zRZjWf",
    "VJ2KejrblErYlFwoORmjOBW3Wc3nVNeinqVsSm42JXebkj8lR2NM1+I2q7mPdkU9y9iUytqUytmUylNyMMa0K26zms+1XkU9",
    "vW1KFW1KPjYlX0r2xphexW1W81nXo6hngE2pkk0p0KYURMnOGNOjuM1qPtcGF/UMsSlVsSmF2pSqFpfyTAUXjan+/gSapm1b",
);

fn importer(id: &str) -> Box<dyn FormatImporter> {
    extra::importer(id).unwrap_or_else(|| panic!("缺少 importer: {id}"))
}

fn exporter(id: &str) -> Box<dyn FormatExporter> {
    extra::exporter(id).unwrap_or_else(|| panic!("缺少 exporter: {id}"))
}

fn import(id: &str, bytes: &[u8]) -> Vec<WordEntry> {
    importer(id)
        .import(bytes, &ImportOptions::default())
        .unwrap_or_else(|err| panic!("导入 {id} 失败: {err}"))
        .entries
}

fn export(id: &str, entries: &[WordEntry]) -> Vec<u8> {
    let outcome = exporter(id)
        .export(entries, &ExportOptions::default())
        .unwrap_or_else(|err| panic!("导出 {id} 失败: {err}"));
    assert_eq!(outcome.entry_count, entries.len(), "{id} 导出词条数");
    outcome.bytes
}

fn entry(word: &str, rank: i32, codes: &[&str], code_type: CodeType) -> WordEntry {
    WordEntry::new(word)
        .with_rank(rank)
        .with_code(WordCode::from_single(
            codes.iter().map(|code| code.to_string()),
        ))
        .with_code_type(code_type)
}

/// 与 2-exports/source-data-csv.txt 相同的 7 条源词条。
fn source_entries(code_type: CodeType, separator: &str) -> Vec<WordEntry> {
    let rows = [
        ("深蓝词库转换器", "shen'lan'ci'ku'zhuan'huan'qi", 1),
        ("深蓝词库转换", "shen'lan'ci'ku'zhuan'huan", 2),
        ("深蓝词库转", "shen'lan'ci'ku'zhuan", 3),
        ("深蓝词库", "shen'lan'ci'ku", 4),
        ("深蓝词", "shen'lan'ci", 5),
        ("深蓝", "shen'lan", 6),
        ("深", "shen", 7),
    ];
    rows.iter()
        .map(|(word, code, rank)| {
            let codes: Vec<String> = if separator.is_empty() {
                code.replace('\'', "").chars().map(String::from).collect()
            } else {
                code.split('\'').map(String::from).collect()
            };
            entry(
                word,
                *rank,
                &codes.iter().map(String::as_str).collect::<Vec<_>>(),
                code_type,
            )
        })
        .collect()
}

fn words_codes(entries: &[WordEntry]) -> Vec<(String, String)> {
    entries
        .iter()
        .map(|item| {
            (
                item.word.clone(),
                item.code
                    .as_ref()
                    .map(WordCode::get_primary_code)
                    .unwrap_or_default(),
            )
        })
        .collect()
}

// ======================================================================
// 真实夹具导入
// ======================================================================

#[test]
fn win10mswb_fixture_import() {
    let entries = import("win10mswb", MSWB_FIXTURE);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].word, "深蓝词库转换");
    assert_eq!(entries[0].primary_code().as_deref(), Some("iayr"));
    assert_eq!(entries[0].rank, 1);
    assert_eq!(entries[0].code_type, CodeType::Wubi98);
    assert_eq!(entries[1].word, "曾毅");
    assert_eq!(entries[1].primary_code().as_deref(), Some("ulue"));
}

#[test]
fn win10mspy_reads_mschxudp_fixture() {
    // 同一份 mschxudp 夹具；拼音方向按 ' 切分，无分隔符时保留单段全码。
    let entries = import("win10mspy", MSWB_FIXTURE);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].word, "深蓝词库转换");
    assert_eq!(entries[0].primary_code().as_deref(), Some("iayr"));
    assert_eq!(entries[0].rank, 1);
    assert_eq!(entries[0].code_type, CodeType::Pinyin);
}

#[test]
fn win10mspyss_fixture_import() {
    let entries = import("win10mspyss", SELF_STUDY_FIXTURE);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].word, "深蓝词库");
    assert_eq!(entries[0].primary_code().as_deref(), Some("shen'lan'ci'ku"));
    assert_eq!(entries[0].rank, 0);
    assert_eq!(entries[0].code_type, CodeType::Pinyin);
    assert_eq!(entries[1].word, "曾举国");
    assert_eq!(entries[1].primary_code().as_deref(), Some("zeng'ju'guo"));
}

#[test]
fn gboardbin_fixture_is_readable_by_existing_importer() {
    // gboardbin 导入由 special_formats 提供，用于后面的导出往返。
    let importer = special_formats::importer("gboardbin").expect("gboardbin importer");
    let entries = importer
        .import(GBOARD_BIN_FIXTURE, &ImportOptions::default())
        .expect("夹具可读")
        .entries;
    assert!(!entries.is_empty());
    println!("夹具词条样例: {:?}", &entries[..entries.len().min(5)]);
    assert!(entries.iter().all(|item| !item.word.is_empty()));
}

// ======================================================================
// 导出 → 再导入往返
// ======================================================================

#[test]
fn win10mspy_roundtrip() {
    let entries = source_entries(CodeType::Pinyin, "'");
    let bytes = export("win10mspy", &entries);
    assert_eq!(&bytes[..8], b"mschxudp");
    assert_eq!(
        u32::from_le_bytes(bytes[0x18..0x1C].try_into().unwrap()),
        bytes.len() as u32
    );
    assert_eq!(
        u32::from_le_bytes(bytes[0x1C..0x20].try_into().unwrap()),
        entries.len() as u32
    );
    let restored = import("win10mspy", &bytes);
    assert_eq!(words_codes(&restored), words_codes(&entries));
    assert_eq!(restored[0].code_type, CodeType::Pinyin);
    assert_eq!(restored[0].rank, 1);
}

#[test]
fn win10mswb_roundtrip() {
    // 五笔全码用夹具里的编码形态；每字一段、无分隔符。
    let entries = vec![
        entry("深蓝词库转换", 1, &["iayr"], CodeType::Wubi98),
        entry("曾毅", 2, &["ulue"], CodeType::Wubi98),
    ];
    let bytes = export("win10mswb", &entries);
    assert_eq!(&bytes[..8], b"mschxudp");
    let restored = import("win10mswb", &bytes);
    assert_eq!(words_codes(&restored), words_codes(&entries));
    assert_eq!(restored[0].code_type, CodeType::Wubi98);
}

#[test]
fn win10mspyss_roundtrip() {
    let entries = source_entries(CodeType::Pinyin, "'");
    // 单字词「深」不满足词长 2..12 的过滤，参考实现同样只导出 6 条。
    let expected: Vec<_> = entries.iter().take(6).cloned().collect();
    let bytes = exporter("win10mspyss")
        .export(&entries, &ExportOptions::default())
        .expect("导出成功");
    assert_eq!(bytes.entry_count, 6);
    assert_eq!(
        &bytes.bytes[..12],
        &[
            0x55, 0xAA, 0x88, 0x81, 0x02, 0x00, 0x60, 0x00, 0x55, 0xAA, 0x55, 0xAA
        ]
    );
    assert_eq!(bytes.bytes.len() % 1024, 0);
    assert_eq!(bytes.bytes.len(), 10240);
    let restored = import("win10mspyss", &bytes.bytes);
    assert_eq!(words_codes(&restored), words_codes(&expected));
    assert!(restored.iter().all(|item| item.rank == 0));
}

#[test]
fn gboardbin_roundtrip() {
    let entries = source_entries(CodeType::Pinyin, "'");
    let bytes = export("gboardbin", &entries);
    assert_eq!(&bytes[..4], &[0x96, 0xA4, 0xCB, 0xA7]);
    assert_eq!(bytes.len() % 8, 0);
    assert!(bytes.windows(8).any(|window| window == b"DA-TRIE\0"));
    assert!(bytes.windows(8).any(|window| window == b"P-TABLE\0"));

    let importer = special_formats::importer("gboardbin").expect("gboardbin importer");
    let restored = importer
        .import(&bytes, &ImportOptions::default())
        .expect("导出产物可被导入器读回")
        .entries;
    assert_eq!(restored.len(), entries.len());
    for item in &entries {
        let found = restored
            .iter()
            .find(|candidate| candidate.word == item.word)
            .unwrap_or_else(|| panic!("{} 未往返", item.word));
        assert_eq!(found.primary_code(), item.primary_code(), "{}", item.word);
        assert_eq!(found.rank, item.rank, "{}", item.word);
        assert_eq!(found.code_type, CodeType::Pinyin);
    }
}

// ======================================================================
// 损坏输入 / 无有效词条
// ======================================================================

#[test]
fn mschxudp_bad_inputs_report_readable_errors() {
    for id in ["win10mspy", "win10mswb"] {
        let err = importer(id)
            .import(&[0u8; 8], &ImportOptions::default())
            .unwrap_err()
            .to_string();
        assert!(err.contains("文件太小"), "{id}: {err}");

        let mut wrong = MSWB_FIXTURE.to_vec();
        wrong[0] = b'X';
        let err = importer(id)
            .import(&wrong, &ImportOptions::default())
            .unwrap_err()
            .to_string();
        assert!(err.contains("mschxudp"), "{id}: {err}");

        let mut broken = MSWB_FIXTURE.to_vec();
        broken[0x1C..0x20].copy_from_slice(&i32::MAX.to_le_bytes());
        let err = importer(id)
            .import(&broken, &ImportOptions::default())
            .unwrap_err()
            .to_string();
        assert!(err.contains("文件结构损坏"), "{id}: {err}");
    }
}

#[test]
fn win10mspyss_bad_inputs_report_readable_errors() {
    let err = importer("win10mspyss")
        .import(&[0u8; 16], &ImportOptions::default())
        .unwrap_err()
        .to_string();
    assert!(err.contains("文件大小至少需要"), "{err}");

    let mut wrong = SELF_STUDY_FIXTURE.to_vec();
    wrong[0] = 0;
    let err = importer("win10mspyss")
        .import(&wrong, &ImportOptions::default())
        .unwrap_err()
        .to_string();
    assert!(err.contains("文件头不是"), "{err}");

    let mut bad_count = SELF_STUDY_FIXTURE.to_vec();
    bad_count[12..16].copy_from_slice(&(-1i32).to_le_bytes());
    let err = importer("win10mspyss")
        .import(&bad_count, &ImportOptions::default())
        .unwrap_err()
        .to_string();
    assert!(err.contains("词条数量异常"), "{err}");

    let mut empty = SELF_STUDY_FIXTURE.to_vec();
    empty[0x2400 + 10] = 0;
    empty[0x2400 + 60 + 10] = 0;
    let err = importer("win10mspyss")
        .import(&empty, &ImportOptions::default())
        .unwrap_err()
        .to_string();
    assert!(err.contains("未能成功解析任何词条"), "{err}");
}

#[test]
fn gboardbin_export_without_pinyin_reports_readable_error() {
    let entries = vec![entry("深蓝", 1, &[], CodeType::Pinyin)];
    let err = exporter("gboardbin")
        .export(&entries, &ExportOptions::default())
        .unwrap_err()
        .to_string();
    assert!(err.contains("没有可导出的词条"), "{err}");
}

fn decode_base64(text: &str) -> Vec<u8> {
    fn value(c: u8) -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some(u32::from(c - b'A')),
            b'a'..=b'z' => Some(u32::from(c - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(c - b'0' + 52)),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text.bytes() {
        if c == b'=' {
            break;
        }
        let Some(v) = value(c) else { continue };
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1u32 << bits) - 1;
        }
    }
    out
}

fn zlib_decompress(data: &[u8]) -> Vec<u8> {
    use std::io::Read;
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(data)
        .read_to_end(&mut out)
        .expect("基线可解压");
    out
}

fn u32_at(data: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(data[off..off + 4].try_into().unwrap())
}

fn find_block(data: &[u8], needle: &[u8], start: usize) -> usize {
    (start..=data.len() - needle.len())
        .find(|&i| &data[i..i + needle.len()] == needle)
        .expect("块存在")
}

/// 掩码非确定字段，使导出产物与规范化后的参考基线可比。
fn normalize(id: &str, mut bytes: Vec<u8>) -> Vec<u8> {
    match id {
        "win10mspy" | "win10mswb" => {
            bytes[0x20..0x24].fill(0);
            let offset_start = u32_at(&bytes, 0x10) as usize;
            let record_start = u32_at(&bytes, 0x14) as usize;
            let count = u32_at(&bytes, 0x1C) as usize;
            for i in 0..count {
                let off = record_start + u32_at(&bytes, offset_start + 4 * i) as usize;
                bytes[off + 12..off + 16].fill(0);
            }
        }
        "win10mspyss" => bytes[20..24].fill(0),
        "gboardbin" => {
            let first = find_block(&bytes, b"FixedPhraseTable", 0);
            let second = find_block(&bytes, b"FixedPhraseTable", first + 1);
            let count = u32_at(&bytes, second + 20) as usize;
            let base = second + 28;
            for i in 0..count {
                bytes[base + i * 14 + 12..base + i * 14 + 14].fill(0);
            }
        }
        _ => {}
    }
    bytes
}

#[test]
fn mschxudp_timestamps_follow_current_unix_seconds() {
    use std::time::{SystemTime, UNIX_EPOCH};
    let entries = source_entries(CodeType::Pinyin, "'");
    for id in ["win10mspy", "win10mswb"] {
        let bytes = exporter(id)
            .export(&entries, &ExportOptions::default())
            .unwrap()
            .bytes;
        let header = u32_at(&bytes, 0x20);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as u32;
        assert!(
            now.wrapping_sub(header) < 5,
            "{id} 头时间戳不是当前 Unix 秒"
        );
        let offset_start = u32_at(&bytes, 0x10) as usize;
        let record_start = u32_at(&bytes, 0x14) as usize;
        let count = u32_at(&bytes, 0x1C) as usize;
        for i in 0..count {
            let off = record_start + u32_at(&bytes, offset_start + 4 * i) as usize;
            assert_eq!(
                u32_at(&bytes, off + 12),
                header.wrapping_sub(946_684_800),
                "{id} 第 {i} 条记录时间戳应为 2000 纪元秒"
            );
        }
    }
}

#[test]
fn exports_match_normalized_reference_baselines() {
    let entries = source_entries(CodeType::Pinyin, "'");
    for (id, baseline) in [
        ("win10mspy", MSPY_BASELINE),
        ("win10mspyss", SELF_STUDY_BASELINE),
        ("win10mswb", MSWB_BASELINE),
        ("gboardbin", GBOARDBIN_BASELINE),
    ] {
        let bytes = exporter(id)
            .export(&entries, &ExportOptions::default())
            .unwrap_or_else(|err| panic!("导出 {id} 失败: {err}"))
            .bytes;
        let expected = zlib_decompress(&decode_base64(baseline));
        let bytes = normalize(id, bytes);
        assert_eq!(bytes.len(), expected.len(), "{id} 产物长度");
        let first_diff = bytes.iter().zip(&expected).position(|(a, b)| a != b);
        assert!(
            first_diff.is_none(),
            "{id} 与规范化参考基线在偏移 {:?} 不一致",
            first_diff
        );
    }
}

#[test]
fn registry_lists_all_directions() {
    assert_eq!(extra::IMPORT_IDS.len(), 3);
    assert_eq!(extra::EXPORT_IDS.len(), 4);
    assert_eq!(extra::importers().len(), 3);
    assert_eq!(extra::exporters().len(), 4);
    for boxed in extra::importers() {
        assert!(extra::IMPORT_IDS.contains(&boxed.id()));
    }
    for boxed in extra::exporters() {
        assert!(extra::EXPORT_IDS.contains(&boxed.id()));
    }
    assert!(extra::importer("gboardbin").is_none());
    assert!(extra::exporter("mspy").is_none());
    assert!(extra::EXPORT_IDS.contains(&"gboardbin"));
}
