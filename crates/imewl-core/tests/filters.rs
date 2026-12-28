// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 任务 3.3 契约测试：FilterConfig 全量语义、9 个模块装配、FilterPipeline 执行顺序。
//!
//! `lib.rs` 由主线程统一接线，故用 `#[path]` 直接引入源文件；模块名与接线名一致，
//! 源文件内部的 `crate::xxx` 引用在测试 crate 与 lib crate 中均可解析。

#[path = "../src/filters.rs"]
mod filters;
#[allow(dead_code)]
#[path = "../src/model.rs"]
mod model;
#[allow(dead_code)]
#[path = "../src/options.rs"]
mod options;

use crate::filters::{
    FilterPipeline, default_module_names, filter_entries, has_only_lowercase_alphabet_code,
    is_cjk_first_char, rank_percentage_keep,
};
use crate::model::{WordCode, WordEntry};
use crate::options::FilterConfig;

fn entry(word: &str) -> WordEntry {
    WordEntry::new(word)
}

fn config(f: impl FnOnce(&mut FilterConfig)) -> FilterConfig {
    let mut c = FilterConfig::default();
    f(&mut c);
    c
}

fn words(entries: &[WordEntry]) -> Vec<&str> {
    entries.iter().map(|e| e.word.as_str()).collect()
}

struct Case {
    name: &'static str,
    config: FilterConfig,
    entries: Vec<WordEntry>,
    expected: Vec<&'static str>,
}

/// 规格场景表驱动：每条 Case 断言 `FilterPipeline::new(config).apply(entries)` 的词条文本序列。
fn run_cases(cases: &[Case]) {
    for case in cases {
        let config = case.config.clone();
        let got = FilterPipeline::new(&config).apply(case.entries.clone());
        assert_eq!(
            words(&got),
            case.expected,
            "场景「{}」失败：config={:?}",
            case.name,
            config
        );
    }
}

fn scenarios() -> Vec<Case> {
    vec![
        // Requirement: FilterConfig 移除类过滤
        Case {
            name: "移除含英文、数字与空格的词条",
            config: config(|c| {
                c.ignore_english = true;
                c.ignore_number = true;
                c.ignore_space = true;
            }),
            entries: vec!["abc", "你好1", "你 好", "中国"]
                .into_iter()
                .map(entry)
                .collect(),
            expected: vec!["中国"],
        },
        Case {
            name: "移除含中文或英文标点的词条",
            config: config(|c| c.ignore_punctuation = true),
            entries: vec!["你好，世界", "你好。", "hi!", "wait...", "--", "中国"]
                .into_iter()
                .map(entry)
                .collect(),
            expected: vec!["中国"],
        },
        Case {
            name: "首字符非 CJK 过滤，扩展 B 区汉字仍算 CJK",
            config: config(|c| c.ignore_first_cjk = true),
            entries: vec![
                "abc",
                "!中国",
                "中国",
                "\u{20000}字",
                "\u{3400}字",
                "\u{2e80}部首",
            ]
            .into_iter()
            .map(entry)
            .collect(),
            expected: vec!["中国", "\u{20000}字", "\u{3400}字", "\u{2e80}部首"],
        },
        Case {
            name: "编码含大写字母/数字/标点时移除，全小写字母或无编码保留",
            config: config(|c| c.ignore_no_alphabet_code = true),
            entries: vec![
                entry("小写码").with_code(WordCode::from_single(["ni", "hao"])),
                entry("大写码").with_code(WordCode::from_single(["ni", "HAO"])),
                entry("数字码").with_code(WordCode::from_single(["ni3"])),
                entry("标点码").with_code(WordCode::from_single(["ni'"])),
                entry("无码"),
                entry("空码").with_code(WordCode::new(vec![])),
            ],
            expected: vec!["小写码", "无码", "空码"],
        },
        Case {
            name: "NoFilter 关闭所有过滤器与替换变换",
            config: config(|c| {
                c.no_filter = true;
                c.ignore_english = true;
                c.ignore_number = true;
                c.ignore_space = true;
                c.ignore_first_cjk = true;
                c.replace_english = true;
                c.replace_number = true;
                c.replace_space = true;
                c.replace_punctuation = true;
                c.word_rank_percentage = 30;
            }),
            entries: vec!["abc", "你好1", "中国", "你 好"]
                .into_iter()
                .map(entry)
                .collect(),
            expected: vec!["abc", "你好1", "中国", "你 好"],
        },
        Case {
            name: "长度与词频区间过滤（字符数/rank 口径）",
            config: config(|c| {
                c.word_length_from = 2;
                c.word_length_to = 3;
                c.word_rank_from = 10;
                c.word_rank_to = 100;
            }),
            entries: vec![
                entry("中").with_rank(50),
                entry("中国").with_rank(50),
                entry("中国人民").with_rank(50),
                entry("你好").with_rank(5),
                entry("世界").with_rank(200),
                entry("\u{20000}字").with_rank(50),
            ],
            expected: vec!["中国", "\u{20000}字"],
        },
        Case {
            name: "空格过滤仅针对半角空格，替换变换移除所有空白",
            config: config(|c| c.ignore_space = true),
            entries: vec!["中国", "你\u{3000}好", "你 好"]
                .into_iter()
                .map(entry)
                .collect(),
            expected: vec!["中国", "你\u{3000}好"],
        },
        // Requirement: FilterConfig 替换类变换
        Case {
            name: "替换移除英文与数字",
            config: config(|c| {
                c.replace_english = true;
                c.replace_number = true;
            }),
            entries: vec![entry("你好abc123"), entry("中国")],
            expected: vec!["你好", "中国"],
        },
        Case {
            name: "替换后为空则丢弃",
            config: config(|c| c.replace_english = true),
            entries: vec![entry("abc"), entry("中国"), entry("123")],
            expected: vec!["中国", "123"],
        },
        Case {
            name: "按顺序应用全部替换变换（空白、中英文标点、数字、英文）",
            config: config(|c| {
                c.replace_space = true;
                c.replace_punctuation = true;
                c.replace_number = true;
                c.replace_english = true;
            }),
            entries: vec![entry(" 你\u{3000}好，abc!12 "), entry("中国")],
            expected: vec!["你好", "中国"],
        },
        // Requirement: 过滤器执行顺序与批量过滤
        Case {
            name: "10 条词频各异、percentage=30 保留词频最高 3 条",
            config: config(|c| c.word_rank_percentage = 30),
            entries: (0..10)
                .map(|i| entry(&format!("词{i}")).with_rank(i * 7 + 1))
                .collect(),
            expected: vec!["词9", "词8", "词7"],
        },
        Case {
            name: "百分比向下取整且 100 不过滤",
            config: config(|c| c.word_rank_percentage = 35),
            entries: (0..10)
                .map(|i| entry(&format!("词{i}")).with_rank(i))
                .collect(),
            expected: vec!["词9", "词8", "词7"],
        },
        Case {
            name: "percentage=100 不启用批量过滤",
            config: config(|c| c.word_rank_percentage = 100),
            entries: vec!["a", "b", "c"].into_iter().map(entry).collect(),
            expected: vec!["a", "b", "c"],
        },
        Case {
            name: "执行顺序：单条过滤 → 替换变换 → 批量过滤",
            config: config(|c| {
                c.ignore_space = true;
                c.replace_english = true;
                c.word_rank_percentage = 50;
            }),
            entries: vec![
                entry("你 好").with_rank(100),
                entry("abc中").with_rank(90),
                entry("中国").with_rank(80),
                entry("日本").with_rank(70),
            ],
            expected: vec!["中"],
        },
    ]
}

#[test]
fn scenario_table() {
    run_cases(&scenarios());
}

#[test]
fn convenience_entry_matches_pipeline() {
    let config = config(|c| {
        c.replace_english = true;
        c.ignore_number = true;
    });
    let entries = vec![entry("abc中国"), entry("你好1"), entry("中国")];
    assert_eq!(
        words(&filter_entries(&config, entries.clone())),
        words(&FilterPipeline::new(&config).apply(entries))
    );
}

#[test]
fn replace_transform_keeps_code_rank_and_code_type() {
    use crate::model::CodeType;

    let config = config(|c| {
        c.replace_english = true;
        c.replace_number = true;
    });
    let source = entry("你好abc123")
        .with_rank(42)
        .with_code(WordCode::from_single(["ni", "hao"]))
        .with_code_type(CodeType::Wubi86);
    let result = FilterPipeline::new(&config).apply(vec![source.clone()]);

    assert_eq!(result.len(), 1);
    assert_eq!(result[0].word, "你好");
    assert_eq!(result[0].rank, source.rank);
    assert_eq!(result[0].code, source.code);
    assert_eq!(result[0].code_type, source.code_type);
    assert_eq!(result[0].is_english, source.is_english);
}

#[test]
fn nine_modules_registered_in_order() {
    assert_eq!(
        default_module_names(),
        vec![
            "English",
            "FirstCjk",
            "Length",
            "Rank",
            "Space",
            "Punctuation",
            "Number",
            "AlphabetCode",
            "RankPercentage",
        ]
    );
}

#[test]
fn noop_config_builds_noop_pipeline() {
    assert!(FilterPipeline::new(&FilterConfig::default()).is_noop());
    assert!(FilterPipeline::new(&config(|c| c.no_filter = true)).is_noop());
    assert!(!FilterPipeline::new(&config(|c| c.ignore_english = true)).is_noop());
}

#[test]
fn helper_rules_are_reusable() {
    assert!(is_cjk_first_char("中国"));
    assert!(is_cjk_first_char("\u{20000}字"));
    assert!(!is_cjk_first_char("abc"));
    assert!(!is_cjk_first_char(""));

    let lower = entry("中国").with_code(WordCode::from_single(["ni", "hao"]));
    let upper = entry("中国").with_code(WordCode::from_single(["NI"]));
    assert!(has_only_lowercase_alphabet_code(&lower));
    assert!(!has_only_lowercase_alphabet_code(&upper));
    assert!(has_only_lowercase_alphabet_code(&entry("无码")));

    let entries: Vec<WordEntry> = (0..5)
        .map(|i| entry(&format!("词{i}")).with_rank(i))
        .collect();
    assert_eq!(
        words(&rank_percentage_keep(entries.clone(), 40)),
        vec!["词4", "词3"]
    );
    assert_eq!(
        words(&rank_percentage_keep(entries.clone(), 100)),
        words(&entries)
    );
    // 稳定排序：词频相同者保持原顺序。
    let tied = vec![
        entry("甲").with_rank(5),
        entry("乙").with_rank(5),
        entry("丙").with_rank(1),
    ];
    assert_eq!(words(&rank_percentage_keep(tied, 80)), vec!["甲", "乙"]);
}
