// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 文本格式实现的行为回归：导出产物与契约金样/集成期望逐字节比对、
//! 编码检测、`self` 自定义格式与导入导出往返。

use std::path::PathBuf;

use imewl_core::model::{CodeType, WordCode, WordEntry};
use imewl_core::options::{ExportOptions, ImportOptions};
use imewl_formats::text_encoding::{self, TextEncoding};
use imewl_formats::text_formats::{self, SelfDefiningSpec};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn golden(id: &str) -> Vec<u8> {
    std::fs::read(root().join(format!("tests/golden/exports/{id}.out"))).unwrap()
}

fn expected(name: &str) -> Vec<u8> {
    std::fs::read(root().join(format!(
        "tests/integration/test-cases/2-exports/expected/{name}"
    )))
    .unwrap()
}

/// 用 `-F "213',nyyy"` 导入集成测试源 CSV，得到 7 条基准词条。
fn baseline_entries() -> Vec<WordEntry> {
    let bytes = std::fs::read(
        root().join("tests/integration/test-cases/2-exports/source/source-data-csv.txt"),
    )
    .unwrap();
    let spec = SelfDefiningSpec::parse("213',nyyy").unwrap();
    let importer = text_formats::importers_with_spec(&spec)
        .into_iter()
        .find(|item| item.id() == "self")
        .unwrap();
    importer
        .import(&bytes, &ImportOptions::default())
        .unwrap()
        .entries
}

/// 与集成脚本 `diff --strip-trailing-cr` 等价的行尾 CR 归一化（含 UTF-16LE 的 `0D 00`）。
fn strip_trailing_cr(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\r' {
            index += 1;
            // UTF-16LE 的 CR 码元为 0D 00，紧跟的 NUL 也属于该码元。
            if index < bytes.len() && bytes[index] == 0 {
                index += 1;
            }
            continue;
        }
        out.push(bytes[index]);
        index += 1;
    }
    out
}

/// mspy 的 `DictionaryGUID` 每次生成不固定，与集成脚本一样掩码后比较。
fn mask_guid(bytes: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(bytes);
    let open = "<ns1:DictionaryGUID>";
    let close = "</ns1:DictionaryGUID>";
    if let (Some(start), Some(end)) = (text.find(open), text.find(close)) {
        format!(
            "{}{}<ns1:DictionaryGUID>{{FIXED-GUID}}</ns1:DictionaryGUID>{}",
            &text[..start],
            "",
            &text[end + close.len()..]
        )
        .into_bytes()
    } else {
        bytes.to_vec()
    }
}

#[test]
fn golden_exports_match_byte_for_byte() {
    let entries = baseline_entries();
    assert_eq!(entries.len(), 7);
    let ids = [
        "sgpy", "qqpy", "qqdy", "bdpy", "ggpy", "pyjj", "fit", "plist", "rime", "zgpy", "libpy",
        "dy", "word",
    ];
    for id in ids {
        let exporter = text_formats::exporter(id).unwrap_or_else(|| panic!("缺少导出器 {id}"));
        let actual = exporter
            .export(&entries, &ExportOptions::default())
            .unwrap();
        // libpy 明确排除单字词条，故写出 6 条。
        let expected_count = if id == "libpy" { 6 } else { 7 };
        assert_eq!(actual.entry_count, expected_count, "{id} 词条数");
        assert_eq!(
            actual.bytes,
            golden(id),
            "{id} 导出与金样不一致：expected {:?} actual {:?}",
            &golden(id)[..golden(id).len().min(80)],
            &actual.bytes[..actual.bytes.len().min(80)]
        );
    }
}

#[test]
fn integration_expected_exports_match() {
    let entries = baseline_entries();
    let cases = [
        ("sgpy", "e01-csv-to-sgpy.expected"),
        ("qqpy", "e02-csv-to-qqpy.expected"),
        ("rime", "e03-csv-to-rime.expected"),
        ("mspy", "e04-csv-to-mspy.expected"),
        ("ggpy", "e06-csv-to-ggpy.expected"),
        ("bdpy", "e07-csv-to-bdpy.expected"),
        ("pyjj", "e08-csv-to-pyjj.expected"),
        ("zgpy", "e09-csv-to-zgpy.expected"),
        ("libpy", "e14-csv-to-libpy.expected"),
        ("fit", "e15-csv-to-fit.expected"),
        ("plist", "e16-csv-to-plist.expected"),
    ];
    for (id, name) in cases {
        let exporter = text_formats::exporter(id).unwrap();
        let actual = exporter
            .export(&entries, &ExportOptions::default())
            .unwrap();
        let want = strip_trailing_cr(&mask_guid(&expected(name)));
        let got = strip_trailing_cr(&mask_guid(&actual.bytes));
        assert_eq!(got, want, "{name} 导出与期望文件不一致");
    }
}

#[test]
fn self_spec_and_array30_export() {
    let spec = SelfDefiningSpec::parse("213',nyyy").unwrap();
    assert_eq!(spec.visible_fields(), vec!['2', '1', '3']);
    assert_eq!(spec.pinyin_separator, '\'');
    assert_eq!(spec.field_separator, ',');
    assert!(SelfDefiningSpec::parse("abc").is_err());
    assert!(SelfDefiningSpec::parse("112,nyyy").is_err());

    // E17 期望：自定义编码（由编码生成器给出）经 self 格式导出后的字节。
    let codes = ["cfy;", "cfyo", "cfyq", "cfyn", "cfyg", "cjfe"];
    let words = [
        "深蓝词库转换器",
        "深蓝词库转换",
        "深蓝词库转",
        "深蓝词库",
        "深蓝词",
        "深蓝",
    ];
    let entries: Vec<WordEntry> = words
        .iter()
        .zip(codes)
        .enumerate()
        .map(|(index, (word, code))| {
            WordEntry::new(*word)
                .with_rank(index as i32 + 1)
                .with_code(WordCode::from_single([code.to_string()]))
                .with_code_type(CodeType::UserDefine)
        })
        .collect();
    let exporter = text_formats::exporters_with_spec(&spec)
        .into_iter()
        .find(|item| item.id() == "self")
        .unwrap();
    let actual = exporter
        .export(&entries, &ExportOptions::default())
        .unwrap();
    assert_eq!(actual.bytes, expected("e17-csv-to-array30.expected"));

    // 同一规范可往返导入。
    let importer = text_formats::importers_with_spec(&spec)
        .into_iter()
        .find(|item| item.id() == "self")
        .unwrap();
    let parsed = importer
        .import(&actual.bytes, &ImportOptions::default())
        .unwrap()
        .entries;
    assert_eq!(parsed.len(), 6);
    assert_eq!(parsed[0].word, "深蓝词库转换器");
    assert_eq!(parsed[0].primary_code().as_deref(), Some("cfy;"));
    assert_eq!(parsed[0].rank, 1);
}

#[test]
fn encoding_detection_and_override() {
    // 无 BOM 的 GBK 文本（sgpy 金样）：自动检测后按 sgpy 解析。
    let importer = text_formats::importer("sgpy").unwrap();
    let parsed = importer
        .import(&golden("sgpy"), &ImportOptions::default())
        .unwrap()
        .entries;
    assert_eq!(parsed.len(), 7);
    assert_eq!(parsed[0].word, "深蓝词库转换器");
    assert_eq!(
        parsed[0].primary_code().as_deref(),
        Some("shen'lan'ci'ku'zhuan'huan'qi")
    );

    // 无 BOM 的 UTF-16LE：零字节分布规则识别。
    let bytes = TextEncoding::Utf16Le.encode("'shen'lan 深蓝\r\n");
    assert_eq!(text_encoding::detect(&bytes), TextEncoding::Utf16Le);
    let parsed = importer
        .import(&bytes, &ImportOptions::default())
        .unwrap()
        .entries;
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].word, "深蓝");

    // 显式编码覆盖检测；未知编码名返回错误。
    let opts = ImportOptions {
        encoding_name: Some("GBK".to_string()),
        ..ImportOptions::default()
    };
    assert_eq!(
        importer
            .import(&golden("sgpy"), &opts)
            .unwrap()
            .entries
            .len(),
        7
    );
    let bad = ImportOptions {
        encoding_name: Some("unknown-enc".to_string()),
        ..ImportOptions::default()
    };
    assert!(importer.import(&golden("sgpy"), &bad).is_err());

    // 导出编码覆盖：qqpy 默认 UTF-16LE BOM，显式指定 UTF-8 后不带 BOM。
    let exporter = text_formats::exporter("qqpy").unwrap();
    let opts = ExportOptions {
        encoding_name: Some("UTF-8".to_string()),
        ..ExportOptions::default()
    };
    let bytes = exporter.export(&baseline_entries(), &opts).unwrap().bytes;
    assert!(!bytes.starts_with(&[0xFF, 0xFE]));
    assert!(String::from_utf8(bytes).unwrap().contains("深蓝词库转换器"));
}

#[test]
fn round_trip_selected_text_formats() {
    let entries = baseline_entries();
    let ids = [
        "qqpy", "fit", "rime", "ggpy", "bdpy", "zgpy", "libpy", "sgpy", "mspy",
    ];
    for id in ids {
        let exporter = text_formats::exporter(id).unwrap();
        let importer = text_formats::importer(id).unwrap();
        let bytes = exporter
            .export(&entries, &ExportOptions::default())
            .unwrap()
            .bytes;
        let parsed = importer
            .import(&bytes, &ImportOptions::default())
            .unwrap()
            .entries;
        // libpy 排除单字、rime 按词频降序重排，故比较排序后的词条/编码集合。
        let mut want: Vec<(&str, Option<String>)> = entries
            .iter()
            .filter(|item| !(id == "libpy" && item.word.chars().count() < 2))
            .map(|item| (item.word.as_str(), item.primary_code()))
            .collect();
        let mut got: Vec<(&str, Option<String>)> = parsed
            .iter()
            .map(|item| (item.word.as_str(), item.primary_code()))
            .collect();
        want.sort();
        got.sort();
        assert_eq!(got, want, "{id} 往返词条与编码");
    }
}

#[test]
fn content_sniff_styles_are_importable() {
    // format-support 规格「文本内容嗅探」的 8 种样式。
    let cases = [
        ("sgpy", "ni'hao 你好"),
        ("fit", "ni'hao,你好"),
        ("qqpy", "ni'hao 你好 123"),
        ("pyjj", "你ni好hao"),
        ("zgpy", "你好\tni'hao\t100"),
        ("ggpy", "你好\t100ni hao"),
        ("bdsj", "你好 ni|hao 100"),
        ("jd", "abcd 你好"),
    ];
    for (id, line) in cases {
        let importer = text_formats::importer(id).unwrap();
        let entries = importer
            .import(line.as_bytes(), &ImportOptions::default())
            .unwrap()
            .entries;
        assert_eq!(entries.len(), 1, "{id} 未解析出嗅探样式的词条");
        assert_eq!(entries[0].word, "你好", "{id} 词条");
        assert!(entries[0].code.is_some(), "{id} 未解析出编码");
    }
}

/// 参考实现行为金样：pyim 带 UTF-8 BOM；bdsje 的 ASCII 编码把汉字替换成 '?'。
const PYIM_BODY: &str = concat!(
    ";; -*- coding: utf-8 -*--\n",
    "shen-lan-ci-ku-zhuan-huan-qi 深蓝词库转换器\n",
    "shen-lan-ci-ku-zhuan-huan 深蓝词库转换\n",
    "shen-lan-ci-ku-zhuan 深蓝词库转\n",
    "shen-lan-ci-ku 深蓝词库\n",
    "shen-lan-ci 深蓝词\n",
    "shen-lan 深蓝\n",
    "shen 深\n",
);
const BDSJE_REFERENCE: &[u8] = b"???????\t55000\r\n??????\t55001\r\n?????\t55002\r\n????\t55003\r\n???\t55004\r\n??\t55005\r\n?\t55006\r\n";

#[test]
fn pyim_bom_yahoo_mixed_newline_bdsje_ascii_replacement() {
    let entries = baseline_entries();
    let mut pyim_want = vec![0xEF, 0xBB, 0xBF];
    pyim_want.extend_from_slice(PYIM_BODY.as_bytes());
    let cases = [("pyim", pyim_want.as_slice()), ("bdsje", BDSJE_REFERENCE)];
    for (id, want) in cases {
        let actual = text_formats::exporter(id)
            .unwrap()
            .export(&entries, &ExportOptions::default())
            .unwrap();
        assert_eq!(actual.bytes, want, "{id} 导出与参考字节不一致");
    }

    // yahoo：UTF-8 BOM，正文（版本行 + 7 词条）CRLF，尾部自动学习库段固定 LF。
    let yahoo = text_formats::exporter("yahoo")
        .unwrap()
        .export(&entries, &ExportOptions::default())
        .unwrap();
    assert!(
        yahoo
            .bytes
            .starts_with(b"\xef\xbb\xbfMJSR version 1.0.0\r\n")
    );
    assert_eq!(yahoo.bytes.windows(2).filter(|w| *w == b"\r\n").count(), 8);
    assert_eq!(yahoo.bytes.len(), 6642);
    assert!(
        yahoo
            .bytes
            .windows(52)
            .any(|w| w == b"\r\n\n# What follows is the Automatic Learning database")
    );
    assert!(!yahoo.bytes[301..].windows(2).any(|w| w == b"\r\n"));
    assert!(yahoo.bytes.ends_with(b"\n</database>\n"));
}

/// 分组格式一行可含多个词条：导出数按实际写出的词条数计，产物字节仍是分组行。
#[test]
fn grouped_exports_count_words_not_lines() {
    let entries = baseline_entries();
    for id in ["erbi", "jdzm", "qqwb", "jd", "xywb", "xiaoxiao"] {
        let actual = text_formats::exporter(id)
            .unwrap()
            .export(&entries, &ExportOptions::default())
            .unwrap();
        assert_eq!(actual.entry_count, 7, "{id} 导出数应为词条数");
    }
    // 分组后行数确实少于词条数，确认统计口径与产物形态不同。
    let erbi = text_formats::exporter("erbi")
        .unwrap()
        .export(&entries, &ExportOptions::default())
        .unwrap();
    assert_eq!(erbi.bytes.iter().filter(|&&b| b == b'\n').count(), 1);
    // 跳过单字词条的格式仍按实际写出的行数计 6。
    for id in ["libpy", "ifly"] {
        let actual = text_formats::exporter(id)
            .unwrap()
            .export(&entries, &ExportOptions::default())
            .unwrap();
        assert_eq!(actual.entry_count, 6, "{id} 导出数");
    }
}

#[test]
fn importers_and_exporters_cover_text_formats() {
    let expected: Vec<&str> = imewl_formats::registry::FORMATS
        .iter()
        .filter(|meta| {
            !meta.is_directory
                && [meta.import, meta.export]
                    .into_iter()
                    .flatten()
                    .any(|info| !info.is_binary)
        })
        .map(|meta| meta.id)
        .chain(std::iter::once("self"))
        .collect();
    let importer_ids: Vec<&str> = text_formats::importers()
        .iter()
        .map(|item| item.id())
        .collect();
    let exporter_ids: Vec<&str> = text_formats::exporters()
        .iter()
        .map(|item| item.id())
        .collect();
    for id in &expected {
        assert!(
            importer_ids.contains(id) || matches!(*id, "dy" | "erbi"),
            "缺少导入器 {id}"
        );
        assert!(
            exporter_ids.contains(id) || matches!(*id, "rimedb" | "emoji"),
            "缺少导出器 {id}"
        );
    }
    assert_eq!(importer_ids.len(), 40);
    assert_eq!(exporter_ids.len(), 40);
}
