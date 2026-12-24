//! 帮助、关于、官网/捐赠入口与 GUI 二进制命令行分流（任务 6.6）。
//!
//! 纯逻辑、无显示环境依赖：版本号与 CLI `--version` 共用 `imewl_core::VERSION`，
//! 帮助文本复用 `imewl_app::cli::help_text()`，分流与入口信息可无头测试。

use imewl_app::cli::{help_text as cli_help_text, version_text as cli_version_text};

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

/// 帮助文本复用 CLI 帮助，GUI 不另写一份。
pub fn help_text() -> String {
    cli_help_text()
}

/// 关于对话框文本；版本必须出现在其中。
pub fn about_text() -> String {
    format!(
        "{APP_NAME}\n版本: {}\n官网: {WEBSITE_URL}\n帮助: {HELP_URL}\n捐赠: {DONATE_URL}",
        version()
    )
}

/// 启动模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchMode {
    Cli,
    Gui,
}

/// 参数分流：首项为程序名；有参数且控制台附着成功（非 Windows 恒 true）时委托 CLI，
/// 无参数或无法附着控制台时进入 Slint 事件循环。
pub fn launch_mode<I, F>(args: I, attach_console: F) -> LaunchMode
where
    I: IntoIterator,
    F: FnOnce() -> bool,
{
    if args.into_iter().nth(1).is_some() && attach_console() {
        LaunchMode::Cli
    } else {
        LaunchMode::Gui
    }
}

/// Windows 上附着父进程控制台；返回 0 表示无法附着，此时回退到 GUI。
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
