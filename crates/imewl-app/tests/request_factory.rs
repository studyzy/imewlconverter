// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 参数映射与 `ConversionRequestFactory` 场景测试（不改动 `lib.rs`，以 `#[path]` 引入源码模块）。
//!
//! 覆盖编码类型推断、双拼、自定义格式/码表、词频阶段、过滤 DSL 委托与失败金样。

#[allow(dead_code)]
#[path = "../src/filter_spec.rs"]
mod filter_spec;
#[allow(dead_code)]
#[path = "../src/request_factory.rs"]
mod request_factory;

use std::path::PathBuf;

use imewl_core::error::{ErrorCode, ExitCodes};
use imewl_core::model::{ChineseConversionMode, CodeType, ExistingDataMode, SortType};
use request_factory::{
    ConversionRequestFactory, CustomFormatSpec, DEFAULT_LLM_ENDPOINT, DEFAULT_LLM_MODEL,
    FactoryOutput, LLM_KEY_ENV, LlmConfig, RankGenerator, RequestParams, SHUANGPIN_SCHEMES,
    infer_code_type, normalize_llm_endpoint, normalize_shuangpin, parse_code_type,
    parse_custom_format, parse_existing_data_mode, parse_rank_generator,
};

const INVALID_RANK_MESSAGE: &str = "无效的词频生成器: \"baidu\"（当前支持固定词频数字（例如 -r 100）或 llm（LLM 生成词频，需配合 --llm-key））";
const INVALID_SHUANGPIN_MESSAGE: &str = "未知双拼方案: \"nosuch\"（可用: full, xiaohe, ziranma, microsoft, abc, ziguang, pyjj, xingkong, daniu, xiaolang，或 Shuangpin.txt 表头中文名）";
const INVALID_SPEC_MESSAGE: &str =
    "无效的自定义格式: \"abc\"（至少需要 7 个字符，如 \"213 ,nyyy\"）";

/// 工厂在转换前校验输入存在性，测试参数必须用真实存在的文件。
fn existing_input() -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("Cargo.toml")
        .to_string_lossy()
        .into_owned()
}

fn params() -> RequestParams {
    RequestParams {
        input_format: Some("self".into()),
        output_format: Some("sgpy".into()),
        output: Some("out.txt".into()),
        input_files: vec![existing_input()],
        ..RequestParams::default()
    }
}

fn output(p: &RequestParams) -> FactoryOutput {
    ConversionRequestFactory::create(p).unwrap()
}

fn error(p: &RequestParams) -> imewl_core::error::CliError {
    ConversionRequestFactory::create(p).unwrap_err()
}

#[test]
fn minimal_request_is_fully_populated() {
    let out = output(&params());
    let req = &out.request;
    assert_eq!(req.input_format_id, "self");
    assert_eq!(req.output_format_id, "sgpy");
    assert_eq!(req.input_paths, vec![PathBuf::from(existing_input())]);
    assert_eq!(req.output_path, Some(PathBuf::from("out.txt")));
    assert_eq!(req.output_directory, None);
    assert!(req.merge_to_one_file);
    assert!(!req.stream_output);
    assert_eq!(out.rank_generator, RankGenerator::Default);
    assert_eq!(out.llm, LlmConfig::default());
    assert_eq!(out.custom_format, None);

    // 四段选项与过滤配置均完整填充，无隐式遗漏。
    assert_eq!(req.options.import.source_code_type, CodeType::Pinyin);
    assert_eq!(req.options.export.target_code_type, CodeType::Pinyin);
    assert_eq!(req.options.export.sort_type, SortType::Default);
    assert!(!req.options.export.sort_descending);
    assert_eq!(req.options.chinese_conversion, ChineseConversionMode::None);
    assert_eq!(req.options.shuangpin_scheme, None);
    assert!(req.filter_config.as_ref().unwrap().is_noop());
}

#[test]
fn code_type_inference_from_output_format() {
    let cases = [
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
    ];
    for (format, expected) in cases {
        assert_eq!(infer_code_type(format, None), expected, "{format}");
        let mut p = params();
        p.output_format = Some(format.into());
        let out = output(&p);
        assert_eq!(
            out.request.options.code_generation.target_code_type, expected,
            "{format}"
        );
        assert_eq!(out.request.options.export.target_code_type, expected);
    }
}

#[test]
fn explicit_code_type_and_code_file_override_inference() {
    assert_eq!(parse_code_type(Some("wubi")), CodeType::Wubi86);
    assert_eq!(parse_code_type(Some("wubi98")), CodeType::Wubi98);
    assert_eq!(parse_code_type(Some("wubi_newage")), CodeType::WubiNewAge);
    assert_eq!(parse_code_type(Some("zhengma")), CodeType::Zhengma);
    assert_eq!(parse_code_type(Some("cangjie")), CodeType::Cangjie5);
    assert_eq!(parse_code_type(Some("zhuyin")), CodeType::Zhuyin);
    assert_eq!(parse_code_type(Some("terra")), CodeType::TerraPinyin);
    assert_eq!(parse_code_type(Some("wanxiang")), CodeType::WanxiangPinyin);
    assert_eq!(parse_code_type(Some("userdefine")), CodeType::UserDefine);
    assert_eq!(parse_code_type(Some("unknown-value")), CodeType::NoCode);
    assert_eq!(parse_code_type(None), CodeType::NoCode);

    let mut p = params();
    p.output_format = Some("rime".into());
    p.code_type = Some("wubi".into());
    assert_eq!(
        output(&p).request.options.code_generation.target_code_type,
        CodeType::Wubi86
    );

    // -c 强制自定义编码；-m 映射到多字词规则。
    p.code_file = Some("code.txt".into());
    p.multi_code = Some("code_e2=p11+p12+p21+p22".into());
    let out = output(&p);
    assert_eq!(
        out.request.options.code_generation.target_code_type,
        CodeType::UserDefine
    );
    assert_eq!(
        out.request
            .options
            .code_generation
            .code_file_path
            .as_deref(),
        Some("code.txt")
    );
    assert_eq!(
        out.request
            .options
            .code_generation
            .multi_code_format
            .as_deref(),
        Some("code_e2=p11+p12+p21+p22")
    );
}

#[test]
fn custom_format_spec_parsed_and_self_infers_pinyin() {
    assert_eq!(parse_custom_format(None).unwrap(), None);
    assert_eq!(parse_custom_format(Some("")).unwrap(), None);
    let spec = parse_custom_format(Some("213 ,nyyy")).unwrap().unwrap();
    assert_eq!(
        spec,
        CustomFormatSpec {
            raw: "213 ,nyyy".into(),
            order_spec: "213".into(),
            pinyin_separator: ' ',
            field_separator: ',',
            position: 'n',
            show_pinyin: true,
            show_word: true,
            show_rank: true,
        }
    );
    assert_eq!(infer_code_type("self", Some(&spec)), CodeType::Pinyin);

    let mut p = params();
    p.output_format = Some("self".into());
    p.custom_format = Some("213',nyyy".into());
    let out = output(&p);
    assert_eq!(out.custom_format.as_ref().unwrap().field_separator, ',');
    assert_eq!(
        out.request.options.code_generation.target_code_type,
        CodeType::Pinyin
    );
}

#[test]
fn invalid_custom_format_matches_golden() {
    let err = parse_custom_format(Some("abc")).unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidSpec);
    assert_eq!(err.code_str(), "invalid-spec");
    assert_eq!(err.exit_code(), ExitCodes::USAGE_ERROR);
    assert_eq!(err.target, None);
    assert_eq!(err.message, INVALID_SPEC_MESSAGE);

    let mut p = params();
    p.custom_format = Some("abc".into());
    assert_eq!(error(&p).message, INVALID_SPEC_MESSAGE);
}

#[test]
fn missing_input_fails_before_conversion_with_input_not_found() {
    let missing = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("no-such-input-file.txt")
        .to_string_lossy()
        .into_owned();
    let mut p = params();
    p.input_files = vec![existing_input(), missing.clone()];
    let err = error(&p);
    assert_eq!(err.code, ErrorCode::InputNotFound);
    assert_eq!(err.code_str(), "input-not-found");
    assert_eq!(err.exit_code(), ExitCodes::INPUT_ERROR);
    assert_eq!(err.target, None);
    assert_eq!(err.message, format!("输入文件不存在: {missing}"));

    // 只有缺失输入时同样直接失败；合法输入仍正常构造请求。
    p.input_files = vec![missing.clone()];
    assert_eq!(error(&p).message, format!("输入文件不存在: {missing}"));
    p.input_files = vec![existing_input()];
    assert!(ConversionRequestFactory::create(&p).is_ok());
}

#[test]
fn bogus_custom_format_is_accepted_like_reference() {
    let spec = parse_custom_format(Some("bogus-spec")).unwrap().unwrap();
    assert_eq!(spec.order_spec, "123");
    assert!(!spec.show_pinyin && !spec.show_word && !spec.show_rank);
    // 交给格式层的 raw 必须能被解析且不产生任何可见字段（导入/导出为空）。
    let parsed = imewl_formats::text_formats::SelfDefiningSpec::parse(&spec.raw).unwrap();
    assert!(parsed.visible_fields().is_empty());

    let mut p = params();
    p.output_format = Some("self".into());
    p.custom_format = Some("bogus-spec".into());
    assert_eq!(output(&p).custom_format.as_ref().unwrap().raw, spec.raw);

    // 长度不足仍按金样拒绝。
    p.custom_format = Some("abc".into());
    let err = error(&p);
    assert_eq!(err.code, ErrorCode::InvalidSpec);
    assert_eq!(err.message, INVALID_SPEC_MESSAGE);
}

#[test]
fn filter_spec_is_delegated_to_3_4_parser() {
    let mut p = params();
    p.filter = Some("len:2-10|rm:eng|rm:num".into());
    let config = output(&p).request.filter_config.unwrap();
    assert_eq!(config.word_length_from, 2);
    assert_eq!(config.word_length_to, 10);
    assert!(config.ignore_english);
    assert!(config.ignore_number);
    assert!(!config.ignore_space);

    p.filter = Some("bogus:1".into());
    let err = error(&p);
    assert_eq!(err.code, ErrorCode::InvalidFilter);
    assert_eq!(err.target, None);
    assert_eq!(err.exit_code(), ExitCodes::USAGE_ERROR);
    assert_eq!(
        err.message,
        "无效的过滤参数: \"bogus:1\"（支持 len:min-max、rank:min-max、rm:eng、rm:num、rm:space、rm:pun）"
    );
}

#[test]
fn rank_generator_mapping_and_invalid_rank_golden() {
    assert_eq!(parse_rank_generator(None).unwrap(), RankGenerator::Default);
    assert_eq!(
        parse_rank_generator(Some("100")).unwrap(),
        RankGenerator::Fixed(100)
    );
    assert_eq!(
        parse_rank_generator(Some(" llm ")).unwrap(),
        RankGenerator::Llm
    );
    for bad in ["baidu", "0", "-3", "abc", "  ", ""] {
        assert_eq!(
            parse_rank_generator(Some(bad)).unwrap_err().code,
            ErrorCode::InvalidRank,
            "{bad}"
        );
    }
    let err = parse_rank_generator(Some("baidu")).unwrap_err();
    assert_eq!(err.message, INVALID_RANK_MESSAGE);
    assert_eq!(err.target.as_deref(), Some("--rank-generator"));

    let mut p = params();
    p.rank_generator = Some("baidu".into());
    let err = error(&p);
    assert_eq!(err.code, ErrorCode::InvalidRank);
    assert_eq!(err.exit_code(), ExitCodes::USAGE_ERROR);
    assert_eq!(err.message, INVALID_RANK_MESSAGE);
    assert_eq!(err.target.as_deref(), Some("--rank-generator"));

    p.rank_generator = Some("100".into());
    assert_eq!(output(&p).rank_generator, RankGenerator::Fixed(100));
}

#[test]
fn llm_rank_key_and_endpoint_mapping() {
    let mut p = params();
    p.rank_generator = Some("llm".into());
    p.llm_key = Some("sk-test".into());
    p.llm_endpoint = Some("https://api.example.com/v1".into());
    p.llm_model = Some("gpt-4o-mini".into());
    let out = output(&p);
    assert_eq!(out.rank_generator, RankGenerator::Llm);
    assert_eq!(out.llm.api_key.as_deref(), Some("sk-test"));
    assert_eq!(out.llm.model, "gpt-4o-mini");
    assert_eq!(
        out.llm.endpoint,
        "https://api.example.com/v1/chat/completions"
    );

    let mut no_key = params();
    no_key.rank_generator = Some("llm".into());
    // 环境变量可能由外部提供；未提供时必须显式拦截缺少 Key。
    if std::env::var_os(LLM_KEY_ENV).is_none() {
        let err = error(&no_key);
        assert_eq!(err.code, ErrorCode::InvalidRank);
        assert_eq!(err.target.as_deref(), Some("--rank-generator"));
        assert!(err.message.contains("IMEWL_LLM_KEY"));
    } else {
        assert_eq!(output(&no_key).rank_generator, RankGenerator::Llm);
    }

    assert_eq!(normalize_llm_endpoint(""), "");
    assert_eq!(
        normalize_llm_endpoint(DEFAULT_LLM_ENDPOINT),
        DEFAULT_LLM_ENDPOINT
    );
    assert_eq!(
        normalize_llm_endpoint("https://api.example.com"),
        "https://api.example.com/v1/chat/completions"
    );
    assert_eq!(
        normalize_llm_endpoint("https://api.example.com/v1/"),
        "https://api.example.com/v1/chat/completions"
    );
    assert_eq!(LlmConfig::default().model, DEFAULT_LLM_MODEL);
}

#[test]
fn shuangpin_aliases_and_chinese_header_names() {
    let aliases = [
        ("full", None),
        ("quanpin", None),
        ("全拼", None),
        ("xiaohe", Some("小鹤双拼")),
        ("小鹤", Some("小鹤双拼")),
        ("ziranma", Some("自然码")),
        ("microsoft", Some("微软双拼")),
        ("ms", Some("微软双拼")),
        ("abc", Some("智能ABC")),
        ("zhinengabc", Some("智能ABC")),
        ("ziguang", Some("紫光拼音")),
        ("pyjj", Some("拼音加加")),
        ("xingkong", Some("星空键道")),
        ("daniu", Some("大牛双拼")),
        ("xiaolang", Some("小浪双拼")),
    ];
    for (alias, expected) in aliases {
        assert_eq!(
            normalize_shuangpin(Some(alias)).unwrap(),
            expected.map(String::from),
            "{alias}"
        );
    }
    assert_eq!(normalize_shuangpin(None).unwrap(), None);
    assert_eq!(normalize_shuangpin(Some("  ")).unwrap(), None);
    for name in SHUANGPIN_SCHEMES {
        assert_eq!(
            normalize_shuangpin(Some(name)).unwrap().as_deref(),
            Some(name)
        );
    }

    let mut p = params();
    p.shuangpin = Some("xiaohe".into());
    assert_eq!(
        output(&p).request.options.shuangpin_scheme.as_deref(),
        Some("小鹤双拼")
    );
    p.shuangpin = Some("full".into());
    assert_eq!(output(&p).request.options.shuangpin_scheme, None);
}

#[test]
fn unknown_shuangpin_matches_golden() {
    let err = normalize_shuangpin(Some("nosuch")).unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidShuangpin);
    assert_eq!(err.target.as_deref(), Some("--shuangpin"));
    assert_eq!(err.exit_code(), ExitCodes::USAGE_ERROR);
    assert_eq!(err.message, INVALID_SHUANGPIN_MESSAGE);

    let mut p = params();
    p.shuangpin = Some("nosuch".into());
    assert_eq!(error(&p).message, INVALID_SHUANGPIN_MESSAGE);
}

#[test]
fn shuangpin_conflicts_with_non_pinyin_code_type() {
    let mut p = params();
    p.output_format = Some("self".into());
    p.custom_format = Some("213',nyyy".into());
    p.code_type = Some("wubi".into());
    p.shuangpin = Some("xiaohe".into());
    let err = error(&p);
    assert_eq!(err.code, ErrorCode::InvalidSpec);
    assert_eq!(err.exit_code(), ExitCodes::USAGE_ERROR);
    assert!(err.message.contains("--shuangpin 仅适用于拼音编码"));
    assert!(err.message.contains("Wubi86"));

    // 输出格式推断出郑码同样冲突。
    p.code_type = None;
    p.output_format = Some("jdzm".into());
    assert_eq!(error(&p).code, ErrorCode::InvalidSpec);

    // 地球拼音与万象拼音（-t 指定或输出格式推断）同样冲突。
    for ct in ["terra", "terra_pinyin", "wanxiang", "wanxiang_pinyin"] {
        let mut cp = params();
        cp.code_type = Some(ct.to_string());
        cp.shuangpin = Some("xiaohe".into());
        let err = error(&cp);
        assert_eq!(
            err.code,
            ErrorCode::InvalidSpec,
            "-t {ct} 应报 invalid-spec"
        );
        assert_eq!(err.exit_code(), ExitCodes::USAGE_ERROR);
        assert_eq!(err.target, None);
    }
    let mut inferred = params();
    inferred.output_format = Some("wanxiang".into());
    inferred.shuangpin = Some("xiaohe".into());
    let err = error(&inferred);
    assert_eq!(err.code, ErrorCode::InvalidSpec);
    assert!(err.message.contains("WanxiangPinyin"));

    // Pinyin 与 NoCode 不冲突；full 方案（解析后 scheme 为 None）不触发冲突。
    let mut allowed = params();
    allowed.output_format = Some("word".into());
    allowed.shuangpin = Some("xiaohe".into());
    assert_eq!(
        output(&allowed).request.options.shuangpin_scheme.as_deref(),
        Some("小鹤双拼")
    );
    allowed.output_format = Some("sgpy".into());
    allowed.code_type = Some("pinyin".into());
    assert!(ConversionRequestFactory::create(&allowed).is_ok());
    allowed.code_type = Some("terra".into());
    allowed.shuangpin = Some("full".into());
    assert!(ConversionRequestFactory::create(&allowed).is_ok());
}

#[test]
fn unknown_formats_and_missing_options_match_golden() {
    let mut p = RequestParams::default();
    let err = error(&p);
    assert_eq!(err.code, ErrorCode::MissingOption);
    assert_eq!(err.target.as_deref(), Some("--input-format"));
    assert_eq!(err.message, "缺少必填选项 --input-format");

    p.input_format = Some("self".into());
    assert_eq!(error(&p).message, "缺少必填选项 --output-format");
    p.output_format = Some("sgpy".into());
    assert_eq!(error(&p).message, "缺少必填选项 --output");
    p.output = Some("out.txt".into());
    assert_eq!(error(&p).message, "未指定输入文件");
    p.input_files = vec![existing_input()];

    p.input_format = Some("no-such-format".into());
    let err = error(&p);
    assert_eq!(err.code, ErrorCode::UnknownFormat);
    assert_eq!(err.target.as_deref(), Some("--input-format"));
    assert_eq!(err.exit_code(), ExitCodes::USAGE_ERROR);
    assert_eq!(err.message, "未知的输入格式: no-such-format");

    p.input_format = Some("self".into());
    p.output_format = Some("no-such-format".into());
    let err = error(&p);
    assert_eq!(err.code, ErrorCode::UnknownFormat);
    assert_eq!(err.target.as_deref(), Some("--output-format"));
    assert_eq!(err.message, "未知的输出格式: no-such-format");

    // 方向能力：dy 只可导出，不可作为输入格式。
    p.output_format = Some("sgpy".into());
    p.input_format = Some("dy".into());
    assert_eq!(error(&p).message, "未知的输入格式: dy");
}

#[test]
fn output_modes_merge_per_file_and_stream() {
    let mut p = params();
    p.input_files.push(existing_input());
    let req = output(&p).request;
    assert_eq!(req.output_path, Some(PathBuf::from("out.txt")));
    assert_eq!(req.output_directory, None);
    assert!(req.merge_to_one_file);
    assert_eq!(req.input_paths.len(), 2);

    let dir = format!("out{}", std::path::MAIN_SEPARATOR);
    p.output = Some(dir.clone());
    let req = output(&p).request;
    assert_eq!(req.output_path, None);
    assert_eq!(req.output_directory, Some(PathBuf::from(&dir)));
    assert!(!req.merge_to_one_file);

    // 目录型格式本身不能走逐文件模式。
    p.output_format = Some("wetype".into());
    let req = output(&p).request;
    assert_eq!(req.output_path, Some(PathBuf::from(&dir)));
    assert_eq!(req.output_directory, None);
    assert!(req.merge_to_one_file);

    // GUI 预览：无 --output 也不报缺少选项。
    let mut stream = params();
    stream.output = None;
    stream.stream_output = true;
    let req = output(&stream).request;
    assert!(req.stream_output);
    assert_eq!(req.output_path, None);
    assert_eq!(req.output_directory, None);
    assert!(req.merge_to_one_file);
}

#[test]
fn export_options_mapping() {
    assert_eq!(
        parse_existing_data_mode(None).unwrap(),
        ExistingDataMode::Merge
    );
    assert_eq!(
        parse_existing_data_mode(Some(" MERGE ")).unwrap(),
        ExistingDataMode::Merge
    );
    for value in ["replace", "overwrite"] {
        assert_eq!(
            parse_existing_data_mode(Some(value)).unwrap(),
            ExistingDataMode::Replace
        );
    }
    assert_eq!(
        parse_existing_data_mode(Some("bogus")).unwrap_err().code,
        ErrorCode::InvalidSpec
    );

    let mut p = params();
    p.dict_id = Some("888888".into());
    p.dict_name = Some("我的词库".into());
    p.dict_category = Some("IT科技".into());
    p.dict_description = Some("描述".into());
    p.wetype_mode = Some("replace".into());
    p.kill_ime = true;
    let export = &output(&p).request.options.export;
    assert_eq!(export.dictionary_id.as_deref(), Some("888888"));
    assert_eq!(export.dictionary_name.as_deref(), Some("我的词库"));
    assert_eq!(export.dictionary_category.as_deref(), Some("IT科技"));
    assert_eq!(export.dictionary_description.as_deref(), Some("描述"));
    assert_eq!(export.existing_data_mode, ExistingDataMode::Replace);
    assert!(export.allow_process_termination);

    p.wetype_mode = Some("bogus".into());
    let err = error(&p);
    assert_eq!(err.code, ErrorCode::InvalidSpec);
    assert_eq!(err.target, None);
    assert_eq!(err.exit_code(), ExitCodes::USAGE_ERROR);
}
