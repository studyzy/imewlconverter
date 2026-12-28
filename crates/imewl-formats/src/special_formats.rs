// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 特殊压缩 / XML / 数据库格式（任务 4.3）。
//!
//! 覆盖 `libimebin`（zstd 字节兼容）、`gboard`/`gboardbin`、`ld2`、`rimedb`、
//! `mspy`（MsPinyin XML）、`plist`（MacPlist）、`rime`/`wanxiang`（行式 YAML 子集）
//! 以及与之同族的 `libimetxt`。每个格式独立实现 `FormatImporter`/`FormatExporter`，
//! 通过 `importer`/`exporter` 按 ID 交给主线程接线。

pub mod gboardbin;
pub mod ld2;
pub mod libime;
pub mod line;
pub mod xml;

use imewl_core::error::{CoreError, Result};
use imewl_core::model::WordEntry;
use imewl_core::options::{ExportOptions, ImportOptions};

use crate::traits::{ExportOutcome, FormatExporter, FormatImporter, ImportOutcome};

/// 本模块实现的全部可导入格式 ID。
pub const IMPORT_IDS: &[&str] = &[
    "gboard",
    "gboardbin",
    "ld2",
    "libimebin",
    "libimetxt",
    "mspy",
    "plist",
    "rime",
    "rimedb",
    "wanxiang",
];

/// 本模块实现的全部可导出格式 ID。
pub const EXPORT_IDS: &[&str] = &[
    "gboard",
    "libimebin",
    "libimetxt",
    "mspy",
    "plist",
    "rime",
    "wanxiang",
];

/// 导入阶段的明确错误（不写出不完整词库）。
pub(crate) fn import_error(id: &str, message: impl Into<String>) -> CoreError {
    CoreError::Import {
        file: id.to_string(),
        message: message.into(),
        exception_type: None,
    }
}

/// 导出阶段的明确错误。
pub(crate) fn export_error(id: &str, message: impl Into<String>) -> CoreError {
    CoreError::Export {
        file: id.to_string(),
        message: message.into(),
        exception_type: None,
    }
}

/// 按编码名解析 `encoding_rs` 编码（大小写与连字符无关）。
fn encoding_by_name(name: &str) -> Option<&'static encoding_rs::Encoding> {
    encoding_rs::Encoding::for_label(name.trim().as_bytes())
}

/// 复现「BOM/UTF 合法性 → chardetng 兜底」的文本解码顺序。
/// 与另一个 Agent 的 `text_encoding.rs` 无关，避免跨模块未落盘代码阻塞。
pub(crate) fn decode_text(input: &[u8], options: &ImportOptions) -> Result<String> {
    let (bytes, encoding) = if let Some(name) = options.encoding_name.as_deref() {
        let enc = encoding_by_name(name).unwrap_or(encoding_rs::UTF_8);
        (strip_bom(input, enc), enc)
    } else {
        detect_encoding(input)
    };
    let (text, _, had_errors) = encoding.decode(bytes);
    if had_errors {
        return Err(import_error(
            "text",
            format!("按 {} 解码文本词库时出现非法字节", encoding.name()),
        ));
    }
    Ok(text.into_owned())
}

fn strip_bom<'a>(input: &'a [u8], encoding: &'static encoding_rs::Encoding) -> &'a [u8] {
    if encoding == encoding_rs::UTF_8 {
        input.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(input)
    } else if encoding == encoding_rs::UTF_16LE {
        input.strip_prefix(&[0xFF, 0xFE]).unwrap_or(input)
    } else if encoding == encoding_rs::UTF_16BE {
        input.strip_prefix(&[0xFE, 0xFF]).unwrap_or(input)
    } else {
        input
    }
}

fn detect_encoding(input: &[u8]) -> (&[u8], &'static encoding_rs::Encoding) {
    if let Some(rest) = input.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return (rest, encoding_rs::UTF_8);
    }
    if let Some(rest) = input.strip_prefix(&[0xFF, 0xFE]) {
        return (rest, encoding_rs::UTF_16LE);
    }
    if let Some(rest) = input.strip_prefix(&[0xFE, 0xFF]) {
        return (rest, encoding_rs::UTF_16BE);
    }
    if std::str::from_utf8(input).is_ok() {
        return (input, encoding_rs::UTF_8);
    }
    let mut detector = chardetng::EncodingDetector::new();
    detector.feed(input, true);
    (input, detector.guess(None, true))
}

/// UTF-8 输出，可选 BOM；各格式自行决定换行与顺序。
pub(crate) fn utf8_bytes(text: &str, bom: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() + 3);
    if bom {
        out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    }
    out.extend_from_slice(text.as_bytes());
    out
}

/// 按词频降序排列（Rime/Wanxiang 的导出顺序）；稳定排序保持同频词条原顺序。
pub(crate) fn sort_by_rank_descending(entries: &[WordEntry]) -> Vec<WordEntry> {
    let mut sorted = entries.to_vec();
    sorted.sort_by_key(|entry| std::cmp::Reverse(entry.rank));
    sorted
}

/// 由导入函数生成无状态 importer。
macro_rules! define_importer {
    ($name:ident, $id:literal, $parse:path) => {
        #[derive(Clone, Copy, Debug, Default)]
        pub struct $name;

        impl FormatImporter for $name {
            fn id(&self) -> &'static str {
                $id
            }

            fn import(&self, input: &[u8], options: &ImportOptions) -> Result<ImportOutcome> {
                Ok(ImportOutcome {
                    entries: $parse(input, options)?,
                })
            }
        }
    };
}

/// 由导出函数生成无状态 exporter。
macro_rules! define_exporter {
    ($name:ident, $id:literal, $render:path) => {
        #[derive(Clone, Copy, Debug, Default)]
        pub struct $name;

        impl FormatExporter for $name {
            fn id(&self) -> &'static str {
                $id
            }

            fn export(
                &self,
                entries: &[WordEntry],
                options: &ExportOptions,
            ) -> Result<ExportOutcome> {
                $render(entries, options)
            }
        }
    };
}

define_importer!(GboardImporter, "gboard", line::parse_gboard);
define_importer!(GboardBinImporter, "gboardbin", gboardbin::parse_gboardbin);
define_importer!(Ld2Importer, "ld2", ld2::parse_ld2);
define_importer!(LibimeBinImporter, "libimebin", libime::parse_libimebin);
define_importer!(LibimeTextImporter, "libimetxt", line::parse_libimetxt);
define_importer!(MsPinyinImporter, "mspy", xml::parse_mspy);
define_importer!(MacPlistImporter, "plist", xml::parse_plist);
define_importer!(RimeImporter, "rime", line::parse_rime);
define_importer!(RimeDbImporter, "rimedb", line::parse_rimedb);
define_importer!(WanxiangImporter, "wanxiang", line::parse_wanxiang);

define_exporter!(GboardExporter, "gboard", line::export_gboard);
define_exporter!(LibimeBinExporter, "libimebin", libime::export_libimebin);
define_exporter!(LibimeTextExporter, "libimetxt", line::export_libimetxt);
define_exporter!(MsPinyinExporter, "mspy", xml::export_mspy);
define_exporter!(MacPlistExporter, "plist", xml::export_plist);
define_exporter!(RimeExporter, "rime", line::export_rime);
define_exporter!(WanxiangExporter, "wanxiang", line::export_wanxiang);

/// 按格式 ID 取得 importer；`None` 表示该格式不由本模块实现。
pub fn importer(id: &str) -> Option<Box<dyn FormatImporter>> {
    match id {
        "gboard" => Some(Box::new(GboardImporter)),
        "gboardbin" => Some(Box::new(GboardBinImporter)),
        "ld2" => Some(Box::new(Ld2Importer)),
        "libimebin" => Some(Box::new(LibimeBinImporter)),
        "libimetxt" => Some(Box::new(LibimeTextImporter)),
        "mspy" => Some(Box::new(MsPinyinImporter)),
        "plist" => Some(Box::new(MacPlistImporter)),
        "rime" => Some(Box::new(RimeImporter)),
        "rimedb" => Some(Box::new(RimeDbImporter)),
        "wanxiang" => Some(Box::new(WanxiangImporter)),
        _ => None,
    }
}

/// 按格式 ID 取得 exporter；`None` 表示该格式不由本模块实现。
pub fn exporter(id: &str) -> Option<Box<dyn FormatExporter>> {
    match id {
        "gboard" => Some(Box::new(GboardExporter)),
        "libimebin" => Some(Box::new(LibimeBinExporter)),
        "libimetxt" => Some(Box::new(LibimeTextExporter)),
        "mspy" => Some(Box::new(MsPinyinExporter)),
        "plist" => Some(Box::new(MacPlistExporter)),
        "rime" => Some(Box::new(RimeExporter)),
        "wanxiang" => Some(Box::new(WanxiangExporter)),
        _ => None,
    }
}

/// 全部 importer（顺序与 `IMPORT_IDS` 一致），供注册表接线。
pub fn importers() -> Vec<Box<dyn FormatImporter>> {
    IMPORT_IDS.iter().filter_map(|id| importer(id)).collect()
}

/// 全部 exporter（顺序与 `EXPORT_IDS` 一致），供注册表接线。
pub fn exporters() -> Vec<Box<dyn FormatExporter>> {
    EXPORT_IDS.iter().filter_map(|id| exporter(id)).collect()
}
