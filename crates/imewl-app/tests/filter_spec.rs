// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 过滤条件 DSL 解析场景测试（不改动 `lib.rs`，以 `#[path]` 引入源码模块）。
//!
//! 覆盖过滤条件 DSL 解析与 JSON 失败输出契约的 invalid-filter 错误码。

#[allow(dead_code)]
#[path = "../src/filter_spec.rs"]
mod filter_spec;

use filter_spec::{
    FILTER_LENGTH_MAX, FILTER_RANK_MAX, FILTER_SPEC_USAGE, invalid_filter, parse_filter_spec,
    try_parse_filter_spec,
};
use imewl_core::error::{CliError, ErrorCode, ExitCodes};
use imewl_core::options::FilterConfig;

/// 断言非法条件返回 invalid-filter、退出码 1、无 target 且消息含非法片段。
fn assert_invalid(spec: &str, fragment: &str) -> CliError {
    let error = parse_filter_spec(Some(spec)).unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidFilter);
    assert_eq!(error.code_str(), "invalid-filter");
    assert_eq!(error.exit_code(), ExitCodes::USAGE_ERROR);
    assert_eq!(error.target, None);
    assert!(
        error.message.contains(fragment),
        "消息应包含非法片段 {fragment:?}: {}",
        error.message
    );
    error
}

#[test]
fn empty_spec_disables_filtering() {
    for spec in [None, Some("")] {
        let config = parse_filter_spec(spec).unwrap();
        assert_eq!(config, FilterConfig::default());
        assert!(config.is_noop());
        assert_eq!(try_parse_filter_spec(spec).unwrap(), None);
    }
}

#[test]
fn default_config_keeps_percentage_and_cjk_code_semantics() {
    // 这些字段不由 DSL 设置，语义由 imewl-core 过滤器链实现，解析结果必须保持默认值。
    let config = parse_filter_spec(Some("rm:eng")).unwrap();
    assert_eq!(config.word_rank_percentage, 100);
    assert!(!config.ignore_first_cjk);
    assert!(!config.ignore_no_alphabet_code);
    assert!(!config.no_filter);
    assert!(!config.replace_english);
    assert!(!config.replace_number);
    assert!(!config.replace_space);
    assert!(!config.replace_punctuation);
}

#[test]
fn parses_valid_filter_spec() {
    let config = parse_filter_spec(Some("len:1-100|rank:2-9999|rm:eng|rm:num")).unwrap();
    assert_eq!(config.word_length_from, 1);
    assert_eq!(config.word_length_to, 100);
    assert_eq!(config.word_rank_from, 2);
    assert_eq!(config.word_rank_to, 9999);
    assert!(config.ignore_english);
    assert!(config.ignore_number);
    assert!(!config.ignore_space);
    assert!(!config.ignore_punctuation);
    assert!(!config.is_noop());
}

#[test]
fn parses_single_sided_ranges_with_default_max() {
    let len = parse_filter_spec(Some("len:2")).unwrap();
    assert_eq!(len.word_length_from, 2);
    assert_eq!(len.word_length_to, FILTER_LENGTH_MAX);
    assert_eq!(len.word_length_to, 9999);
    assert_eq!(len.word_rank_from, 1);
    assert_eq!(len.word_rank_to, FILTER_RANK_MAX);

    let rank = parse_filter_spec(Some("rank:5")).unwrap();
    assert_eq!(rank.word_rank_from, 5);
    assert_eq!(rank.word_rank_to, FILTER_RANK_MAX);
    assert_eq!(rank.word_rank_to, 999999);
    assert_eq!(rank.word_length_from, 1);
    assert_eq!(rank.word_length_to, FILTER_LENGTH_MAX);
}

#[test]
fn parses_all_remove_switches() {
    let config = parse_filter_spec(Some("rm:eng|rm:num|rm:space|rm:pun")).unwrap();
    assert!(config.ignore_english);
    assert!(config.ignore_number);
    assert!(config.ignore_space);
    assert!(config.ignore_punctuation);
    let only_pun = try_parse_filter_spec(Some("rm:pun")).unwrap().unwrap();
    assert!(only_pun.ignore_punctuation);
    assert!(!only_pun.ignore_english);
    assert!(!config.is_noop());
}

#[test]
fn later_range_overrides_earlier_one() {
    let config = parse_filter_spec(Some("len:1-100|len:3-8")).unwrap();
    assert_eq!((config.word_length_from, config.word_length_to), (3, 8));
}

#[test]
fn unknown_condition_matches_golden_error_message() {
    let error = assert_invalid("bogus:1", "bogus:1");
    assert_eq!(
        error.message,
        format!("无效的过滤参数: \"bogus:1\"（{FILTER_SPEC_USAGE}）")
    );
    assert_eq!(invalid_filter("bogus:1"), error);
}

#[test]
fn unknown_condition_error_matches_json_golden() {
    let golden_path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/golden/json/error-invalid-filter.json"
    );
    let golden: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(golden_path).unwrap()).unwrap();
    let error = parse_filter_spec(Some("bogus:1")).unwrap_err();
    assert_eq!(golden["schema"], 1);
    assert_eq!(golden["ok"], false);
    assert_eq!(serde_json::to_value(&error).unwrap(), golden["error"]);
}

#[test]
fn invalid_ranges_report_readable_error() {
    for (spec, fragment) in [
        ("len:abc-10", "len:abc-10"),
        ("rank:x-y", "rank:x-y"),
        ("bad:part", "bad:part"),
        ("len:2-", "len:2-"),
        ("len:", "len:"),
        ("rank:", "rank:"),
        ("len:-1", "len:-1"),
        ("rank:1--2", "rank:1--2"),
        ("len:1-2-3", "len:1-2-3"),
        ("len:999999999999999999999", "len:999999999999999999999"),
        ("len:2|", "len:2|"),
        ("|rm:eng", "|rm:eng"),
    ] {
        let error = assert_invalid(spec, fragment);
        assert!(
            error.message.starts_with("无效的过滤参数: "),
            "{}",
            error.message
        );
    }
}

#[test]
fn malformed_range_explains_expected_shape() {
    let error = assert_invalid("len:abc-10", "len:abc-10");
    assert!(error.message.contains("应为 min 或 min-max 形式的数字区间"));
    assert!(error.message.contains("len:abc-10"));
}

#[test]
fn illegal_interval_is_rejected() {
    let error = assert_invalid("len:10-2", "len:10-2");
    assert!(error.message.contains("区间下限不能大于上限"));
    let error = assert_invalid("rank:9-1", "rank:9-1");
    assert!(error.message.contains("区间下限不能大于上限"));
}

#[test]
fn error_stops_at_first_invalid_part() {
    let error = assert_invalid("rm:eng|len:2|bogus:1|len:1-3", "bogus:1");
    assert_eq!(
        error.message,
        format!("无效的过滤参数: \"bogus:1\"（{FILTER_SPEC_USAGE}）")
    );
    assert_eq!(
        try_parse_filter_spec(Some("len:2|nope")).unwrap_err(),
        invalid_filter("nope")
    );
}

#[test]
fn zero_and_equal_bounds_are_valid() {
    let config = parse_filter_spec(Some("len:0|rank:3-3")).unwrap();
    assert_eq!((config.word_length_from, config.word_length_to), (0, 9999));
    assert_eq!((config.word_rank_from, config.word_rank_to), (3, 3));
}
