//! 全部 Importer/Exporter 与格式专属编解码；声明式宏生成静态格式注册表。

pub mod binary_formats;
pub mod detection;
pub mod extra_binary_formats;
pub mod extra_windows_formats;
pub mod registry;
pub mod special_formats;
pub mod text_encoding;
pub mod text_formats;
pub mod traits;
pub mod wetype;
