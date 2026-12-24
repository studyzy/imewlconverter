//! 版本注入：算法集中在共享 `build/version.rs`，本文件只负责调用。
#[path = "../../build/version.rs"]
mod version;

fn main() {
    version::run();
    // 编译 Slint 视图；`slint::include_modules!()` 由主线程在 crate 内接线。
    slint_build::compile_with_config(
        "ui/main-window.slint",
        slint_build::CompilerConfiguration::new().with_edition((1, 19)),
    )
    .expect("编译 ui/main-window.slint 失败");
}
