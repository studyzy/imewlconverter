// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 进度输出（任务 5.4）：终端行内刷新、重定向静默、`--verbose` 逐行、`--json` 默认静默。
//!
//! 判定顺序与 `cli-output-contract` 规格一致：
//! `--verbose`（含 `--json --verbose`）逐行；否则 `--json` 或 stderr 非终端时静默；
//! 其余（人读模式 + 终端）用 `\r` 在同一行刷新。

use std::io::{self, IsTerminal, Stderr, Write};

/// 进度输出模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressMode {
    /// 不写任何进度文本。
    Silent,
    /// `\r` 行内刷新，不逐行累积。
    Inline,
    /// 每条消息一行。
    Lines,
}

impl ProgressMode {
    pub fn resolve(json: bool, verbose: bool, stderr_is_terminal: bool) -> Self {
        if verbose {
            ProgressMode::Lines
        } else if json || !stderr_is_terminal {
            ProgressMode::Silent
        } else {
            ProgressMode::Inline
        }
    }
}

/// 进度写入器；`W` 可注入以便契约测试断言字节。
pub struct Progress<W: Write = Stderr> {
    writer: W,
    stderr_is_terminal: bool,
    mode: ProgressMode,
    last_len: usize,
}

impl Progress<Stderr> {
    /// 真实 stderr：用 `IsTerminal` 判定终端后配置模式。
    pub fn for_stderr(json: bool, verbose: bool) -> Self {
        let mut progress = Self::with_writer(io::stderr().is_terminal(), io::stderr());
        progress.configure(json, verbose);
        progress
    }
}

impl<W: Write> Progress<W> {
    /// `stderr_is_terminal` 由调用方判定（真实入口用 `io::stderr().is_terminal()`）。
    pub fn with_writer(stderr_is_terminal: bool, writer: W) -> Self {
        Self {
            writer,
            stderr_is_terminal,
            mode: ProgressMode::Silent,
            last_len: 0,
        }
    }

    /// 按 CLI 选项重新解析模式；`run_with` 在 `Run` 分支调用，保证 `--json` 静默。
    pub fn configure(&mut self, json: bool, verbose: bool) {
        self.mode = ProgressMode::resolve(json, verbose, self.stderr_is_terminal);
        self.last_len = 0;
    }

    pub fn mode(&self) -> ProgressMode {
        self.mode
    }

    /// 一条阶段消息（如「正在过滤...」「正在生成编码...」）。
    pub fn report(&mut self, message: &str) -> io::Result<()> {
        match self.mode {
            ProgressMode::Silent => Ok(()),
            ProgressMode::Lines => {
                self.writer.write_all(message.as_bytes())?;
                self.writer.write_all(b"\n")
            }
            ProgressMode::Inline => {
                let clear = " ".repeat(self.last_len.saturating_sub(message.len()));
                self.writer.write_all(b"\r")?;
                self.writer.write_all(message.as_bytes())?;
                self.writer.write_all(clear.as_bytes())?;
                self.writer.flush()?;
                self.last_len = message.len();
                Ok(())
            }
        }
    }

    /// 行内刷新结束后补换行，避免覆盖 shell 提示符。
    pub fn finish(&mut self) -> io::Result<()> {
        if self.mode == ProgressMode::Inline && self.last_len > 0 {
            self.writer.write_all(b"\n")?;
            self.last_len = 0;
        }
        Ok(())
    }

    pub fn into_inner(self) -> W {
        self.writer
    }
}

impl<W: Write + 'static> Progress<W> {
    /// 擦除具体写入器类型，供 `runner::DynProgress` 注入回调。
    pub fn boxed(self) -> Progress<Box<dyn Write>> {
        Progress {
            writer: Box::new(self.writer),
            stderr_is_terminal: self.stderr_is_terminal,
            mode: self.mode,
            last_len: self.last_len,
        }
    }
}
