//! 格式导入/导出 trait 的重导出。
//!
//! trait 由 `imewl-core` 定义（design 决策 2 的依赖方向），此处保持
//! `imewl_formats::traits::*` 路径不变，供各格式实现与装配层使用。

pub use imewl_core::formats::{ExportOutcome, FormatExporter, FormatImporter, ImportOutcome};
