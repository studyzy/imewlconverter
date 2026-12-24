//! 共享应用服务与完整 CLI 实现（参数映射、请求组装、输出写入器、退出码、`--json`）。

pub mod assembly;
pub mod cli;
pub mod filter_spec;
pub mod output;
pub mod preview;
pub mod progress;
pub mod request_factory;
pub mod runner;
pub mod split_merge;
