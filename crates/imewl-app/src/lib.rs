// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 共享应用服务与完整 CLI 实现（参数映射、请求组装、输出写入器、退出码、`--json`）。

pub mod assembly;
pub mod cli;
pub mod filter_spec;
pub mod output;
pub mod preview;
pub mod progress;
pub mod request_factory;
pub mod runner;
pub mod split_merge;
