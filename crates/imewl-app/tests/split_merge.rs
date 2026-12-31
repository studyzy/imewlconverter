// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 拆分 / 合并服务单元测试（临时目录做文件 IO，结束时清理）。

#[allow(dead_code)]
#[path = "../src/split_merge.rs"]
mod split_merge;

use split_merge::{
    MergeEntry, MergeError, SplitError, SplitMode, TextEncoding, decode_text, merge_entries,
    merge_files, merge_texts, parse_entry_line, render_entries, split_file,
};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// 自建临时目录：无需额外依赖，panic 时也会通过 Drop 清理。
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "imewl-app-sm-{tag}-{}-{nanos}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn entry_count(&self) -> usize {
        fs::read_dir(&self.0).unwrap().count()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn utf16le_text(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes[2..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    String::from_utf16(&units).unwrap()
}

fn shard_contents(shards: &[PathBuf], bom_len: usize) -> Vec<u8> {
    let mut all = Vec::new();
    for shard in shards {
        all.extend_from_slice(&fs::read(shard).unwrap()[bom_len..]);
    }
    all
}

#[test]
fn split_by_line_10_lines_into_01_to_04() {
    let dir = TempDir::new("byline");
    let src = dir.join("词库.txt");
    let content: String = (1..=10).map(|i| format!("词{i}\tcode{i}\n")).collect();
    fs::write(&src, &content).unwrap();

    let result = split_file(&src, SplitMode::ByLine(3)).unwrap();
    assert_eq!(result.encoding, TextEncoding::Utf8);
    assert_eq!(result.line_counts, vec![3, 3, 3, 1]);
    assert_eq!(result.shards.len(), 4);
    for (i, shard) in result.shards.iter().enumerate() {
        assert_eq!(shard, &dir.join(&format!("词库{:02}.txt", i + 1)));
        assert_eq!(
            fs::read_to_string(shard).unwrap().lines().count(),
            result.line_counts[i]
        );
    }
    assert_eq!(shard_contents(&result.shards, 0), content.as_bytes());
    assert_eq!(dir.entry_count(), 5); // 源文件 + 4 个分片
}

#[test]
fn split_preserves_utf8_bom_and_crlf() {
    let dir = TempDir::new("utf8bom");
    let src = dir.join("bom.txt");
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice("甲\tA\r\n乙\tB\r\n丙\tC\r\n丁\tD\r\n".as_bytes());
    fs::write(&src, &bytes).unwrap();

    let result = split_file(&src, SplitMode::ByLine(2)).unwrap();
    assert_eq!(result.encoding, TextEncoding::Utf8Bom);
    assert_eq!(result.line_counts, vec![2, 2]);
    for shard in &result.shards {
        let data = fs::read(shard).unwrap();
        assert!(data.starts_with(&[0xEF, 0xBB, 0xBF]));
        assert!(data.windows(2).any(|w| w == b"\r\n"));
    }
    assert_eq!(shard_contents(&result.shards, 3), &bytes[3..]);
}

#[test]
fn split_preserves_utf16le_encoding() {
    let dir = TempDir::new("utf16");
    let src = dir.join("u16.txt");
    let lines = ["一\ta", "二\tb", "三\tc", "四\td", "五\te"];
    let mut bytes = vec![0xFF, 0xFE];
    for line in &lines {
        for unit in format!("{line}\r\n").encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
    }
    fs::write(&src, &bytes).unwrap();

    let result = split_file(&src, SplitMode::ByLine(2)).unwrap();
    assert_eq!(result.encoding, TextEncoding::Utf16Le);
    assert_eq!(result.line_counts, vec![2, 2, 1]);
    let decoded: Vec<String> = result
        .shards
        .iter()
        .map(|p| utf16le_text(&fs::read(p).unwrap()))
        .collect();
    assert_eq!(decoded[0], "一\ta\r\n二\tb\r\n");
    assert_eq!(decoded[1], "三\tc\r\n四\td\r\n");
    assert_eq!(decoded[2], "五\te\r\n");
    assert_eq!(shard_contents(&result.shards, 2), &bytes[2..]);
}

#[test]
fn split_by_size_kb() {
    let dir = TempDir::new("bysize");
    let src = dir.join("size.txt");
    let content: String = (1..=6)
        .map(|_| format!("{}\r\n", "字".repeat(100)))
        .collect();
    fs::write(&src, &content).unwrap();

    let result = split_file(&src, SplitMode::BySize(1)).unwrap();
    assert!(result.shards.len() > 1);
    for shard in &result.shards {
        assert!(fs::read(shard).unwrap().len() <= 1024);
    }
    assert_eq!(shard_contents(&result.shards, 0), content.as_bytes());
}

#[test]
fn split_by_length_chars() {
    let dir = TempDir::new("bylength");
    let src = dir.join("len.txt");
    let content = "汉字汉字汉字\r\n".repeat(6);
    fs::write(&src, &content).unwrap();

    let result = split_file(&src, SplitMode::ByLength(12)).unwrap();
    assert_eq!(result.line_counts, vec![2, 2, 2]);
    assert_eq!(shard_contents(&result.shards, 0), content.as_bytes());
}

#[test]
fn empty_file_returns_readable_error_without_shards() {
    let dir = TempDir::new("empty");
    let src = dir.join("空.txt");
    fs::write(&src, b"").unwrap();
    let err = split_file(&src, SplitMode::ByLine(3)).unwrap_err();
    assert!(matches!(err, SplitError::EmptyFile));
    assert_eq!(err.to_string(), "文件内容为空，无需分割");
    assert!(!dir.join("空01.txt").exists());
    assert_eq!(dir.entry_count(), 1);

    fs::write(&src, [0xEF, 0xBB, 0xBF]).unwrap(); // 仅 BOM 也算空
    assert!(matches!(
        split_file(&src, SplitMode::ByLine(3)),
        Err(SplitError::EmptyFile)
    ));
    assert_eq!(dir.entry_count(), 1);
}

#[test]
fn single_line_file_returns_readable_error_without_shards() {
    let dir = TempDir::new("single");
    let src = dir.join("一行.txt");
    fs::write(&src, "唯一一行\tcode\n").unwrap();
    let err = split_file(&src, SplitMode::ByLine(3)).unwrap_err();
    assert!(matches!(err, SplitError::SingleLine));
    assert_eq!(err.to_string(), "文件只有 1 行，无需分割");
    assert_eq!(dir.entry_count(), 1);
}

#[test]
fn invalid_zero_parameter_and_single_shard_produce_no_files() {
    let dir = TempDir::new("params");
    let src = dir.join("p.txt");
    let content = "a\t1\nb\t2\nc\t3\n";
    fs::write(&src, content).unwrap();

    for mode in [
        SplitMode::ByLine(0),
        SplitMode::BySize(0),
        SplitMode::ByLength(0),
    ] {
        let err = split_file(&src, mode).unwrap_err();
        assert!(matches!(err, SplitError::InvalidParameter(_)));
        assert!(err.to_string().contains("必须大于 0"));
    }
    assert!(matches!(
        split_file(&src, SplitMode::ByLine(100)),
        Err(SplitError::SingleShard)
    ));
    assert_eq!(dir.entry_count(), 1);
}

#[test]
fn unknown_ansi_encoding_is_byte_transparent() {
    let dir = TempDir::new("ansi");
    let src = dir.join("gbk.txt");
    // 非 UTF-8 字节（模拟 GBK 等多字节编码），逐字节透传
    let mut bytes = Vec::new();
    for pair in [[0xC9, 0xEE], [0xC0, 0xB6], [0xD7, 0xD6], [0xBF, 0xE2]] {
        bytes.extend_from_slice(&pair);
        bytes.extend_from_slice(b"\tcode\n");
    }
    fs::write(&src, &bytes).unwrap();

    let result = split_file(&src, SplitMode::ByLine(2)).unwrap();
    assert_eq!(result.encoding, TextEncoding::Ansi);
    assert_eq!(result.line_counts, vec![2, 2]);
    assert_eq!(shard_contents(&result.shards, 0), bytes);
}

#[test]
fn parse_entry_line_accepts_both_orders_and_csv_like_lines() {
    let expected = MergeEntry {
        code: "abc".to_owned(),
        word: "深蓝".to_owned(),
    };
    assert_eq!(parse_entry_line("abc 深蓝"), Some(expected.clone()));
    assert_eq!(parse_entry_line("abc\t深蓝"), Some(expected.clone()));
    assert_eq!(parse_entry_line("深蓝,abc,1"), Some(expected));
    assert_eq!(parse_entry_line("  # comment"), None);
    assert_eq!(parse_entry_line("   "), None);
    assert_eq!(parse_entry_line("onlyonefield"), None);
}

#[test]
fn merge_entries_dedupes_and_sorts_by_code() {
    let entries = merge_texts(
        "abc\t深蓝\nxyz\t测试\nabc\t深蓝\n",
        &["abc\t深蓝\nxyz\t新增\n"],
        true,
    );
    assert_eq!(
        entries,
        vec![
            MergeEntry {
                code: "abc".into(),
                word: "深蓝".into()
            },
            MergeEntry {
                code: "xyz".into(),
                word: "新增".into()
            },
            MergeEntry {
                code: "xyz".into(),
                word: "测试".into()
            },
        ]
    );
    let unsorted = merge_texts("xyz\t测试\n", &["abc\t深蓝\n"], false);
    assert_eq!(unsorted[0].code, "xyz");
    assert_eq!(merge_entries(entries.clone(), false).len(), 3);
}

#[test]
fn render_entries_uses_unicode_bom_and_crlf() {
    let entries = merge_texts("abc\t深蓝\nxyz\t测试\n", &[], true);
    let bytes = render_entries(&entries);
    assert_eq!(&bytes[..2], &[0xFF, 0xFE]);
    let text = utf16le_text(&bytes);
    assert_eq!(text, "abc\t深蓝\r\nxyz\t测试\r\n");
    assert!(!text.replace("\r\n", "").contains(['\r', '\n']));
}

#[test]
fn merge_files_dedupes_writes_unicode_file() {
    let dir = TempDir::new("merge");
    let main = dir.join("main.txt");
    let extra = dir.join("extra.txt");
    let out = dir.join("merged.txt");
    fs::write(&main, "xyz\t测试\r\nabc\t深蓝\r\nabc\t深蓝\r\n").unwrap();
    fs::write(&extra, "# 注释\nabc\t深蓝\nxyz\t新增\n").unwrap();

    let result = merge_files(&main, std::slice::from_ref(&extra), &out, true).unwrap();
    assert_eq!(result.output, out);
    assert_eq!(result.entry_count, 3);
    let data = fs::read(&out).unwrap();
    assert_eq!(&data[..2], &[0xFF, 0xFE]);
    assert_eq!(
        utf16le_text(&data),
        "abc\t深蓝\r\nxyz\t新增\r\nxyz\t测试\r\n"
    );

    let unsorted = merge_files(&main, &[extra], &dir.join("unsorted.txt"), false).unwrap();
    assert_eq!(unsorted.entry_count, 3);
    assert_eq!(
        utf16le_text(&fs::read(&unsorted.output).unwrap()),
        "xyz\t测试\r\nabc\t深蓝\r\nxyz\t新增\r\n"
    );
}

#[test]
fn merge_files_accepts_utf16le_input() {
    let dir = TempDir::new("mergeu16");
    let main = dir.join("main.txt");
    let out = dir.join("merged.txt");
    let mut bytes = vec![0xFF, 0xFE];
    for unit in "abc\t深蓝\r\nxyz\t测试\r\n".encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write(&main, &bytes).unwrap();

    let result = merge_files(&main, &[], &out, false).unwrap();
    assert_eq!(result.entry_count, 2);
    assert_eq!(
        utf16le_text(&fs::read(&out).unwrap()),
        "abc\t深蓝\r\nxyz\t测试\r\n"
    );
}

#[test]
fn decode_text_detects_bom_and_utf8() {
    assert_eq!(decode_text(b"abc"), "abc");
    assert_eq!(decode_text(&[0xEF, 0xBB, 0xBF, b'a']), "a");
    let mut u16be = vec![0xFE, 0xFF];
    for unit in "中".encode_utf16() {
        u16be.extend_from_slice(&unit.to_be_bytes());
    }
    assert_eq!(decode_text(&u16be), "中");
}

#[test]
fn merge_missing_file_returns_io_error() {
    let dir = TempDir::new("missing");
    let err = merge_files(&dir.join("nope.txt"), &[], &dir.join("out.txt"), false).unwrap_err();
    assert!(matches!(err, MergeError::Io(_)));
    assert!(!dir.join("out.txt").exists());
}

/// GUI 合并工具采用 `decode_text` → `merge_texts` → `render_entries` 的纯函数组合
/// （先预览再决定是否保存），这里验证该组合与 `merge_files` 产物逐字节一致，
/// 覆盖 UTF-8 BOM / UTF-16LE 输入、多附加词库、排序开关与去重。
#[test]
fn preview_composition_matches_merge_files_byte_for_byte() {
    let dir = TempDir::new("preview");
    let main = dir.join("main.txt");
    let extra_a = dir.join("extra-a.txt");
    let extra_b = dir.join("extra-b.txt");
    // 主词库：UTF-8 BOM + CRLF，含重复行与注释行。
    let mut main_bytes = b"\xEF\xBB\xBF".to_vec();
    main_bytes.extend_from_slice("xyz\t测试\r\nabc\t深蓝\r\nabc\t深蓝\r\n# 注释\r\n".as_bytes());
    fs::write(&main, &main_bytes).unwrap();
    fs::write(&extra_a, "xyz\t新增\nabc\t深蓝\n").unwrap();
    // 附加词库：UTF-16LE + BOM。
    let mut u16 = vec![0xFF, 0xFE];
    for unit in "qq\t青简\r\n".encode_utf16() {
        u16.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write(&extra_b, &u16).unwrap();

    let main_text = decode_text(&fs::read(&main).unwrap());
    let additional: Vec<String> = [&extra_a, &extra_b]
        .iter()
        .map(|path| decode_text(&fs::read(path).unwrap()))
        .collect();
    let refs: Vec<&str> = additional.iter().map(String::as_str).collect();

    for sort_by_code in [false, true] {
        let entries = merge_texts(&main_text, &refs, sort_by_code);
        let preview_bytes = render_entries(&entries);
        assert_eq!(&preview_bytes[..2], &[0xFF, 0xFE]);
        let text = utf16le_text(&preview_bytes);
        assert_eq!(text.lines().count(), 4, "去重后应为 4 条词条");
        assert!(text.contains("qq\t青简"));
        assert!(!text.contains("注释"));

        let out = dir.join(if sort_by_code {
            "merged-sorted.txt"
        } else {
            "merged-unsorted.txt"
        });
        let result = merge_files(
            &main,
            &[extra_a.clone(), extra_b.clone()],
            &out,
            sort_by_code,
        )
        .unwrap();
        assert_eq!(result.entry_count, entries.len());
        assert_eq!(
            fs::read(&out).unwrap(),
            preview_bytes,
            "sort_by_code={sort_by_code} 时预览组合应与 merge_files 逐字节一致"
        );
    }
}
