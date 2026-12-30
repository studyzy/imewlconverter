// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 声明式静态格式注册表。
//!
//! `FORMATS` 静态元数据表保留 59 个 ID（`sort_order` 0..58 升序）。
//! 其中 `wetype` 因微信输入法词库已加密，不在词库列表中展示：
//! `import_formats` / `export_formats` 过滤后为 56 个可导入、49 个可导出（供 `--list-formats` 与 GUI 下拉列表使用）。
//! 同一 ID 的导入/导出方向可有不同的 `is_binary` 与 `extension`，故用
//! `Option<DirectionInfo>` 分别表达方向能力与方向相关元数据。

/// 转换方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Import,
    Export,
}

/// 某一方向上的实现元数据。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectionInfo {
    pub is_binary: bool,
    pub extension: &'static str,
}

pub const fn direction(is_binary: bool, extension: &'static str) -> DirectionInfo {
    DirectionInfo {
        is_binary,
        extension,
    }
}

/// 单个格式的稳定元数据；`import` / `export` 为 `None` 表示不支持该方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormatMetadata {
    pub id: &'static str,
    pub name: &'static str,
    pub sort_order: u16,
    pub is_directory: bool,
    pub import: Option<DirectionInfo>,
    pub export: Option<DirectionInfo>,
}

impl FormatMetadata {
    pub const fn can_import(&self) -> bool {
        self.import.is_some()
    }

    pub const fn can_export(&self) -> bool {
        self.export.is_some()
    }

    pub const fn info(&self, direction: Direction) -> Option<DirectionInfo> {
        match direction {
            Direction::Import => self.import,
            Direction::Export => self.export,
        }
    }
}

/// 集中清单生成静态表；无运行时反射或 DI 容器。
macro_rules! declare_formats {
    ($(
        $id:literal, $name:literal, $sort_order:literal, $is_directory:literal,
        $import:expr, $export:expr;
    )*) => {
        &[
            $(
                FormatMetadata {
                    id: $id,
                    name: $name,
                    sort_order: $sort_order,
                    is_directory: $is_directory,
                    import: $import,
                    export: $export,
                },
            )*
        ]
    };
}

/// 按 `sort_order` 升序排列的编译期静态表。
pub const FORMATS: &[FormatMetadata] = declare_formats!(
    "sgpy", "搜狗拼音txt", 0, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "dy", "搜狗用户自定义短语", 1, false, None, Some(direction(false, ".txt"));
    "scel", "搜狗细胞词库scel", 2, false, Some(direction(true, ".txt")), Some(direction(true, ".scel"));
    "sgpybin", "搜狗拼音备份词库bin", 3, false, Some(direction(true, ".txt")), Some(direction(true, ".bin"));
    "qqpy", "QQ拼音", 4, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "qqdy", "QQ输入法自定义短语", 5, false, Some(direction(false, ".ini")), Some(direction(false, ".ini"));
    "qcel", "QQ分类词库qcel", 6, false, Some(direction(true, ".txt")), None;
    "qpyd", "QQ分类词库qpyd", 7, false, Some(direction(true, ".txt")), None;
    "qqwb", "QQ五笔", 8, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "qqpye", "QQ拼音英文", 9, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "bdpy", "百度拼音", 10, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "bdict", "百度分类词库bdict", 11, false, Some(direction(true, ".txt")), None;
    "bdpybin", "百度拼音备份词库bin", 12, false, Some(direction(true, ".txt")), None;
    "erbi", "二笔输入法", 13, false, None, Some(direction(false, ".txt"));
    "xiaoxiao", "小小输入法", 14, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "ggpy", "谷歌拼音", 15, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "gboard", "Gboard", 16, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "gboardbin", "Gboard user_dict_3_3", 17, false, Some(direction(true, ".dict")), Some(direction(true, ".dict"));
    "pyjj", "拼音加加", 18, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "win10mspy", "Win10微软拼音（用户自定义短语）", 19, false, Some(direction(true, ".txt")), Some(direction(true, ".dat"));
    "win10mspyss", "Win10微软拼音（自学习词汇）", 20, false, Some(direction(true, ".txt")), Some(direction(true, ".dat"));
    "win10mswb", "Win10微软五笔（用户自定义短语）", 21, false, Some(direction(true, ".txt")), Some(direction(true, ".dat"));
    "bing", "必应输入法", 22, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "mspy", "微软拼音", 23, false, Some(direction(false, ".txt")), Some(direction(false, ".dctx"));
    "fit", "FIT输入法", 24, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "plist", "Mac简体拼音", 25, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "rime", "Rime中州韵", 26, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "rimedb", "Rime UserDb 用户词典", 27, false, Some(direction(false, ".txt")), None;
    "wanxiang", "万象拼音", 28, false, Some(direction(false, ".dict.yaml")), Some(direction(false, ".dict.yaml"));
    "qingjiantsv", "青简 TSV", 29, false, Some(direction(false, ".tsv")), Some(direction(false, ".tsv"));
    "qj", "青简词库（.qj）", 30, false, Some(direction(true, ".qj")), Some(direction(true, ".qj"));
    // 微信输入法词库加密了，从词库列表移除（下方 UNLISTED_FORMAT_IDS 过滤；元数据与底层读写代码逻辑保留）。
    "wetype", "微信输入法", 31, true, Some(direction(true, "")), Some(direction(true, ""));
    "zgpy", "华宇紫光拼音", 32, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "uwl", "紫光拼音词库uwl", 33, false, Some(direction(true, ".txt")), None;
    "libpy", "libpinyin", 34, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "pyim", "Chinese-pyim", 35, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "sxpy", "手心输入法", 36, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "cysl", "超音速录", 37, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "jd", "极点五笔", 38, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "jdzm", "极点郑码", 39, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "jdmb", "极点五笔.mb文件", 40, false, Some(direction(true, ".txt")), None;
    "xywb", "小鸭五笔", 41, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "ld2", "灵格斯ld2", 42, false, Some(direction(true, ".txt")), None;
    "yahoo", "雅虎奇摩", 43, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "wb86", "五笔86版", 44, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "wb98", "五笔98版", 45, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "wbnewage", "五笔新世纪版", 46, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "cjpt", "仓颉平台", 47, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "libimetxt", "LibIME 拼音词库（文本格式）", 48, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "libimebin", "LibIME 拼音词库（二进制）", 49, false, Some(direction(true, ".dict")), Some(direction(true, ".dict"));
    "sspy", "水杉输入法（全拼）", 50, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "emoji", "Emoji", 51, false, Some(direction(false, ".txt")), None;
    "bdsj", "百度手机或Mac版百度拼音", 52, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "bdsje", "百度手机英文", 53, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "bcd", "百度手机bcd", 54, false, Some(direction(true, ".txt")), Some(direction(true, ".bcd"));
    "qqsj", "QQ手机", 55, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "ifly", "讯飞输入法", 56, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
    "self", "自定义", 57, false, Some(direction(true, ".txt")), Some(direction(false, ".txt"));
    "word", "无拼音纯汉字", 58, false, Some(direction(false, ".txt")), Some(direction(false, ".txt"));
);

/// 保留在静态注册表中、但不展示到词库列表（`--list-formats` 与 GUI 下拉）的格式 ID。
/// 当前包含 `wetype`：微信输入法词库已加密，仅从列表移除，底层代码逻辑不删除。
const UNLISTED_FORMAT_IDS: &[&str] = &["wetype"];

pub fn find(id: &str) -> Option<&'static FormatMetadata> {
    FORMATS.iter().find(|meta| meta.id == id)
}

fn is_listed(meta: &&'static FormatMetadata) -> bool {
    !UNLISTED_FORMAT_IDS.contains(&meta.id)
}

/// 按 `sort_order` 升序返回词库列表中的可导入格式（不含已从列表移除的格式）。
pub fn import_formats() -> impl Iterator<Item = &'static FormatMetadata> {
    FORMATS
        .iter()
        .filter(|meta| meta.can_import() && is_listed(meta))
}

/// 按 `sort_order` 升序返回词库列表中的可导出格式（不含已从列表移除的格式）。
pub fn export_formats() -> impl Iterator<Item = &'static FormatMetadata> {
    FORMATS
        .iter()
        .filter(|meta| meta.can_export() && is_listed(meta))
}
