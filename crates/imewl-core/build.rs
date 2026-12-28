// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 版本注入：算法集中在共享 `build/version.rs`，本文件只负责调用。
#[path = "../../build/version.rs"]
mod version;

fn main() {
    version::run();
}
