// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 编译级验证：`build.rs` 生成的 `MainWindow` 与 `ui.rs` 桥接代码可编译。
//! 本机无显示环境，故不实例化窗口、不启动事件循环（启动冒烟由 6.8/人工清单接续）。

#![allow(dead_code)]

#[path = "../src/app_state.rs"]
mod app_state;
#[path = "../src/ui.rs"]
mod ui;

#[test]
fn generated_component_and_bridge_compile() {
    let _ = std::any::type_name::<ui::MainWindow>();
    let _ = app_state::WINDOW_TITLE;
    let _ = ui::push_state as fn(&ui::MainWindow, &app_state::AppState);
    let _ = ui::pull_state as fn(&ui::MainWindow, &mut app_state::AppState);
}

#[test]
fn preview_display_caps_very_long_text() {
    let short = "深蓝\n";
    assert_eq!(ui::preview_display_text(short).as_str(), short);

    let long = "词".repeat(25_000);
    let capped = ui::preview_display_text(&long);
    let text = capped.as_str();
    assert!(text.starts_with(&"词".repeat(20_000)));
    assert!(text.contains("完整结果请保存到文件"));
    assert!(text.chars().count() < 20_100);
}

#[test]
fn format_icon_source_maps_categories_and_falls_back_to_generic() {
    // 同类别格式共享同一中性徽标，避免 SVG 重复内嵌；图标为仓库自创，不含第三方品牌图形。
    assert_eq!(
        ui::format_icon_source("sgpy"),
        ui::format_icon_source("scel")
    );
    assert_eq!(
        ui::format_icon_source("qqpy"),
        ui::format_icon_source("qqwb")
    );
    assert_eq!(
        ui::format_icon_source("gboard"),
        ui::format_icon_source("gboardbin")
    );
    assert_ne!(
        ui::format_icon_source("ggpy"),
        ui::format_icon_source("gboard")
    );
    assert_eq!(
        ui::format_icon_source("win10mspy"),
        ui::format_icon_source("win10mswb")
    );
    assert_eq!(
        ui::format_icon_source("bdpy"),
        ui::format_icon_source("bdsj")
    );
    assert_eq!(
        ui::format_icon_source("rime"),
        ui::format_icon_source("rimedb")
    );
    assert_ne!(
        ui::format_icon_source("sgpy"),
        ui::format_icon_source("bdpy")
    );
    let generic = ui::format_icon_source("generic-probe");
    for category in [
        "sgpy", "qqpy", "wetype", "ggpy", "bing", "mspy", "plist", "rime", "bdpy", "ifly",
    ] {
        assert_ne!(
            generic,
            ui::format_icon_source(category),
            "{category} 不应与通用图标相同"
        );
    }
    assert_eq!(generic, ui::format_icon_source("self"));
    assert_eq!(generic, ui::format_icon_source("word"));
    // 超音速录是独立速录软件，与腾讯无关，使用通用中性徽标（不引入第三方牌标）。
    assert_eq!(generic, ui::format_icon_source("cysl"));
    // Emoji 使用独立徽标，不再是通用图标。
    assert_ne!(generic, ui::format_icon_source("emoji"));
    // 五笔86/98/新世纪共用一个图标；极点五笔 / 极点郑码 / 极点五笔 .mb 共用同一中性徽标。
    assert_eq!(
        ui::format_icon_source("wb86"),
        ui::format_icon_source("wb98")
    );
    assert_eq!(ui::format_icon_source("jd"), ui::format_icon_source("jdmb"));
    assert_eq!(ui::format_icon_source("jd"), ui::format_icon_source("jdzm"));
    assert_ne!(ui::format_icon_source("wb86"), ui::format_icon_source("jd"));
    assert_ne!(ui::format_icon_source("jd"), generic);
    assert_ne!(
        ui::format_icon_source("wb86"),
        ui::format_icon_source("sxpy")
    );
    assert_ne!(
        ui::format_icon_source("sxpy"),
        ui::format_icon_source("xywb")
    );
    assert_ne!(ui::format_icon_source("xiaoxiao"), generic);
    // 仓颉平台使用自创中性徽标，且与青简及通用图标区分开（不保留上游第三方图标）。
    assert_ne!(ui::format_icon_source("cjpt"), generic);
    assert_ne!(
        ui::format_icon_source("cjpt"),
        ui::format_icon_source("qingjiantsv")
    );
    assert!(ui::format_icon_source("cjpt").starts_with(b"<svg"));
}

#[test]
fn format_icons_model_matches_format_list_length() {
    let formats = app_state::Formats::load();
    for (list, model) in [
        (&formats.import, ui::format_icons(&formats.import)),
        (&formats.export, ui::format_icons(&formats.export)),
    ] {
        assert_eq!(slint::Model::row_count(&model), list.len() + 1);
        // 每个格式都有图标源（占位符行除外）。
        for item in list {
            assert!(!ui::format_icon_source(&item.id).is_empty());
            assert!(ui::format_icon_source(&item.id).starts_with(b"<svg"));
        }
    }
}
