// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 任务 3.6 验收测试：编码类型推断、全部生成器、多字词规则、后处理与自定义码表。
//!
//! `lib.rs` 由主线程统一接线，故沿用仓库惯例用 `#[path]` 直接引入源文件；
//! 模块名与接线名一致，源文件内的 `crate::xxx` 引用可解析。

#[allow(dead_code)]
#[path = "../src/code_generation.rs"]
mod code_generation;
#[allow(dead_code)]
#[path = "../src/error.rs"]
mod error;
#[allow(dead_code)]
#[path = "../src/model.rs"]
mod model;
#[allow(dead_code)]
#[path = "../src/options.rs"]
mod options;

use crate::code_generation::{
    CodeGenerationService, CustomCodeMap, generate_custom_code, has_valid_code,
    infer_from_output_format, is_supported_code_type, postprocess_entries,
    remove_empty_code_entries, resolve_target_code_type, supported_code_types,
};
use crate::model::{CodeType, WordCode, WordEntry};
use crate::options::CodeGenerationOptions;

fn service(target: CodeType) -> CodeGenerationService {
    let options = CodeGenerationOptions {
        target_code_type: target,
        ..CodeGenerationOptions::default()
    };
    CodeGenerationService::new(&options).expect("装配编码生成服务")
}

fn code(service: &CodeGenerationService, word: &str, target: CodeType) -> String {
    service
        .generate_code(word, target)
        .get_primary_code_with(" ")
}

fn single(service: &CodeGenerationService, word: &str, target: CodeType) -> String {
    service.generate_code(word, target).get_primary_code()
}

fn segments(service: &CodeGenerationService, word: &str, target: CodeType) -> Vec<Vec<String>> {
    service.generate_code(word, target).into_segments()
}

fn entry(word: &str, codes: &[&str]) -> WordEntry {
    WordEntry::new(word).with_code(WordCode::from_single(codes.iter().copied()))
}

fn options(f: impl FnOnce(&mut CodeGenerationOptions)) -> CodeGenerationOptions {
    let mut o = CodeGenerationOptions::default();
    f(&mut o);
    o
}

// ---------------------------------------------------------------------------
// 目标编码类型推断与覆盖
// ---------------------------------------------------------------------------

#[test]
fn infer_code_type_from_output_format() {
    let cases: &[(&str, CodeType)] = &[
        ("wb86", CodeType::Wubi86),
        ("wb98", CodeType::Wubi98),
        ("wbnewage", CodeType::WubiNewAge),
        ("jd", CodeType::Wubi86),
        ("qqwb", CodeType::Wubi86),
        ("xywb", CodeType::Wubi86),
        ("jdzm", CodeType::Zhengma),
        ("cjpt", CodeType::Cangjie5),
        ("wanxiang", CodeType::WanxiangPinyin),
        ("qqdy", CodeType::UserDefinePhrase),
        ("word", CodeType::NoCode),
        ("rime", CodeType::Pinyin),
        ("self", CodeType::Pinyin),
        ("qqpy", CodeType::Pinyin),
        ("unknown", CodeType::Pinyin),
    ];
    for &(format, expected) in cases {
        assert_eq!(
            infer_from_output_format(format),
            expected,
            "输出格式 {format} 的推断"
        );
    }
    // 显式指定覆盖推断结果。
    assert_eq!(
        resolve_target_code_type(Some(CodeType::Wubi86), "rime"),
        CodeType::Wubi86
    );
    assert_eq!(resolve_target_code_type(None, "rime"), CodeType::Pinyin);
    assert_eq!(
        resolve_target_code_type(Some(CodeType::NoCode), "wb98"),
        CodeType::NoCode
    );
}

#[test]
fn supported_code_types_cover_generators() {
    assert_eq!(supported_code_types().len(), 16);
    for code_type in [
        CodeType::Pinyin,
        CodeType::TerraPinyin,
        CodeType::WanxiangPinyin,
        CodeType::Wubi86,
        CodeType::Wubi98,
        CodeType::WubiNewAge,
        CodeType::Zhengma,
        CodeType::Cangjie5,
        CodeType::Zhuyin,
        CodeType::Chaoyin,
        CodeType::QingsongErbi,
        CodeType::ChaoqiangErbi,
        CodeType::XiandaiErbi,
        CodeType::YinxingErbi,
        CodeType::Phrase,
        CodeType::UserDefine,
    ] {
        assert!(is_supported_code_type(code_type), "{code_type:?}");
        assert!(CodeGenerationService::is_supported(code_type));
    }
    for code_type in [
        CodeType::English,
        CodeType::NoCode,
        CodeType::Shuangpin,
        CodeType::Yong,
        CodeType::InnerCode,
        CodeType::UserDefinePhrase,
        CodeType::Unknown,
    ] {
        assert!(!is_supported_code_type(code_type), "{code_type:?}");
    }
}

// ---------------------------------------------------------------------------
// 拼音、地球拼音、万象拼音、注音、超音
// ---------------------------------------------------------------------------

#[test]
fn pinyin_generator_matches_phrase_baseline() {
    let service = service(CodeType::Pinyin);
    let cases: &[(&str, &str)] = &[
        ("曾毅", "zeng yi"),
        ("音乐", "yin yue"),
        ("快乐", "kuai le"),
        ("银行", "yin hang"),
        ("行走", "xing zou"),
        ("〇〇七", "ling ling qi"),
        ("剑器行", "jian qi xing"),
        ("深蓝词库", "shen lan ci ku"),
        ("深蓝词库转换器", "shen lan ci ku zhuan huan qi"),
        ("hello", "h e l l o"),
        ("你ok", "ni o k"),
        ("3楼", "3 lou"),
    ];
    for &(word, expected) in cases {
        assert_eq!(code(&service, word, CodeType::Pinyin), expected, "{word}");
    }
    // 一字一段，与非 BMP 汉字对齐。
    assert_eq!(
        segments(&service, "𫚉娘", CodeType::Pinyin).len(),
        2,
        "非 BMP 汉字只占一个 segment"
    );
    assert_eq!(segments(&service, "𫚉娘", CodeType::Pinyin)[1][0], "niang");
}

#[test]
fn pinyin_generator_matches_export_golden() {
    let service = service(CodeType::Pinyin);
    let golden = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/golden/exports/fit.out"
    ));
    for line in golden.lines() {
        let (pinyin, word) = line.split_once(',').expect("金样行含逗号");
        let word = word.trim_end_matches('\r');
        assert_eq!(
            single(&service, word, CodeType::Pinyin),
            pinyin,
            "金样导出 {word}"
        );
    }
}

#[test]
fn terra_pinyin_generator_adds_tone_digits() {
    let service = service(CodeType::Pinyin);
    let cases: &[(&str, &str)] = &[
        ("曾经", "ceng2 jing1"),
        ("曾毅", "zeng1 yi4"),
        ("音乐", "yin1 yue4"),
        ("快乐", "kuai4 le4"),
        ("深蓝", "shen1 lan2"),
    ];
    for &(word, expected) in cases {
        assert_eq!(
            code(&service, word, CodeType::TerraPinyin),
            expected,
            "{word}"
        );
    }
    assert_eq!(segments(&service, "深蓝", CodeType::TerraPinyin).len(), 2);
}

#[test]
fn wanxiang_pinyin_generator_adds_tone_marks() {
    let service = service(CodeType::Pinyin);
    let cases: &[(&str, &str)] = &[
        ("深蓝", "shēn lán"),
        ("曾经", "céng jīng"),
        ("中国", "zhōng guó"),
        ("快乐", "kuài lè"),
    ];
    for &(word, expected) in cases {
        assert_eq!(
            code(&service, word, CodeType::WanxiangPinyin),
            expected,
            "{word}"
        );
    }
    // 英文/数字不按汉字加声调符号。
    assert_eq!(code(&service, "a3", CodeType::WanxiangPinyin), "a 3");
}

#[test]
fn zhuyin_generator_matches_baseline() {
    let service = service(CodeType::Pinyin);
    let cases: &[(&str, &str)] = &[
        ("曾毅", "ㄗㄥ,ㄧˋ"),
        ("北京吃饭", "ㄅㄟˇ,ㄐㄧㄥ,ㄔ,ㄈㄢˋ"),
        ("煤矿", "ㄇㄟˊ,ㄎㄨㄤˋ"),
        ("故乡", "ㄍㄨˋ,ㄒㄧㄤ"),
    ];
    for &(word, expected) in cases {
        assert_eq!(
            service
                .generate_code(word, CodeType::Zhuyin)
                .get_primary_code_with(","),
            expected,
            "{word}"
        );
    }
}

#[test]
fn chaoyin_generator_matches_mapping_rules() {
    let service = service(CodeType::Pinyin);
    // 单音节：直接取超音码。
    assert_eq!(
        single(&service, "啊", CodeType::Chaoyin),
        imewl_codedata::chaoyin().code_of("a").unwrap()
    );
    // 双音节：两码拼接；第二音节若带声母 Y 标记则追加 ';'。
    assert_eq!(
        single(&service, "波", CodeType::Chaoyin),
        imewl_codedata::chaoyin().code_of("bo").unwrap()
    );
    let expected_two = format!(
        "{}{}{}",
        imewl_codedata::chaoyin().code_of("ni").unwrap(),
        imewl_codedata::chaoyin().code_of("hao").unwrap(),
        if imewl_codedata::chaoyin().is_shenmu_y("hao") {
            ";"
        } else {
            ""
        }
    );
    assert_eq!(single(&service, "你好", CodeType::Chaoyin), expected_two);
    // 无拼音可生成的词条返回空编码。
    assert!(service.generate_code("", CodeType::Chaoyin).is_empty());
}

// ---------------------------------------------------------------------------
// 五笔、郑码、仓颉五代
// ---------------------------------------------------------------------------

#[test]
fn wubi_generators_match_regression_expected() {
    let service = service(CodeType::Wubi86);
    // 4-regression/expected 的 5 条词（UTF-16LE 期望文件解码后的编码列）。
    let cases: &[(&str, &str)] = &[
        ("你好", "wqvb"),
        ("世界", "anlw"),
        ("测试", "imya"),
        ("深蓝词库转换", "iayr"),
        ("输入法", "ltif"),
    ];
    for variant in [CodeType::Wubi86, CodeType::Wubi98, CodeType::WubiNewAge] {
        for &(word, expected) in cases {
            assert_eq!(
                single(&service, word, variant),
                expected,
                "{word} {variant:?}"
            );
        }
    }
    // 86/98/新世纪在同一字上确实取不同列：库 ylk/olk、试 yaag/yaay。
    assert_eq!(single(&service, "试库", CodeType::Wubi86), "yayl");
    assert_eq!(single(&service, "试库", CodeType::Wubi98), "yaol");
    assert_eq!(single(&service, "试库", CodeType::WubiNewAge), "yaol");
    // 缺字 → 空编码。
    assert!(service.generate_code("好a", CodeType::Wubi86).is_empty());
}

#[test]
fn zhengma_generator_uses_short_codes() {
    let service = service(CodeType::Zhengma);
    let short = |c: char| imewl_codedata::zhengma().codes_of(c)[0];
    let first = |c: char| short(c).chars().next().unwrap();
    assert_eq!(
        single(&service, "你好", CodeType::Zhengma),
        format!("{}{}", short('你'), short('好'))
    );
    assert_eq!(
        single(&service, "输入法", CodeType::Zhengma),
        format!("{}{}{}", first('输'), short('入'), first('法'))
    );
    assert_eq!(
        single(&service, "深蓝词库", CodeType::Zhengma),
        format!(
            "{}{}{}{}",
            first('深'),
            first('蓝'),
            first('词'),
            first('库')
        )
    );
    // 单字返回全部候选码。
    let all: Vec<String> = imewl_codedata::zhengma()
        .codes_of('好')
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    assert_eq!(segments(&service, "好", CodeType::Zhengma)[0], all);
    assert!(service.generate_code("好a", CodeType::Zhengma).is_empty());
}

#[test]
fn cangjie5_generator_matches_rules() {
    let service = service(CodeType::Cangjie5);
    // 一码字表覆盖：日=a、月=b → 二字词 a + b。
    assert_eq!(single(&service, "日月", CodeType::Cangjie5), "ab");
    // 单字返回全部主码。
    let codes: Vec<String> = imewl_codedata::cangjie5()
        .entries_of('昌')
        .map(|e| e.code.to_string())
        .collect();
    assert_eq!(segments(&service, "昌", CodeType::Cangjie5)[0], codes);
    // 多字词：由各字候选码笛卡尔积组成的单一 segment。
    let seg = &segments(&service, "深蓝词库", CodeType::Cangjie5)[0];
    assert!(!seg.is_empty());
    assert!(seg.iter().all(|c| !c.is_empty()));
    assert!(service.generate_code("深a", CodeType::Cangjie5).is_empty());
}

// ---------------------------------------------------------------------------
// 四种二笔、短语编码
// ---------------------------------------------------------------------------

#[test]
fn erbi_generators_match_baseline() {
    let service = service(CodeType::QingsongErbi);
    for variant in [
        CodeType::QingsongErbi,
        CodeType::ChaoqiangErbi,
        CodeType::YinxingErbi,
    ] {
        let cases = &segments(&service, "中国人民", variant)[0];
        assert!(cases.contains(&"zgrm".to_string()), "{variant:?}");
        let long = &segments(&service, "中华人民共和国", variant)[0];
        assert!(long.contains(&"zhrg".to_string()), "{variant:?}");
    }
    // 〇 在青松列（第 4 列）编码为 o，现代列（第 1 列）为 b。
    assert!(segments(&service, "〇", CodeType::QingsongErbi)[0].contains(&"lo".to_string()));
    assert!(segments(&service, "〇", CodeType::XiandaiErbi)[0].contains(&"lb".to_string()));
    // 现代二笔每字取 2 码，无 4 码长度限制。
    let modern = &segments(&service, "中国人民", CodeType::XiandaiErbi)[0];
    assert!(modern.iter().all(|c| c.chars().count() == 8));
}

#[test]
fn phrase_generator_uses_default_pinyin() {
    let service = service(CodeType::Phrase);
    let cases: &[(&str, &str)] = &[
        ("深", "shen"),
        ("深蓝", "shla"),
        ("深蓝词", "shlc"),
        ("深蓝词库", "slck"),
        ("深蓝词库转换", "slch"),
    ];
    for &(word, expected) in cases {
        assert_eq!(single(&service, word, CodeType::Phrase), expected, "{word}");
    }
}

// ---------------------------------------------------------------------------
// 自定义码表与多字词规则
// ---------------------------------------------------------------------------

#[test]
fn custom_code_map_loads_tab_separated_file() {
    let path =
        std::env::temp_dir().join(format!("imewl-code-generation-{}.txt", std::process::id()));
    std::fs::write(&path, "深\tipws\n深\tcj\n蓝\tajtl\n").expect("写入测试码表");
    let map = CustomCodeMap::load(path.to_str().unwrap()).expect("加载码表");
    assert_eq!(
        map.get('深').unwrap(),
        &vec!["ipws".to_string(), "cj".to_string()]
    );
    assert_eq!(map.get('蓝').unwrap(), &vec!["ajtl".to_string()]);
    assert!(map.get('词').is_none());
    std::fs::remove_file(&path).ok();

    assert!(CustomCodeMap::parse("深\tipws\textra\n").is_err());
}

#[test]
fn multi_word_rules_generate_custom_codes() {
    let map = CustomCodeMap::parse(
        "深\tcjkv\n蓝\tfeou\n词\tygqi\n库\tnqf\n转\tqfab\n换\tojjzi\n器\t;;z;\n深\tcj\n",
    )
    .expect("解析码表");
    let format = Some("code_e2=p11+p12+p21+p22,code_e3=p11+p21+p31+p32,code_a4=p11+p21+p31+n11");
    // 与 tests/integration/test-cases/2-exports/expected/e17-csv-to-array30.expected 对齐。
    let cases: &[(&str, &str)] = &[
        ("深蓝", "cjfe"),
        ("深蓝词", "cfyg"), // e3 规则
        ("深蓝词库", "cfyn"),
        ("深蓝词库转换", "cfyo"),
        ("深蓝词库转换器", "cfy;"),
    ];
    for &(word, expected) in cases {
        assert_eq!(
            generate_custom_code(&map, format, word, false).get_primary_code(),
            expected,
            "{word}"
        );
    }
    // 一字一码模式：每字一段，含全部候选码。
    let segments = generate_custom_code(&map, format, "深蓝", true).into_segments();
    assert_eq!(segments.len(), 2);
    assert_eq!(segments[0], vec!["cjkv".to_string(), "cj".to_string()]);
    assert_eq!(segments[1], vec!["feou".to_string()]);
}

#[test]
fn user_define_service_uses_code_file() {
    let path = std::env::temp_dir().join(format!(
        "imewl-code-generation-service-{}.txt",
        std::process::id()
    ));
    std::fs::write(&path, "深\tipws\n蓝\tajtl\n").expect("写入测试码表");
    let opts = options(|o| {
        o.target_code_type = CodeType::UserDefine;
        o.code_file_path = Some(path.to_str().unwrap().to_string());
        o.multi_code_format = Some("code_e2=p11+p12+p21+p22,code_a4=p11+p21+p31+n11".to_string());
    });
    let service = CodeGenerationService::new(&opts).expect("装配服务");
    assert_eq!(single(&service, "深蓝", CodeType::UserDefine), "ipaj");
    let entries = service.generate_entries(vec![WordEntry::new("深蓝")]);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].code_type, CodeType::UserDefine);
    assert_eq!(entries[0].primary_code().as_deref(), Some("ipaj"));
    std::fs::remove_file(&path).ok();
}

// ---------------------------------------------------------------------------
// 后处理、保留导入编码、空编码移除
// ---------------------------------------------------------------------------

#[test]
fn postprocessor_scenarios() {
    // 每个场景：词条、各 segment 的编码、选项、期望 segment。
    struct Case {
        name: &'static str,
        word: &'static str,
        codes: &'static [&'static str],
        options: CodeGenerationOptions,
        expected: Vec<Vec<String>>,
    }
    let s = |v: &[&str]| v.iter().map(|x| vec![(*x).to_string()]).collect::<Vec<_>>();
    let cases = vec![
        Case {
            name: "默认选项不改中文",
            word: "我你",
            codes: &["wo", "ni"],
            options: CodeGenerationOptions::default(),
            expected: s(&["wo", "ni"]),
        },
        Case {
            name: "不保留数字",
            word: "我3你",
            codes: &["wo", "3", "ni"],
            options: options(|o| o.keep_number_in_code = false),
            expected: vec![vec!["wo".into()], vec![], vec!["ni".into()]],
        },
        Case {
            name: "不保留英文",
            word: "我a你",
            codes: &["wo", "a", "ni"],
            options: options(|o| o.keep_english_in_code = false),
            expected: vec![vec!["wo".into()], vec![], vec!["ni".into()]],
        },
        Case {
            name: "默认清除标点",
            word: "我·你",
            codes: &["wo", "", "ni"],
            options: CodeGenerationOptions::default(),
            expected: vec![vec!["wo".into()], vec![], vec!["ni".into()]],
        },
        Case {
            name: "保留标点",
            word: "我·你",
            codes: &["wo", "", "ni"],
            options: options(|o| o.keep_punctuation_in_code = true),
            expected: s(&["wo", "", "ni"]),
        },
        Case {
            name: "英文加下划线前缀",
            word: "我a你",
            codes: &["wo", "a", "ni"],
            options: options(|o| o.prefix_english_with_underscore = true),
            expected: s(&["wo", "_a", "ni"]),
        },
        Case {
            name: "数字转中文",
            word: "3楼",
            codes: &["3", "lou"],
            options: options(|o| o.translate_numbers_to_chinese = true),
            expected: s(&["三", "lou"]),
        },
        Case {
            name: "全角转半角",
            word: "你",
            codes: &["ａ"],
            options: options(|o| o.convert_full_width = true),
            expected: s(&["a"]),
        },
        Case {
            name: "中英数标混合",
            word: "a1·b",
            codes: &["a", "1", "", "b"],
            options: options(|o| {
                o.keep_number_in_code = false;
                o.prefix_english_with_underscore = true;
            }),
            expected: vec![vec!["_a".into()], vec![], vec![], vec!["_b".into()]],
        },
        Case {
            name: "CJK 扩展 A 与私用区不是标点",
            word: "㐖\u{E123}汗",
            codes: &["xie", "po", "han"],
            options: CodeGenerationOptions::default(),
            expected: s(&["xie", "po", "han"]),
        },
        Case {
            name: "非 BMP 汉字与标点对齐",
            word: "𫚉·人",
            codes: &["hong", "", "ren"],
            options: CodeGenerationOptions::default(),
            expected: vec![vec!["hong".into()], vec![], vec!["ren".into()]],
        },
        Case {
            name: "导入格式省略标点音节时按非标点码点对齐",
            word: "芭芭拉·巴布科克",
            codes: &["ba", "ba", "la", "ba", "bu", "ke", "ke"],
            options: CodeGenerationOptions::default(),
            expected: s(&["ba", "ba", "la", "ba", "bu", "ke", "ke"]),
        },
        Case {
            name: "word 比 segments 短时其余段原样保留",
            word: "我",
            codes: &["wo", "ni"],
            options: CodeGenerationOptions::default(),
            expected: s(&["wo", "ni"]),
        },
    ];
    for case in cases {
        let result = postprocess_entries(&case.options, vec![entry(case.word, case.codes)]);
        assert_eq!(
            result[0].code.as_ref().unwrap().segments(),
            case.expected.as_slice(),
            "{}",
            case.name
        );
    }
    // 无编码的词条原样返回。
    let result = postprocess_entries(
        &options(|o| o.keep_number_in_code = false),
        vec![WordEntry::new("abc")],
    );
    assert!(result[0].code.is_none());
}

#[test]
fn generation_keeps_imported_code_for_unsupported_types() {
    let imported = WordEntry::new("你好")
        .with_code(WordCode::from_single(["ni'hao"]))
        .with_code_type(CodeType::UserDefinePhrase);
    for opts in [
        options(|o| o.target_code_type = CodeType::NoCode),
        options(|o| o.target_code_type = CodeType::UserDefinePhrase),
        options(|o| o.target_code_type = CodeType::UserDefine),
    ] {
        let local = CodeGenerationService::new(&opts).unwrap();
        let result = local.generate_entries(vec![imported.clone()]);
        assert_eq!(
            result,
            vec![imported.clone()],
            "{:?}",
            opts.target_code_type
        );
    }
    // 已有同类型有效编码时不被重新生成覆盖（双拼替换依赖此行为）。
    let pinyin_opts = options(|o| o.target_code_type = CodeType::Pinyin);
    let local = CodeGenerationService::new(&pinyin_opts).unwrap();
    let pinyin_entry = WordEntry::new("银行")
        .with_code(WordCode::from_single(["yin", "hang"]))
        .with_code_type(CodeType::Pinyin);
    assert_eq!(
        local.generate_entries(vec![pinyin_entry.clone()]),
        vec![pinyin_entry]
    );
    // 目标类型不同则重新生成。
    let generated = local.generate_entries(vec![WordEntry::new("你好")]);
    assert_eq!(generated[0].primary_code().as_deref(), Some("ni'hao"));
    assert_eq!(generated[0].code_type, CodeType::Pinyin);
    assert!(CodeGenerationService::is_supported(CodeType::Pinyin));
}

#[test]
fn remove_empty_code_entries_drops_entries_without_code() {
    let entries = vec![
        WordEntry::new("无码"),
        entry("空段", &[""]),
        entry("有码", &["hao"]),
        entry("混合", &["", "ma"]),
    ];
    assert!(!has_valid_code(&entries[0]));
    assert!(!has_valid_code(&entries[1]));
    assert!(has_valid_code(&entries[2]));
    assert!(has_valid_code(&entries[3]));
    let kept = remove_empty_code_entries(entries);
    assert_eq!(
        kept.iter().map(|e| e.word.as_str()).collect::<Vec<_>>(),
        vec!["有码", "混合"]
    );
}
