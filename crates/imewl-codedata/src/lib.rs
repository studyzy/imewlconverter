//! 编译内嵌的只读码表与简繁映射（`include_str!` + `OnceLock`，无全局可变状态）。

mod tables;
pub use tables::*;
