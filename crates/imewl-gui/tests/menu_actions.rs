// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 高级设置 / 帮助菜单的动作接线契约测试（无头）。
//!
//! `ui/main-window.slint` 用 `advanced-action-ids` / `help-action-ids` 把菜单项
//! 映射为字符串 id，`MenuPanel.activated` 把它传给 `MainWindow.menu-action`，
//! 再由 `bin/imewlconverter-gui.rs` 的 `on_menu_action` 分发。分发末尾是 `_ => {}`，
//! 因此**漏接某个菜单项不会有任何编译错误或运行错误**，只会被静默吞掉。
//! 这里用编译期 `include_str!` 做双向比对，把这份映射锁成契约。

use std::collections::BTreeSet;

const MAIN_WINDOW: &str = include_str!("../ui/main-window.slint");
const DIALOGS: &str = include_str!("../ui/dialogs.slint");
const GUI_BIN: &str = include_str!("../src/bin/imewlconverter-gui.rs");

/// 从 `.slint` 里抽取 `property <[string]> <name>: [ ... ];` 的字符串数组。
fn slint_string_array(name: &str) -> Vec<String> {
    let marker = format!("property <[string]> {name}:");
    let start = MAIN_WINDOW
        .find(&marker)
        .unwrap_or_else(|| panic!("main-window.slint 中找不到 {marker}"));
    let rest = &MAIN_WINDOW[start + marker.len()..];
    let open = rest.find('[').expect("数组缺少 [");
    let close = rest.find("];").expect("数组缺少 ];");
    assert!(open < close, "{name} 的数组括号顺序异常");
    let body = &rest[open + 1..close];
    body.split(',')
        .map(|item| item.trim().trim_matches('"').trim().to_string())
        .collect()
}

/// 抽取 `on_menu_action` 闭包体内 `match id.as_str()` 的所有 `"xxx" =>` 分支。
fn menu_action_arms() -> BTreeSet<String> {
    let body = dispatch_body();
    let match_at = body
        .find("match id.as_str()")
        .expect("找不到 match id.as_str()");
    let arms = &body[match_at..];
    arms.split('\n')
        .filter_map(|line| {
            let line = line.trim();
            let after_quote = line.strip_prefix('"')?;
            let quote_end = after_quote.find('"')?;
            let rest_of_line = after_quote[quote_end + 1..].trim_start();
            if rest_of_line.starts_with("=>") {
                Some(after_quote[..quote_end].to_string())
            } else {
                None
            }
        })
        .collect()
}

/// 菜单里真正会触发 `activated` 的 id：分隔符 `""` 对应的 `—` 项 disabled。
fn effective_ids(name: &str, labels_name: &str) -> BTreeSet<String> {
    let ids = slint_string_array(name);
    let labels = slint_string_array(labels_name);
    assert_eq!(
        ids.len(),
        labels.len(),
        "{name} 与 {labels_name} 长度必须一致，否则 MenuPanel 的 index 会错位"
    );
    for (label, id) in labels.iter().zip(ids.iter()) {
        if label == "—" {
            assert_eq!(id, "", "分隔符 — 对应的 action id 必须为空");
        } else {
            assert!(!id.is_empty(), "菜单项 {label:?} 缺少 action id");
        }
    }
    ids.into_iter().filter(|id| !id.is_empty()).collect()
}

#[test]
fn advanced_menu_ids_match_dispatch_arms() {
    let ids = effective_ids("advanced-action-ids", "advanced-items");
    assert_eq!(ids.len(), 7, "高级设置菜单应有 7 个可触发项");
    let arms = menu_action_arms();
    let missing: Vec<_> = ids.difference(&arms).collect();
    assert!(
        missing.is_empty(),
        "高级菜单项未在 on_menu_action 中接线（会被 `_ => {{}}` 静默吞掉）: {missing:?}"
    );
}

#[test]
fn help_menu_ids_match_dispatch_arms() {
    let ids = effective_ids("help-action-ids", "help-items");
    assert_eq!(ids.len(), 6, "帮助菜单应有 6 个可触发项");
    let arms = menu_action_arms();
    let missing: Vec<_> = ids.difference(&arms).collect();
    assert!(
        missing.is_empty(),
        "帮助菜单项未在 on_menu_action 中接线（会被 `_ => {{}}` 静默吞掉）: {missing:?}"
    );
}

#[test]
fn every_dispatch_arm_is_a_menu_entry() {
    // 反向比对：防止接线里残留已删除菜单项的死分支。
    // `quit` 只来自 macOS 原生应用菜单（`menu-action("quit")`），不在两个面板里，
    // 由 `native_menu_actions_are_dispatched` 单独锁定，这里显式列为合法例外。
    let mut ids = effective_ids("advanced-action-ids", "advanced-items");
    ids.extend(effective_ids("help-action-ids", "help-items"));
    ids.insert("quit".to_string());
    let arms = menu_action_arms();
    let extras: Vec<_> = arms.difference(&ids).collect();
    assert!(
        extras.is_empty(),
        "on_menu_action 存在无菜单来源的死分支: {extras:?}"
    );
}

#[test]
fn native_menu_actions_are_dispatched() {
    // macOS 原生应用菜单的「关于」「退出」也走同一个 menu-action 回调。
    assert!(MAIN_WINDOW.contains(r#"root.menu-action("about");"#));
    assert!(MAIN_WINDOW.contains(r#"root.menu-action("quit");"#));
    let arms = menu_action_arms();
    assert!(arms.contains("about"));
    assert!(arms.contains("quit"));
}

// ---------------------------------------------------------------- 关于/帮助菜单入口

#[test]
fn info_menu_arms_use_about_module_text() {
    let arm_body = dispatch_body();
    for (id, text_fn) in [
        ("about", "about::about_text()"),
        ("help", "about::help_text()"),
        ("donate", "about::donate_text()"),
    ] {
        let arm = arm_slice(&arm_body, id);
        assert!(
            arm.contains(text_fn),
            "{id} 分支应使用 {text_fn}，实际: {arm}"
        );
        assert!(arm.contains("set_"), "{id} 分支应设置对话框可见性/文本");
    }
    let website = arm_slice(&arm_body, "website");
    assert!(website.contains("about::WEBSITE_URL"));
    assert!(website.contains("open_url"));
}

// ---------------------------------------------------------------- 文件分割 / 词库合并

#[test]
fn split_menu_delegates_to_shared_split_service() {
    let body = dispatch_body();
    assert!(arm_slice(&body, "split-file").contains("set_split_visible(true)"));
    assert!(
        GUI_BIN.contains("imewl_app::split_merge::split_file(&src, mode)"),
        "分割必须委托 imewl-app 共享服务"
    );
    // 三种拆分方式都要映射到共享 SplitMode。
    for variant in ["ByLine(value)", "BySize(value)", "ByLength(value)"] {
        assert!(GUI_BIN.contains(variant), "缺少 SplitMode::{variant} 映射");
    }
}

#[test]
fn merge_menu_is_wired_to_shared_service() {
    let body = dispatch_body();
    assert!(arm_slice(&body, "merge-wl").contains("set_merge_visible(true)"));
    let handler = handler_body("window.on_merge_requested(");
    assert!(
        handler.contains("merge_dictionaries(&main, &extra, sort)"),
        "合并按钮应调用复用共享服务的新函数"
    );
    assert!(handler.contains("message_box("), "合并后应询问是否保存");
    assert!(handler.contains("native_file_dialog().save_file()"));
    assert!(
        !handler.contains("encode_utf16()"),
        "不应再由 GUI 自行序列化 Unicode"
    );
}

#[test]
fn merge_delegates_parsing_dedup_sort_and_rendering_to_shared_pure_functions() {
    // `merge_dictionaries` 是 bin 内私有函数（无法 #[path] 包含整个 bin 源码），
    // 这里以静态契约锁住「只做读文件 + 组合共享纯函数」的接线。
    let body = function_body("fn merge_dictionaries(");
    for expected in [
        "imewl_app::split_merge::{decode_text, merge_texts, render_entries}",
        "decode_text(&bytes)",
        "merge_texts(&main, &refs, sort_by_code)",
        "render_entries(&entries)",
        "extra_text.split('|')", // 多文件以 ` | ` 分隔，按 | 拆分
    ] {
        assert!(
            body.contains(expected),
            "merge_dictionaries 缺少共享服务调用 {expected:?}"
        );
    }
    // 旧实现里自己做的解析/分组/去重/排序必须已移除。
    for forbidden in [
        "parse_dict",
        "String::from_utf16_lossy(&bytes",
        "words.join(\" \")",
    ] {
        assert!(
            !body.contains(forbidden),
            "merge_dictionaries 不应再自行实现 {forbidden:?}"
        );
    }
    assert!(
        !GUI_BIN.contains("csharp_merge"),
        "仓库已是 Rust 实现，不应残留 csharp 命名"
    );
}

#[test]
fn merge_save_writes_shared_rendered_bytes() {
    let handler = handler_body("window.on_merge_requested(");
    assert!(handler.contains("std::fs::write(path, &preview.bytes)"));
    let body = function_body("fn merge_dictionaries(");
    assert!(body.contains("entry_count: entries.len()"));
    assert!(
        GUI_BIN.contains("struct MergePreview"),
        "预览结果应携带共享 render_entries 的字节供保存使用"
    );
    assert!(GUI_BIN.contains("bytes: Vec<u8>"));
}

#[test]
fn merge_logs_hint_matches_shared_entry_format() {
    // main-window 的 merge-logs 与 MergeWLDialog 的 logs 双向绑定，两处默认值须一致。
    for (name, source) in [
        ("main-window.slint", MAIN_WINDOW),
        ("dialogs.slint", DIALOGS),
    ] {
        assert!(
            source.contains("编码<tab>词条"),
            "{name} 的合并提示应与共享服务的 `编码\\t词条` 输出格式一致"
        );
        assert!(
            !source.contains("编码 词1 词2 词3"),
            "{name} 不应残留旧的「编码 词1 词2 词3」分组格式提示"
        );
    }
}

// ---------------------------------------------------------------- 文本解析辅助

fn dispatch_body() -> String {
    let start = GUI_BIN
        .find("window.on_menu_action(")
        .expect("找不到 on_menu_action");
    let rest = &GUI_BIN[start..];
    let end = rest.find("\n        });").expect("找不到回调结束");
    rest[..end].to_string()
}

/// 取某个 `"id" => { ... }` 分支体（到下一个分支或结尾）。
fn arm_slice(body: &str, id: &str) -> String {
    let needle = format!("\"{id}\" =>");
    let start = body
        .find(&needle)
        .unwrap_or_else(|| panic!("找不到分支 {needle}"));
    let after = &body[start + needle.len()..];
    let end = after.find("\n                \"").unwrap_or(after.len());
    after[..end].to_string()
}

/// 取某个 `window.on_*(move || { ... })` 回调体。
fn handler_body(marker: &str) -> String {
    let start = GUI_BIN
        .find(marker)
        .unwrap_or_else(|| panic!("找不到 {marker}"));
    let rest = &GUI_BIN[start..];
    let end = rest.find("\n    }").expect("找不到回调结束");
    rest[..end].to_string()
}

/// 取某个顶层 `fn` 的函数体（按大括号配平）。
fn function_body(marker: &str) -> String {
    let start = GUI_BIN
        .find(marker)
        .unwrap_or_else(|| panic!("找不到 {marker}"));
    let rest = &GUI_BIN[start..];
    let open = rest.find('{').expect("函数缺少 {");
    let mut depth = 0usize;
    let mut end = open;
    for (i, ch) in rest[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = open + i;
                    break;
                }
            }
            _ => {}
        }
    }
    rest[..=end].to_string()
}
