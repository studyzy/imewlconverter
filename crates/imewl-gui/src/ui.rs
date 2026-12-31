// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! Slint 生成组件与状态模型的接线辅助（任务 6.1）。
//!
//! `slint::include_modules!()` 引入 `build.rs` 编译 `ui/main-window.slint` 生成的
//! `MainWindow`；主线程只需 `mod ui;` 并在回调里调用 `pull_state` / `push_state`。

use std::collections::HashMap;

use slint::{Image, ModelRc, SharedString, VecModel};

use crate::app_state::{AppState, FormatItem};

slint::include_modules!();

/// 把状态模型推送到视图（启动接线与每次状态变更后调用）。
pub fn push_state(ui: &MainWindow, state: &AppState) {
    ui.set_import_model(strings(&state.formats.import_model()));
    ui.set_export_model(strings(&state.formats.export_model()));
    ui.set_import_icons(format_icons(&state.formats.import));
    ui.set_export_icons(format_icons(&state.formats.export));
    ui.set_import_index(state.import_combo_index());
    ui.set_export_index(state.export_combo_index());
    ui.set_file_paths(state.file_paths_text().into());
    ui.set_merge_output(state.merge_output);
    ui.set_stream_export(state.stream_export);
    ui.set_direct_export(state.direct_export);
    ui.set_show_less(state.show_less);
    ui.set_overwrite_wetype(state.overwrite_wetype);
    ui.set_show_wetype_options(state.show_wetype_options());
    ui.set_shuangpin_model(strings(&AppState::shuangpin_model()));
    ui.set_shuangpin_index(i32::try_from(state.shuangpin_index).unwrap_or(0));
    ui.set_progress(state.progress_ratio());
    ui.set_converting(state.converting);
    ui.set_status_text(state.status.as_str().into());
    ui.set_preview_text(preview_display_text(state.preview.as_str()));
    push_input_hints(ui, state);
}

/// 仅刷新“源文件提示 + 转换按钮可用态”。路径框逐字编辑时不回写 file-paths，
/// 避免覆盖用户正在输入的内容与光标位置。
pub fn push_input_hints(ui: &MainWindow, state: &AppState) {
    let summary = match state.input_files.len() {
        0 => "可直接把词库文件拖入窗口".to_string(),
        1 => "已选择 1 个文件".to_string(),
        n => format!("已选择 {n} 个文件"),
    };
    ui.set_file_summary(summary.into());
    ui.set_can_convert(state.can_convert());
}

/// 展示层预览上限：Slint 的 `Text`（word-wrap）对超长文本布局极慢，
/// 大词库的首尾各 10 万字符预览会把界面卡死，连带挡住保存对话框。
/// 只限制显示内容；完整结果仍由保存对话框按 `export_data` 原始字节写出。
const PREVIEW_DISPLAY_CHARS: usize = 20_000;
const PREVIEW_DISPLAY_MORE: &str =
    "\n\n……（预览内容过长，仅显示前 20000 字符；完整结果请保存到文件）\n";

pub fn preview_display_text(text: &str) -> SharedString {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(PREVIEW_DISPLAY_CHARS).collect();
    if chars.next().is_some() {
        format!("{head}{PREVIEW_DISPLAY_MORE}").into()
    } else {
        head.into()
    }
}

/// 从视图读回用户交互产生的状态（下拉/开关回调中调用）。
pub fn pull_state(ui: &MainWindow, state: &mut AppState) {
    state.set_import_combo_index(ui.get_import_index());
    state.set_export_combo_index(ui.get_export_index());
    state.merge_output = ui.get_merge_output();
    state.stream_export = ui.get_stream_export();
    state.direct_export = ui.get_direct_export();
    state.show_less = ui.get_show_less();
    state.overwrite_wetype = ui.get_overwrite_wetype();
    state.shuangpin_index = usize::try_from(ui.get_shuangpin_index()).unwrap_or(0);
}

fn strings(values: &[String]) -> ModelRc<SharedString> {
    let items: Vec<SharedString> = values
        .iter()
        .map(|value| SharedString::from(value.as_str()))
        .collect();
    ModelRc::new(VecModel::from(items))
}

/// 格式下拉每项的图标（首项占位符无图标）。
///
/// 映射到「品牌牌标」：同厂商/同系格式复用同一图标，未找到官方图标的格式
/// 统一归到通用输入法图标。图标以 48x48 基准随 crate 内嵌（SVG 或 PNG）。
pub fn format_icon_source(format_id: &str) -> &'static [u8] {
    match format_id {
        // 搜狗
        "sgpy" | "sgpybin" | "scel" | "dy" => include_bytes!("../ui/icons/sogou.svg"),
        // 腾讯 QQ
        "qqpy" | "qqdy" | "qcel" | "qpyd" | "qqwb" | "qqpye" | "qqsj" => {
            include_bytes!("../ui/icons/qq.png")
        }
        // 微信输入法
        "wetype" => include_bytes!("../ui/icons/wetype.png"),
        // 谷歌拼音
        "ggpy" => include_bytes!("../ui/icons/google.svg"),
        // Gboard
        "gboard" | "gboardbin" => include_bytes!("../ui/icons/gboard.png"),
        // 必应
        "bing" => include_bytes!("../ui/icons/bing.svg"),
        // 微软拼音 / 微软五笔
        "mspy" | "win10mspy" | "win10mspyss" | "win10mswb" => {
            include_bytes!("../ui/icons/microsoft.svg")
        }
        // 苹果 / 系统自带（Mac 拼音等）
        "plist" => include_bytes!("../ui/icons/apple.svg"),
        "fit" => include_bytes!("../ui/icons/macos.svg"),
        // Rime 中州韵
        "rime" | "rimedb" => include_bytes!("../ui/icons/rime.svg"),
        // 百度
        "bdpy" | "bdpybin" | "bdict" | "bdsj" | "bdsje" | "bcd" => {
            include_bytes!("../ui/icons/baidu.png")
        }
        // 讯飞
        "ifly" => include_bytes!("../ui/icons/iflytek.svg"),
        // Linux 系
        "libpy" | "pyim" | "libimetxt" | "libimebin" => include_bytes!("../ui/icons/linux.svg"),
        // 手心输入法
        "sxpy" => include_bytes!("../ui/icons/shouxin.png"),
        // 五笔系（五笔86/98/新世纪）
        "wb86" | "wb98" | "wbnewage" => include_bytes!("../ui/icons/wubi.png"),
        // 极点五笔 / 极点郑码 / 极点五笔 .mb 共用同一牌标
        "jd" | "jdzm" | "jdmb" => include_bytes!("../ui/icons/jidian.png"),
        // 小鸭五笔
        "xywb" => include_bytes!("../ui/icons/xywb.png"),
        // 小小输入法（Yong）
        "xiaoxiao" => include_bytes!("../ui/icons/xiaoxiao.png"),
        // 灵格斯词霸
        "ld2" => include_bytes!("../ui/icons/lingoes.png"),
        // 青简（TSV 与 .qj 词库共用）
        "qingjiantsv" | "qj" => include_bytes!("../ui/icons/qingjian.svg"),
        // 仓颉平台
        "cjpt" => include_bytes!("../ui/icons/cangjie.png"),
        // 华宇紫光拼音 / 紫光拼音词库
        "zgpy" | "uwl" => include_bytes!("../ui/icons/ziguang.png"),
        // 雅虎奇摩
        "yahoo" => include_bytes!("../ui/icons/yahoo.png"),
        // Emoji
        "emoji" => include_bytes!("../ui/icons/emoji.svg"),
        // 拼音加加
        "pyjj" => include_bytes!("../ui/icons/pyjj.png"),
        // 水杉输入法（msime）
        "sspy" => include_bytes!("../ui/icons/msime.png"),
        // 其余（自定义、纯汉字、二笔、万象拼音、超音速录等无官方牌标的格式）统一通用图标
        _ => include_bytes!("../ui/icons/generic.svg"),
    }
}

/// 按格式列表生成与下拉项一一对应的图标模型（首项占位符为空图）。
pub fn format_icons(formats: &[FormatItem]) -> ModelRc<Image> {
    let mut items = Vec::with_capacity(formats.len() + 1);
    items.push(Image::default());
    for item in formats {
        items.push(icon_image(format_icon_source(&item.id)));
    }
    ModelRc::new(VecModel::from(items))
}

/// 把内嵌图标字节解析成 Slint Image；同一资源只解析一次。
///
/// 资源以 PNG 魔数开头按 PNG 处理，否则按 SVG 文本解析。
fn icon_image(source: &'static [u8]) -> Image {
    thread_local! {
        static CACHE: std::cell::RefCell<HashMap<&'static [u8], Image>> =
            std::cell::RefCell::new(HashMap::new());
    }
    CACHE.with(|cache| {
        if let Some(image) = cache.borrow().get(source) {
            return image.clone();
        }
        let image = if source.starts_with(&[0x89, b'P', b'N', b'G']) {
            Image::load_from_data(source, Some("png"))
        } else {
            Image::load_from_svg_data(source)
        }
        .unwrap_or_else(|_| Image::default());
        cache.borrow_mut().insert(source, image.clone());
        image
    })
}
