// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 格式注册表元数据契约测试：对照任务 1.3 的 `--list-formats --json` 金样。
//! 骨架阶段 `lib.rs` 尚未声明模块，故用 `#[path]` 直接引入源文件，避免改动主线程文件。

#[path = "../src/registry.rs"]
mod registry;

use registry::{Direction, FORMATS, FormatMetadata, export_formats, find, import_formats};
use std::collections::{BTreeSet, HashSet};

const GOLDEN: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/golden/formats/list-formats.json"
));

/// 格式清单与参考基线一致的 59 个 ID。
const SPEC_IDS: &[&str] = &[
    "bcd",
    "bdict",
    "bdpy",
    "bdpybin",
    "bdsj",
    "bdsje",
    "bing",
    "cjpt",
    "cysl",
    "dy",
    "emoji",
    "erbi",
    "fit",
    "gboard",
    "gboardbin",
    "ggpy",
    "ifly",
    "jd",
    "jdmb",
    "jdzm",
    "ld2",
    "libimebin",
    "libimetxt",
    "libpy",
    "mspy",
    "plist",
    "pyim",
    "pyjj",
    "qcel",
    "qingjiantsv",
    "qj",
    "qpyd",
    "qqdy",
    "qqpy",
    "qqpye",
    "qqsj",
    "qqwb",
    "rime",
    "rimedb",
    "scel",
    "self",
    "sgpy",
    "sgpybin",
    "sspy",
    "sxpy",
    "uwl",
    "wanxiang",
    "wb86",
    "wb98",
    "wbnewage",
    "wetype",
    "win10mspy",
    "win10mspyss",
    "win10mswb",
    "word",
    "xiaoxiao",
    "xywb",
    "yahoo",
    "zgpy",
];

/// 金样中单个条目的五个字段（顺序 fixed: id/name/isBinary/extension/isDirectory）。
#[derive(Clone, Debug, PartialEq, Eq)]
struct GoldenEntry {
    id: String,
    name: String,
    is_binary: bool,
    extension: String,
    is_directory: bool,
}

fn string_value(raw: &str) -> String {
    let s = raw.trim().trim_end_matches(',').trim();
    assert!(s.starts_with('"') && s.ends_with('"'), "not a string: {s}");
    let inner = &s[1..s.len() - 1];
    assert!(
        !inner.contains('\\'),
        "unexpected escape in golden: {inner}"
    );
    inner.to_string()
}

fn bool_value(raw: &str) -> bool {
    match raw.trim().trim_end_matches(',').trim() {
        "true" => true,
        "false" => false,
        other => panic!("not a bool: {other}"),
    }
}

/// 金样是固定形状的 pretty JSON，无需序列化依赖即可取出指定数组。
fn parse_array(text: &str, key: &str) -> Vec<GoldenEntry> {
    let marker = format!("\"{key}\"");
    let start = text
        .find(&marker)
        .unwrap_or_else(|| panic!("missing {key} in golden"));
    let rest = &text[start + marker.len()..];
    let open = rest.find('[').expect("array opener");
    let body = &rest[open + 1..];
    let close = body.find(']').expect("array closer"); // 元素内无嵌套数组
    let body = &body[..close];

    let mut out = Vec::new();
    for block in body.split('{').skip(1) {
        let block = block.split('}').next().unwrap();
        let mut entry = GoldenEntry {
            id: String::new(),
            name: String::new(),
            is_binary: false,
            extension: String::new(),
            is_directory: false,
        };
        let mut fields = BTreeSet::new();
        for line in block.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let (k, v) = line.split_once(':').expect("field separator");
            let k = string_value(k);
            assert!(fields.insert(k.clone()), "duplicate field {k}");
            match k.as_str() {
                "id" => entry.id = string_value(v),
                "name" => entry.name = string_value(v),
                "extension" => entry.extension = string_value(v),
                "isBinary" => entry.is_binary = bool_value(v),
                "isDirectory" => entry.is_directory = bool_value(v),
                _ => panic!("unexpected field: {k}"),
            }
        }
        assert_eq!(fields.len(), 5, "incomplete golden entry: {block}");
        out.push(entry);
    }
    out
}

fn projected<'a>(
    iter: impl Iterator<Item = &'a FormatMetadata>,
    direction: Direction,
) -> Vec<GoldenEntry> {
    iter.map(|meta| {
        let info = meta.info(direction).unwrap();
        GoldenEntry {
            id: meta.id.to_string(),
            name: meta.name.to_string(),
            is_binary: info.is_binary,
            extension: info.extension.to_string(),
            is_directory: meta.is_directory,
        }
    })
    .collect()
}

#[test]
fn golden_projections_match_exactly() {
    assert_eq!(
        projected(import_formats(), Direction::Import),
        parse_array(GOLDEN, "importFormats")
    );
    assert_eq!(
        projected(export_formats(), Direction::Export),
        parse_array(GOLDEN, "exportFormats")
    );
}

#[test]
fn ids_are_unique_and_cover_all_59_spec_ids() {
    let ids: HashSet<&str> = FORMATS.iter().map(|meta| meta.id).collect();
    assert_eq!(FORMATS.len(), 59);
    assert_eq!(ids.len(), 59, "IDs must be unique");
    assert_eq!(SPEC_IDS.len(), 59);
    assert_eq!(ids, SPEC_IDS.iter().copied().collect());
}

#[test]
fn direction_capabilities_match_baseline() {
    let imports: Vec<&str> = import_formats().map(|m| m.id).collect();
    let exports: Vec<&str> = export_formats().map(|m| m.id).collect();
    // 列表口径（import_formats / export_formats）已移除 wetype（微信输入法词库已加密）
    assert_eq!(imports.len(), 56);
    assert_eq!(exports.len(), 49);

    let i: HashSet<&str> = imports.iter().copied().collect();
    let e: HashSet<&str> = exports.iter().copied().collect();
    assert_eq!(i.union(&e).count(), 58);
    assert_eq!(i.intersection(&e).count(), 47);

    let import_only: BTreeSet<&str> = i.difference(&e).copied().collect();
    let export_only: BTreeSet<&str> = e.difference(&i).copied().collect();
    assert_eq!(
        import_only,
        [
            "bdict", "bdpybin", "emoji", "jdmb", "ld2", "qcel", "qpyd", "rimedb", "uwl"
        ]
        .into_iter()
        .collect()
    );
    assert_eq!(export_only, ["dy", "erbi"].into_iter().collect());

    // 仅导出/仅导入的格式不会出现在相反方向。
    assert!(!imports.contains(&"erbi") && !imports.contains(&"dy"));
    assert!(!exports.contains(&"emoji"));
}

#[test]
fn sort_order_is_strictly_ascending_and_stable() {
    let orders: Vec<u16> = FORMATS.iter().map(|meta| meta.sort_order).collect();
    assert_eq!(orders, (0..59_u16).collect::<Vec<_>>());
    assert!(orders.windows(2).all(|w| w[0] < w[1]));

    let mut sorted = FORMATS.to_vec();
    sorted.sort_by_key(|meta| meta.sort_order);
    assert_eq!(sorted.as_slice(), FORMATS);

    for direction in [Direction::Import, Direction::Export] {
        let orders: Vec<u16> = FORMATS
            .iter()
            .filter(|meta| meta.info(direction).is_some())
            .map(|meta| meta.sort_order)
            .collect();
        assert!(orders.windows(2).all(|w| w[0] < w[1]));
    }
}

#[test]
fn find_returns_direction_specific_metadata() {
    let scel = find("scel").unwrap();
    assert_eq!(scel.name, "搜狗细胞词库scel");
    assert_eq!(scel.sort_order, 2);
    assert_eq!(scel.info(Direction::Import).unwrap().extension, ".txt");
    assert_eq!(scel.info(Direction::Export).unwrap().extension, ".scel");

    let erbi = find("erbi").unwrap();
    assert!(!erbi.can_import() && erbi.can_export());
    assert!(erbi.info(Direction::Import).is_none());

    let self_fmt = find("self").unwrap();
    assert!(self_fmt.info(Direction::Import).unwrap().is_binary);
    assert!(!self_fmt.info(Direction::Export).unwrap().is_binary);

    assert!(FORMATS.iter().all(|m| m.can_import() || m.can_export()));
    assert!(find("no-such-format").is_none());
}

#[test]
fn wetype_excluded_from_lists_but_logic_and_metadata_kept() {
    // 微信输入法词库已加密，只从列表移除：FORMATS 与 find() 元数据仍保留
    assert!(FORMATS.iter().any(|m| m.id == "wetype"));
    assert!(find("wetype").is_some_and(|m| m.is_directory && m.can_import() && m.can_export()));
    assert!(!import_formats().any(|m| m.id == "wetype"));
    assert!(!export_formats().any(|m| m.id == "wetype"));
}
