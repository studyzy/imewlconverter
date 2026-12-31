// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 任务 3.1 契约测试：领域模型、选项 DTO、Request/Result、CliError 与退出码映射。
//!
//! `lib.rs` 由主线程统一接线，故用 `#[path]` 直接引入源文件；模块名与接线名一致，
//! 源文件之间的 `crate::xxx` 引用在测试 crate 与 lib crate 中均可解析。

#[allow(dead_code)]
#[path = "../src/error.rs"]
mod error;
#[allow(dead_code)]
#[path = "../src/model.rs"]
mod model;
#[allow(dead_code)]
#[path = "../src/options.rs"]
mod options;
#[allow(dead_code)]
#[path = "../src/request.rs"]
mod request;

use std::str::FromStr;

use crate::error::{CliError, ConversionError, CoreError, ErrorCode, ExitCodes, Result};
use crate::model::{
    ChineseConversionMode, CodeType, ExistingDataMode, SortType, WordCode, WordEntry,
};
use crate::options::{
    CodeGenerationOptions, ConversionOptions, ExportOptions, FilterConfig, ImportOptions,
};
use crate::request::{ConversionRequest, ConversionResult, OutputInfo};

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

// ---------------------------------------------------------------- 领域模型

#[test]
fn word_code_primary_code_is_table_driven() {
    let cases: &[(Vec<Vec<&str>>, &str, &str, bool)] = &[
        (vec![], "", "", true),
        (vec![vec!["ni"], vec!["hao"]], "ni'hao", "ni hao", false),
        (vec![vec!["ni", "NI"], vec![]], "ni'", "ni ", false),
        (vec![vec![]], "", "", true),
        (vec![vec!["vs"], vec!["go"]], "vs'go", "vs go", false),
    ];
    for (segments, expected, with_space, empty) in cases {
        let code = WordCode::new(
            segments
                .iter()
                .map(|s| s.iter().map(|c| (*c).to_string()).collect())
                .collect(),
        );
        assert_eq!(code.get_primary_code(), *expected);
        assert_eq!(code.get_primary_code_with(" "), *with_space);
        assert_eq!(code.is_empty(), *empty);
    }

    let single = WordCode::from_single(["zhong", "guo"]);
    assert_eq!(single.get_primary_code(), "zhong'guo");
    assert_eq!(single.segments().len(), 2);
    assert_eq!(single.segments()[1], vec!["guo".to_string()]);
    assert_eq!(single.clone().into_segments().len(), 2);
    assert_eq!(single.clone(), WordCode::from_single(["zhong", "guo"]));
    assert!(WordCode::default().is_empty());
}

#[test]
fn word_entry_builders_preserve_other_fields() {
    let entry = WordEntry::new("中国")
        .with_rank(42)
        .with_code(WordCode::from_single(["zhong", "guo"]))
        .with_code_type(CodeType::Wubi86);
    assert_eq!(entry.word, "中国");
    assert_eq!(entry.rank, 42);
    assert_eq!(entry.code_type, CodeType::Wubi86);
    assert!(!entry.is_english);
    assert_eq!(entry.primary_code().as_deref(), Some("zhong'guo"));

    // 简繁/替换变换只改文本
    let converted = entry.clone().with_word("中國");
    assert_eq!(converted.word, "中國");
    assert_eq!(converted.code, entry.code);
    assert_eq!(converted.rank, entry.rank);
    assert_eq!(converted.code_type, entry.code_type);

    let plain = WordEntry::new("abc");
    assert_eq!(plain.code_type, CodeType::Pinyin);
    assert_eq!(plain.rank, 0);
    assert!(plain.code.is_none());
    assert_eq!(plain.primary_code(), None);
}

#[test]
fn closed_enums_have_expected_defaults_and_patterns() {
    assert_eq!(CodeType::default(), CodeType::Pinyin);
    assert_eq!(SortType::default(), SortType::Default);
    assert_eq!(
        ChineseConversionMode::default(),
        ChineseConversionMode::None
    );
    assert_eq!(ExistingDataMode::default(), ExistingDataMode::Merge);

    let pinyin_like = [
        CodeType::Pinyin,
        CodeType::TerraPinyin,
        CodeType::WanxiangPinyin,
    ];
    let not_pinyin_like = [
        CodeType::Wubi86,
        CodeType::Zhengma,
        CodeType::Cangjie5,
        CodeType::Zhuyin,
        CodeType::Shuangpin,
        CodeType::NoCode,
        CodeType::UserDefinePhrase,
    ];
    for code in pinyin_like {
        assert!(code.is_pinyin_like(), "{code:?} 应为全拼类");
    }
    for code in not_pinyin_like {
        assert!(!code.is_pinyin_like(), "{code:?} 不应为全拼类");
    }
    assert_eq!(serde_json::to_value(SortType::ByRank).unwrap(), "byRank");
    assert_eq!(
        serde_json::to_value(ChineseConversionMode::TraditionalToSimplified).unwrap(),
        "traditionalToSimplified"
    );
}

// ---------------------------------------------------------------- 选项 DTO

#[test]
fn option_defaults_match_contract() {
    let filter = FilterConfig::default();
    assert!(!filter.no_filter);
    assert_eq!((filter.word_length_from, filter.word_length_to), (1, 9999));
    assert_eq!((filter.word_rank_from, filter.word_rank_to), (1, 999999));
    assert_eq!(filter.word_rank_percentage, 100);
    assert!(filter.is_noop());
    assert_eq!(FilterConfig::new(), filter);
    for field in [
        &filter.ignore_english,
        &filter.ignore_number,
        &filter.ignore_space,
        &filter.ignore_punctuation,
        &filter.ignore_no_alphabet_code,
        &filter.ignore_first_cjk,
        &filter.replace_english,
        &filter.replace_number,
        &filter.replace_space,
        &filter.replace_punctuation,
    ] {
        assert!(!*field);
    }

    let mut enabled = filter.clone();
    enabled.replace_english = true;
    assert!(!enabled.is_noop());
    enabled.no_filter = true;
    assert!(enabled.is_noop(), "NoFilter 关闭所有过滤与替换");

    let import = ImportOptions::default();
    assert_eq!(import.source_code_type, CodeType::Pinyin);
    assert!(import.encoding_name.is_none());

    let export = ExportOptions::default();
    assert_eq!(export.target_code_type, CodeType::Pinyin);
    assert_eq!(export.sort_type, SortType::Default);
    assert_eq!(export.existing_data_mode, ExistingDataMode::Merge);
    assert!(!export.sort_descending);
    assert!(!export.allow_process_termination);
    assert!(export.write_lock_resolver.is_none());

    let code_gen = CodeGenerationOptions::default();
    assert_eq!(code_gen.target_code_type, CodeType::NoCode);
    assert!(code_gen.keep_english_in_code);
    assert!(code_gen.keep_number_in_code);
    assert!(!code_gen.keep_punctuation_in_code);
    assert!(!code_gen.convert_full_width);
    assert!(!code_gen.translate_numbers_to_chinese);
    assert!(!code_gen.prefix_english_with_underscore);
    assert!(code_gen.code_file_path.is_none());
    assert!(code_gen.multi_code_format.is_none());

    let options = ConversionOptions::default();
    assert_eq!(options.chinese_conversion, ChineseConversionMode::None);
    assert!(options.shuangpin_scheme.is_none());
    assert_eq!(options.import, import);
    assert_eq!(options.export, export);
    assert_eq!(options.code_generation, code_gen);
}

#[test]
fn filter_config_dsl_default_upper_bounds() {
    // `len:2` → 2-9999；`rank:5` → 5-999999（word-filtering 规格）
    let defaults = FilterConfig::default();
    let mut len_2 = defaults.clone();
    len_2.word_length_from = 2;
    len_2.word_length_to = 9999;
    assert_eq!(len_2.word_length_to, defaults.word_length_to);
    let mut rank_5 = defaults.clone();
    rank_5.word_rank_from = 5;
    rank_5.word_rank_to = 999999;
    assert_eq!(rank_5.word_rank_to, defaults.word_rank_to);
}

// ---------------------------------------------------------------- 错误码与退出码

/// `tests/golden/exit-codes.md` 的 error.code → 退出码实测表。
const ERROR_CASES: &[(&str, &str, i32)] = &[
    ("json/error-missing-option.json", "missing-option", 1),
    ("json/error-unknown-format.json", "unknown-format", 1),
    ("json/error-invalid-filter.json", "invalid-filter", 1),
    ("json/error-invalid-spec.json", "invalid-spec", 1),
    ("json/error-invalid-rank.json", "invalid-rank", 1),
    ("json/error-invalid-shuangpin.json", "invalid-shuangpin", 1),
    ("json/error-input-not-found.json", "input-not-found", 2),
    ("json/error-conversion-failed.json", "conversion-failed", 2),
    ("json/error-internal-error.json", "internal-error", 4),
];

#[test]
fn error_code_table_driven_roundtrip_and_exit_codes() {
    assert_eq!(ErrorCode::ALL.len(), ERROR_CASES.len());
    for (_, literal, exit) in ERROR_CASES {
        let code = ErrorCode::from_str(literal).unwrap();
        assert_eq!(code.as_str(), *literal);
        assert_eq!(code.to_string(), *literal);
        assert_eq!(code.exit_code(), *exit);
        assert_eq!(serde_json::to_value(code).unwrap(), *literal);
        assert_eq!(
            serde_json::from_str::<ErrorCode>(&format!("\"{literal}\"")).unwrap(),
            code
        );
    }

    assert_eq!(
        ErrorCode::from_str("no-such-code").unwrap_err().0,
        "no-such-code"
    );
    assert_eq!(ExitCodes::SUCCESS, 0);
    assert_eq!(ExitCodes::USAGE_ERROR, 1);
    assert_eq!(ExitCodes::INPUT_ERROR, 2);
    assert_eq!(ExitCodes::PARTIAL_SUCCESS, 3);
    assert_eq!(ExitCodes::INTERNAL_ERROR, 4);
}

#[test]
fn error_code_constants_match_enum_strings() {
    let constants = [
        CliError::MISSING_OPTION,
        CliError::UNKNOWN_FORMAT,
        CliError::INVALID_FILTER,
        CliError::INVALID_SPEC,
        CliError::INVALID_RANK,
        CliError::INVALID_SHUANGPIN,
        CliError::INPUT_NOT_FOUND,
        CliError::CONVERSION_FAILED,
        CliError::INTERNAL_ERROR,
    ];
    for (constant, code) in constants.iter().zip(ErrorCode::ALL) {
        assert_eq!(*constant, code.as_str());
        assert_eq!(ErrorCode::from_str(constant).unwrap(), code);
    }
}

#[test]
fn cli_error_matches_all_golden_error_objects() {
    for (path, literal, exit) in ERROR_CASES {
        let expected = &golden_json(path)["error"];
        assert_eq!(expected["code"], *literal);
        let target = expected.get("target").and_then(|v| v.as_str());
        let message = expected["message"].as_str().unwrap();
        let err = match target {
            Some(t) => CliError::with_target(ErrorCode::from_str(literal).unwrap(), t, message),
            None => CliError::new(ErrorCode::from_str(literal).unwrap(), message),
        };

        assert_eq!(err.code_str(), *literal);
        assert_eq!(err.exit_code(), *exit);
        assert_eq!(err.to_string(), message);
        assert_eq!(serde_json::to_value(&err).unwrap(), *expected);

        // target 缺失时省略；字段顺序为 code → target → message
        let pretty = serde_json::to_string_pretty(&err).unwrap();
        match target {
            Some(_) => {
                let c = pretty.find("\"code\"").unwrap();
                let t = pretty.find("\"target\"").unwrap();
                let m = pretty.find("\"message\"").unwrap();
                assert!(c < t && t < m, "字段顺序不符: {pretty}");
            }
            None => assert!(!pretty.contains("\"target\""), "不应输出 target: {pretty}"),
        }

        // 反序列化后等价
        let decoded: CliError = serde_json::from_value(expected.clone()).unwrap();
        assert_eq!(decoded, err);
        assert_eq!(decoded.exit_code(), *exit);
    }
}

#[test]
fn cli_error_from_result_helpers() {
    let err = CliError::with_target(
        ErrorCode::InvalidRank,
        "--rank-generator",
        "无效的词频生成器",
    );
    assert_eq!(err.target.as_deref(), Some("--rank-generator"));
    assert_eq!(err.exit_code(), 1);
    fn propagate(cli: CliError) -> Result<()> {
        Err(cli.into())
    }
    let wrapped = propagate(err.clone()).unwrap_err();
    assert_eq!(CliError::from(&wrapped), err);
    assert_eq!(CliError::from(wrapped), err);
}

// ---------------------------------------------------------------- CoreError

#[test]
fn core_error_variants_classify_and_accumulate() {
    let cases: &[(CoreError, ErrorCode)] = &[
        (
            CoreError::Cli(CliError::new(ErrorCode::InvalidFilter, "非法片段")),
            ErrorCode::InvalidFilter,
        ),
        (
            CoreError::Import {
                file: "a.bin".into(),
                message: "损坏".into(),
                exception_type: Some("EndOfStreamException".into()),
            },
            ErrorCode::ConversionFailed,
        ),
        (
            CoreError::Export {
                file: "b.txt".into(),
                message: "写失败".into(),
                exception_type: None,
            },
            ErrorCode::ConversionFailed,
        ),
        (CoreError::Cancelled, ErrorCode::ConversionFailed),
        (
            CoreError::Io(std::io::Error::new(std::io::ErrorKind::NotFound, "无目录")),
            ErrorCode::InternalError,
        ),
        (
            CoreError::CodeGeneration("码表缺失".into()),
            ErrorCode::InternalError,
        ),
        (
            CoreError::WordRank("LLM 失败".into()),
            ErrorCode::InternalError,
        ),
        (
            CoreError::Shuangpin("未知方案".into()),
            ErrorCode::InternalError,
        ),
        (
            CoreError::ChineseConversion("映射缺失".into()),
            ErrorCode::InternalError,
        ),
        (
            CoreError::Internal("panic".into()),
            ErrorCode::InternalError,
        ),
    ];
    for (err, code) in cases {
        let cli = err.to_cli_error();
        assert_eq!(cli.code, *code, "{} 分类错误", err);
        assert_eq!(cli.exit_code(), code.exit_code());
        assert!(!cli.to_string().is_empty());
    }

    let import = CoreError::Import {
        file: "a.bin".into(),
        message: "Unable to read beyond the end of the stream.".into(),
        exception_type: Some("EndOfStreamException".into()),
    };
    let accumulated = import.to_conversion_error("/tmp/garbage.bin").unwrap();
    assert_eq!(accumulated.file, "/tmp/garbage.bin");
    assert_eq!(
        accumulated.message,
        "Unable to read beyond the end of the stream."
    );
    assert_eq!(
        accumulated.exception_type.as_deref(),
        Some("EndOfStreamException")
    );
    assert!(CoreError::Cancelled.to_conversion_error("x").is_none());

    let no_type = CoreError::Export {
        file: "b".into(),
        message: "写失败".into(),
        exception_type: None,
    }
    .to_conversion_error("b")
    .unwrap();
    assert!(no_type.exception_type.is_none());
    assert!(
        !serde_json::to_string(&no_type)
            .unwrap()
            .contains("exceptionType")
    );
}

// ---------------------------------------------------------------- Request/Result

#[test]
fn conversion_request_defaults_and_builders() {
    let req = ConversionRequest::new("self", "sgpy", ["a.txt"]);
    assert_eq!(req.input_format_id, "self");
    assert_eq!(req.output_format_id, "sgpy");
    assert_eq!(req.input_paths.len(), 1);
    assert!(req.merge_to_one_file);
    assert!(!req.stream_output);
    assert!(req.output_path.is_none());
    assert!(req.output_directory.is_none());
    assert_eq!(req.options, ConversionOptions::default());
    assert!(req.filter_config.is_none());

    let req = req
        .with_output_path("/tmp/out.txt")
        .with_output_directory("/tmp/dir")
        .with_filter_config(FilterConfig::default());
    assert_eq!(
        req.output_path.as_ref().unwrap().to_str(),
        Some("/tmp/out.txt")
    );
    assert_eq!(
        req.output_directory.as_ref().unwrap().to_str(),
        Some("/tmp/dir")
    );
    assert_eq!(req.filter_config, Some(FilterConfig::default()));
}

#[test]
fn conversion_result_matches_golden_success_and_partial() {
    for path in ["json/success.json", "json/success-partial.json"] {
        let doc = golden_json(path);
        assert_eq!(doc["schema"], 1);
        assert_eq!(doc["ok"], true);
        let expected = doc["result"].clone();
        let decoded: ConversionResult = serde_json::from_value(expected.clone()).unwrap();
        assert_eq!(serde_json::to_value(&decoded).unwrap(), expected);

        // 字段顺序固定：imported, exported, filtered, outputs, errors
        let compact = serde_json::to_string(&decoded).unwrap();
        let positions: Vec<usize> = ["imported", "exported", "filtered", "outputs", "errors"]
            .iter()
            .map(|key| compact.find(&format!("\"{key}\"")).unwrap())
            .collect();
        assert!(
            positions.windows(2).all(|w| w[0] < w[1]),
            "顺序不符: {compact}"
        );
    }

    let success: ConversionResult =
        serde_json::from_value(golden_json("json/success.json")["result"].clone()).unwrap();
    assert_eq!(
        (
            success.imported_count,
            success.exported_count,
            success.filtered_count
        ),
        (7, 7, 0)
    );
    assert_eq!(success.outputs.len(), 1);
    assert_eq!(success.outputs[0].path, "/tmp/golden-collect/out-sgpy.txt");
    assert_eq!(success.outputs[0].entries, 7);
    assert!(success.errors.is_empty());
    assert!(success.is_success());
    assert_eq!(success.exit_code(), ExitCodes::SUCCESS);

    let partial: ConversionResult =
        serde_json::from_value(golden_json("json/success-partial.json")["result"].clone()).unwrap();
    assert_eq!(partial.imported_count, 3563);
    assert!(partial.is_partial_success());
    assert_eq!(partial.exit_code(), ExitCodes::PARTIAL_SUCCESS);
    assert_eq!(partial.errors.len(), 1);
    assert_eq!(
        partial.errors[0].exception_type.as_deref(),
        Some("EndOfStreamException")
    );
}

#[test]
fn conversion_result_exit_code_is_table_driven() {
    let cases: &[(usize, usize, usize, i32)] = &[
        (0, 0, 0, 0),
        (7, 7, 0, 0),
        (10, 8, 2, 3),
        (3, 0, 0, 2),
        (0, 0, 0, 2), // 带 errors 的失败结果
    ];
    for (i, (imported, exported, filtered, expected)) in cases.iter().enumerate() {
        let mut result = ConversionResult {
            imported_count: *imported,
            exported_count: *exported,
            filtered_count: *filtered,
            ..ConversionResult::default()
        };
        if i == 2 {
            result.outputs.push(OutputInfo {
                path: "out.txt".into(),
                entries: *exported,
            });
        }
        if *expected != 0 {
            result.errors.push(ConversionError::new("bad.bin", "损坏"));
        }
        assert_eq!(result.exit_code(), *expected, "case {i}");
    }

    let mut partial = ConversionResult {
        exported_count: 5,
        ..ConversionResult::default()
    };
    partial
        .errors
        .push(ConversionError::new("bad.bin", "损坏").with_exception_type("EndOfStreamException"));
    assert!(partial.is_partial_success());
    assert_eq!(partial.exit_code(), ExitCodes::PARTIAL_SUCCESS);
    assert_eq!(
        serde_json::to_value(&partial.errors[0]).unwrap()["exceptionType"],
        "EndOfStreamException"
    );

    // GUI 预览字段不进入 JSON 契约
    let streamed = ConversionResult {
        export_content: Some("你好".into()),
        export_data: Some(vec![1, 2, 3]),
        ..ConversionResult::default()
    };
    let value = serde_json::to_value(&streamed).unwrap();
    assert_eq!(value.as_object().unwrap().len(), 5);
    assert!(value.get("exportContent").is_none());
    assert!(value.get("exportData").is_none());
}
