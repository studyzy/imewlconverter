// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! Slint 视图与对话框、GUI 状态模型、工作线程调度与设置持久化。

pub mod about;
pub mod app_state;
pub mod config_dialogs;
#[cfg(windows)]
pub mod file_drop;
pub mod macos;
pub mod settings;
pub mod tools_ui;
pub mod ui;
pub mod worker;
