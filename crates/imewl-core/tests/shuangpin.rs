// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 双拼方案表 / 别名解析 / 冲突校验 / 替换器的规格场景与金样对齐测试。

use imewl_codedata::shuangpin;
use imewl_core::error::{ErrorCode, ExitCodes};
use imewl_core::model::{CodeType, WordCode, WordEntry};
use imewl_core::shuangpin::{
    SHUANGPIN_ALIASES, SHUANGPIN_USAGE, ShuangpinConverter, parse_shuangpin, replace_code,
    resolve_scheme, validate_code_type,
};

const INPUT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/golden/shuangpin/input.txt"
));

/// 9 个方案输出 + 全拼金样。
const SCHEME_GOLDENS: [(&str, &str); 10] = [
    (
        "full",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/golden/shuangpin/full.txt"
        )),
    ),
    (
        "xiaohe",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/golden/shuangpin/xiaohe.txt"
        )),
    ),
    (
        "ziranma",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/golden/shuangpin/ziranma.txt"
        )),
    ),
    (
        "microsoft",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/golden/shuangpin/microsoft.txt"
        )),
    ),
    (
        "abc",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/golden/shuangpin/abc.txt"
        )),
    ),
    (
        "ziguang",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/golden/shuangpin/ziguang.txt"
        )),
    ),
    (
        "pyjj",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/golden/shuangpin/pyjj.txt"
        )),
    ),
    (
        "xingkong",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/golden/shuangpin/xingkong.txt"
        )),
    ),
    (
        "daniu",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/golden/shuangpin/daniu.txt"
        )),
    ),
    (
        "xiaolang",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/golden/shuangpin/xiaolang.txt"
        )),
    ),
];

/// 3 个规范样例（导出文本以 `'` 连接分段编码）。
const CANONICAL_GOLDENS: [(&str, &str); 3] = [
    (
        "xiaohe",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/golden/shuangpin/canonical-xiaohe.txt"
        )),
    ),
    (
        "ziranma",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/golden/shuangpin/canonical-ziranma.txt"
        )),
    ),
    (
        "abc",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/golden/shuangpin/canonical-abc.txt"
        )),
    ),
];

/// 「深蓝词库转换器」逐字全拼，金样各行是其前缀。
const SYLLABLES: [&str; 7] = ["shen", "lan", "ci", "ku", "zhuan", "huan", "qi"];

/// 金样行形如 `词条,编码,词频`。
fn parse_golden_line(line: &str) -> (&str, &str, &str) {
    let mut parts = line.trim().splitn(3, ',');
    (
        parts.next().unwrap(),
        parts.next().unwrap(),
        parts.next().unwrap(),
    )
}

fn entry_with_syllables<'a>(
    word: &str,
    syllables: impl IntoIterator<Item = &'a str>,
    rank: i32,
) -> WordEntry {
    WordEntry::new(word)
        .with_rank(rank)
        .with_code(WordCode::from_single(syllables))
}

fn table_primary_code(scheme: &str, syllables: &[&str]) -> String {
    syllables
        .iter()
        .map(|syllable| shuangpin().code(scheme, syllable).unwrap())
        .collect::<Vec<_>>()
        .join("'")
}

// ---------------------------------------------------------------- 方案表

#[test]
fn scheme_table_and_alias_whitelist_are_consistent() {
    assert_eq!(shuangpin().schemes().len(), 9);
    assert_eq!(shuangpin().schemes().first(), Some(&"小鹤双拼"));
    assert_eq!(shuangpin().schemes().last(), Some(&"小浪双拼"));

    for (alias, name) in SHUANGPIN_ALIASES {
        if name.is_empty() {
            continue;
        }
        assert!(
            shuangpin().schemes().contains(&name),
            "别名 {alias} 指向未知方案 {name}"
        );
        let mapping = shuangpin().mapping(name).unwrap();
        assert_eq!(mapping.len(), shuangpin().len(), "方案 {name} 映射不完整");
        for syllable in shuangpin().syllables() {
            assert!(
                mapping.contains_key(syllable),
                "方案 {name} 缺少 {syllable}"
            );
        }
    }
    // 9 个中文表头名全部可被解析。
    for &name in shuangpin().schemes() {
        assert_eq!(resolve_scheme(Some(name)).unwrap(), Some(name));
    }
}

// ---------------------------------------------------------------- 别名解析

#[test]
fn aliases_and_chinese_header_names_resolve() {
    let cases: [(&str, Option<&str>); 15] = [
        ("full", None),
        ("quanpin", None),
        ("全拼", None),
        ("xiaohe", Some("小鹤双拼")),
        ("小鹤", Some("小鹤双拼")),
        ("ziranma", Some("自然码")),
        ("microsoft", Some("微软双拼")),
        ("ms", Some("微软双拼")),
        ("abc", Some("智能ABC")),
        ("zhinengabc", Some("智能ABC")),
        ("ziguang", Some("紫光拼音")),
        ("pyjj", Some("拼音加加")),
        ("xingkong", Some("星空键道")),
        ("daniu", Some("大牛双拼")),
        ("xiaolang", Some("小浪双拼")),
    ];
    for (alias, expected) in cases {
        assert_eq!(resolve_scheme(Some(alias)).unwrap(), expected, "{alias}");
    }
    assert_eq!(resolve_scheme(None).unwrap(), None);
    assert_eq!(resolve_scheme(Some("  ")).unwrap(), None);
    assert_eq!(resolve_scheme(Some(" XIAOHE ")).unwrap(), Some("小鹤双拼"));
}

#[test]
fn unknown_scheme_reports_invalid_shuangpin() {
    let err = resolve_scheme(Some("nosuch")).unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidShuangpin);
    assert_eq!(err.target.as_deref(), Some("--shuangpin"));
    assert_eq!(err.exit_code(), ExitCodes::USAGE_ERROR);
    assert_eq!(
        err.message,
        format!("未知双拼方案: \"nosuch\"（可用: {SHUANGPIN_USAGE}）")
    );
    assert_eq!(
        parse_shuangpin(Some("nosuch"), CodeType::Pinyin)
            .unwrap_err()
            .code,
        ErrorCode::InvalidShuangpin
    );
}

// ---------------------------------------------------------------- 冲突校验

#[test]
fn non_pinyin_code_type_conflicts_with_shuangpin() {
    for code_type in [
        CodeType::Wubi86,
        CodeType::Wubi98,
        CodeType::Zhengma,
        CodeType::Cangjie5,
        CodeType::Zhuyin,
        CodeType::UserDefine,
        CodeType::English,
        CodeType::Shuangpin,
        CodeType::TerraPinyin,
        CodeType::WanxiangPinyin,
    ] {
        let err = validate_code_type(Some("小鹤双拼"), code_type).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidSpec, "{code_type:?}");
        assert_eq!(err.exit_code(), ExitCodes::USAGE_ERROR);
        assert!(err.message.contains("--shuangpin 仅适用于拼音编码"));
        assert!(err.message.contains(&format!("{code_type:?}")));
    }
    for code_type in [CodeType::Pinyin, CodeType::NoCode] {
        assert!(validate_code_type(Some("小鹤双拼"), code_type).is_ok());
    }
    // 未指定方案（含 full）不触发冲突。
    assert!(validate_code_type(None, CodeType::Wubi86).is_ok());
    assert!(validate_code_type(None, CodeType::TerraPinyin).is_ok());
    assert!(validate_code_type(None, CodeType::WanxiangPinyin).is_ok());
    assert_eq!(
        ShuangpinConverter::new(Some("xiaohe"), CodeType::Wubi86)
            .unwrap_err()
            .code,
        ErrorCode::InvalidSpec
    );
    assert_eq!(
        ShuangpinConverter::new(Some("xiaohe"), CodeType::WanxiangPinyin)
            .unwrap_err()
            .code,
        ErrorCode::InvalidSpec
    );
}

#[test]
fn parse_shuangpin_resolves_then_validates() {
    assert_eq!(
        parse_shuangpin(Some("xiaohe"), CodeType::Pinyin).unwrap(),
        Some("小鹤双拼")
    );
    assert_eq!(
        parse_shuangpin(Some("FULL"), CodeType::Pinyin).unwrap(),
        None
    );
    assert_eq!(
        parse_shuangpin(Some("quanpin"), CodeType::Wubi86).unwrap(),
        None
    );
    assert_eq!(
        parse_shuangpin(Some("xiaohe"), CodeType::Wubi86)
            .unwrap_err()
            .code,
        ErrorCode::InvalidSpec
    );
    // 解析错误优先于冲突校验。
    assert_eq!(
        parse_shuangpin(Some("nosuch"), CodeType::Wubi86)
            .unwrap_err()
            .code,
        ErrorCode::InvalidShuangpin
    );
}

// ---------------------------------------------------------------- 替换器与样例

#[test]
fn xiaohe_samples_match_spec_and_canonical_golden() {
    let converter = ShuangpinConverter::new(Some("xiaohe"), CodeType::Pinyin).unwrap();
    assert_eq!(converter.scheme(), Some("小鹤双拼"));

    for (alias, golden) in CANONICAL_GOLDENS {
        let converter = ShuangpinConverter::new(Some(alias), CodeType::Pinyin).unwrap();
        let scheme = converter.scheme().unwrap();
        for (input_line, golden_line) in INPUT.lines().zip(golden.lines()) {
            let (word, code, rank) = parse_golden_line(input_line);
            let (g_word, g_code, g_rank) = parse_golden_line(golden_line);
            assert_eq!(word, g_word);
            assert_eq!(rank, g_rank);

            let entry = entry_with_syllables(word, code.split('\''), rank.parse().unwrap());
            let converted = converter.convert_entry(&entry);
            // 金样编码与 Shuangpin.txt 查表结果一致，替换器输出与金样一致。
            let expected = table_primary_code(scheme, &code.split('\'').collect::<Vec<_>>());
            assert_eq!(g_code, expected, "{alias} {word} 表数据不一致");
            assert_eq!(
                converted.primary_code().as_deref(),
                Some(g_code),
                "{alias} {word}"
            );
            assert_eq!(converted.word, word);
            assert_eq!(converted.rank, rank.parse::<i32>().unwrap());
            assert_eq!(converted.code_type, CodeType::Pinyin);
        }
    }
}

#[test]
fn xiaohe_bare_code_form_matches_spec_samples() {
    let converter = ShuangpinConverter::new(Some("xiaohe"), CodeType::Pinyin).unwrap();
    for (word, code, spec_bare) in [("你好", "ni'hao", "nihc"), ("中国", "zhong'guo", "vsgo")] {
        let syllables: Vec<&str> = code.split('\'').collect();
        // 期望值来自码表查表，而非硬编码编码表。
        let expected_bare = table_primary_code("小鹤双拼", &syllables)
            .split('\'')
            .collect::<String>();
        assert_eq!(expected_bare, spec_bare);

        let entry = entry_with_syllables(word, syllables.iter().copied(), 1);
        let converted = converter.convert_entry(&entry);
        assert_eq!(
            converted.code.as_ref().unwrap().get_primary_code_with(""),
            expected_bare
        );
    }
}

#[test]
fn all_scheme_goldens_match_table_based_replacement() {
    for (alias, golden) in SCHEME_GOLDENS {
        let scheme = resolve_scheme(Some(alias)).unwrap();
        let converter = ShuangpinConverter::new(Some(alias), CodeType::Pinyin).unwrap();
        assert_eq!(converter.scheme(), scheme);
        for (index, line) in golden.lines().enumerate() {
            let (word, code, rank) = parse_golden_line(line);
            // 金样各行依次是 7、6、5、4、3、2、1 字词。
            let syllables = &SYLLABLES[..SYLLABLES.len() - index];
            let expected = match scheme {
                Some(name) => table_primary_code(name, syllables),
                None => syllables.join("'"),
            };
            assert_eq!(code, expected, "{alias} {word} 表数据不一致");

            let entry =
                entry_with_syllables(word, syllables.iter().copied(), rank.parse().unwrap());
            let converted = converter.convert_entry(&entry);
            assert_eq!(
                converted.primary_code().as_deref(),
                Some(code),
                "{alias} {word}"
            );
            assert_eq!(converted.word, word);
            assert_eq!(converted.rank, rank.parse::<i32>().unwrap());
        }
    }
}

#[test]
fn replacement_preserves_imported_codes_when_no_scheme() {
    let entries = vec![
        entry_with_syllables("深蓝", ["shen", "lan"].iter().copied(), 6),
        WordEntry::new("无编码").with_rank(9),
    ];
    for spec in [None, Some("full"), Some("quanpin"), Some("  ")] {
        let converter = ShuangpinConverter::new(spec, CodeType::NoCode).unwrap();
        assert_eq!(converter.scheme(), None);
        assert_eq!(converter.convert(entries.clone()), entries);
    }
}

#[test]
fn replacement_only_changes_code() {
    let mut entry = entry_with_syllables("你好", ["ni", "hao"].iter().copied(), 7);
    entry.is_english = true;
    let converter = ShuangpinConverter::new(Some("xiaohe"), CodeType::Pinyin).unwrap();
    let out = converter.convert(vec![entry.clone()]).pop().unwrap();
    assert_eq!(out.word, entry.word);
    assert_eq!(out.rank, entry.rank);
    assert_eq!(out.code_type, entry.code_type);
    assert_eq!(out.is_english, entry.is_english);
    assert_eq!(out.primary_code().as_deref(), Some("ni'hc"));
}

#[test]
fn replace_code_handles_candidates_separator_and_unknown_syllables() {
    let code = WordCode::new(vec![
        vec!["hao".to_string(), "zhong'guo".to_string()],
        vec!["ni".to_string()],
        vec!["notinsyllables".to_string()],
        vec![],
    ]);
    let replaced = replace_code(&code, "小鹤双拼");
    let segments = replaced.segments();
    assert_eq!(segments.len(), 4);
    assert_eq!(segments[0], vec!["hc", "vs'go"]);
    assert_eq!(segments[1], vec!["ni"]);
    assert_eq!(segments[2], vec!["notinsyllables"]);
    assert!(segments[3].is_empty());
    // 未收录方案不做任何替换。
    assert_eq!(replace_code(&code, "全拼"), code);
}
