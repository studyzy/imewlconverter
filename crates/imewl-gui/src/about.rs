// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 帮助、关于、官网/捐赠入口与 GUI 二进制命令行分流（任务 6.6）。
//!
//! 纯逻辑、无显示环境依赖：版本号与 CLI `--version` 共用 `imewl_core::VERSION`，
//! 帮助文本复用 `imewl_app::cli::help_text()`，分流与入口信息可无头测试。

use imewl_app::cli::{
    COPYRIGHT_LINE, LICENSE_NAME, NO_WARRANTY_LINE, version_text as cli_version_text,
};

/// 程序显示名，与主窗口标题一致。
pub const APP_NAME: &str = "深蓝词库转换";
/// 官网入口（发布页）。
pub const WEBSITE_URL: &str = "https://github.com/studyzy/imewlconverter/releases";
/// 帮助文档入口（项目 wiki）。
pub const HELP_URL: &str = "https://github.com/studyzy/imewlconverter/wiki";
/// 捐赠入口（`docs/donate.md` 中 PayPal 捐赠表单的 action）。
pub const DONATE_URL: &str = "https://www.paypal.com/cgi-bin/webscr";
/// 捐赠账户信息（`docs/donate.md`）。
pub const DONATE_INFO: &str =
    "支付宝收款账户：曾毅 studyzy@163.com\nPayPal 账户：studyzy@gmail.com";

/// 帮助菜单与关于对话框中的入口。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Help,
    About,
    Website,
    Donate,
}

impl Entry {
    /// 菜单/按钮文案。
    pub fn label(self) -> &'static str {
        match self {
            Entry::Help => "帮助",
            Entry::About => "关于",
            Entry::Website => "访问官网",
            Entry::Donate => "捐赠",
        }
    }

    /// 入口内容：帮助/关于展示文本，官网/捐赠为可打开的 URL 与说明。
    pub fn content(self) -> String {
        match self {
            Entry::Help => help_text(),
            Entry::About => about_text(),
            Entry::Website => WEBSITE_URL.to_string(),
            Entry::Donate => format!("{DONATE_URL}\n{DONATE_INFO}"),
        }
    }
}

/// 关于对话框版本号，与 CLI `--version` 及构建注入版本同源。
pub fn version() -> &'static str {
    imewl_core::VERSION
}

/// 与 `imewl_app::cli::version_text()` 逐字一致的版本串。
pub fn version_text() -> String {
    cli_version_text()
}

/// 界面展示用的短版本号（前三段数值，如 4.0.0）。
///
/// 优先取构建注入版本（如 tag 构建的 4.0.0.0 → 4.0.0）；开发构建在最近 tag 之后时
/// 注入版本为 0.0.0-dev.N.sha，此时回退到 Cargo 包版本（workspace 的 4.0.0），
/// 避免标题/关于对话框显示成 0.0.0。
pub fn display_version() -> String {
    let core = version().split('-').next().unwrap_or("");
    let parts: Vec<&str> = core.split('.').collect();
    let is_numeric = parts
        .iter()
        .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()));
    if parts.len() >= 3 && is_numeric && !parts[..3].iter().all(|part| *part == "0") {
        return parts[..3].join(".");
    }
    env!("CARGO_PKG_VERSION").to_string()
}

pub fn window_title() -> String {
    format!("{APP_NAME} {}", display_version())
}

/// 帮助文本对齐 WinForms HelpForm 的版本更新记录。
pub fn help_text() -> String {
    [
        "深蓝词库转换 - 版本更新记录\r\n\r\n",
        "注意：该小工具基于Rust开发，支持Windows、Linux和macOS平台。\r\n\r\n",
        "1.1版支持搜狗的细胞词库（scel格式）的转换，您可以到搜狗网站下载细胞词库导入到您其他输入法或者手机输入法中！\r\n",
        "1.2版支持了紫光拼音输入法和拼音加加输入法的词库导入导出功能。增加了批量导入的功能。修复了有些scel格式词库导入时报错。\r\n",
        "1.3版增强了多音字注音功能和外挂多音字注音词库功能，另外还提供了直接导出而不显示转换结果的选项。\r\n",
        "1.4版增加了对触宝输入法的支持，增加了拖拽功能。\r\n",
        "1.5版增加了百度分类词库bdict格式的转换，增加了命令行调用功能。\r\n",
        "1.6版修改了搜狗细胞词库解析和QQ手机词库解析的函数，支持最新格式。\r\n",
        "1.7版增加了QQ分类词库（qpyd格式）的转换，调整了下拉列表的顺序，增加了拖拽文件时的文件类型自动识别等功能。\r\n",
        "1.8版增加了自定义编码的输出，增强了命令行功能。实现了百度手机分类词库（bcd格式）、小小输入法和微软拼音输入法的词库功能。\r\n",
        "1.9版增加了微软英库拼音输入法、FIT输入法、搜狗Bin格式备份词库、中州韵（小狼毫、鼠须管）、各种常用五笔输入法的支持，增加词库文件分割功能。\r\n",
        "2.0版支持多种编码的Rime输入法和小小输入法，增加了灵格斯ld2格式、简繁体转换、雅虎奇摩、仓颉平台支持，增强了五笔和郑码输入法支持。\r\n",
        "2.1版修复了自定义导出Bug，增加了超音速写、手心输入法等支持，增加了批量转换一对一和词库合并功能。升级为.NET 3.5。\r\n",
        "2.2版全面支持Win10微软拼音输入法词库导入导出。\r\n",
        "2.3版增加了文件夹作为源的功能，支持将文件夹中所有词库文件批量转换。\r\n",
        "2.4版增加了最新搜狗输入法备份词库的解析。\r\n",
        "2.5版增加了Win10微软五笔支持，增加了Linux和macOS命令行模式。\r\n",
        "2.6版增加了对Emoji颜文字的支持，微软拼音自定义短语支持小鹤双拼编码。\r\n",
        "2.7版增加了QQ拼音新细胞词库qcel格式和MacOS原生拼音自定义短语plist支持。升级dotnet到3.1。\r\n",
        "2.8版增加了微软拼音自学习词库的导入导出功能，增强双拼支持。\r\n",
        "2.9版增加了对GBoard手机输入法的词库导入导出功能。\r\n",
        "3.0版增加了新世纪五笔的支持，升级dotnet到6.0。\r\n",
        "3.1版增加了对rime userdb的支持，修复了搜狗备份词库解析问题，升级.NET到8.0。\r\n",
        "3.2版增加了百度拼音备份词库、LibIME拼音词库的支持，修复搜狗细胞词库和微软自学习词汇索引溢出问题。\r\n",
        "3.3版增加了macOS GUI应用（基于Avalonia UI），修复了自定义编码、Rime拼音码表、新世纪五笔生成器等问题。\r\n",
        "3.4版升级.NET到10.0，支持导出搜狗细胞词库scel格式，增加LLM词频生成功能，重构命令行参数为GNU风格，增加集成测试框架，修复多个Bug。\r\n",
        "3.5版修复了百度bdict词库旧版头部解析问题（此前官网下载及部分词库导入为空），新增Windows GUI自动化转换矩阵测试，覆盖35条转换路径，接入搜狗备份、百度bcd/bdict、紫光uwl、Gboard等多种真实词库测试样本。\r\n\r\n",
        "关于各种输入法的词库转换操作方法或提交新的Issue，请前往项目网站：\r\nhttps://github.com/studyzy/imewlconverter/\r\n\r\n",
        "有任何问题和建议请联系我：studyzy@163.com\r\n",
    ].concat()
}

pub fn donate_text() -> String {
    "很高兴深蓝词库转换这个小工具能够帮助你，同时也感谢您的支持。\n您可以通过小额捐赠的方式支持这款小工具的开发工作。\n通过支付宝捐赠\n支付宝收款账户：曾毅 studyzy@163.com\n也可通过扫码捐赠:".to_string()
}

/// 关于对话框文本；版本必须出现在其中，并包含 GPLNC-1.0 法律告示与第三方声明位置。
pub fn about_text() -> String {
    format!(
        "深蓝词库转换\n版本 {}\nCopyright © 2010-2026\n深蓝 http://studyzy.cnblogs.com\n随手写的一个词库转换小工具，支持主流的电脑和手机输入法，希望大家喜欢。\n有问题请联系我：studyzy@163.com\nGitHub: https://github.com/studyzy/imewlconverter\n\nLicense: {LICENSE_NAME}\nCopyright: {COPYRIGHT_LINE}\n{NO_WARRANTY_LINE}\nSlint is used under the Slint Royalty-free 2.0 license (see THIRD_PARTY_NOTICES.md).",
        display_version()
    )
}

/// 启动模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchMode {
    Cli,
    Gui,
}

/// 参数分流：首项为程序名；有参数时尽力附着控制台（供输出使用）并委托 CLI，
/// 无参数时进入 Slint 事件循环。附着失败（如已附加父控制台）不改变 CLI 委托。
pub fn launch_mode<I, F>(args: I, attach_console: F) -> LaunchMode
where
    I: IntoIterator,
    F: FnOnce() -> bool,
{
    if args.into_iter().nth(1).is_some() {
        let _ = attach_console();
        LaunchMode::Cli
    } else {
        LaunchMode::Gui
    }
}

/// Windows 上附着父进程控制台；返回 false 表示无法附着（如已附加控制台或无父控制台）。
#[cfg(windows)]
pub fn attach_parent_console() -> bool {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    // SAFETY: 仅传入进程 ID 常量，无指针或缓冲区；返回 0 表示附着失败。
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) != 0 }
}

/// 非 Windows 平台无需附着控制台。
#[cfg(not(windows))]
pub fn attach_parent_console() -> bool {
    true
}
