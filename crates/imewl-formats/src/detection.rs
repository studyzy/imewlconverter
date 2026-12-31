// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 输入格式自动识别：`FormatDetectionService`。
//!
//! 识别顺序：扩展名别名表 → 元数据扩展名最长匹配 → 前 5 行文本内容嗅探。
//! 无法识别时返回 `None`（空结果），由调用方提示用户手动选择输入格式。
//! 格式清单与默认扩展名复用 `crate::registry`，不另维护一份格式清单。

use std::path::Path;
use std::sync::OnceLock;

use crate::registry::FORMATS;

/// 内容嗅探检查的最大行数。
pub const SNIFF_LINE_LIMIT: usize = 5;

/// 已知扩展名别名：这些扩展名不在注册表元数据中或无法由元数据唯一确定，
/// 故显式列出；值均为 `registry::FORMATS` 中的有效 ID。
const EXTENSION_ALIASES: &[(&str, &str)] = &[
    (".scel", "scel"),
    (".qcel", "qcel"),
    (".qpyd", "qpyd"),
    (".uwl", "uwl"),
    (".bin", "sgpybin"),
    (".dat", "win10mspy"),
    (".bcd", "bcd"),
    (".bdict", "bdict"),
    (".ld2", "ld2"),
    (".zip", "gboard"),
    (".mb", "jdmb"),
];

struct SniffStyle {
    id: &'static str,
    pattern: &'static str,
}

/// 已知文本词库样式，按判别优先级排列，全行锚定。
/// 特征更强的样式（交错拼音、制表符、词频、逗号）先判；
/// 短码 jd 需在泛化的带撇拼音 sgpy 之前，否则 `abcd 你好` 会被误判。
const SNIFF_STYLES: &[SniffStyle] = &[
    // 拼音加加：汉字与拼音交错且无分隔符，如 `你ni好hao`
    SniffStyle {
        id: "pyjj",
        pattern: r"^(?:\p{Han}+[a-z]+){2,}\p{Han}*\s*$",
    },
    // 华宇紫光拼音：词\t拼音'拼音\t词频，如 `你好\tni'hao\t100`
    SniffStyle {
        id: "zgpy",
        pattern: r"^\p{Han}+\t[a-z']+\t\d+\s*$",
    },
    // 谷歌拼音：词\t词频+拼音（空格分隔），如 `你好\t100ni hao`
    SniffStyle {
        id: "ggpy",
        pattern: r"^\p{Han}+\t\d+[a-z]+(?:\s[a-z]+)*\s*$",
    },
    // 百度手机：词 拼音|拼音 词频，如 `你好 ni|hao 100`
    SniffStyle {
        id: "bdsj",
        pattern: r"^\p{Han}+\s+[a-z|]+\s+\d+\s*$",
    },
    // FIT：拼音'拼音,词，如 `ni'hao,你好`
    SniffStyle {
        id: "fit",
        pattern: r"^[a-z']+,\p{Han}+\s*$",
    },
    // QQ拼音：拼音'拼音 词 词频，如 `ni'hao 你好 123`
    SniffStyle {
        id: "qqpy",
        pattern: r"^[a-z']+\s+\p{Han}+\s+\d+\s*$",
    },
    // 极点五笔：≤4 字母码 词，如 `abcd 你好`
    SniffStyle {
        id: "jd",
        pattern: r"^[a-z]{1,4}\s+\p{Han}+\s*$",
    },
    // 搜狗拼音txt：带撇拼音 词，如 `ni'hao 你好`
    SniffStyle {
        id: "sgpy",
        pattern: r"^[a-z]*'[a-z']*\s+\p{Han}+\s*$",
    },
];

fn compiled_styles() -> &'static [(regex::Regex, &'static str)] {
    static STYLES: OnceLock<Vec<(regex::Regex, &'static str)>> = OnceLock::new();
    STYLES.get_or_init(|| {
        SNIFF_STYLES
            .iter()
            .map(|style| {
                (
                    regex::Regex::new(style.pattern).expect("内置嗅探正则必须为合法模式"),
                    style.id,
                )
            })
            .collect()
    })
}

/// 按规格顺序识别输入词库格式，返回格式 ID；无法识别返回 `None`。
pub struct FormatDetectionService;

impl FormatDetectionService {
    /// `content` 为已按输入编码解码的文本，仅前 [`SNIFF_LINE_LIMIT`] 行参与嗅探。
    pub fn detect(path: &Path, content: &str) -> Option<&'static str> {
        Self::detect_extension(path).or_else(|| Self::detect_content(content))
    }

    /// 扩展名别名表 → 元数据扩展名最长匹配。
    pub fn detect_extension(path: &Path) -> Option<&'static str> {
        let file_name = path.file_name()?.to_str()?.to_ascii_lowercase();

        for (alias, id) in EXTENSION_ALIASES {
            if file_name.ends_with(alias) {
                return Some(*id);
            }
        }

        // FORMATS 按 sort_order 升序，故同长度扩展名取排序最前者，结果确定。
        let mut best: Option<(&str, &'static str)> = None;
        for meta in FORMATS {
            for info in [meta.import, meta.export].into_iter().flatten() {
                let ext = info.extension;
                if ext.is_empty() || !file_name.ends_with(ext) {
                    continue;
                }
                if best.is_none_or(|(best_ext, _)| ext.len() > best_ext.len()) {
                    best = Some((ext, meta.id));
                }
            }
        }
        best.map(|(_, id)| id)
    }

    /// 前 [`SNIFF_LINE_LIMIT`] 行逐行匹配已知文本词库样式，首个命中即返回。
    pub fn detect_content(content: &str) -> Option<&'static str> {
        let styles = compiled_styles();
        for line in content.lines().take(SNIFF_LINE_LIMIT) {
            if line.trim().is_empty() {
                continue;
            }
            for (regex, id) in styles {
                if regex.is_match(line) {
                    return Some(*id);
                }
            }
        }
        None
    }
}
