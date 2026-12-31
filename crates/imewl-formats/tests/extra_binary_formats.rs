// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 补齐方向回归测试：`bdpybin` / `sgpybin` / `jdmb` 导入与 `sgpybin` 导出。
//!
//! 夹具从 `data/fixtures/` 按字节读取，覆盖真实文件导入、导出→再导入往返、
//! 导出布局常量（与夹具及格式行为基线对齐）、边界容量布局，以及损坏输入必须报错。

// 通过 #[path] 直接编译待接线模块，避免改动 lib.rs（由主线程接线）；
// traits 同样以 path 引入，使 `crate::traits` 在测试 crate 中可解析。
#[path = "../src/extra_binary_formats.rs"]
mod extra_binary_formats;
#[path = "../src/traits.rs"]
mod traits;

use std::path::PathBuf;

use extra_binary_formats::{
    BdpybinImporter, JdmbImporter, PINYIN_DATA, SgpybinExporter, SgpybinImporter,
    exporter as lookup_exporter, exporters, importer, importers,
};
use imewl_core::error::CoreError;
use imewl_core::model::{CodeType, WordCode, WordEntry};
use imewl_core::options::{ExportOptions, ImportOptions};
use traits::{FormatExporter, FormatImporter};

const IMPORT: ImportOptions = ImportOptions {
    source_code_type: CodeType::Pinyin,
    encoding_name: None,
};
const EXPORT: ExportOptions = ExportOptions {
    target_code_type: CodeType::Pinyin,
    encoding_name: None,
    sort_type: imewl_core::model::SortType::Default,
    sort_descending: false,
    dictionary_id: None,
    dictionary_name: None,
    dictionary_category: None,
    dictionary_description: None,
    source_file_name: None,
    existing_data_mode: imewl_core::model::ExistingDataMode::Merge,
    allow_process_termination: false,
    write_lock_resolver: None,
};

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("data")
        .join("fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|err| panic!("读取夹具 {} 失败: {err}", path.display()))
}

fn word(text: &str, codes: &[&str], rank: i32) -> WordEntry {
    WordEntry::new(text)
        .with_rank(rank)
        .with_code(WordCode::from_single(
            codes.iter().map(|code| code.to_string()),
        ))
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

fn set_u32(data: &mut [u8], offset: usize, value: u32) {
    data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn codes(entry: &WordEntry) -> Vec<String> {
    entry
        .code
        .as_ref()
        .map(|code| {
            code.segments()
                .iter()
                .filter_map(|segment| segment.first().cloned())
                .collect()
        })
        .unwrap_or_default()
}

fn failure(err: CoreError) -> String {
    assert!(matches!(
        err,
        CoreError::Import { .. } | CoreError::Export { .. }
    ));
    err.to_string()
}

// ---------------------------------------------------------------------------
// 注册表形状与 ID 契约
// ---------------------------------------------------------------------------

#[test]
fn importers_exporters_cover_exactly_the_four_directions() {
    let import_ids: Vec<&str> = importers().iter().map(|item| item.id()).collect();
    let export_ids: Vec<&str> = exporters().iter().map(|item| item.id()).collect();
    assert_eq!(import_ids, ["bdpybin", "sgpybin", "jdmb"]);
    assert_eq!(export_ids, ["sgpybin"]);
    for id in import_ids {
        assert_eq!(importer(id).unwrap().id(), id);
    }
    assert_eq!(lookup_exporter("sgpybin").unwrap().id(), "sgpybin");
    assert!(importer("scel").is_none());
    assert!(lookup_exporter("bdpybin").is_none());
    assert_eq!(PINYIN_DATA.len(), 450);
}

// ---------------------------------------------------------------------------
// bdpybin
// ---------------------------------------------------------------------------

#[test]
fn bdpybin_import_real_fixture() {
    let outcome = BdpybinImporter
        .import(&fixture("百度拼音备份.bin"), &IMPORT)
        .unwrap();
    assert_eq!(outcome.entries.len(), 1);
    let first = &outcome.entries[0];
    assert_eq!(first.word, "曾毅");
    assert_eq!(codes(first), ["zeng", "yi"]);
    assert_eq!(first.rank, 2);
    assert_eq!(first.code_type, CodeType::Pinyin);
}

#[test]
fn bdpybin_fixture_roundtrip_via_sgpybin_export() {
    let imported = BdpybinImporter
        .import(&fixture("百度拼音备份.bin"), &IMPORT)
        .unwrap()
        .entries;
    let data = export(&imported);
    let roundtrip = SgpybinImporter.import(&data, &IMPORT).unwrap().entries;
    assert_eq!(roundtrip.len(), 1);
    assert_eq!(roundtrip[0].word, "曾毅");
    assert_eq!(codes(&roundtrip[0]), ["zeng", "yi"]);
    assert_eq!(roundtrip[0].rank, 2);
}

#[test]
fn bdpybin_rejects_corrupted_input() {
    let fixture_bytes = fixture("百度拼音备份.bin");
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("空输入", vec![]),
        ("缺 BOM", b"\x00\x00\x41\x00\x0a\x00\x00\x00".to_vec()),
        (
            "乱码行",
            vec![0xFF, 0xFE, 0x7A, 0x00, 0x7A, 0x00, 0x0A, 0x00, 0, 0],
        ),
        ("有段标记但词条行损坏", {
            let mut data = fixture_bytes[..0x20].to_vec();
            data.extend_from_slice(b"zzzz");
            data.extend_from_slice(&[0x0A, 0x00]);
            data
        }),
    ];
    for (label, data) in cases {
        let err = BdpybinImporter.import(&data, &IMPORT).unwrap_err();
        let message = failure(err);
        assert!(message.contains("百度拼音备份"), "{label}: {message}");
    }
}

// ---------------------------------------------------------------------------
// jdmb
// ---------------------------------------------------------------------------

#[test]
fn jdmb_import_real_fixture() {
    let outcome = JdmbImporter
        .import(&fixture("极点五笔.mb"), &IMPORT)
        .unwrap();
    assert_eq!(outcome.entries.len(), 3);
    let expected = [("你好", "nihao"), ("世界", "shijie"), ("设置", "shezhi")];
    for (entry, (word_text, code)) in outcome.entries.iter().zip(expected) {
        assert_eq!(entry.word, word_text);
        assert_eq!(codes(entry), [code]);
        assert_eq!(entry.rank, 0);
        assert_eq!(entry.code_type, CodeType::Pinyin);
    }
}

#[test]
fn jdmb_rejects_corrupted_input() {
    let bytes = fixture("极点五笔.mb");
    let no_header = {
        let mut data = bytes.clone();
        data[..4].copy_from_slice(b"XXXX");
        data
    };
    let truncated = bytes[..0x1B625].to_vec();
    for data in [vec![], b"Freeime Dictionary".to_vec(), no_header, truncated] {
        let err = JdmbImporter.import(&data, &IMPORT).unwrap_err();
        assert!(failure(err).contains("极点五笔.mb"));
    }
}

// ---------------------------------------------------------------------------
// sgpybin 导入
// ---------------------------------------------------------------------------

#[test]
fn sgpybin_import_real_fixture() {
    let outcome = SgpybinImporter
        .import(&fixture("搜狗备份.bin"), &IMPORT)
        .unwrap();
    assert_eq!(outcome.entries.len(), 30);
    assert_eq!(outcome.entries[0].word, "斌");
    assert_eq!(codes(&outcome.entries[0]), ["bin"]);
    assert_eq!(outcome.entries[0].rank, 0);
    let cases: Vec<(&str, &[&str])> = vec![
        ("不通", &["bu", "tong"]),
        ("不一定", &["bu", "yi", "ding"]),
        ("GitHub", &["g", "i", "t", "h", "u", "b"]),
        ("bug", &["b", "u", "g"]),
        ("是不是", &["shi", "bu", "shi"]),
    ];
    for (word_text, expected) in cases {
        let found = outcome
            .entries
            .iter()
            .find(|item| item.word == word_text)
            .unwrap();
        assert_eq!(codes(found), expected, "{word_text}");
        assert_eq!(found.code_type, CodeType::Pinyin);
    }
    assert!(outcome.entries.iter().all(|item| !item.word.is_empty()));
}

#[test]
fn sgpybin_fixture_header_matches_layout() {
    let data = fixture("搜狗备份.bin");
    assert_eq!(u32le(&data, 0), 0x5550_4753);
    assert_eq!(u32le(&data, 0x04), 0x28);
    assert_eq!(u32le(&data, 0x08), 0x0133_A009);
    assert_eq!(u32le(&data, 0x10) as usize, data.len());
    assert_eq!(u32le(&data, 0x38), 0x8C);
    assert_eq!(u32le(&data, 0x3C), 40_000);
    assert_eq!(u32le(&data, 0x40), 30);
    assert_eq!(u32le(&data, 0x44), 0x8C + 40_000);
    assert_eq!(u32le(&data, 0x48), 400_000);
    assert_eq!(u32le(&data, 0x4C), 898);
    assert_eq!(u32le(&data, 0x50), 9);
    assert_eq!(u32le(&data, 0x54), 3);
    assert_eq!(u32le(&data, 0x64), u32::MAX);
    assert_eq!(u32le(&data, 0x68), 4);
    assert_eq!(u32le(&data, 0x6C), u32::MAX);
    // marker = 常量 + 已用字节 + 词条数 - 1 + 零词频条数
    assert_eq!(
        u32le(&data, 0x20),
        0x5691_F359u32
            .wrapping_add(898)
            .wrapping_add(29)
            .wrapping_add(3)
    );
}

#[test]
fn sgpybin_rejects_corrupted_input() {
    let bytes = fixture("搜狗备份.bin");
    let old_format = fixture("sougoubak.bin");
    let mut bad_offset = bytes.clone();
    set_u32(&mut bad_offset, 0x8C, u32::MAX - 16);
    let mut bad_index_size = bytes.clone();
    set_u32(&mut bad_index_size, 0x3C, 4);
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("空输入", vec![]),
        ("旧版格式", old_format),
        ("截断头部", bytes[..0x60].to_vec()),
        ("截断词典区", bytes[..0xA000].to_vec()),
        ("索引越界", bad_offset),
        ("索引区长度过小", bad_index_size),
    ];
    for (label, data) in cases {
        let err = SgpybinImporter.import(&data, &IMPORT).unwrap_err();
        let message = failure(err);
        assert!(message.contains("搜狗拼音备份"), "{label}: {message}");
    }
    let old_message = failure(
        SgpybinImporter
            .import(&fixture("sougoubak.bin"), &IMPORT)
            .unwrap_err(),
    );
    assert!(old_message.contains("旧版"), "{old_message}");
}

// ---------------------------------------------------------------------------
// sgpybin 导出与往返
// ---------------------------------------------------------------------------

fn export(entries: &[WordEntry]) -> Vec<u8> {
    let outcome = SgpybinExporter.export(entries, &EXPORT).unwrap();
    assert_eq!(outcome.entry_count, entries.len());
    outcome.bytes
}

#[test]
fn sgpybin_export_then_import_roundtrip() {
    let entries = vec![
        word("深蓝词库", &["shen", "lan", "ci", "ku"], 17),
        word("软件测试", &["ruan", "jian", "ce", "shi"], 1),
        word("女绿", &["nv", "lv"], 0),
    ];
    let data = export(&entries);
    assert_eq!(u32le(&data, 0), 0x5550_4753);
    assert_eq!(u32le(&data, 0x10) as usize, data.len());
    assert_eq!(u32le(&data, 0x38), 0x8C);
    assert_eq!(u32le(&data, 0x40), entries.len() as u32);
    assert_eq!(u32le(&data, 0x44), 0x8C + 40_000);
    assert_eq!(u32le(&data, 0x48), 400_000);
    assert_eq!(u32le(&data, 0x24), 84);
    assert_eq!(u32le(&data, 0x64), u32::MAX);

    let imported = SgpybinImporter.import(&data, &IMPORT).unwrap().entries;
    assert_eq!(imported.len(), entries.len());
    for expected in &entries {
        let actual = imported
            .iter()
            .find(|item| item.word == expected.word)
            .unwrap();
        assert_eq!(codes(actual), codes(expected));
        assert_eq!(actual.rank, expected.rank);
        assert_eq!(actual.code_type, CodeType::Pinyin);
    }
}

#[test]
fn sgpybin_export_writes_lue_and_nue_as_lve_and_nve() {
    let data = export(&[
        word("战略", &["zhan", "lue"], 1),
        word("虐待", &["nue", "dai"], 1),
    ]);
    let imported = SgpybinImporter.import(&data, &IMPORT).unwrap().entries;
    assert_eq!(
        codes(imported.iter().find(|item| item.word == "战略").unwrap()),
        ["zhan", "lve"]
    );
    assert_eq!(
        codes(imported.iter().find(|item| item.word == "虐待").unwrap()),
        ["nve", "dai"]
    );
}

#[test]
fn sgpybin_export_skips_entries_without_supported_pinyin() {
    let entries = vec![
        word("正常", &["zheng", "chang"], 1),
        word("无效", &["not-pinyin"], 1),
        WordEntry::new("缺少").with_rank(1),
    ];
    let outcome = SgpybinExporter.export(&entries, &EXPORT).unwrap();
    assert_eq!(outcome.entry_count, 1);
    assert_eq!(u32le(&outcome.bytes, 0x40), 1);
    let imported = SgpybinImporter
        .import(&outcome.bytes, &IMPORT)
        .unwrap()
        .entries;
    assert_eq!(imported.len(), 1);
    assert_eq!(imported[0].word, "正常");
}

#[test]
fn sgpybin_export_marker_from_dictionary_size_and_zero_ranks() {
    let data = export(&[
        word("仄阿甲", &["ze", "a", "jia"], 1),
        word("仄阿假", &["ze", "a", "jia"], 0),
    ]);
    let dictionary_size = u32le(&data, 0x4C);
    let word_count = u32le(&data, 0x40);
    let zero_rank_count = u32le(&data, 0x54);
    assert_eq!(zero_rank_count, 1);
    assert_eq!(
        u32le(&data, 0x20),
        0x5691_F359u32
            .wrapping_add(dictionary_size)
            .wrapping_add(word_count - 1)
            .wrapping_add(zero_rank_count)
    );
}

#[test]
fn sgpybin_export_duplicate_uses_pinyin_tail() {
    let entries = vec![
        word("词库", &["ci", "ku"], 1),
        word("词库", &["ci", "ku"], 2),
    ];
    let data = export(&entries);
    let dictionary_begin = u32le(&data, 0x44) as usize;
    let used = u32le(&data, 0x4C) as usize;
    let ci = PINYIN_DATA.iter().position(|&item| item == "ci").unwrap() as u16;
    let ku = PINYIN_DATA.iter().position(|&item| item == "ku").unwrap() as u16;
    // 首条 27 字节（15 + 4 拼音 + 4 词 + 4 尾标），重复条 29 字节（尾标换成 6 字节拼音表）。
    assert_eq!(used, 27 + 29);
    let second = &data[dictionary_begin + 27..dictionary_begin + used];
    assert_eq!(u16le(second, 0), 2);
    assert_eq!(u16le(second, 9), 4);
    let mut tail = 4u16.to_le_bytes().to_vec();
    tail.extend_from_slice(&ci.to_le_bytes());
    tail.extend_from_slice(&ku.to_le_bytes());
    assert_eq!(&second[second.len() - 6..], tail.as_slice());
    assert_eq!(
        &data[dictionary_begin + 23..dictionary_begin + 27],
        &[0x02, 0x00, 0xA0, 0x03]
    );
    let imported = SgpybinImporter.import(&data, &IMPORT).unwrap().entries;
    assert_eq!(imported.len(), 2);
}

#[test]
fn sgpybin_export_at_ten_thousand_entries_uses_single_block_layout() {
    let entries: Vec<WordEntry> = (0..10_000)
        .map(|index| word(&format!("词{index}"), &["ci"], 1))
        .collect();
    let data = export(&entries);
    assert_eq!(u32le(&data, 0x40), 10_000);
    assert_eq!(u32le(&data, 0x28), 10_001);
    assert_eq!(u32le(&data, 0x30), 10_000);
    assert_ne!(u32le(&data, 0x34), 0);
    assert_eq!(u32le(&data, 0x48), 400_000);
    let dictionary_begin = u32le(&data, 0x44) as usize;
    let first_offset = u32le(&data, 0x8C) as usize;
    let last_offset = u32le(&data, 0x8C + 4 * 9_999) as usize;
    assert_eq!(u16le(&data, dictionary_begin + first_offset + 2), 2);
    assert_eq!(u16le(&data, dictionary_begin + last_offset + 2), 10_001);
    let imported = SgpybinImporter.import(&data, &IMPORT).unwrap().entries;
    assert_eq!(imported.len(), 10_000);
}

#[test]
fn sgpybin_export_large_dictionary_uses_allocator_layout() {
    let entries: Vec<WordEntry> = (0..10_001)
        .map(|index| word(&format!("词{index}"), &["ci"], 1))
        .collect();
    let data = export(&entries);
    assert_eq!(u32le(&data, 0x40), 10_001);
    assert_eq!(u32le(&data, 0x28), 1);
    assert_eq!(u32le(&data, 0x30), 0);
    assert_eq!(u32le(&data, 0x34), 0);
    assert_eq!(u32le(&data, 0x3C), 80_000);
    assert_eq!(u32le(&data, 0x48), 710_000);
    let used = u32le(&data, 0x4C);
    let index_size = u32le(&data, 0x3C);
    assert_eq!(
        u32le(&data, 0x20),
        0x5691_F359u64
            .wrapping_add(u64::from(used))
            .wrapping_add(10_000)
            .wrapping_add(2 * (710_000 - 400_000))
            .wrapping_add(3 * u64::from(index_size - 40_000)) as u32
    );
    let dictionary_begin = u32le(&data, 0x44) as usize;
    for index in [0usize, 5_000, 10_000] {
        let offset = u32le(&data, 0x8C + 4 * index) as usize;
        assert_eq!(u16le(&data, dictionary_begin + offset + 2), 0);
    }
}
