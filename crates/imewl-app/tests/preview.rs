// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 预览服务单元测试（不改动 `lib.rs`，以 `#[path]` 引入源码模块）。

#[allow(dead_code)]
#[path = "../src/preview.rs"]
mod preview;

use preview::{
    DEFAULT_FILE_STEM, PREVIEW_EDGE_CHARS, PREVIEW_ELLIPSIS, PREVIEW_HINT,
    PREVIEW_TRUNCATE_THRESHOLD, Preview, PreviewService, suggested_file_name, truncate_text,
};

#[test]
fn short_text_is_not_truncated() {
    let p = truncate_text("深蓝词库转换\nabc", true);
    assert!(!p.truncated);
    assert_eq!(p.total_chars, 10);
    assert_eq!(p.text, "深蓝词库转换\nabc");
}

#[test]
fn exactly_threshold_is_not_truncated() {
    let text = "a".repeat(PREVIEW_TRUNCATE_THRESHOLD);
    let p = truncate_text(&text, true);
    assert!(!p.truncated);
    assert_eq!(p.text.len(), PREVIEW_TRUNCATE_THRESHOLD);
}

#[test]
fn show_less_disabled_keeps_full_text() {
    let text = "b".repeat(PREVIEW_TRUNCATE_THRESHOLD + 1);
    let p = truncate_text(&text, false);
    assert!(!p.truncated);
    assert_eq!(p.text, text);
}

#[test]
fn show_less_keeps_head_and_tail_with_ellipsis() {
    let head = "H".repeat(PREVIEW_EDGE_CHARS);
    let middle = "M".repeat(50_000);
    let tail = "T".repeat(PREVIEW_EDGE_CHARS);
    let text = format!("{head}{middle}{tail}");
    let p = truncate_text(&text, true);

    assert!(p.truncated);
    assert_eq!(p.total_chars, 250_000);
    let expected = format!("{PREVIEW_HINT}{head}{PREVIEW_ELLIPSIS}{tail}");
    assert_eq!(p.text, expected);
    assert!(p.text.starts_with(PREVIEW_HINT));
    assert!(p.text.contains(PREVIEW_ELLIPSIS));
    assert!(!p.text.contains('M'));
}

#[test]
fn truncation_respects_multibyte_char_boundaries() {
    let head = "中".repeat(PREVIEW_EDGE_CHARS);
    let middle = "间".repeat(20_000);
    let tail = "末".repeat(PREVIEW_EDGE_CHARS);
    let p = truncate_text(&format!("{head}{middle}{tail}"), true);

    assert!(p.truncated);
    assert_eq!(
        p.text,
        format!("{PREVIEW_HINT}{head}{PREVIEW_ELLIPSIS}{tail}")
    );
    assert_eq!(
        p.text.chars().count(),
        PREVIEW_HINT.chars().count()
            + PREVIEW_EDGE_CHARS
            + PREVIEW_ELLIPSIS.chars().count()
            + PREVIEW_EDGE_CHARS
    );
}

#[test]
fn binary_preview_shows_summary_not_raw_bytes() {
    let service = PreviewService::new();
    let p = service.preview_binary(1234, 65_536);
    match &p {
        Preview::Binary(b) => {
            assert_eq!(b.entry_count, 1234);
            assert_eq!(b.byte_count, 65_536);
        }
        Preview::Text(_) => panic!("二进制结果应为摘要预览"),
    }
    let text = p.display_text();
    assert!(text.contains("1234"));
    assert!(text.contains("65536"));
    assert!(text.contains("二进制"));
    assert!(!text.contains('\u{FFFD}'));
}

#[test]
fn text_preview_display_text() {
    let p = PreviewService::new().preview_text("abc", false);
    assert_eq!(p.display_text(), "abc");
}

#[test]
fn suggested_name_uses_export_extension() {
    assert_eq!(suggested_file_name(Some("txt"), None), "转换结果.txt");
    assert_eq!(suggested_file_name(Some(".txt"), None), "转换结果.txt");
    assert_eq!(suggested_file_name(None, None), DEFAULT_FILE_STEM);
    assert_eq!(suggested_file_name(Some(""), None), DEFAULT_FILE_STEM);
}

#[test]
fn fixed_default_name_wins() {
    let service = PreviewService::new();
    assert_eq!(
        service.suggested_file_name(Some("yaml"), Some("rime.dict.yaml")),
        "rime.dict.yaml"
    );
    assert_eq!(
        service.suggested_file_name(Some("yaml"), Some("")),
        "转换结果.yaml"
    );
}
