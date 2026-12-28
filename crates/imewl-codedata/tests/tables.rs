// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! `imewl-codedata` 内嵌码表验收测试。
//!
//! 通过 `#[path]` 直接引入 `src/tables.rs`，无需改动 `lib.rs`。

#[path = "../src/tables.rs"]
mod tables;

use std::sync::{Arc, Barrier};
use tables::*;

/// 10 张表的条目数（源文件行数，不含表头），防止静默丢数据。
#[test]
fn entry_counts_match_data_assets() {
    assert_eq!(pinyin().len(), 1378, "WordPinyin.txt");
    assert_eq!(shuangpin().len(), 414, "Shuangpin.txt 数据行");
    assert_eq!(shuangpin().schemes().len(), 9, "Shuangpin.txt 方案列");
    assert_eq!(zhuyin().len(), 404, "Zhuyin.txt");
    assert_eq!(chaoyin().len(), 413, "ChaoyinCodeMapping.txt");
    assert_eq!(chinese_code().len(), 20993, "ChineseCode.txt");
    assert_eq!(cangjie5().len(), 79316, "Cangjie5.txt");
    // Zhengma.txt 共 21004 行，其中 3 行是无字空行（仅制表符），有效条目 21001。
    assert_eq!(zhengma().len(), 21001, "Zhengma.txt 有效条目");
    assert_eq!(erbi().len(), 21004, "Erbi.txt");
    assert_eq!(s2t().len(), 3882, "S2T.txt");
    assert_eq!(t2s().len(), 4105, "T2S.txt");

    for (name, empty) in [
        ("pinyin", pinyin().is_empty()),
        ("shuangpin", shuangpin().is_empty()),
        ("zhuyin", zhuyin().is_empty()),
        ("chaoyin", chaoyin().is_empty()),
        ("chinese_code", chinese_code().is_empty()),
        ("cangjie5", cangjie5().is_empty()),
        ("zhengma", zhengma().is_empty()),
        ("erbi", erbi().is_empty()),
        ("s2t", s2t().is_empty()),
        ("t2s", t2s().is_empty()),
    ] {
        assert!(!empty, "{name} 不应为空");
    }
}

/// 关键样例全部取自码表真实内容。
#[test]
fn key_samples_from_real_data() {
    // WordPinyin.txt：'jiao'gai 校改
    assert_eq!(pinyin().pinyin_of("校改"), Some(vec!["jiao", "gai"]));
    assert_eq!(pinyin().raw_pinyin_of("校改"), Some("'jiao'gai"));
    assert_eq!(
        pinyin().raw_pinyin_of("低声下气地"),
        Some("'di'sheng'xia'qi'de")
    );
    assert_eq!(pinyin().pinyin_of("不存在的词"), None);
    assert_eq!(pinyin().rows()[0].word, "校改");

    // Shuangpin.txt：全拼/小鹤双拼/自然码/微软双拼/智能ABC/紫光拼音/拼音加加/星空键道/大牛双拼/小浪双拼
    assert_eq!(shuangpin().schemes().first(), Some(&"小鹤双拼"));
    assert_eq!(shuangpin().schemes().last(), Some(&"小浪双拼"));
    assert_eq!(shuangpin().code("微软双拼", "zhong"), Some("vs"));
    assert_eq!(shuangpin().code("小鹤双拼", "hao"), Some("hc"));
    assert_eq!(shuangpin().code("全拼", "zhong"), None);
    assert_eq!(shuangpin().mapping("小鹤双拼").unwrap().len(), 414);
    assert_eq!(shuangpin().syllables().last(), Some(&"zuo"));

    // Zhuyin.txt：ㄚ a / ㄅㄚ ba
    assert_eq!(zhuyin().zhuyin_of("ba"), Some("ㄅㄚ"));
    assert_eq!(zhuyin().pinyin_of("ㄚ"), Some("a"));
    assert_eq!(zhuyin().zhuyin_of("不存在的拼音"), None);
    assert_eq!(zhuyin().rows()[0], ("ㄚ", "a"));

    // ChaoyinCodeMapping.txt：a ki / zhong lu / bo a Y
    assert_eq!(chaoyin().code_of("a"), Some("ki"));
    assert_eq!(chaoyin().code_of("zhong"), Some("lu"));
    assert!(chaoyin().is_shenmu_y("bo"));
    assert!(!chaoyin().is_shenmu_y("zhong"));
    assert_eq!(chaoyin().shenmu_y_count(), 27);
    assert_eq!(chaoyin().rows()[0].pinyin, "a");

    // ChineseCode.txt：U+4E00 一 ggll ggll ggll yi1 37283.98
    let yi = chinese_code().get('一').unwrap();
    assert_eq!(yi.code, "U+4E00");
    assert_eq!(yi.word, '一');
    assert_eq!(yi.wubi86, "ggll");
    assert_eq!(yi.wubi98, "ggll");
    assert_eq!(yi.wubi_newage, "ggll");
    assert_eq!(yi.pinyins, "yi1");
    assert_eq!(yi.freq, 37283.98);
    assert_eq!(chinese_code().get('且').unwrap().pinyins, "qie3,ju1");
    assert_eq!(chinese_code().get('Z'), None);
    assert_eq!(chinese_code().rows()[0].code, "U+3007");

    // Cangjie5.txt：日 a / 曰 a、xa / 晭 abgr、ab'gr
    assert_eq!(cangjie5().codes_of('日'), vec!["a"]);
    assert_eq!(cangjie5().codes_of('曰'), vec!["a", "xa"]);
    assert_eq!(
        cangjie5().entries_of('晭').next().unwrap().alt_code,
        Some("ab'gr")
    );
    assert_eq!(cangjie5().codes_of('\0'), Vec::<&str>::new());
    assert_eq!(cangjie5().rows()[0].word, '日');

    // Zhengma.txt：丨 ia iaaa / 一 av a
    assert_eq!(zhengma().codes_of('丨'), ["ia", "iaaa"]);
    assert_eq!(zhengma().codes_of('一'), ["av", "a"]);
    assert!(zhengma().codes_of('\0').is_empty());
    assert_eq!(zhengma().rows()[0].word, '丨');

    // Erbi.txt：〇 b <空> <空> o
    assert_eq!(erbi().get('〇').unwrap().codes, ["b", "", "", "o"]);
    assert_eq!(erbi().code_of('〇', 0), Some("b"));
    assert_eq!(erbi().code_of('〇', 1), None);
    assert_eq!(erbi().code_of('〇', 3), Some("o"));
    assert_eq!(erbi().code_of('〇', 99), None);
    assert_eq!(erbi().rows()[0].word, '〇');

    // S2T.txt / T2S.txt
    assert_eq!(s2t().get('师'), Some("師"));
    assert_eq!(s2t().get('師'), None);
    assert_eq!(s2t().rows()[0], ('㐷', "傌"));
    assert_eq!(t2s().get('師'), Some("师"));
    assert_eq!(t2s().get('乾'), Some("干"));
    assert_eq!(t2s().rows()[0], ('㑮', "𫝈"));
}

/// 4 份带 UTF-8 BOM 的文件首行不应混入 BOM 字符。
#[test]
fn bom_is_stripped() {
    assert_eq!(cangjie5().rows()[0].code, "a");
    assert_eq!(chaoyin().rows()[0].pinyin, "a");
    assert_eq!(zhuyin().rows()[0].0, "ㄚ");
    assert_eq!(erbi().rows()[0].codes[0], "b");
}

/// 每次访问都返回同一个 `&'static` 实例（OnceLock 只初始化一次）。
fn table_ptrs() -> [usize; 10] {
    [
        pinyin() as *const PinyinTable as usize,
        shuangpin() as *const ShuangpinTable as usize,
        zhuyin() as *const ZhuyinTable as usize,
        chaoyin() as *const ChaoyinTable as usize,
        chinese_code() as *const ChineseCodeTable as usize,
        cangjie5() as *const Cangjie5Table as usize,
        zhengma() as *const ZhengmaTable as usize,
        erbi() as *const ErbiTable as usize,
        s2t() as *const CharMap as usize,
        t2s() as *const CharMap as usize,
    ]
}

/// 并发读取：多线程同时首次访问，结果一致且共享同一实例，无可变状态。
#[test]
fn concurrent_reads_share_one_instance() {
    const THREADS: usize = 8;
    let barrier = Arc::new(Barrier::new(THREADS + 1));
    let expected = table_ptrs(); // 主线程先触发一次，确保其他测试并行时也有稳定基线

    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..THREADS)
            .map(|_| {
                let barrier = Arc::clone(&barrier);
                scope.spawn(move || {
                    barrier.wait();
                    for _ in 0..100 {
                        assert_eq!(table_ptrs(), expected);
                        assert_eq!(pinyin().pinyin_of("校改"), Some(vec!["jiao", "gai"]));
                        assert_eq!(shuangpin().code("微软双拼", "zhong"), Some("vs"));
                        assert_eq!(zhuyin().zhuyin_of("ba"), Some("ㄅㄚ"));
                        assert_eq!(chaoyin().code_of("zhong"), Some("lu"));
                        assert_eq!(chinese_code().get('一').unwrap().wubi86, "ggll");
                        assert_eq!(cangjie5().codes_of('曰'), vec!["a", "xa"]);
                        assert_eq!(zhengma().codes_of('丨'), ["ia", "iaaa"]);
                        assert_eq!(erbi().code_of('〇', 3), Some("o"));
                        assert_eq!(s2t().get('师'), Some("師"));
                        assert_eq!(t2s().get('師'), Some("师"));
                    }
                    table_ptrs()
                })
            })
            .collect();
        barrier.wait();
        for handle in handles {
            assert_eq!(handle.join().unwrap(), expected);
        }
    });
}

/// 在临时空目录中**首次**加载全部 10 张表：验证运行时不依赖外部文件/网络。
///
/// 用子进程保证 OnceLock 全新且工作目录已被切换；父进程不改自身 cwd，
/// 避免干扰并行执行的其他测试。
#[test]
fn no_external_file_dependency() {
    if std::env::var_os("IMEWL_CODEDATA_OFFLINE_CHILD").is_some() {
        let cwd = std::env::current_dir().unwrap();
        assert!(!cwd.join("data").exists(), "子进程工作目录应无数据目录");
        assert_eq!(table_ptrs().len(), 10); // 首次触发全部惰性加载
        assert_eq!(pinyin().len(), 1378);
        assert_eq!(shuangpin().len(), 414);
        assert_eq!(zhuyin().len(), 404);
        assert_eq!(chaoyin().len(), 413);
        assert_eq!(chinese_code().len(), 20993);
        assert_eq!(cangjie5().len(), 79316);
        assert_eq!(zhengma().len(), 21001);
        assert_eq!(erbi().len(), 21004);
        assert_eq!(s2t().len(), 3882);
        assert_eq!(t2s().len(), 4105);
        assert_eq!(chinese_code().get('一').unwrap().pinyins, "yi1");
        return;
    }

    let temp = std::env::temp_dir().join(format!(
        "imewl-codedata-offline-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&temp).unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .current_dir(&temp)
        .env("IMEWL_CODEDATA_OFFLINE_CHILD", "1")
        .args(["no_external_file_dependency", "--exact"])
        .status()
        .unwrap();
    std::fs::remove_dir_all(&temp).ok();
    assert!(
        status.success(),
        "工作目录切到临时空目录后仍应能加载全部内嵌码表"
    );
}
