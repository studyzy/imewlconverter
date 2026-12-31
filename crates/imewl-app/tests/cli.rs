// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 任务 5.2 契约测试：参数组合、legacy 金样、帮助/版本与解析失败退出码。
//!
//! 不改动 `lib.rs`，以 `#[path]` 引入源码模块（与仓库内其他契约测试一致）。

#[allow(dead_code)]
#[path = "../src/cli.rs"]
mod cli;

use cli::{
    COPYRIGHT_LINE, CliArgs, CliOutcome, LEGACY_MIGRATION_PROMPT, LICENSE_NAME, NO_WARRANTY_LINE,
    detect_legacy_args, help_text, parse_from, version_text,
};
use imewl_core::error::{ErrorCode, ExitCodes};

const GOLD_LEGACY: &str = include_str!("../../../tests/golden/cli/legacy-migration.txt");
const GOLD_HELP: &str = include_str!("../../../tests/golden/cli/help.txt");
const GOLD_VERSION: &str = include_str!("../../../tests/golden/cli/version.txt");
const GOLD_MISSING_OPTION: &str =
    include_str!("../../../tests/golden/cli/error-missing-option.stderr.txt");

fn run(args: &[&str]) -> CliOutcome {
    let mut argv = vec!["imewlconverter"];
    argv.extend_from_slice(args);
    parse_from(argv)
}

fn run_args(args: &[&str]) -> CliArgs {
    match run(args) {
        CliOutcome::Run(args) => *args,
        other => panic!("期望 Run，实际 {other:?}"),
    }
}

fn assert_error(args: &[&str]) -> imewl_core::error::CliError {
    match run(args) {
        CliOutcome::Error(err) => {
            assert_eq!(
                err.exit_code(),
                ExitCodes::USAGE_ERROR,
                "参数错误退出码应为 1"
            );
            err
        }
        other => panic!("期望 Error，实际 {other:?}"),
    }
}

#[test]
fn parses_full_long_option_combination() {
    let args = run_args(&[
        "--input-format",
        "scel",
        "--output-format",
        "ggpy",
        "--output",
        "out.txt",
        "--filter",
        "len:1-100|rm:eng",
        "--custom-format",
        "213 ,nyyy",
        "--code-type",
        "pinyin",
        "--code-file",
        "code.txt",
        "--multi-code",
        "code_e2=p11+p12",
        "--rank-generator",
        "llm",
        "--llm-endpoint",
        "https://example.com/v1",
        "--llm-key",
        "key",
        "--llm-model",
        "gpt-4o-mini",
        "--shuangpin",
        "xiaohe",
        "--dict-id",
        "ABC",
        "--dict-name",
        "我的词库",
        "--dict-category",
        "自定义",
        "--dict-description",
        "说明",
        "--wetype-mode",
        "replace",
        "--kill-ime",
        "--json",
        "--verbose",
        "input.scel",
    ]);
    assert_eq!(args.input_format.as_deref(), Some("scel"));
    assert_eq!(args.output_format.as_deref(), Some("ggpy"));
    assert_eq!(args.output.as_deref(), Some("out.txt"));
    assert_eq!(args.filter.as_deref(), Some("len:1-100|rm:eng"));
    assert_eq!(args.custom_format.as_deref(), Some("213 ,nyyy"));
    assert_eq!(args.code_type.as_deref(), Some("pinyin"));
    assert_eq!(args.code_file.as_deref(), Some("code.txt"));
    assert_eq!(args.multi_code.as_deref(), Some("code_e2=p11+p12"));
    assert_eq!(args.rank_generator.as_deref(), Some("llm"));
    assert_eq!(args.llm_endpoint.as_deref(), Some("https://example.com/v1"));
    assert_eq!(args.llm_key.as_deref(), Some("key"));
    assert_eq!(args.llm_model.as_deref(), Some("gpt-4o-mini"));
    assert_eq!(args.shuangpin.as_deref(), Some("xiaohe"));
    assert_eq!(args.dict_id.as_deref(), Some("ABC"));
    assert_eq!(args.dict_name.as_deref(), Some("我的词库"));
    assert_eq!(args.dict_category.as_deref(), Some("自定义"));
    assert_eq!(args.dict_description.as_deref(), Some("说明"));
    assert_eq!(args.wetype_mode.as_deref(), Some("replace"));
    assert!(args.kill_ime && args.json && args.verbose);
    assert_eq!(args.input_files, ["input.scel"]);
    assert_eq!(run(&["--list-formats"]).exit_code(), ExitCodes::SUCCESS);
}

#[test]
fn parses_short_options_with_interleaved_positionals() {
    let outcome = run(&[
        "-i",
        "scel",
        "-o",
        "ggpy",
        "-O",
        "out.txt",
        "file1.scel",
        "-f",
        "len:1-100|rm:eng",
        "-F",
        "213 ,nyyy",
        "-t",
        "wubi",
        "-c",
        "code.txt",
        "-m",
        "code_e2=p11+p12",
        "-r",
        "100",
        "file2.scel",
    ]);
    let CliOutcome::Run(args) = outcome else {
        panic!("期望 Run");
    };
    assert_eq!(args.input_format.as_deref(), Some("scel"));
    assert_eq!(args.output_format.as_deref(), Some("ggpy"));
    assert_eq!(args.output.as_deref(), Some("out.txt"));
    assert_eq!(args.filter.as_deref(), Some("len:1-100|rm:eng"));
    assert_eq!(args.custom_format.as_deref(), Some("213 ,nyyy"));
    assert_eq!(args.code_type.as_deref(), Some("wubi"));
    assert_eq!(args.code_file.as_deref(), Some("code.txt"));
    assert_eq!(args.multi_code.as_deref(), Some("code_e2=p11+p12"));
    assert_eq!(args.rank_generator.as_deref(), Some("100"));
    assert_eq!(args.input_files, ["file1.scel", "file2.scel"]);
}

#[test]
fn list_formats_and_json_combo_is_exposed() {
    let args = run_args(&["--list-formats", "--json"]);
    assert!(args.list_formats && args.json);
    assert!(args.input_files.is_empty());
    assert_eq!(args.input_format, None);
}

#[test]
fn help_matches_reference_golden_byte_for_byte() {
    let text = match run(&["--help"]) {
        CliOutcome::Help(text) => text,
        other => panic!("期望 Help，实际 {other:?}"),
    };
    assert_eq!(text, help_text());
    assert_eq!(text, GOLD_HELP, "帮助 stdout 应与参考金样逐字节一致");
    assert_eq!(text.lines().count(), GOLD_HELP.lines().count());
    for section in ["Description:", "Usage:", "Arguments:", "Options:"] {
        assert!(text.contains(section), "帮助缺少 {section}");
    }
    for option in [
        "--input-format",
        "--output-format",
        "--output",
        "--filter",
        "--custom-format",
        "--code-type",
        "--code-file",
        "--multi-code",
        "--rank-generator",
        "--llm-endpoint",
        "--llm-key",
        "--llm-model",
        "--shuangpin",
        "--dict-id",
        "--dict-name",
        "--dict-category",
        "--dict-description",
        "--wetype-mode",
        "--kill-ime",
        "--list-formats",
        "--json",
        "--verbose",
        "--version",
        "--help",
    ] {
        assert!(text.contains(option), "帮助缺少选项 {option}");
    }
    assert!(text.contains("ImeWlConverterCmd"));
    assert!(text.contains("深蓝词库转换"));
    assert!(text.contains(LICENSE_NAME), "帮助应含 GPLNC-1.0 法律告示");
    assert!(text.contains(COPYRIGHT_LINE), "帮助应含项目版权行");
    assert!(
        text.contains(NO_WARRANTY_LINE),
        "帮助应含免责声明与 LICENSE/NOTICE 位置"
    );
    assert_eq!(run(&["--help"]).exit_code(), ExitCodes::SUCCESS);
    for flag in ["-h", "-?"] {
        assert!(
            matches!(run(&[flag]), CliOutcome::Help(_)),
            "{flag} 应显示帮助"
        );
    }
}

#[test]
fn version_outputs_injected_version_in_golden_shape() {
    for flag in ["--version", "-v"] {
        match run(&[flag]) {
            CliOutcome::Version(text) => {
                let lines: Vec<&str> = text.lines().collect();
                assert_eq!(lines.len(), GOLD_VERSION.lines().count());
                assert_eq!(lines[0], imewl_core::VERSION);
                // 正式版为 X.Y.Z.0，预发布为 X.Y.Z.0-<pre>（pre 内可能含点号，不能简单按 '.' 计段数）
                let core_ok = |core: &str| {
                    let nums: Vec<&str> = core.split('.').collect();
                    nums.len() == 4
                        && nums
                            .iter()
                            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                };
                let pre_ok = |pre: &str| {
                    !pre.is_empty()
                        && pre.split('.').all(|seg| {
                            !seg.is_empty()
                                && seg.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                        })
                };
                let shape_ok = if lines[0] == "0.0.0" || lines[0].starts_with("0.0.0-dev.") {
                    true
                } else {
                    let (core, pre) = match lines[0].split_once('-') {
                        Some((core, pre)) => (core, Some(pre)),
                        None => (lines[0], None),
                    };
                    core_ok(core) && pre.is_none_or(pre_ok)
                };
                assert!(
                    shape_ok,
                    "版本由 build.rs 注入，应形如 X.Y.Z.0[-<pre>] 或 0.0.0-dev.<n>.<sha>，实际 {}",
                    lines[0]
                );
                assert!(!lines[0].contains(' '), "版本串不含程序名前缀");
                assert_eq!(lines[1], LICENSE_NAME);
                assert_eq!(lines[2], COPYRIGHT_LINE);
                assert_eq!(lines[3], NO_WARRANTY_LINE);
                assert_eq!(lines[1..], GOLD_VERSION.lines().skip(1).collect::<Vec<_>>());
            }
            other => panic!("{flag} 期望 Version，实际 {other:?}"),
        }
    }
    let version = version_text();
    assert!(version.starts_with(imewl_core::VERSION));
    assert!(version.contains(LICENSE_NAME));
    assert!(version.contains(COPYRIGHT_LINE));
    assert!(version.contains(NO_WARRANTY_LINE));
    assert_eq!(run(&["--version"]).exit_code(), ExitCodes::SUCCESS);
}

#[test]
fn legacy_prompt_matches_golden() {
    let outcome = run(&["-i:scel", "input.scel"]);
    let CliOutcome::LegacyMigration(text) = outcome else {
        panic!("期望 LegacyMigration");
    };
    assert_eq!(text, GOLD_LEGACY);
    assert_eq!(text, LEGACY_MIGRATION_PROMPT);
    assert!(text.contains("-i:<format>  →  --input-format <format>  或  -i <format>"));
    assert!(text.contains("详细迁移指南请参阅: MIGRATION.md"));
    assert!(text.starts_with("错误: 检测到旧的参数格式"));
    assert_eq!(
        CliOutcome::LegacyMigration(text).exit_code(),
        ExitCodes::USAGE_ERROR
    );

    for prefix in [
        "-i:", "-o:", "-c:", "-f:", "-ft:", "-r:", "-ct:", "-os:", "-mc:", "-ld2:",
    ] {
        let arg = format!("{prefix}value");
        assert!(
            detect_legacy_args(["imewlconverter", arg.as_str()]),
            "应检测 {arg}"
        );
        assert!(
            matches!(run(&[arg.as_str()]), CliOutcome::LegacyMigration(_)),
            "{arg} 应触发迁移提示"
        );
    }
    assert!(!detect_legacy_args([
        "imewlconverter",
        "-i",
        "scel",
        "input.scel"
    ]));
    assert!(detect_legacy_args([
        "imewlconverter",
        "-i",
        "scel",
        "-o:ggpy"
    ]));
}

#[test]
fn missing_input_format_matches_golden_error() {
    let err = assert_error(&[]);
    assert_eq!(err.code, ErrorCode::MissingOption);
    assert_eq!(err.code_str(), "missing-option");
    assert_eq!(err.target.as_deref(), Some("--input-format"));
    assert_eq!(err.message, "缺少必填选项 --input-format");
    assert_eq!(
        format!("错误: {}\n使用 --help 查看帮助信息\n", err.message),
        GOLD_MISSING_OPTION
    );
    assert_eq!(CliOutcome::Error(err).exit_code(), ExitCodes::USAGE_ERROR);
}

#[test]
fn json_without_required_option_matches_golden_error_code() {
    let err = assert_error(&["--json"]);
    assert_eq!(err.code_str(), "missing-option");
    assert_eq!(err.target.as_deref(), Some("--input-format"));
    assert_eq!(err.message, "缺少必填选项 --input-format");
}

#[test]
fn parse_failures_map_to_readable_error_and_exit_code_one() {
    for args in [
        &["--bogus"][..],
        &["-Z"][..],
        &["-i"][..],
        &["--input-format", "scel", "--output-format"][..],
        &["--kill-ime=yes"][..],
    ] {
        let err = assert_error(args);
        assert_eq!(err.code, ErrorCode::MissingOption, "参数: {args:?}");
        assert!(err.message.starts_with("无效的参数: "), "参数: {args:?}");
        assert!(
            !err.message.contains("Usage:"),
            "不应夹带 clap 用法页脚: {args:?}"
        );
        assert_eq!(CliOutcome::Error(err).exit_code(), ExitCodes::USAGE_ERROR);
    }
}
