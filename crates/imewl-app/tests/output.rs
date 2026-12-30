// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 任务 5.3 契约测试：输出写入器与任务 1.3 金样逐字段/逐字节比对。
//!
//! `lib.rs` 由主线程统一接线，故用 `#[path]` 直接引入源码模块。

#[allow(dead_code)]
#[path = "../src/output.rs"]
mod output;

use std::str::FromStr;

use imewl_core::error::{CliError, ConversionError, ErrorCode, ExitCodes};
use imewl_core::request::{ConversionResult, OutputInfo};
use output::{
    HELP_HINT, LEGACY_MIGRATION_TEXT, OutputWriter, SCHEMA_VERSION, human_conversion_errors,
    human_error, json_failure, json_formats, json_success, list_formats_text, success_summary,
};

fn golden(relative: &str) -> String {
    let path = format!(
        "{}/../../tests/golden/{}",
        env!("CARGO_MANIFEST_DIR"),
        relative
    );
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("读取金样 {relative} 失败: {e}"))
}

fn golden_json(relative: &str) -> serde_json::Value {
    serde_json::from_str(&golden(relative)).expect("金样必须是合法 JSON")
}

fn golden_result(relative: &str) -> ConversionResult {
    serde_json::from_value(golden_json(relative)["result"].clone())
        .expect("金样 result 必须可反序列化为 ConversionResult")
}

fn golden_error(relative: &str) -> CliError {
    serde_json::from_value(golden_json(relative)["error"].clone())
        .expect("金样 error 必须可反序列化为 CliError")
}

/// `serde_json::Value` 的 Map 按字典序存放，字段顺序只能从原始文本断言。
fn assert_key_order(text: &str, keys: &[&str]) {
    let mut cursor = 0;
    for key in keys {
        let marker = format!("\"{key}\":");
        let at = text[cursor..]
            .find(&marker)
            .unwrap_or_else(|| panic!("文本中缺少字段 {key}"))
            + cursor;
        cursor = at + marker.len();
    }
}

// ------------------------------------------------------------ JSON 成功输出

#[test]
fn json_success_matches_golden_byte_for_byte() {
    for file in ["json/success.json", "json/success-partial.json"] {
        let expected = golden(file);
        assert_eq!(json_success(&golden_result(file)), expected, "{file}");
    }
}

#[test]
fn json_success_normalizes_output_path_without_touching_other_fields() {
    // 金样 README：`outputs[].path` 是采集时 /tmp 绝对路径，消费方按自己的输出路径替换。
    let file = "json/success.json";
    let original = golden(file);
    let normalized = original.replace("/tmp/golden-collect/out-sgpy.txt", "out/result.txt");
    assert_ne!(original, normalized);

    let mut result = golden_result(file);
    result.outputs[0].path = "out/result.txt".to_string();
    assert_eq!(json_success(&result), normalized);

    // 归一化后仍是 schema=1、ok=true 且字段顺序不变
    let value: serde_json::Value = serde_json::from_str(&normalized).unwrap();
    assert_eq!(value["schema"], SCHEMA_VERSION);
    assert_eq!(value["ok"], true);
    assert_key_order(&normalized, &["schema", "ok", "result"]);
    assert_key_order(
        &normalized,
        &["imported", "exported", "filtered", "outputs", "errors"],
    );
    assert_key_order(&normalized, &["path", "entries"]);
}

#[test]
fn json_success_is_pretty_two_space_and_keeps_non_ascii_unescaped() {
    let mut result = ConversionResult {
        imported_count: 7,
        exported_count: 7,
        ..Default::default()
    };
    result.outputs.push(OutputInfo {
        path: "中文路径.txt".to_string(),
        entries: 7,
    });
    let text = json_success(&result);
    assert!(text.ends_with('\n'));
    assert!(text.contains("  \"schema\": 1,\n"));
    assert!(text.contains("      \"path\": \"中文路径.txt\","));
    assert!(!text.contains("\\u"));
    assert!(serde_json::from_str::<serde_json::Value>(&text).is_ok());
}

#[test]
fn json_success_omits_null_exception_type() {
    let mut result = ConversionResult::default();
    result
        .errors
        .push(ConversionError::new("bad.bin", "无法读取"));
    let text = json_success(&result);
    assert!(!text.contains("exceptionType"));
    assert_key_order(&text, &["file", "message"]);
}

// ------------------------------------------------------------ JSON 失败输出

const ERROR_GOLDENS: &[(&str, ErrorCode, i32)] = &[
    (
        "json/error-missing-option.json",
        ErrorCode::MissingOption,
        1,
    ),
    (
        "json/error-unknown-format.json",
        ErrorCode::UnknownFormat,
        1,
    ),
    (
        "json/error-invalid-filter.json",
        ErrorCode::InvalidFilter,
        1,
    ),
    ("json/error-invalid-spec.json", ErrorCode::InvalidSpec, 1),
    ("json/error-invalid-rank.json", ErrorCode::InvalidRank, 1),
    (
        "json/error-invalid-shuangpin.json",
        ErrorCode::InvalidShuangpin,
        1,
    ),
    (
        "json/error-input-not-found.json",
        ErrorCode::InputNotFound,
        2,
    ),
    (
        "json/error-conversion-failed.json",
        ErrorCode::ConversionFailed,
        2,
    ),
    (
        "json/error-internal-error.json",
        ErrorCode::InternalError,
        4,
    ),
];

#[test]
fn json_failure_matches_all_nine_golden_error_objects_byte_for_byte() {
    assert_eq!(ERROR_GOLDENS.len(), ErrorCode::ALL.len());
    for (file, code, exit_code) in ERROR_GOLDENS {
        let error = golden_error(file);
        assert_eq!(error.code, *code, "{file}");
        assert_eq!(ErrorCode::from_str(code.as_str()).unwrap(), *code);
        assert_eq!(error.exit_code(), *exit_code, "{file}");
        assert_eq!(code.exit_code(), *exit_code, "{file}");

        let text = json_failure(&error);
        assert_eq!(text, golden(file), "{file}");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&text).unwrap()["error"]["code"],
            code.as_str()
        );
    }
    assert_eq!(ExitCodes::SUCCESS, 0);
    assert_eq!(ExitCodes::PARTIAL_SUCCESS, 3);
}

#[test]
fn json_failure_omits_target_only_when_absent() {
    let without = CliError::new(ErrorCode::ConversionFailed, "目录型格式不支持逐文件模式");
    let text = json_failure(&without);
    assert!(!text.contains("target"));
    assert_eq!(text, golden("json/error-conversion-failed.json"));

    let with = CliError::with_target(
        ErrorCode::InvalidRank,
        "--rank-generator",
        "无效的词频生成器",
    );
    assert_key_order(&json_failure(&with), &["code", "target", "message"]);
}

// ------------------------------------------------------------ 格式清单

#[test]
fn json_formats_matches_golden_byte_for_byte() {
    let text = json_formats();
    assert_eq!(text, golden("formats/list-formats.json"));

    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["schema"], SCHEMA_VERSION);
    assert_eq!(value["ok"], true);
    assert_key_order(&text, &["schema", "ok", "importFormats", "exportFormats"]);
    assert_eq!(value["importFormats"].as_array().unwrap().len(), 56);
    assert_eq!(value["exportFormats"].as_array().unwrap().len(), 49);
    for entry in value["importFormats"]
        .as_array()
        .unwrap()
        .iter()
        .chain(value["exportFormats"].as_array().unwrap())
    {
        assert_eq!(entry.as_object().unwrap().len(), 5);
        assert!(!entry.as_object().unwrap().contains_key("sortOrder"));
    }
    assert_key_order(
        &text,
        &["id", "name", "isBinary", "extension", "isDirectory"],
    );
    assert!(!text.contains("\\u")); // 非 ASCII 不转义
}

#[test]
fn list_formats_text_matches_golden_byte_for_byte() {
    let text = list_formats_text();
    assert_eq!(text, golden("formats/list-formats.txt"));
    assert_eq!(text.lines().count(), 108); // 1 + 56 + 1 + 1 + 49
    assert!(text.starts_with("支持的输入格式：\n  sgpy            搜狗拼音txt\n"));
    assert!(text.contains("\n\n支持的输出格式：\n"));
}

#[test]
fn json_and_human_format_lists_share_sort_order() {
    let value: serde_json::Value = serde_json::from_str(&json_formats()).unwrap();
    let ids = |key: &str| -> Vec<&str> {
        value[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["id"].as_str().unwrap())
            .collect()
    };
    let human_text = list_formats_text();
    let human: Vec<&str> = human_text
        .lines()
        .filter(|line| line.starts_with("  "))
        .map(|line| line.split_whitespace().next().unwrap())
        .collect();
    let mut json_ids = ids("importFormats");
    json_ids.extend(ids("exportFormats"));
    assert_eq!(human, json_ids);
}

// ------------------------------------------------------------ 人类可读文案

#[test]
fn success_summary_matches_golden() {
    let result = golden_result("json/success.json");
    assert_eq!(success_summary(&result), golden("cli/success-summary.txt"));
    assert_eq!(
        success_summary(&result),
        "转换完成: 导入 7 条, 过滤 0 条, 导出 7 条\n"
    );
}

#[test]
fn human_error_matches_golden_stderr() {
    // 两个错误文案与 JSON 金样同消息
    for (json_file, stderr_file) in [
        (
            "json/error-missing-option.json",
            "cli/error-missing-option.stderr.txt",
        ),
        (
            "json/error-unknown-format.json",
            "cli/error-unknown-format.stderr.txt",
        ),
    ] {
        assert_eq!(human_error(&golden_error(json_file)), golden(stderr_file));
    }
    // 第三个人读金样使用不同的绝对路径
    let stderr = golden("cli/error-input-not-found.stderr.txt");
    let message = stderr
        .lines()
        .next()
        .unwrap()
        .strip_prefix("错误: ")
        .unwrap();
    let error = CliError::new(ErrorCode::InputNotFound, message);
    assert_eq!(human_error(&error), stderr);
    assert!(stderr.ends_with(&format!("{HELP_HINT}\n")));
}

#[test]
fn legacy_migration_text_matches_golden_byte_for_byte() {
    assert_eq!(LEGACY_MIGRATION_TEXT, golden("cli/legacy-migration.txt"));
    assert!(
        LEGACY_MIGRATION_TEXT.contains("-i:<format>  →  --input-format <format>  或  -i <format>")
    );
    assert!(LEGACY_MIGRATION_TEXT.contains("MIGRATION.md"));
}

#[test]
fn human_conversion_errors_report_each_file_and_help_hint() {
    let mut result = golden_result("json/success-partial.json");
    let text = human_conversion_errors(&result.errors);
    assert_eq!(text.lines().count(), 2);
    assert!(text.contains("错误: 处理 /tmp/golden-collect/garbage.bin 失败: Unable to read beyond the end of the stream."));
    assert!(text.ends_with(&format!("{HELP_HINT}\n")));
    assert_eq!(result.exit_code(), ExitCodes::PARTIAL_SUCCESS);

    result.errors.clear();
    assert_eq!(human_conversion_errors(&result.errors), "");
}

// ------------------------------------------------------------ 写入器分流

#[test]
fn json_writer_routes_everything_to_stdout_and_never_emits_progress() {
    let mut writer = OutputWriter::with_writers(true, Vec::new(), Vec::new());
    assert!(writer.is_json());
    writer
        .write_success(&golden_result("json/success.json"))
        .unwrap();
    let (out, err) = writer.into_inner();
    assert_eq!(String::from_utf8(out).unwrap(), golden("json/success.json"));
    assert!(err.is_empty(), "--json 默认不输出进度");

    let mut writer = OutputWriter::with_writers(true, Vec::new(), Vec::new());
    writer
        .write_error(&golden_error("json/error-invalid-rank.json"))
        .unwrap();
    let (out, err) = writer.into_inner();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        golden("json/error-invalid-rank.json")
    );
    assert!(err.is_empty());

    let mut writer = OutputWriter::with_writers(true, Vec::new(), Vec::new());
    writer.write_list_formats().unwrap();
    let (out, err) = writer.into_inner();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        golden("formats/list-formats.json")
    );
    assert!(err.is_empty());
}

#[test]
fn human_writer_splits_stdout_summary_and_stderr_errors() {
    let mut writer = OutputWriter::with_writers(false, Vec::new(), Vec::new());
    assert!(!writer.is_json());
    writer
        .write_success(&golden_result("json/success.json"))
        .unwrap();
    writer
        .write_error(&golden_error("json/error-unknown-format.json"))
        .unwrap();
    writer.write_list_formats().unwrap();
    let (out, err) = writer.into_inner();
    let out = String::from_utf8(out).unwrap();
    let err = String::from_utf8(err).unwrap();
    assert_eq!(
        out,
        format!(
            "{}{}",
            golden("cli/success-summary.txt"),
            golden("formats/list-formats.txt")
        )
    );
    assert_eq!(err, golden("cli/error-unknown-format.stderr.txt"));
}

#[test]
fn human_writer_reports_partial_errors_on_stderr() {
    let mut writer = OutputWriter::with_writers(false, Vec::new(), Vec::new());
    writer
        .write_success(&golden_result("json/success-partial.json"))
        .unwrap();
    let (out, err) = writer.into_inner();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "转换完成: 导入 3563 条, 过滤 0 条, 导出 3563 条\n"
    );
    assert_eq!(
        String::from_utf8(err).unwrap(),
        human_conversion_errors(&golden_result("json/success-partial.json").errors)
    );
}

#[test]
fn legacy_migration_goes_to_stdout_only() {
    for json in [false, true] {
        let mut writer = OutputWriter::with_writers(json, Vec::new(), Vec::new());
        writer.write_legacy_migration().unwrap();
        let (out, err) = writer.into_inner();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            golden("cli/legacy-migration.txt")
        );
        assert!(err.is_empty());
    }
}
