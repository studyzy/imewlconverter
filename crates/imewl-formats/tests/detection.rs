// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 输入格式自动识别场景测试：已知扩展名别名识别、文本内容嗅探、无法识别格式。
//! 骨架阶段 `lib.rs` 尚未声明模块，故用 `#[path]` 直接引入源文件，避免改动主线程文件。

#[path = "../src/detection.rs"]
mod detection;
// 本测试只用到 FORMATS，其余注册表 API 在此 target 中未使用。
#[allow(dead_code)]
#[path = "../src/registry.rs"]
mod registry;

use detection::{FormatDetectionService, SNIFF_LINE_LIMIT};
use registry::FORMATS;
use std::collections::HashSet;
use std::path::Path;

/// 场景「已知扩展名别名识别」的 11 组期望。
const ALIASES: &[(&str, &str)] = &[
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

/// 场景「文本内容嗅探」的 8 组期望（首行样式 → 格式 ID）。
const SNIFF_SAMPLES: &[(&str, &str)] = &[
    ("ni'hao 你好", "sgpy"),
    ("ni'hao,你好", "fit"),
    ("ni'hao 你好 123", "qqpy"),
    ("你ni好hao", "pyjj"),
    ("你好\tni'hao\t100", "zgpy"),
    ("你好\t100ni hao", "ggpy"),
    ("你好 ni|hao 100", "bdsj"),
    ("abcd 你好", "jd"),
];

#[test]
fn known_extension_aliases_are_detected() {
    assert_eq!(ALIASES.len(), 11);
    for (ext, expected) in ALIASES {
        let name = format!("词库{ext}");
        let path = Path::new(&name);
        assert_eq!(
            FormatDetectionService::detect_extension(path),
            Some(*expected),
            "别名 {ext} 的扩展名识别"
        );
        // 附带嗅探样式的内容也不得覆盖别名命中（别名优先）。
        assert_eq!(
            FormatDetectionService::detect(path, "ni'hao 你好 123"),
            Some(*expected),
            "别名 {ext} 的完整识别"
        );
    }
}

#[test]
fn extension_aliases_are_case_insensitive() {
    assert_eq!(
        FormatDetectionService::detect(Path::new("词库.SCEL"), ""),
        Some("scel")
    );
    assert_eq!(
        FormatDetectionService::detect(Path::new("词库.MB"), ""),
        Some("jdmb")
    );
}

#[test]
fn content_sniffing_styles_are_detected() {
    assert_eq!(SNIFF_SAMPLES.len(), 8);
    for (line, expected) in SNIFF_SAMPLES {
        assert_eq!(
            FormatDetectionService::detect_content(line),
            Some(*expected),
            "样式 {line:?} 的直接嗅探"
        );
        // 无扩展名与未知扩展名均应落到内容嗅探。
        for name in ["词库", "词库.unknownext"] {
            assert_eq!(
                FormatDetectionService::detect(Path::new(name), line),
                Some(*expected),
                "样式 {line:?} 在文件 {name} 上的识别"
            );
        }
    }
}

#[test]
fn sniffing_only_inspects_first_five_lines() {
    assert_eq!(SNIFF_LINE_LIMIT, 5);
    // 前 4 行均为不匹配任何样式的注释/元数据行。
    let header = "# 词库\n// 说明\n\nmetadata\n";
    let hit = "ni'hao,你好";
    assert_eq!(header.lines().count(), 4);

    let fifth_line = format!("{header}{hit}");
    assert_eq!(
        FormatDetectionService::detect_content(&fifth_line),
        Some("fit"),
        "第 5 行应命中"
    );
    assert_eq!(
        FormatDetectionService::detect(Path::new("词库"), &fifth_line),
        Some("fit")
    );

    let sixth_line = format!("{header}\n{hit}");
    assert_eq!(
        FormatDetectionService::detect_content(&sixth_line),
        None,
        "第 6 行不应参与嗅探"
    );
}

#[test]
fn metadata_extension_longest_match_is_used() {
    // 复合/专属扩展名从 registry 元数据推导，无扩展名别名覆盖。
    let cases: &[(&str, &str)] = &[
        ("词库.dict.yaml", "wanxiang"),
        ("词库.tsv", "qingjiantsv"),
        ("词库.qj", "qj"),
        ("词库.ini", "qqdy"),
        ("词库.dctx", "mspy"),
        ("词库.dict", "gboardbin"),
        ("词库.txt", "sgpy"),
    ];
    for (name, expected) in cases {
        assert_eq!(
            FormatDetectionService::detect_extension(Path::new(name)),
            Some(*expected),
            "元数据扩展名 {name}"
        );
        // 元数据命中优先于内容嗅探。
        assert_eq!(
            FormatDetectionService::detect(Path::new(name), "你ni好hao"),
            Some(*expected),
            "元数据扩展名 {name} 优先于嗅探"
        );
    }
}

#[test]
fn unknown_extension_and_content_returns_empty_result() {
    assert_eq!(
        FormatDetectionService::detect(Path::new("词库.xyz"), "随便写点什么\n第二行"),
        None
    );
    assert_eq!(
        FormatDetectionService::detect_extension(Path::new("词库.xyz")),
        None
    );
    assert_eq!(FormatDetectionService::detect_content(""), None);
    assert_eq!(FormatDetectionService::detect_content("\n \n\t\n"), None);
    assert_eq!(FormatDetectionService::detect(Path::new("词库"), ""), None);
}

#[test]
fn all_detected_ids_belong_to_registry() {
    // 识别结果不得引入注册表之外的格式 ID（单一信息源）。
    let ids: HashSet<&str> = FORMATS.iter().map(|meta| meta.id).collect();
    assert_eq!(ids.len(), 59);
    for (_, id) in ALIASES.iter().chain(SNIFF_SAMPLES.iter()) {
        assert!(ids.contains(*id), "识别结果 {id} 不在注册表 59 个 ID 中");
    }
    for (name, expected) in [
        ("词库.dict.yaml", "wanxiang"),
        ("词库.tsv", "qingjiantsv"),
        ("词库.qj", "qj"),
        ("词库.ini", "qqdy"),
        ("词库.dctx", "mspy"),
        ("词库.dict", "gboardbin"),
        ("词库.txt", "sgpy"),
    ] {
        assert!(
            ids.contains(expected),
            "元数据扩展名 {name} 推导出的 {expected} 不在注册表中"
        );
    }
}
