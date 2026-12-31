// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 领域模型、选项 DTO、格式 trait、转换管道、过滤器、编码生成器与错误类型。

/// 由构建脚本 `cargo:rustc-env=IMEWL_VERSION` 注入的版本号，与 `--version`、GUI 关于对话框同源。
pub const VERSION: &str = env!("IMEWL_VERSION");

pub mod chinese_convert;
pub mod code_generation;
pub mod error;
pub mod filters;
pub mod formats;
pub mod model;
pub mod options;
pub mod pipeline;
pub mod request;
pub mod shuangpin;
pub mod word_rank;
