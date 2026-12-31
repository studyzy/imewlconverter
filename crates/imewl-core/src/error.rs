// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 结构化错误模型：CLI 错误码/退出码契约、逐文件错误与 `thiserror` 具名变体。

use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// CLI 退出码常量（契约见 `docs/MIGRATION.md`）。
pub struct ExitCodes;

impl ExitCodes {
    pub const SUCCESS: i32 = 0;
    pub const USAGE_ERROR: i32 = 1;
    pub const INPUT_ERROR: i32 = 2;
    pub const PARTIAL_SUCCESS: i32 = 3;
    pub const INTERNAL_ERROR: i32 = 4;
}

/// `--json` 失败输出中的 `error.code`，与既有枚举一一对应。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCode {
    MissingOption,
    UnknownFormat,
    InvalidFilter,
    InvalidSpec,
    InvalidRank,
    InvalidShuangpin,
    InputNotFound,
    ConversionFailed,
    InternalError,
}

impl ErrorCode {
    pub const ALL: [ErrorCode; 9] = [
        ErrorCode::MissingOption,
        ErrorCode::UnknownFormat,
        ErrorCode::InvalidFilter,
        ErrorCode::InvalidSpec,
        ErrorCode::InvalidRank,
        ErrorCode::InvalidShuangpin,
        ErrorCode::InputNotFound,
        ErrorCode::ConversionFailed,
        ErrorCode::InternalError,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            ErrorCode::MissingOption => "missing-option",
            ErrorCode::UnknownFormat => "unknown-format",
            ErrorCode::InvalidFilter => "invalid-filter",
            ErrorCode::InvalidSpec => "invalid-spec",
            ErrorCode::InvalidRank => "invalid-rank",
            ErrorCode::InvalidShuangpin => "invalid-shuangpin",
            ErrorCode::InputNotFound => "input-not-found",
            ErrorCode::ConversionFailed => "conversion-failed",
            ErrorCode::InternalError => "internal-error",
        }
    }

    /// conversion-failed / input-not-found → 2；internal-error → 4；其余 → 1。
    pub const fn exit_code(self) -> i32 {
        match self {
            ErrorCode::ConversionFailed | ErrorCode::InputNotFound => ExitCodes::INPUT_ERROR,
            ErrorCode::InternalError => ExitCodes::INTERNAL_ERROR,
            _ => ExitCodes::USAGE_ERROR,
        }
    }
}

impl std::fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ErrorCode {
    type Err = UnknownErrorCode;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        ErrorCode::ALL
            .into_iter()
            .find(|code| code.as_str() == s)
            .ok_or(UnknownErrorCode(s.to_string()))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("未知错误码: {0}")]
pub struct UnknownErrorCode(pub String);

/// CLI 结构化错误：`code` 机器可读、`target` 定位参数（适用时）、`message` 人读。
/// 字段顺序对应 `--json` 失败输出中 `error` 对象的字段顺序。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{message}")]
pub struct CliError {
    pub code: ErrorCode,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub target: Option<String>,
    pub message: String,
}

impl CliError {
    pub const MISSING_OPTION: &'static str = "missing-option";
    pub const UNKNOWN_FORMAT: &'static str = "unknown-format";
    pub const INVALID_FILTER: &'static str = "invalid-filter";
    pub const INVALID_SPEC: &'static str = "invalid-spec";
    pub const INVALID_RANK: &'static str = "invalid-rank";
    pub const INVALID_SHUANGPIN: &'static str = "invalid-shuangpin";
    pub const INPUT_NOT_FOUND: &'static str = "input-not-found";
    pub const CONVERSION_FAILED: &'static str = "conversion-failed";
    pub const INTERNAL_ERROR: &'static str = "internal-error";

    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            target: None,
            message: message.into(),
        }
    }

    pub fn with_target(
        code: ErrorCode,
        target: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            target: Some(target.into()),
            message: message.into(),
        }
    }

    pub fn code_str(&self) -> &'static str {
        self.code.as_str()
    }

    pub fn exit_code(&self) -> i32 {
        self.code.exit_code()
    }
}

/// 单条逐文件错误，供 CLI/GUI 展示与 `--json` 的 `result.errors` 消费。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversionError {
    pub file: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub exception_type: Option<String>,
}

impl ConversionError {
    pub fn new(file: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            file: file.into(),
            message: message.into(),
            exception_type: None,
        }
    }

    pub fn with_exception_type(mut self, exception_type: impl Into<String>) -> Self {
        self.exception_type = Some(exception_type.into());
        self
    }
}

/// 核心层错误：具名变体 + `Result` 传播，用户输入路径不 unwrap/panic。
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("{0}")]
    Cli(#[from] CliError),
    #[error("I/O 错误: {0}")]
    Io(#[from] std::io::Error),
    #[error("导入 {file} 失败: {message}")]
    Import {
        file: String,
        message: String,
        exception_type: Option<String>,
    },
    #[error("导出 {file} 失败: {message}")]
    Export {
        file: String,
        message: String,
        exception_type: Option<String>,
    },
    #[error("编码生成失败: {0}")]
    CodeGeneration(String),
    #[error("简繁转换失败: {0}")]
    ChineseConversion(String),
    #[error("词频生成失败: {0}")]
    WordRank(String),
    #[error("双拼转换失败: {0}")]
    Shuangpin(String),
    #[error("转换已取消")]
    Cancelled,
    #[error("内部错误: {0}")]
    Internal(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;

impl CoreError {
    /// 未捕获错误统一分类到 CLI 错误码；参数类错误保持原码。
    pub fn to_cli_error(&self) -> CliError {
        match self {
            CoreError::Cli(err) => err.clone(),
            CoreError::Import { message, .. } | CoreError::Export { message, .. } => {
                CliError::new(ErrorCode::ConversionFailed, message.clone())
            }
            CoreError::Cancelled => CliError::new(ErrorCode::ConversionFailed, self.to_string()),
            other => CliError::new(ErrorCode::InternalError, other.to_string()),
        }
    }

    /// 逐文件错误累积入口；仅导入/导出失败产生结构化条目。
    pub fn to_conversion_error(&self, file: &str) -> Option<ConversionError> {
        match self {
            CoreError::Import {
                message,
                exception_type,
                ..
            }
            | CoreError::Export {
                message,
                exception_type,
                ..
            } => {
                let mut error = ConversionError::new(file, message);
                if let Some(kind) = exception_type {
                    error = error.with_exception_type(kind);
                }
                Some(error)
            }
            _ => None,
        }
    }
}

impl From<CoreError> for CliError {
    fn from(err: CoreError) -> Self {
        err.to_cli_error()
    }
}

impl From<&CoreError> for CliError {
    fn from(err: &CoreError) -> Self {
        err.to_cli_error()
    }
}
