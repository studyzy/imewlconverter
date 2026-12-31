// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 帮助、关于、官网/捐赠入口与 GUI 二进制命令行分流（任务 6.6）。
//!
//! 纯逻辑、无显示环境依赖：版本号与 CLI `--version` 共用 `imewl_core::VERSION`，
//! 关于/帮助/捐赠文案与分流入口均为纯逻辑（无显示环境依赖），可无头测试；
//! 命令行 `--help` 文本仍由 `imewl_app::cli::help_text()` 提供。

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

/// 当前词库列表中的导入/导出格式数量摘要（随注册表动态计算，不写死）。
pub fn format_summary() -> String {
    let import_count = imewl_formats::registry::import_formats().count();
    let export_count = imewl_formats::registry::export_formats().count();
    format!("{import_count} 种格式可导入 · {export_count} 种格式可导出")
}

/// GPLNC-1.0 免责声明与 Slint 许可证归属说明。
pub fn legal_notice_text() -> String {
    format!(
        "{NO_WARRANTY_LINE}\nSlint is used under the Slint Royalty-free 2.0 license (see THIRD_PARTY_NOTICES.md)."
    )
}

/// 帮助窗口「更新日志」分页文本：以近期版本与当前 Rust/Slint 架构为主，早期版本合并概述。
pub fn help_text() -> String {
    format!(
        "深蓝词库转换 - 版本更新记录\n\n\
当前版本基于 Rust 原生开发，界面采用 Slint，支持 Windows、Linux 和 macOS，无需安装 .NET 等额外运行时环境。当前词库列表提供 {}，完整格式代码可运行 imewlconverter --list-formats 查看。\n\n\
4.0版：整体以 Rust 原生重写，统一为单一跨平台 Slint 图形界面与原生命令行程序，告别 .NET 运行时依赖；统一 ConversionPipeline 转换管道，支持转换取消、逐文件错误累积、目录型词库契约与完整的 CLI/GUI 等价性测试。\n\n\
3.8版：新增万象拼音（wanxiang）和 QQ 输入法自定义短语（qqdy）格式导入导出，恢复双拼方案转换，新增 Windows ARM64 发布包；许可证升级为 GPLNC-1.0。\n\n\
3.7版：新增百度手机 bcd 词库导出与水杉输入法全拼词库（sspy）导入导出；修复 libimebin 压缩帧布局、GUI 导出 scel 被误存为文本等问题。\n\n\
3.6版：新增 Fcitx5 / libime 二进制拼音词库（libimebin）导入导出；修复 libimetxt 列顺序与转义、生僻字（CJK 扩展区与私用区）拼音丢失、姓名间隔号导致拼音错位等问题。\n\n\
3.5版：修复百度 bdict 词库旧版头部解析导入为空的问题，补充多种真实词库测试样本与 Windows GUI 自动化转换测试。\n\n\
3.4版：支持导出搜狗细胞词库 scel 格式，新增 LLM 大模型词频生成功能，命令行参数重构为 GNU 风格并完善集成测试。\n\n\
3.3版：新增 macOS 图形界面支持，修复自定义编码、Rime 拼音码表与新世纪五笔生成器等问题。\n\n\
3.2版：新增百度拼音备份词库、LibIME 拼音词库导入支持，修复搜狗细胞词库与微软自学习词库索引溢出问题。\n\n\
更早版本（3.1 ~ 1.1）：陆续加入 Rime UserDb、GBoard、微软拼音自学习词库、双拼、Mac 原生拼音 plist、Emoji、简繁转换、灵格斯 ld2、中州韵、自定义编码、五笔/二笔/仓颉/注音、百度 bdict/bcd、QQ qpyd/qcel、搜狗 scel 等格式，以及批量转换、文件夹源、拖拽导入、文件分割与词库合并功能。\n\n\
各输入法词库的导出方法与详细教程请查看 Wiki：\n{HELP_URL}\n\n\
问题反馈与功能建议（GitHub Issues）：\nhttps://github.com/studyzy/imewlconverter/issues\n\n\
联系作者：深蓝 studyzy@163.com\n",
        format_summary()
    )
}

pub fn donate_text() -> String {
    "很高兴深蓝词库转换这个小工具能够帮助你，同时也感谢您的支持！\n您可以通过扫码或转账进行小额捐赠，支持这款小工具的持续开发与维护。".to_string()
}

/// 关于信息纯文本（供 `Entry::About` 与无头契约测试使用）；图形界面使用 `AboutDialog` 的结构化排版。
pub fn about_text() -> String {
    format!(
        "{APP_NAME}\n版本 {}\n{}\n\n跨平台的输入法词库格式转换工具，支持主流电脑与手机输入法词库互转，内置简繁转换、双拼、编码生成、词条过滤与词频生成。\n\n作者：深蓝（曾毅）\n邮箱：studyzy@163.com\nGitHub: https://github.com/studyzy/imewlconverter\n\nLicense: {LICENSE_NAME}\nCopyright: {COPYRIGHT_LINE}\n{NO_WARRANTY_LINE}\nSlint is used under the Slint Royalty-free 2.0 license (see THIRD_PARTY_NOTICES.md).",
        display_version(),
        format_summary()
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

/// Windows 窗口子系统下若启动方给的标准句柄为 NULL 或 INVALID_HANDLE_VALUE（例如部分 CreateProcess 调用方），
/// 在 `attach_parent_console` 之后用 `CONIN$`/`CONOUT$` 补齐句柄；已有管道或文件重定向句柄保持不变。
#[cfg(windows)]
pub fn fix_missing_console_std_handles() {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Console::{
        GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
    };

    for (id, is_input) in [
        (STD_INPUT_HANDLE, true),
        (STD_OUTPUT_HANDLE, false),
        (STD_ERROR_HANDLE, false),
    ] {
        // SAFETY: id 为标准句柄常量；仅在句柄为空或 -1 时替换，不触碰有效的管道/文件/控制台句柄。
        let handle = unsafe { GetStdHandle(id) };
        let value = handle as isize;
        if value != 0 && value != -1 {
            continue;
        }
        let opened = if is_input {
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open("CONIN$")
        } else {
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open("CONOUT$")
        };
        if let Ok(file) = opened {
            let raw = file.as_raw_handle();
            // SAFETY: file 持有有效句柄，mem::forget 防止 Drop 关闭正交给进程使用的标准句柄。
            unsafe { SetStdHandle(id, raw as _) };
            std::mem::forget(file);
        }
    }
}

/// 非 Windows 平台无需补齐句柄。
#[cfg(not(windows))]
pub fn fix_missing_console_std_handles() {}
