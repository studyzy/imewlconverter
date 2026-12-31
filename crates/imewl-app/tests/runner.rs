// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 任务 5.4 契约测试：退出码 0–4、`--json` 进度静默、终端判定、`--verbose`、
//! `IMEWL_DEBUG`、环境变量与 `--list-formats` 双模式。
//!
//! `lib.rs` 由主线程接线，故与各契约测试一致，以 `#[path]` 直接引入源码模块。

#[allow(dead_code)]
#[path = "../src/cli.rs"]
mod cli;
#[allow(dead_code)]
#[path = "../src/output.rs"]
mod output;
#[allow(dead_code)]
#[path = "../src/progress.rs"]
mod progress;
#[allow(dead_code)]
#[path = "../src/runner.rs"]
mod runner;

use std::sync::Mutex;

use cli::{CliArgs, CliOutcome, parse_from};
use imewl_core::error::{CliError, ErrorCode, ExitCodes};
use imewl_core::request::{ConversionResult, OutputInfo};
use output::{OutputWriter, json_formats, list_formats_text};
use progress::{Progress, ProgressMode};

const GOLD_VERBOSE: &str = include_str!("../../../tests/golden/cli/verbose-progress.stderr.txt");

/// `std::env::set_var` 是进程级状态；涉及真实环境变量的测试共用此锁。
static ENV_LOCK: Mutex<()> = Mutex::new(());

struct Captured {
    code: i32,
    stdout: String,
    stderr: String,
    progress: String,
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).expect("输出必须是 UTF-8")
}

fn execute<F>(argv: &[&str], debug: bool, terminal: bool, convert: F) -> Captured
where
    F: FnOnce(&CliArgs, &mut Progress<Vec<u8>>) -> Result<ConversionResult, CliError>,
{
    let mut full = vec!["imewlconverter"];
    full.extend_from_slice(argv);
    let outcome = parse_from(full);
    let json = argv.contains(&"--json");
    let writer = OutputWriter::with_writers(json, Vec::new(), Vec::new());
    let mut progress = Progress::with_writer(terminal, Vec::new());
    let (code, writer) = runner::run_with(outcome, writer, &mut progress, debug, convert);
    let (stdout, stderr) = writer.into_inner();
    Captured {
        code,
        stdout: text(stdout),
        stderr: text(stderr),
        progress: text(progress.into_inner()),
    }
}

fn success_result() -> ConversionResult {
    let mut result = ConversionResult {
        imported_count: 7,
        exported_count: 7,
        ..Default::default()
    };
    result.outputs.push(OutputInfo {
        path: "out.txt".to_string(),
        entries: 7,
    });
    result
}

fn partial_result() -> ConversionResult {
    let mut result = success_result();
    result.errors.push(imewl_core::error::ConversionError::new(
        "bad.bin",
        "无法读取",
    ));
    result
}

fn golden_stage_messages() -> Vec<String> {
    let mut messages = vec![
        runner::import_message(1, 1, "source-data-csv.txt"),
        runner::STAGE_RANK.to_string(),
    ];
    messages.extend(vec![runner::STAGE_CODE.to_string(); 8]);
    messages.push(runner::export_message(7));
    messages
}

fn emit_stages(progress: &mut Progress<Vec<u8>>, messages: &[String]) {
    for message in messages {
        progress.report(message).expect("写入进度缓冲区不会失败");
    }
}

fn convert_args() -> &'static [&'static str] {
    &["-i", "scel", "-o", "ggpy", "-O", "out.txt", "in.scel"]
}

fn argv_with(extra: &[&'static str]) -> Vec<&'static str> {
    let mut argv = extra.to_vec();
    argv.extend_from_slice(convert_args());
    argv
}

// ------------------------------------------------------------ 进度模式解析

#[test]
fn progress_mode_resolution_follows_spec() {
    use ProgressMode::{Inline, Lines, Silent};
    assert_eq!(ProgressMode::resolve(false, false, true), Inline);
    assert_eq!(ProgressMode::resolve(false, false, false), Silent);
    assert_eq!(ProgressMode::resolve(true, false, true), Silent);
    assert_eq!(ProgressMode::resolve(true, false, false), Silent);
    assert_eq!(ProgressMode::resolve(false, true, false), Lines);
    assert_eq!(ProgressMode::resolve(true, true, false), Lines);
    assert_eq!(ProgressMode::resolve(true, true, true), Lines);
}

// ------------------------------------------------------------ 退出码 0–4

#[test]
fn success_exits_zero_with_single_json_object() {
    let captured = execute(&argv_with(&["--json"]), false, false, |_, _| {
        Ok(success_result())
    });
    assert_eq!(captured.code, ExitCodes::SUCCESS);
    assert_eq!(captured.stderr, "");
    assert_eq!(captured.progress, "");
    let value: serde_json::Value = serde_json::from_str(&captured.stdout).unwrap();
    assert_eq!(value["schema"], 1);
    assert_eq!(value["ok"], true);
    assert_eq!(value["result"]["exported"], 7);
}

#[test]
fn json_directory_output_collapses_to_single_entry() {
    let mut result = ConversionResult {
        imported_count: 9,
        exported_count: 9,
        ..Default::default()
    };
    result.outputs = vec![
        OutputInfo {
            path: "out-dir/canon.txt".to_string(),
            entries: 6,
        },
        OutputInfo {
            path: "out-dir/shuangpin.txt".to_string(),
            entries: 3,
        },
    ];
    let captured = execute(
        &[
            "--json",
            "-i",
            "self",
            "-o",
            "self",
            "-O",
            "out-dir/",
            "canon.csv",
            "shuangpin.csv",
        ],
        false,
        false,
        |_, _| Ok(result),
    );
    assert_eq!(captured.code, ExitCodes::SUCCESS);
    let value: serde_json::Value = serde_json::from_str(&captured.stdout).unwrap();
    let outputs = value["result"]["outputs"].as_array().unwrap();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0]["path"], "out-dir/");
    assert_eq!(outputs[0]["entries"], 9);
}

#[test]
fn usage_error_exits_one() {
    // 缺少 --input-format 时 clap 层返回 Error(missing-option)。
    let captured = execute(&["--json"], false, false, |_, _| unreachable!());
    assert_eq!(captured.code, ExitCodes::USAGE_ERROR);
    let value: serde_json::Value = serde_json::from_str(&captured.stdout).unwrap();
    assert_eq!(value["error"]["code"], "missing-option");
    assert_eq!(captured.stderr, "");
}

#[test]
fn input_errors_exit_two() {
    for code in [ErrorCode::InputNotFound, ErrorCode::ConversionFailed] {
        let captured = execute(&argv_with(&["--json"]), false, false, |_, _| {
            Err(CliError::new(code, "输入文件不存在"))
        });
        assert_eq!(captured.code, ExitCodes::INPUT_ERROR, "{code}");
        let value: serde_json::Value = serde_json::from_str(&captured.stdout).unwrap();
        assert_eq!(value["error"]["code"], code.as_str());
    }
}

#[test]
fn partial_success_exits_three_and_reports_per_file_errors() {
    let json = execute(&argv_with(&["--json"]), false, false, |_, _| {
        Ok(partial_result())
    });
    assert_eq!(json.code, ExitCodes::PARTIAL_SUCCESS);
    let value: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    assert_eq!(value["result"]["errors"][0]["file"], "bad.bin");
    assert_eq!(json.stderr, "");

    let human = execute(&argv_with(&[]), false, false, |_, _| Ok(partial_result()));
    assert_eq!(human.code, ExitCodes::PARTIAL_SUCCESS);
    assert!(
        human
            .stdout
            .contains("转换完成: 导入 7 条, 过滤 0 条, 导出 7 条")
    );
    assert!(human.stderr.contains("错误: 处理 bad.bin 失败: 无法读取"));
}

#[test]
fn internal_error_exits_four_without_stack_leak() {
    let captured = execute(&argv_with(&["--json"]), false, false, |_, _| {
        Err(CliError::new(ErrorCode::InternalError, "内部故障"))
    });
    assert_eq!(captured.code, ExitCodes::INTERNAL_ERROR);
    let value: serde_json::Value = serde_json::from_str(&captured.stdout).unwrap();
    assert_eq!(value["error"]["code"], "internal-error");
    assert!(!captured.stdout.contains("backtrace"));
    assert!(!captured.stderr.contains("backtrace"));

    let human = execute(&argv_with(&[]), false, false, |_, _| {
        Err(CliError::new(ErrorCode::InternalError, "内部故障"))
    });
    assert_eq!(human.code, ExitCodes::INTERNAL_ERROR);
    assert_eq!(human.stderr, "错误: 内部故障\n使用 --help 查看帮助信息\n");
}

#[test]
fn all_nine_error_codes_map_through_error_code_exit_code() {
    for code in ErrorCode::ALL {
        let captured = execute(&argv_with(&["--json"]), false, false, |_, _| {
            Err(CliError::new(code, "错误"))
        });
        assert_eq!(captured.code, code.exit_code(), "{code}");
        let value: serde_json::Value = serde_json::from_str(&captured.stdout).unwrap();
        assert_eq!(value["error"]["code"], code.as_str());
    }
}

#[test]
fn conversion_panic_is_mapped_to_internal_error_four() {
    let captured = execute(&argv_with(&["--json"]), false, false, |_, _| panic!("boom"));
    assert_eq!(captured.code, ExitCodes::INTERNAL_ERROR);
    let value: serde_json::Value = serde_json::from_str(&captured.stdout).unwrap();
    assert_eq!(value["error"]["code"], "internal-error");
    assert!(value["error"]["message"].as_str().unwrap().contains("boom"));
    assert!(!captured.stdout.contains("backtrace"));
}

#[test]
fn help_version_and_legacy_migration_use_their_exit_codes() {
    let help = execute(&["--help"], false, false, |_, _| unreachable!());
    assert_eq!(help.code, ExitCodes::SUCCESS);
    assert_eq!(help.stdout, cli::help_text());

    let version = execute(&["--version"], false, false, |_, _| unreachable!());
    assert_eq!(version.code, ExitCodes::SUCCESS);
    assert_eq!(version.stdout, format!("{}\n", cli::version_text()));

    let legacy = execute(&["-i:scel", "in.scel"], false, false, |_, _| unreachable!());
    assert_eq!(legacy.code, ExitCodes::USAGE_ERROR);
    assert_eq!(legacy.stdout, output::LEGACY_MIGRATION_TEXT);
}

// ------------------------------------------------------------ 进度输出与详细日志

#[test]
fn json_silences_progress_even_when_stderr_is_a_terminal() {
    let stages = golden_stage_messages();
    for terminal in [false, true] {
        let captured = execute(&argv_with(&["--json"]), false, terminal, |_, progress| {
            emit_stages(progress, &stages);
            Ok(success_result())
        });
        assert_eq!(captured.progress, "", "terminal={terminal}");
        assert_eq!(captured.stderr, "");
        assert!(serde_json::from_str::<serde_json::Value>(&captured.stdout).is_ok());
    }
}

#[test]
fn redirected_stderr_is_quiet_by_default() {
    let stages = golden_stage_messages();
    let captured = execute(&argv_with(&[]), false, false, |_, progress| {
        emit_stages(progress, &stages);
        Ok(success_result())
    });
    assert_eq!(captured.progress, "");
    assert!(captured.stdout.starts_with("转换完成:"));
}

#[test]
fn terminal_progress_uses_carriage_return_without_accumulating_lines() {
    let stages = golden_stage_messages();
    let captured = execute(&argv_with(&[]), false, true, |_, progress| {
        emit_stages(progress, &stages);
        Ok(success_result())
    });
    assert_eq!(captured.progress.matches('\r').count(), stages.len());
    assert_eq!(
        captured.progress.matches('\n').count(),
        1,
        "仅 finish 补一行"
    );
    assert!(captured.progress.ends_with('\n'));
    assert!(captured.progress.contains(runner::STAGE_CODE));
}

#[test]
fn verbose_writes_each_stage_line_in_both_human_and_json_mode() {
    let stages = golden_stage_messages();
    let expected: String = stages
        .iter()
        .map(|message| format!("{message}\n"))
        .collect();

    // 规格要求 --verbose 逐行输出（非 --json 且 stderr 重定向时亦输出）。
    let human = execute(&argv_with(&["--verbose"]), false, false, |_, progress| {
        emit_stages(progress, &stages);
        Ok(success_result())
    });
    assert_eq!(human.progress, expected);
    assert_eq!(human.code, ExitCodes::SUCCESS);

    let json = execute(
        &argv_with(&["--json", "--verbose"]),
        false,
        false,
        |_, progress| {
            emit_stages(progress, &stages);
            Ok(success_result())
        },
    );
    assert_eq!(json.progress, expected);
    assert_eq!(json.progress, GOLD_VERBOSE);
    assert!(serde_json::from_str::<serde_json::Value>(&json.stdout).is_ok());
    assert_eq!(json.stderr, "");
}

#[test]
fn configure_overrides_injected_progress_flags() {
    let mut progress = Progress::with_writer(true, Vec::new());
    progress.configure(true, false);
    assert_eq!(progress.mode(), ProgressMode::Silent);
    progress.configure(true, true);
    assert_eq!(progress.mode(), ProgressMode::Lines);
    progress.report("阶段").unwrap();
    assert_eq!(text(progress.into_inner()), "阶段\n");
}

// ------------------------------------------------------------ IMEWL_DEBUG

#[test]
fn debug_enabled_only_for_exactly_one() {
    assert!(runner::debug_enabled_with(|_| Some("1".to_string())));
    assert!(!runner::debug_enabled_with(|_| Some("0".to_string())));
    assert!(!runner::debug_enabled_with(|_| Some("  ".to_string())));
    assert!(!runner::debug_enabled_with(|_| None));
}

#[test]
fn imewl_debug_emits_error_chain_and_backtrace_only_in_debug_mode() {
    let error = CliError::new(ErrorCode::InternalError, "内部故障");
    let report = runner::debug_report(&error);
    assert!(report.contains("错误链: 内部故障"));
    assert!(report.contains("backtrace"));

    let quiet = execute(&argv_with(&["--json"]), false, false, |_, _| {
        Err(error.clone())
    });
    assert!(!quiet.stderr.contains("backtrace"));
    assert!(!quiet.stdout.contains("错误链"));

    let debug = execute(&argv_with(&["--json"]), true, false, |_, _| Err(error));
    assert_eq!(debug.code, ExitCodes::INTERNAL_ERROR);
    assert!(debug.stderr.contains("错误链: 内部故障"));
    assert!(debug.stderr.contains("backtrace"));
    assert!(serde_json::from_str::<serde_json::Value>(&debug.stdout).is_ok());

    // 非内部错误即使 debug=true 也不输出堆栈。
    let usage = execute(&argv_with(&["--json"]), true, false, |_, _| {
        Err(CliError::new(ErrorCode::InvalidRank, "词频参数错误"))
    });
    assert_eq!(usage.code, ExitCodes::USAGE_ERROR);
    assert!(!usage.stderr.contains("backtrace"));
}

#[test]
fn imewl_debug_env_is_read_by_run_entry() {
    let _guard = ENV_LOCK.lock().unwrap();
    let key = runner::DEBUG_ENV;
    unsafe { std::env::set_var(key, "1") };
    assert!(runner::debug_enabled());
    unsafe { std::env::set_var(key, "0") };
    assert!(!runner::debug_enabled());
    unsafe { std::env::remove_var(key) };
    assert!(!runner::debug_enabled());
}

// ------------------------------------------------------------ IMEWL_LLM_KEY

fn fake_env(value: Option<&str>) -> impl FnOnce(&str) -> Option<String> {
    let owned = value.map(str::to_string);
    move |key| {
        assert_eq!(key, runner::LLM_KEY_ENV);
        owned.clone()
    }
}

#[test]
fn llm_key_env_is_default_with_explicit_key_taking_precedence() {
    let mut args = match parse_from(["imewlconverter", "--list-formats"]) {
        CliOutcome::Run(args) => *args,
        other => panic!("期望 Run，实际 {other:?}"),
    };
    assert_eq!(runner::effective_llm_key_with(&args, fake_env(None)), None);
    assert_eq!(
        runner::effective_llm_key_with(&args, fake_env(Some("sk-env"))),
        Some("sk-env".to_string())
    );
    runner::apply_env_defaults_with(&mut args, fake_env(Some("sk-env")));
    assert_eq!(args.llm_key.as_deref(), Some("sk-env"));
    assert_eq!(
        runner::effective_llm_key_with(&args, fake_env(Some("sk-other"))),
        Some("sk-env".to_string())
    );

    args.llm_key = Some("  ".to_string());
    assert_eq!(
        runner::effective_llm_key_with(&args, fake_env(Some("sk-env"))),
        Some("sk-env".to_string())
    );
    assert_eq!(
        runner::effective_llm_key_with(&args, fake_env(Some("  "))),
        None
    );
}

#[test]
fn imewl_llm_key_env_is_injected_into_conversion_args() {
    let _guard = ENV_LOCK.lock().unwrap();
    unsafe { std::env::set_var(runner::LLM_KEY_ENV, "sk-from-env") };
    let captured = execute(&argv_with(&["-r", "llm"]), false, false, |args, _| {
        assert_eq!(args.llm_key.as_deref(), Some("sk-from-env"));
        assert_eq!(args.rank_generator.as_deref(), Some("llm"));
        Ok(success_result())
    });
    unsafe { std::env::remove_var(runner::LLM_KEY_ENV) };
    assert_eq!(captured.code, ExitCodes::SUCCESS);
}

// ------------------------------------------------------------ --list-formats

#[test]
fn list_formats_human_mode_exits_zero_with_two_sections() {
    let captured = execute(&["--list-formats"], false, false, |_, _| {
        panic!("清单模式不应调用转换回调")
    });
    assert_eq!(captured.code, ExitCodes::SUCCESS);
    assert_eq!(captured.stdout, list_formats_text());
    assert!(captured.stdout.contains("支持的输入格式："));
    assert!(captured.stdout.contains("支持的输出格式："));
    assert_eq!(captured.stderr, "");
    assert_eq!(captured.progress, "");
}

#[test]
fn list_formats_json_mode_exits_zero_with_schema_and_both_directions() {
    let captured = execute(&["--list-formats", "--json"], false, false, |_, _| {
        panic!("清单模式不应调用转换回调")
    });
    assert_eq!(captured.code, ExitCodes::SUCCESS);
    assert_eq!(captured.stdout, json_formats());
    let value: serde_json::Value = serde_json::from_str(&captured.stdout).unwrap();
    assert_eq!(value["schema"], 1);
    assert_eq!(value["ok"], true);
    assert_eq!(value["importFormats"].as_array().unwrap().len(), 56);
    assert_eq!(value["exportFormats"].as_array().unwrap().len(), 49);
    assert_eq!(captured.stderr, "");
    assert_eq!(captured.progress, "");
}
