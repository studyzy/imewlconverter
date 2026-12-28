// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! CLI 二进制入口：`imewl_app::runner::run` 负责 parse/stdio/env/panic hook 与退出码，
//! 转换回调由 `imewl_app::assembly` 装配真实转换管道与格式实现。

fn main() {
    std::process::exit(imewl_app::runner::run(imewl_app::assembly::convert));
}
