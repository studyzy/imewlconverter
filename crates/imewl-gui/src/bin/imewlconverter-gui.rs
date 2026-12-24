//! GUI 二进制入口（任务 6.6）：有命令行参数时委托共享 CLI 运行器并透传退出码，
//! 无参数或 Windows 无法附着父进程控制台时进入 Slint 事件循环。

// 入口只消费分流与 AttachConsole；帮助/关于/官网/捐赠入口由 lib.rs 接线层使用。
#[allow(dead_code)]
#[path = "../about.rs"]
mod about;

use imewl_app::cli::CliArgs;
use imewl_app::runner::DynProgress;
use imewl_core::error::{CliError, ErrorCode};
use imewl_core::request::ConversionResult;
use imewl_gui::app_state::AppState;
use imewl_gui::ui::{MainWindow, push_state};
use slint::ComponentHandle;

fn main() {
    match about::launch_mode(std::env::args_os(), about::attach_parent_console) {
        about::LaunchMode::Cli => std::process::exit(imewl_app::runner::run(convert)),
        about::LaunchMode::Gui => run_gui(),
    }
}

/// 命令行转换回调：`imewl_app::runner::run` 已负责 parse/stdio/env/panic hook。
/// 转换执行待转换管道（任务 3.8）接线后由 CLI 与 GUI 两个二进制统一注入。
fn convert(_args: &CliArgs, _progress: &mut DynProgress) -> Result<ConversionResult, CliError> {
    Err(CliError::new(ErrorCode::InternalError, "转换管道尚未接线"))
}

fn run_gui() {
    match MainWindow::new() {
        Ok(ui) => {
            push_state(&ui, &AppState::new());
            if let Err(err) = ui.run() {
                eprintln!("GUI 事件循环失败: {err}");
            }
        }
        Err(err) => eprintln!("创建主窗口失败: {err}"),
    }
}
