// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! WeType 目录型 LevelDB 格式测试：用临时目录构造合成库，覆盖编解码、路径解析、
//! merge/replace、备份、锁冲突与进程保护，不依赖真实微信输入法数据目录。
//!
//! 独立编译源码模块以便 `cargo test -p imewl-formats` 在主线程接线 `lib.rs` 前即可验证；
//! 主线程接线后可改为 `use imewl_formats::wetype;`。

#[allow(dead_code)]
#[path = "../src/wetype.rs"]
mod wetype;

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use imewl_core::model::{CodeType, ExistingDataMode, WordCode, WordEntry};
use imewl_core::options::{ExportOptions, ImportOptions, WriteLockResolver};
use std::sync::Arc;

use wetype::*;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let unique = format!(
            "wetype-test-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(unique);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn create_database(dir: &Path) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("CURRENT"), b"MANIFEST-000001\n").unwrap();
    fs::write(dir.join("000001.log"), []).unwrap();
    dir.to_path_buf()
}

fn append_entries(dir: &Path, sequence: u64, operations: Vec<(Vec<u8>, Option<Vec<u8>>)>) {
    let ops: Vec<_> = operations
        .into_iter()
        .map(|(key, value)| BatchOperation { key, value })
        .collect();
    let payload = LevelDbWriter::encode_batch(sequence, &ops);
    LevelDbWriter::append_log(&LevelDbWriter::current_log(dir).unwrap(), &payload).unwrap();
}

fn chinese(word: &str, pinyin: &str, rank: i32) -> WordEntry {
    WordEntry::new(word)
        .with_rank(rank)
        .with_code(WordCode::from_single(pinyin.split(' ').map(str::to_string)))
        .with_code_type(CodeType::Pinyin)
}

fn english(word: &str, rank: i32) -> WordEntry {
    WordEntry::new(word)
        .with_rank(rank)
        .with_code_type(CodeType::NoCode)
}

fn word_value(word: &str, count: u32) -> Vec<u8> {
    build_word_value(&[], word, count, 1_700_000_000).unwrap()
}

fn index_value(frequency: u8) -> Vec<u8> {
    build_index_value(frequency, &[])
}

fn v2u_word(database: &BTreeMap<Vec<u8>, Vec<u8>>, pinyin: &str) -> Option<WordRecord> {
    database
        .get(&build_v2u_key(pinyin))
        .and_then(|stored| parse_word_record(&decode_value(stored)))
}

fn index_frequency(database: &BTreeMap<Vec<u8>, Vec<u8>>, pinyin: &str, word: &str) -> Option<u8> {
    let key = build_index_key(pinyin, word, WeTypeVariant::MacOS, 0, 0);
    database
        .get(&key)
        .and_then(|stored| parse_index_frequency(&decode_value(stored)))
}

fn export(dir: &Path, entries: &[WordEntry]) -> DirectoryExportOutcome {
    export_to_dir(entries, dir, &ExportOptions::default()).unwrap()
}

// ---------------------------------------------------------------- 底层编解码

#[test]
fn crc32c_standard_vector_and_leveldb_mask() {
    assert_eq!(crc32c::crc32c(b"123456789"), 0xE306_9283);
    let crc = crc32c::crc32c(&[1, 2, 3]);
    assert_eq!(
        crc32c_mask(crc),
        crc.rotate_right(15).wrapping_add(0xA282_EAD8)
    );
}

#[test]
fn append_log_header_matches_leveldb_bytes() {
    let temp = TempDir::new();
    let log = temp.path().join("000001.log");
    fs::write(&log, []).unwrap();
    let operations = vec![BatchOperation {
        key: b"!v2u!a".to_vec(),
        value: Some(vec![1, 2, 3]),
    }];
    LevelDbWriter::append_log(&log, &LevelDbWriter::encode_batch(5, &operations)).unwrap();
    let bytes = fs::read(&log).unwrap();
    assert_eq!(&bytes[..7], &[0xFA, 0xE4, 0x12, 0xA9, 0x18, 0x00, 0x01]);
    assert_eq!(bytes.len(), 31);
}

#[test]
fn log_roundtrip_latest_sequence_wins_and_deletion_removes_key() {
    let temp = TempDir::new();
    let dir = create_database(temp.path());
    let key = b"!v2u!a".to_vec();
    append_entries(&dir, 5, vec![(key.clone(), Some(vec![1]))]);
    append_entries(&dir, 6, vec![(key.clone(), Some(vec![2]))]);
    let database = LevelDbReader::read_database(&dir).unwrap();
    assert_eq!(database[&key], vec![2]);
    assert_eq!(LevelDbReader::max_sequence(&dir).unwrap(), 6);

    append_entries(&dir, 7, vec![(key.clone(), None)]);
    assert!(
        !LevelDbReader::read_database(&dir)
            .unwrap()
            .contains_key(&key)
    );
    assert_eq!(LevelDbReader::max_sequence(&dir).unwrap(), 7);
}

#[test]
fn log_fragments_cross_32k_blocks() {
    let temp = TempDir::new();
    let dir = create_database(temp.path());
    let value = vec![0xABu8; 40_000];
    append_entries(
        &dir,
        3,
        vec![(b"!en_fe!long".to_vec(), Some(value.clone()))],
    );
    let records = LevelDbReader::read_log(&dir.join("000001.log")).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].value, value);
    assert_eq!(
        LevelDbReader::read_database(&dir).unwrap()[b"!en_fe!long".as_slice()],
        value
    );
}

// ---------------------------------------------------------------- SSTable（Snappy + CRC32C）

fn build_table(entries: &[(&str, u64, u8, &[u8])], compressed: bool, valid_crc: bool) -> Vec<u8> {
    let data_block = build_block(
        &entries
            .iter()
            .map(|(key, seq, record_type, value)| {
                let mut internal_key = key.as_bytes().to_vec();
                internal_key
                    .extend_from_slice(&((seq << 8) | u64::from(*record_type)).to_le_bytes());
                (internal_key, value.to_vec())
            })
            .collect::<Vec<_>>(),
    );
    let (content, compression_type) = if compressed {
        (
            snap::raw::Encoder::new().compress_vec(&data_block).unwrap(),
            1u8,
        )
    } else {
        (data_block.clone(), 0u8)
    };
    let mut buffer = content.clone();
    let mut trailer_check = content.clone();
    trailer_check.push(compression_type);
    let crc = if valid_crc {
        masked_crc32c(&trailer_check)
    } else {
        0
    };
    buffer.push(compression_type);
    buffer.extend_from_slice(&crc.to_le_bytes());

    let index_offset = buffer.len();
    let last = entries.last().unwrap();
    let mut last_key = last.0.as_bytes().to_vec();
    last_key.extend_from_slice(&((last.1 << 8) | u64::from(last.2)).to_le_bytes());
    let mut handle = Vec::new();
    // data block 句柄：offset=0，size=data_block.len()（varint）
    push_varint(&mut handle, 0);
    push_varint(&mut handle, data_block.len() as u64);
    let index_block = build_block(&[(last_key, handle)]);
    buffer.extend_from_slice(&index_block);
    buffer.extend_from_slice(&[0, 0, 0, 0, 0]);

    let mut footer = vec![0u8; 48];
    let mut pos = 0;
    push_varint_into(&mut footer, &mut pos, 0);
    push_varint_into(&mut footer, &mut pos, 0);
    push_varint_into(&mut footer, &mut pos, index_offset as u64);
    push_varint_into(&mut footer, &mut pos, index_block.len() as u64);
    footer[40..48].copy_from_slice(&0xDB47_7524_8B80_FB57u64.to_le_bytes());
    buffer.extend_from_slice(&footer);
    buffer
}

fn push_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn push_varint_into(buffer: &mut [u8], pos: &mut usize, mut value: u64) {
    while value >= 0x80 {
        buffer[*pos] = (value as u8) | 0x80;
        *pos += 1;
        value >>= 7;
    }
    buffer[*pos] = value as u8;
    *pos += 1;
}

fn build_block(entries: &[(Vec<u8>, Vec<u8>)]) -> Vec<u8> {
    let mut buffer = Vec::new();
    for (key, value) in entries {
        push_varint(&mut buffer, 0);
        push_varint(&mut buffer, key.len() as u64);
        push_varint(&mut buffer, value.len() as u64);
        buffer.extend_from_slice(key);
        buffer.extend_from_slice(value);
    }
    buffer.extend_from_slice(&0u32.to_le_bytes()); // restart offset
    buffer.extend_from_slice(&1u32.to_le_bytes()); // restart count
    buffer
}

#[test]
fn read_table_parses_snappy_block_and_verifies_crc() {
    let temp = TempDir::new();
    let path = temp.path().join("000005.ldb");
    fs::write(
        &path,
        build_table(&[("aaa", 3, 1, b"A"), ("bbb", 4, 1, b"B")], true, true),
    )
    .unwrap();
    let records = LevelDbReader::read_table(&path).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].key, b"aaa");
    assert_eq!(records[0].sequence, 3);
    assert_eq!(records[0].value, b"A");
    assert_eq!(records[1].key, b"bbb");
}

#[test]
fn read_table_accepts_zero_crc_placeholder_and_rejects_bad_crc() {
    let temp = TempDir::new();
    let plain = temp.path().join("000006.ldb");
    fs::write(&plain, build_table(&[("aaa", 1, 1, b"A")], false, false)).unwrap();
    assert_eq!(LevelDbReader::read_table(&plain).unwrap().len(), 1);

    // 破坏 data block trailer 的 CRC（紧跟 content 与压缩类型字节之后）
    let mut broken = build_table(&[("aaa", 1, 1, b"A")], false, true);
    let data_block_len = build_block(&[(
        {
            let mut key = b"aaa".to_vec();
            key.extend_from_slice(&((1u64 << 8) | 1).to_le_bytes());
            key
        },
        b"A".to_vec(),
    )])
    .len();
    broken[data_block_len + 1] ^= 0xFF;
    let path = temp.path().join("000007.ldb");
    fs::write(&path, &broken).unwrap();
    assert!(LevelDbReader::read_table(&path).is_err());
}

#[test]
fn read_database_merges_sstable_then_log() {
    let temp = TempDir::new();
    let dir = create_database(temp.path());
    fs::write(
        dir.join("000005.ldb"),
        build_table(&[("!v2u!a", 2, 1, b"old")], false, false),
    )
    .unwrap();
    append_entries(&dir, 4, vec![(b"!v2u!a".to_vec(), Some(b"new".to_vec()))]);
    let database = LevelDbReader::read_database(&dir).unwrap();
    assert_eq!(database[b"!v2u!a".as_slice()], b"new");
    assert_eq!(LevelDbReader::max_sequence(&dir).unwrap(), 4);
}

// ---------------------------------------------------------------- 键值编解码

const V2U_A_HEX: &str = "0609062a06060676efbf702b060606060606060606060606060606060606060606060623068645060606060606864507060606eb9b90360000005aa55aa5";
const EN_FE_ABOUT_HEX: &str = "060b06070606061641a16e070606060606060606060606060606060606060606060606060686450606060606068645060606066768757b7a380000005aa55aa5";
const UDP_AI_HEX: &str = "0708060606060606060606060606060606060606060606060627334348060606060606060606060606060606060606060606060606060606060606060606060606410000005aa55aa5";

fn from_hex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn value_codec_real_vectors_and_roundtrips() {
    let decoded = decode_value(&from_hex(V2U_A_HEX));
    assert!(is_record(&decoded));
    let record = parse_word_record(&decoded).unwrap();
    assert_eq!(record.word, "啊");
    assert_eq!(record.count, 36);
    assert_eq!(record.timestamp, 1_790_568_816);

    let en_fe = parse_word_record(&decode_value(&from_hex(EN_FE_ABOUT_HEX))).unwrap();
    assert_eq!(en_fe.word, "about");
    assert_eq!(en_fe.count, 1);

    assert_eq!(
        parse_index_frequency(&decode_value(&from_hex(UDP_AI_HEX))),
        Some(2)
    );

    let rebuilt = build_word_value(&decoded, "哦", 500, 1_700_000_000).unwrap();
    let rebuilt = parse_word_record(&decode_value(&rebuilt)).unwrap();
    assert_eq!(rebuilt.word, "哦");
    assert_eq!(rebuilt.count, 500);
    assert_eq!(rebuilt.timestamp, 1_700_000_000);

    let no_template = parse_word_record(&decode_value(&word_value("深蓝词库", 7))).unwrap();
    assert_eq!(no_template.word, "深蓝词库");
    assert_eq!(no_template.count, 7);

    assert_eq!(
        parse_index_frequency(&decode_value(&index_value(200))),
        Some(200)
    );
}

#[test]
fn key_codec_mac_windows_and_variant_detection() {
    let mac = build_index_key("ai,qing", "爱情", WeTypeVariant::MacOS, 12, 0);
    let parsed = parse_index_key(&mac, WeTypeVariant::MacOS).unwrap();
    assert_eq!(parsed.pinyin, "ai,qing");
    assert_eq!(parsed.word, "爱情");
    assert_eq!(parsed.frequency, 0);

    let windows = build_index_key("ai,qing", "爱情", WeTypeVariant::Windows, 210, 12_345);
    let parsed = parse_index_key(&windows, WeTypeVariant::Windows).unwrap();
    assert_eq!(parsed.pinyin, "ai,qing");
    assert_eq!(parsed.word, "爱情");
    assert_eq!(parsed.frequency, 210);
    assert_eq!(parsed.word_id, 12_345);
    assert_eq!(windows.len() - mac.len(), 8);

    assert_eq!(parse_v2u_key(b"!v2u!ni,hao").unwrap(), "ni,hao");
    assert_eq!(build_en_fe_key("Hello"), b"!en_fe!hello");

    assert_eq!(
        detect_variant([windows.as_slice()].into_iter(), None),
        WeTypeVariant::Windows
    );
    assert_eq!(
        detect_variant([mac.as_slice()].into_iter(), None),
        WeTypeVariant::MacOS
    );
    assert_eq!(
        detect_variant([].into_iter(), Some(Path::new("/x/DictDir2/v5/9"))),
        WeTypeVariant::Windows
    );
}

// ---------------------------------------------------------------- 路径解析

#[test]
fn path_resolution_root_v5_and_account() {
    let temp = TempDir::new();
    let root = temp.path();
    let mac = create_database(&root.join("userDict").join("v5").join("1"));
    let windows = create_database(&root.join("DictDir2").join("v5").join("9"));

    let found = resolve_database_directories(root).unwrap();
    assert_eq!(found, vec![windows.clone(), mac.clone()]);
    assert!(resolve_export_directory(root).is_err());
    assert_eq!(resolve_export_directory(&mac).unwrap(), mac);
    assert_eq!(resolve_export_directory(&windows).unwrap(), windows);
    assert!(is_database_directory(&mac));
    assert!(!is_database_directory(root));
    assert!(resolve_database_directories(&root.join("missing")).is_err());
}

#[test]
fn process_guard_is_noop_outside_default_root() {
    let temp = TempDir::new();
    assert_eq!(ensure_stopped(temp.path(), false).unwrap(), 0);
    assert_eq!(ensure_stopped(temp.path(), true).unwrap(), 0);
    assert!(!is_under_default_root(temp.path()));
}

// ---------------------------------------------------------------- 导入

#[test]
fn import_merges_v2u_index_and_english_records() {
    let temp = TempDir::new();
    let dir = create_database(&temp.path().join("userDict").join("v5").join("1"));
    append_entries(
        &dir,
        1,
        vec![
            (build_v2u_key("ni,hao"), Some(word_value("你好", 20))),
            (
                build_index_key("ni,hao", "你好", WeTypeVariant::MacOS, 0, 0),
                Some(index_value(5)),
            ),
            (
                build_index_key("ni,hao", "拟好", WeTypeVariant::MacOS, 0, 0),
                Some(index_value(3)),
            ),
            (build_en_fe_key("Hello"), Some(word_value("Hello", 8))),
            (b"!user_bigram2!keep".to_vec(), Some(vec![1, 2, 3])),
        ],
    );
    let outcome = import_from_dir(temp.path(), &ImportOptions::default()).unwrap();
    assert!(outcome.errors.is_empty());
    let mut entries = outcome.entries;
    entries.sort_by(|a, b| a.word.cmp(&b.word));
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].word, "Hello");
    assert_eq!(entries[0].rank, 8);
    assert_eq!(entries[0].code_type, CodeType::NoCode);
    assert_eq!(entries[1].word, "你好");
    assert_eq!(entries[1].rank, 20);
    assert_eq!(entries[1].primary_code().unwrap(), "ni'hao");
    assert_eq!(entries[2].word, "拟好");
    assert_eq!(entries[2].rank, 3);
}

// ---------------------------------------------------------------- 导出 merge / replace

#[test]
fn merge_keeps_higher_count_and_adds_index_candidate() {
    let temp = TempDir::new();
    let dir = create_database(&temp.path().join("userDict").join("v5").join("1"));
    append_entries(
        &dir,
        1,
        vec![
            (build_v2u_key("ni,hao"), Some(word_value("你好", 10))),
            (
                build_index_key("ni,hao", "你好", WeTypeVariant::MacOS, 0, 0),
                Some(index_value(5)),
            ),
        ],
    );
    let outcome = export(
        &dir,
        &[chinese("你好", "ni hao", 5), chinese("拟好", "ni hao", 3)],
    );
    assert_eq!(outcome.entry_count, 2);
    let database = LevelDbReader::read_database(&dir).unwrap();
    assert_eq!(v2u_word(&database, "ni,hao").unwrap().word, "你好");
    assert_eq!(v2u_word(&database, "ni,hao").unwrap().count, 10);
    assert_eq!(index_frequency(&database, "ni,hao", "你好"), Some(5));
    assert_eq!(index_frequency(&database, "ni,hao", "拟好"), Some(3));
}

#[test]
fn merge_raises_count_when_new_is_higher() {
    let temp = TempDir::new();
    let dir = create_database(&temp.path().join("userDict").join("v5").join("1"));
    append_entries(
        &dir,
        1,
        vec![(build_v2u_key("ni,hao"), Some(word_value("你好", 2)))],
    );
    export(&dir, &[chinese("你好", "ni hao", 20)]);
    let database = LevelDbReader::read_database(&dir).unwrap();
    assert_eq!(v2u_word(&database, "ni,hao").unwrap().count, 20);
}

#[test]
fn merge_is_idempotent() {
    let temp = TempDir::new();
    let dir = create_database(&temp.path().join("userDict").join("v5").join("1"));
    let entries = [chinese("你好", "ni hao", 5), chinese("拟好", "ni hao", 3)];
    export(&dir, &entries);
    let sequence = LevelDbReader::max_sequence(&dir).unwrap();
    export(&dir, &entries);
    assert_eq!(LevelDbReader::max_sequence(&dir).unwrap(), sequence);
}

#[test]
fn replace_removes_personal_entries_but_keeps_bigram_prefix() {
    let temp = TempDir::new();
    let dir = create_database(&temp.path().join("userDict").join("v5").join("1"));
    append_entries(
        &dir,
        1,
        vec![
            (build_v2u_key("jiu,ci"), Some(word_value("旧词", 5))),
            (
                build_index_key("jiu,ci", "旧词", WeTypeVariant::MacOS, 0, 0),
                Some(index_value(5)),
            ),
            (b"!user_bigram2!keep".to_vec(), Some(vec![1, 2, 3])),
            (b"!user_prefix2!keep".to_vec(), Some(vec![4, 5])),
            (build_en_fe_key("old"), Some(word_value("old", 3))),
        ],
    );
    let options = ExportOptions {
        existing_data_mode: ExistingDataMode::Replace,
        ..ExportOptions::default()
    };
    let outcome = export_to_dir(&[chinese("新词", "xin ci", 7)], &dir, &options).unwrap();
    assert!(outcome.deleted >= 3);
    let database = LevelDbReader::read_database(&dir).unwrap();
    assert!(v2u_word(&database, "jiu,ci").is_none());
    assert!(
        !database
            .keys()
            .any(|key| key.starts_with(b"!u_d_v_p!jiu,ci"))
    );
    assert!(database.contains_key(b"!user_bigram2!keep".as_slice()));
    assert!(database.contains_key(b"!user_prefix2!keep".as_slice()));
    assert_eq!(v2u_word(&database, "xin,ci").unwrap().count, 7);
}

#[test]
fn export_english_writes_lower_cased_en_fe() {
    let temp = TempDir::new();
    let dir = create_database(&temp.path().join("userDict").join("v5").join("1"));
    export(&dir, &[english("Hello", 2)]);
    let database = LevelDbReader::read_database(&dir).unwrap();
    let record = parse_word_record(&decode_value(&database[b"!en_fe!hello".as_slice()])).unwrap();
    assert_eq!(record.word, "Hello");
    assert_eq!(record.count, 2);
}

#[test]
fn export_windows_writes_index_tail_and_no_v2u() {
    let temp = TempDir::new();
    let dir = create_database(&temp.path().join("DictDir2").join("v5").join("9"));
    export(&dir, &[chinese("你好", "ni hao", 9)]);
    let database = LevelDbReader::read_database(&dir).unwrap();
    assert!(!database.keys().any(|key| key.starts_with(b"!v2u!")));
    let key = database
        .keys()
        .find(|key| key.starts_with(b"!u_d_v_p!"))
        .unwrap();
    let parsed = parse_index_key(key, WeTypeVariant::Windows).unwrap();
    assert_eq!(parsed.pinyin, "ni,hao");
    assert_eq!(parsed.word, "你好");
    assert_eq!(parsed.frequency, 9);
    assert_ne!(parsed.word_id, 0);
}

#[test]
fn export_chinese_without_pinyin_is_skipped() {
    let temp = TempDir::new();
    let dir = create_database(&temp.path().join("userDict").join("v5").join("1"));
    let outcome = export(&dir, &[WordEntry::new("你好").with_rank(5)]);
    assert_eq!(outcome.entry_count, 0);
    assert_eq!(outcome.skipped, 1);
    assert!(
        !LevelDbReader::read_database(&dir)
            .unwrap()
            .keys()
            .any(|key| key.starts_with(b"!en_fe!"))
    );
}

// ---------------------------------------------------------------- 备份 / 锁 / 进程保护

#[test]
fn export_creates_backup_before_write_without_lock_file() {
    let temp = TempDir::new();
    let dir = create_database(&temp.path().join("userDict").join("v5").join("1"));
    let before = fs::read(dir.join("000001.log")).unwrap();
    let outcome = export(&dir, &[chinese("你好", "ni hao", 5)]);
    assert!(outcome.backup_directory.is_dir());
    let name = outcome
        .backup_directory
        .file_name()
        .unwrap()
        .to_string_lossy();
    let stamp = name.strip_prefix("1_backup_").unwrap();
    assert_eq!(stamp.len(), 15, "{stamp}");
    assert_eq!(&stamp[8..9], "_");
    let year: u32 = stamp[..4].parse().unwrap();
    let month: u32 = stamp[4..6].parse().unwrap();
    let day: u32 = stamp[6..8].parse().unwrap();
    let hour: u32 = stamp[9..11].parse().unwrap();
    let minute: u32 = stamp[11..13].parse().unwrap();
    let second: u32 = stamp[13..15].parse().unwrap();
    assert!((2020..=2100).contains(&year));
    assert!((1..=12).contains(&month));
    assert!((1..=31).contains(&day));
    assert!(hour < 24 && minute < 60 && second < 60);
    assert_eq!(
        fs::read(outcome.backup_directory.join("000001.log")).unwrap(),
        before
    );
    assert!(!outcome.backup_directory.join("LOCK").exists());
    assert_ne!(fs::read(dir.join("000001.log")).unwrap(), before);
}

#[test]
fn restore_backup_rolls_back_written_log() {
    let temp = TempDir::new();
    let dir = create_directory_with_backup(temp.path());
    let before = fs::read(dir.join("000001.log")).unwrap();
    append_entries(&dir, 9, vec![(b"!v2u!a".to_vec(), Some(vec![1]))]);
    assert_ne!(fs::read(dir.join("000001.log")).unwrap(), before);
    restore_backup(&dir, &dir.parent().unwrap().join("backup"));
    assert_eq!(fs::read(dir.join("000001.log")).unwrap(), before);
}

fn create_directory_with_backup(temp: &Path) -> PathBuf {
    let dir = create_database(&temp.join("userDict").join("v5").join("1"));
    append_entries(&dir, 1, vec![(b"!v2u!keep".to_vec(), Some(vec![7]))]);
    let backup = dir.parent().unwrap().join("backup");
    fs::create_dir(&backup).unwrap();
    fs::copy(dir.join("000001.log"), backup.join("000001.log")).unwrap();
    fs::copy(dir.join("CURRENT"), backup.join("CURRENT")).unwrap();
    dir
}

#[test]
fn lock_conflict_without_kill_ime_fails_and_does_not_modify_database() {
    let temp = TempDir::new();
    let dir = create_database(&temp.path().join("userDict").join("v5").join("1"));
    let held = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("LOCK"))
        .unwrap();
    held.lock().unwrap();
    let before = fs::read(dir.join("000001.log")).unwrap();
    let parent_before: Vec<_> = fs::read_dir(dir.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();

    let error = export_to_dir(
        &[chinese("你好", "ni hao", 5)],
        &dir,
        &ExportOptions::default(),
    )
    .unwrap_err();
    let message = error.to_string();
    assert!(message.contains("输入法"), "{message}");
    assert_eq!(fs::read(dir.join("000001.log")).unwrap(), before);
    let parent_after: Vec<_> = fs::read_dir(dir.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(parent_before, parent_after); // 备份目录也不应创建
    held.unlock().unwrap();
}

#[test]
fn lock_conflict_resolver_releases_then_writes() {
    let temp = TempDir::new();
    let dir = create_database(&temp.path().join("userDict").join("v5").join("1"));
    let held = Arc::new(
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("LOCK"))
            .unwrap(),
    );
    held.lock().unwrap();
    let resolver = Arc::clone(&held);
    let options = ExportOptions {
        write_lock_resolver: Some(WriteLockResolver(Arc::new(move |_| {
            resolver.unlock().unwrap();
            true
        }))),
        ..ExportOptions::default()
    };
    let outcome = export_to_dir(&[chinese("你好", "ni hao", 5)], &dir, &options).unwrap();
    assert_eq!(outcome.entry_count, 1);
    assert_eq!(
        v2u_word(&LevelDbReader::read_database(&dir).unwrap(), "ni,hao")
            .unwrap()
            .word,
        "你好"
    );
}

#[test]
fn lock_conflict_resolver_cancel_does_not_write() {
    let temp = TempDir::new();
    let dir = create_database(&temp.path().join("userDict").join("v5").join("1"));
    let held = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("LOCK"))
        .unwrap();
    held.lock().unwrap();
    let options = ExportOptions {
        write_lock_resolver: Some(WriteLockResolver(Arc::new(|_| false))),
        ..ExportOptions::default()
    };
    assert!(export_to_dir(&[chinese("你好", "ni hao", 5)], &dir, &options).is_err());
    assert!(v2u_word(&LevelDbReader::read_database(&dir).unwrap(), "ni,hao").is_none());
    held.unlock().unwrap();
}

#[test]
fn kill_ime_without_resolver_reports_readable_error() {
    let temp = TempDir::new();
    let dir = create_database(&temp.path().join("userDict").join("v5").join("1"));
    let held = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("LOCK"))
        .unwrap();
    held.lock().unwrap();
    let options = ExportOptions {
        allow_process_termination: true,
        ..ExportOptions::default()
    };
    let error = export_to_dir(&[chinese("你好", "ni hao", 5)], &dir, &options).unwrap_err();
    assert!(error.to_string().contains("输入法"));
    held.unlock().unwrap();
}

#[test]
fn write_lock_guard_is_released_on_drop() {
    let temp = TempDir::new();
    let dir = create_database(temp.path());
    {
        let _guard = WriteLockGuard::acquire(&dir).unwrap();
        assert!(WriteLockGuard::acquire(&dir).is_err());
    }
    assert!(WriteLockGuard::acquire(&dir).is_ok());
}

// ---------------------------------------------------------------- 往返

#[test]
fn export_then_import_roundtrips_entries() {
    let temp = TempDir::new();
    let dir = create_database(&temp.path().join("userDict").join("v5").join("1"));
    export(&dir, &[chinese("你好", "ni hao", 12), english("Hello", 4)]);
    let imported = import_from_dir(temp.path(), &ImportOptions::default()).unwrap();
    assert!(imported.errors.is_empty());
    let mut words: Vec<_> = imported
        .entries
        .iter()
        .map(|entry| entry.word.clone())
        .collect();
    words.sort();
    assert_eq!(words, vec!["Hello", "你好"]);
    let chinese_entry = imported
        .entries
        .iter()
        .find(|entry| entry.word == "你好")
        .unwrap();
    assert_eq!(chinese_entry.primary_code().unwrap(), "ni'hao");
    assert_eq!(chinese_entry.rank, 12);
    assert!(File::open(dir.join("LOCK")).is_ok());
}
