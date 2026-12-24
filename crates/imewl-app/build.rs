//! 版本注入：算法集中在共享 `build/version.rs`，本文件只负责调用。
#[path = "../../build/version.rs"]
mod version;

fn main() {
    version::run();
}
