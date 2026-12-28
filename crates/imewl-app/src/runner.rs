// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! CLI 运行器（任务 5.4）：`CliOutcome` 分流、退出码 0–4 映射、进度/环境变量/
//! `IMEWL_DEBUG` 堆栈控制与 `--list-formats` 双模式。
//!
//! 实际转换由二进制入口注入回调（`run` / `run_with` 的 `convert` 参数），本模块不依赖
//! 转换管道；回调 panic 经 `catch_unwind` 兜底为 `internal-error`/4。

use std::io::Write;
use std::panic::{self, AssertUnwindSafe};

use imewl_core::error::{CliError, ErrorCode, ExitCodes};
use imewl_core::request::ConversionResult;

use crate::cli::{CliArgs, CliOutcome, parse};
use crate::output::{OutputWriter, human_error, json_failure, json_outputs};
use crate::progress::Progress;

/// `--llm-key` 缺省环境变量。
pub const LLM_KEY_ENV: &str = "IMEWL_LLM_KEY";
/// 内部错误时输出错误链/backtrace 的开关值（`1`）。
pub const DEBUG_ENV: &str = "IMEWL_DEBUG";

/// 进度阶段文案（规格「进度输出与详细日志」示例）。
pub const STAGE_FILTER: &str = "正在过滤...";
pub const STAGE_RANK: &str = "正在生成词频...";
pub const STAGE_CODE: &str = "正在生成编码...";

/// 可注入写入器的进度句柄，供转换回调回报阶段消息。
pub type DynProgress = Progress<Box<dyn Write>>;

pub fn import_message(index: usize, total: usize, path: &str) -> String {
    format!("正在导入文件 {index}/{total}: {path}")
}

pub fn export_message(entries: usize) -> String {
    format!("正在导出 {entries} 条词条...")
}

/// `IMEWL_DEBUG=1` 才启用调试输出。
pub fn debug_enabled() -> bool {
    debug_enabled_with(|key| std::env::var(key).ok())
}

/// 可注入环境变量查表，供契约测试使用。
pub fn debug_enabled_with<F>(env: F) -> bool
where
    F: FnOnce(&str) -> Option<String>,
{
    env(DEBUG_ENV).is_some_and(|value| value.trim() == "1")
}

/// 显式 `--llm-key` 优先，其次 `IMEWL_LLM_KEY`；空值视为未提供。
pub fn effective_llm_key(args: &CliArgs) -> Option<String> {
    effective_llm_key_with(args, |key| std::env::var(key).ok())
}

/// 可注入环境变量查表版本的 [`effective_llm_key`]。
pub fn effective_llm_key_with<F>(args: &CliArgs, env: F) -> Option<String>
where
    F: FnOnce(&str) -> Option<String>,
{
    args.llm_key
        .clone()
        .filter(|key| !key.trim().is_empty())
        .or_else(|| env(LLM_KEY_ENV))
        .filter(|key| !key.trim().is_empty())
}

/// 把环境变量缺省注入解析结果，供 5.1 的参数映射直接消费 `CliArgs.llm_key`。
pub fn apply_env_defaults(args: &mut CliArgs) {
    args.llm_key = effective_llm_key(args);
}

/// 可注入环境变量查表版本的 [`apply_env_defaults`]。
pub fn apply_env_defaults_with<F>(args: &mut CliArgs, env: F)
where
    F: FnOnce(&str) -> Option<String>,
{
    args.llm_key = effective_llm_key_with(args, env);
}

/// 内部错误在 `IMEWL_DEBUG=1` 时的错误链与 backtrace；仅写 stderr。
pub fn debug_report(error: &CliError) -> String {
    let mut text = format!("调试信息 ({DEBUG_ENV}=1):\n错误链: {}\n", error.message);
    let mut source = std::error::Error::source(error);
    while let Some(err) = source {
        text.push_str(&format!("  由: {err}\n"));
        source = err.source();
    }
    text.push_str("backtrace:\n");
    text.push_str(&std::backtrace::Backtrace::force_capture().to_string());
    text.push('\n');
    text
}

/// 转换回调 panic → `internal-error`，消息只含可读部分，不含堆栈帧。
pub fn guard_conversion<F>(convert: F) -> Result<ConversionResult, CliError>
where
    F: FnOnce() -> Result<ConversionResult, CliError>,
{
    panic::catch_unwind(AssertUnwindSafe(convert)).unwrap_or_else(|payload| {
        Err(CliError::new(
            ErrorCode::InternalError,
            panic_message(payload.as_ref()),
        ))
    })
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    let detail = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str));
    match detail {
        Some(text) if !text.is_empty() => format!("未捕获的内部错误: {text}"),
        _ => "未捕获的内部错误".to_string(),
    }
}

/// 抑制默认 panic hook 的堆栈/位置外泄；调试模式保留一行 panic 信息。
pub fn install_panic_hook(debug: bool) {
    panic::set_hook(Box::new(move |info| {
        if debug {
            eprintln!("panic: {info}");
        }
    }));
}

/// 分流一个 [`CliOutcome`] 并返回退出码；`output` 原样返回以便注入式测试断言字节。
///
/// `convert` 只在 `Run` 且非 `--list-formats` 时调用；进度模式由 `args.json`/`args.verbose`
/// 在调用前重新配置，因此 `--json` 默认静默、`--verbose`（含 `--json --verbose`）逐行输出。
pub fn run_with<O, E, P, F>(
    outcome: CliOutcome,
    output: OutputWriter<O, E>,
    progress: &mut Progress<P>,
    debug: bool,
    convert: F,
) -> (i32, OutputWriter<O, E>)
where
    O: Write,
    E: Write,
    P: Write,
    F: FnOnce(&CliArgs, &mut Progress<P>) -> Result<ConversionResult, CliError>,
{
    match outcome {
        CliOutcome::Help(text) => (ExitCodes::SUCCESS, write_raw_stdout(output, &text)),
        CliOutcome::Version(text) => (
            ExitCodes::SUCCESS,
            write_raw_stdout(output, &format!("{text}\n")),
        ),
        CliOutcome::LegacyMigration(_) => {
            let mut output = output;
            let _ = output.write_legacy_migration();
            (ExitCodes::USAGE_ERROR, output)
        }
        CliOutcome::Error(err) => write_failure(output, &err, debug),
        CliOutcome::Run(mut args) => {
            apply_env_defaults(&mut args);
            let mut output = output;
            if args.list_formats {
                let _ = output.write_list_formats();
                return (ExitCodes::SUCCESS, output);
            }
            progress.configure(args.json, args.verbose);
            let result = guard_conversion(|| convert(&args, progress));
            let _ = progress.finish();
            match result {
                Ok(mut result) => {
                    let code = result.exit_code();
                    if args.json {
                        result.outputs =
                            json_outputs(args.output.as_deref(), result.exported_count);
                    }
                    let _ = output.write_success(&result);
                    (code, output)
                }
                Err(err) => write_failure(output, &err, debug),
            }
        }
    }
}

fn write_failure<O: Write, E: Write>(
    mut output: OutputWriter<O, E>,
    err: &CliError,
    debug: bool,
) -> (i32, OutputWriter<O, E>) {
    let code = err.exit_code();
    let _ = output.write_error(err);
    let output = if debug && err.code == ErrorCode::InternalError {
        write_stderr_text(output, &debug_report(err))
    } else {
        output
    };
    (code, output)
}

fn write_raw_stdout<O: Write, E: Write>(
    output: OutputWriter<O, E>,
    text: &str,
) -> OutputWriter<O, E> {
    let json = output.is_json();
    let (mut stdout, stderr) = output.into_inner();
    let _ = stdout.write_all(text.as_bytes());
    OutputWriter::with_writers(json, stdout, stderr)
}

fn write_stderr_text<O: Write, E: Write>(
    output: OutputWriter<O, E>,
    text: &str,
) -> OutputWriter<O, E> {
    let json = output.is_json();
    let (stdout, mut stderr) = output.into_inner();
    let _ = stderr.write_all(text.as_bytes());
    OutputWriter::with_writers(json, stdout, stderr)
}

/// 真实入口：解析 `std::env::args_os()`、装配 stdio 写入器并兜底所有 panic。
///
/// 二进制入口只需提供转换回调，例如
/// `std::process::exit(imewl_app::runner::run(|args, progress| { ... }))`。
pub fn run<F>(convert: F) -> i32
where
    F: FnOnce(&CliArgs, &mut DynProgress) -> Result<ConversionResult, CliError>,
{
    let debug = debug_enabled();
    install_panic_hook(debug);
    let json = std::env::args_os().skip(1).any(|arg| arg == "--json");
    let verbose = std::env::args_os().skip(1).any(|arg| arg == "--verbose");
    let outcome = parse();
    let output = OutputWriter::new(json);
    let mut progress = Progress::for_stderr(json, verbose).boxed();

    match panic::catch_unwind(AssertUnwindSafe(|| {
        run_with(outcome, output, &mut progress, debug, convert)
    })) {
        Ok((code, _)) => code,
        Err(payload) => {
            let err = CliError::new(ErrorCode::InternalError, panic_message(payload.as_ref()));
            if json {
                print!("{}", json_failure(&err));
            } else {
                eprint!("{}", human_error(&err));
            }
            if debug {
                eprint!("{}", debug_report(&err));
            }
            ExitCodes::INTERNAL_ERROR
        }
    }
}
