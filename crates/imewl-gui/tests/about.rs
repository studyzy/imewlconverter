// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 任务 6.6 单元测试：参数分流、AttachConsole 失败仍委托 CLI、版本一致性与帮助/关于/官网/捐赠入口。
//! 本机无显示环境，故只覆盖纯逻辑，不实例化窗口、不启动事件循环。

#![allow(dead_code)]

use std::cell::Cell;

#[path = "../src/about.rs"]
mod about;

use about::{APP_NAME, DONATE_INFO, DONATE_URL, Entry, LaunchMode, WEBSITE_URL};

#[test]
fn no_args_launch_gui_without_attaching_console() {
    let attached = Cell::new(false);
    let mode = about::launch_mode(["imewlconverter-gui"], || {
        attached.set(true);
        true
    });
    assert_eq!(mode, LaunchMode::Gui);
    assert!(!attached.get(), "无参数时不应尝试附着控制台");
}

#[test]
fn args_launch_cli_when_console_attached() {
    assert_eq!(
        about::launch_mode(["imewlconverter-gui", "--version"], || true),
        LaunchMode::Cli
    );
    assert_eq!(
        about::launch_mode(["imewlconverter-gui", "-i", "scel"], || true),
        LaunchMode::Cli
    );
}

#[test]
fn failed_attach_still_delegates_cli_when_args_present() {
    let attempted = Cell::new(false);
    let mode = about::launch_mode(["imewlconverter-gui", "--version"], || {
        attempted.set(true);
        false
    });
    assert_eq!(mode, LaunchMode::Cli);
    assert!(attempted.get(), "带参数时仍应尝试附着控制台以便输出");

    // 模拟已附加父控制台（AttachConsole 返回 ERROR_ACCESS_DENIED）场景
    assert_eq!(
        about::launch_mode(["imewlconverter-gui", "-i", "scel"], || false),
        LaunchMode::Cli
    );
}

#[cfg(not(windows))]
#[test]
fn non_windows_attach_always_succeeds() {
    assert!(about::attach_parent_console());
    assert_eq!(
        about::launch_mode(
            ["imewlconverter-gui", "--help"],
            about::attach_parent_console
        ),
        LaunchMode::Cli
    );
}

#[test]
fn about_version_matches_cli_version_and_build_injection() {
    assert_eq!(about::version(), imewl_core::VERSION);
    assert_eq!(about::version_text(), imewl_app::cli::version_text());
    let version_text = about::version_text();
    assert!(version_text.starts_with(imewl_core::VERSION));
    assert!(version_text.contains(imewl_app::cli::LICENSE_NAME));
    assert!(version_text.contains(imewl_app::cli::COPYRIGHT_LINE));
    assert!(version_text.contains(imewl_app::cli::NO_WARRANTY_LINE));
    let text = about::about_text();
    assert!(text.contains(APP_NAME));
    assert!(text.contains(&about::display_version()));
    assert!(text.contains("github.com/studyzy/imewlconverter"));
    assert!(text.contains(imewl_app::cli::LICENSE_NAME));
    assert!(text.contains(imewl_app::cli::COPYRIGHT_LINE));
    assert!(text.contains(imewl_app::cli::NO_WARRANTY_LINE));
    assert!(text.contains("THIRD_PARTY_NOTICES.md"));
    assert_eq!(
        about::window_title(),
        format!("{APP_NAME} {}", about::display_version())
    );
    assert_ne!(about::display_version(), "0.0.0");
    // 命令行帮助仍复用 imewl-app 的 CLI 帮助文本
    assert!(imewl_app::cli::help_text().contains("Usage:"));
}

#[test]
fn help_entry_uses_changelog_text() {
    let text = about::help_text();
    assert!(text.contains("版本更新记录"));
    assert!(text.contains("3.5版"));
    assert_eq!(Entry::Help.content(), text);
}

#[test]
fn gui_binary_delegates_cli_version_and_exit_code() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_imewlconverter-gui"))
        .arg("--version")
        .output()
        .expect("运行 GUI 二进制失败");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).expect("stdout 非 UTF-8"),
        format!("{}\n", imewl_app::cli::version_text())
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn gui_binary_delegates_cli_help() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_imewlconverter-gui"))
        .arg("--help")
        .output()
        .expect("运行 GUI 二进制失败");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).expect("stdout 非 UTF-8"),
        imewl_app::cli::help_text()
    );
}

#[test]
fn about_dialog_exposes_about_slint_attribution() {
    let dialogs = include_str!("../ui/dialogs.slint");
    assert!(
        dialogs.contains("AboutSlint"),
        "Slint Royalty-free 2.0 要求显示 AboutSlint"
    );
    assert!(dialogs.contains("std-widgets.slint"));
    assert!(dialogs.contains("export component AboutDialog"));
}

#[test]
fn entries_have_labels_and_content() {
    let labels: Vec<_> = [Entry::Help, Entry::About, Entry::Website, Entry::Donate]
        .iter()
        .map(|entry| entry.label())
        .collect();
    assert_eq!(labels, ["帮助", "关于", "访问官网", "捐赠"]);
    assert_eq!(Entry::About.content(), about::about_text());
    assert_eq!(Entry::Website.content(), WEBSITE_URL);
    assert_eq!(
        Entry::Donate.content(),
        format!("{DONATE_URL}\n{DONATE_INFO}")
    );
    assert!(about::about_text().contains("github.com/studyzy/imewlconverter"));
    assert_eq!(Entry::Help.content(), about::help_text());
}
