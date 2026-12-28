// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! macOS 未打包运行（如 `cargo run`）时的应用外观补齐：Dock 图标与菜单栏应用名。
//!
//! 打包为 `.app` 时这些信息来自 `Info.plist` 与 `AppIcon.icns`；直接运行可执行文件时
//! 系统只能拿到二进制名与通用 exec 图标，需要运行时补上。

/// 与窗口、关于对话框共用的应用图标（PNG，用于运行时设置 Dock 图标）。
#[cfg(target_os = "macos")]
const APP_ICON_PNG: &[u8] = include_bytes!("../ui/app-icon.png");

/// 设置 Dock 中显示的应用图标。
#[cfg(target_os = "macos")]
pub fn set_dock_icon() {
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::{MainThreadMarker, NSData};

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(APP_ICON_PNG);
    let Some(image) = NSImage::initWithData(mtm.alloc::<NSImage>(), &data) else {
        return;
    };
    // SAFETY: 在主线程为当前应用设置图标，图像对象仅在本进程内使用。
    unsafe {
        NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image));
    }
}

#[cfg(not(target_os = "macos"))]
pub fn set_dock_icon() {}

/// 修改菜单栏首个菜单（应用菜单）的标题。
#[cfg(target_os = "macos")]
pub fn set_app_menu_title(title: &str) {
    use objc2_app_kit::NSApplication;
    use objc2_foundation::{MainThreadMarker, NSString};

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let Some(main_menu) = app.mainMenu() else {
        return;
    };
    if let Some(item) = main_menu.itemAtIndex(0)
        && let Some(submenu) = item.submenu()
    {
        submenu.setTitle(&NSString::from_str(title));
    }
}

#[cfg(not(target_os = "macos"))]
pub fn set_app_menu_title(_title: &str) {}
