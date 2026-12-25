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
