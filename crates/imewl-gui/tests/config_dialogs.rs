// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 任务 6.4 状态模型单元测试：`lib.rs` 接线完成前用 `#[path]` 直接包含源码。
//!
//! 覆盖 `gui-checklist.md` DG-R5.a~h、DG-S10、DG-S11：各配置项到
//! `RequestParams` / `ConversionOptions` 的映射。

#![allow(dead_code)]

#[path = "../src/config_dialogs.rs"]
mod config_dialogs;

use std::path::PathBuf;

use config_dialogs::{
    AUTO_DETECT_ENCODING_INDEX, ConfigDialog, DEFAULT_CUSTOM_FORMAT_SPEC,
    DEFAULT_LD2_ENCODING_INDEX, DEFAULT_MULTI_CODE_FORMAT, DEFAULT_PHRASE_USER_FORMAT,
    ERBI_TYPE_LABELS, ErbiConfig, ErbiType, FormatEncodingConfig, Ld2EncodingConfig,
    PHRASE_CODE_TYPE_LABELS, PHRASE_PRESET_LABELS, PhraseCodeType, PhraseConfig, PhrasePreset,
    RIME_CODE_TYPE_LABELS, ResultSortConfig, ResultSortType, RimeCodeType, RimeConfig,
    SORT_TYPE_LABELS, SelfDefiningConfig, TEXT_ENCODINGS, XIAOXIAO_CODE_TYPE_LABELS,
    XiaoxiaoCodeType, XiaoxiaoConfig, config_dialog_for, text_encoding_name,
};
use imewl_app::request_factory::{ConversionRequestFactory, RequestParams, parse_custom_format};
use imewl_core::model::{CodeType, SortType, WordEntry};
use imewl_core::options::ConversionOptions;
use imewl_core::request::ConversionRequest;

/// 共享工厂在转换前校验输入存在性，测试参数使用仓库内真实文件。
fn existing_input() -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("Cargo.toml")
        .to_string_lossy()
        .into_owned()
}

fn conversion_request(output_format: &str) -> ConversionRequest {
    ConversionRequest::new("sgpy", output_format, ["in.txt"])
}

#[test]
fn config_dialogs_follow_format_ids() {
    assert_eq!(config_dialog_for("rime"), Some(ConfigDialog::Rime));
    assert_eq!(config_dialog_for("self"), Some(ConfigDialog::SelfDefining));
    assert_eq!(config_dialog_for("erbi"), Some(ConfigDialog::Erbi));
    assert_eq!(config_dialog_for("xiaoxiao"), Some(ConfigDialog::Xiaoxiao));
    assert_eq!(config_dialog_for("dy"), Some(ConfigDialog::Phrase));
    assert_eq!(config_dialog_for("qqdy"), Some(ConfigDialog::Phrase));
    assert_eq!(config_dialog_for("ld2"), Some(ConfigDialog::Ld2Encoding));
    assert_eq!(config_dialog_for("sgpy"), None);
}

#[test]
fn all_dialogs_offer_labels_and_stable_indices() {
    let models: [(&[&str], Vec<i32>); 6] = [
        (
            &RIME_CODE_TYPE_LABELS,
            (0..RIME_CODE_TYPE_LABELS.len() as i32)
                .map(RimeCodeType::from_index)
                .map(RimeCodeType::index)
                .collect(),
        ),
        (
            &ERBI_TYPE_LABELS,
            (0..ERBI_TYPE_LABELS.len() as i32)
                .map(ErbiType::from_index)
                .map(ErbiType::index)
                .collect(),
        ),
        (
            &XIAOXIAO_CODE_TYPE_LABELS,
            (0..XIAOXIAO_CODE_TYPE_LABELS.len() as i32)
                .map(XiaoxiaoCodeType::from_index)
                .map(XiaoxiaoCodeType::index)
                .collect(),
        ),
        (
            &PHRASE_PRESET_LABELS,
            (0..PHRASE_PRESET_LABELS.len() as i32)
                .map(PhrasePreset::from_index)
                .map(PhrasePreset::index)
                .collect(),
        ),
        (
            &PHRASE_CODE_TYPE_LABELS,
            (0..PHRASE_CODE_TYPE_LABELS.len() as i32)
                .map(PhraseCodeType::from_index)
                .map(PhraseCodeType::index)
                .collect(),
        ),
        (
            &SORT_TYPE_LABELS,
            (0..SORT_TYPE_LABELS.len() as i32)
                .map(ResultSortType::from_index)
                .map(ResultSortType::index)
                .collect(),
        ),
    ];
    for (labels, indices) in models {
        assert_eq!(indices, (0..labels.len() as i32).collect::<Vec<_>>());
        assert!(!labels.is_empty());
    }
    // 越界索引回落到第一项（对话框取消/未选择）。
    assert_eq!(RimeCodeType::from_index(99), RimeCodeType::Pinyin);
    assert_eq!(ErbiType::from_index(-1), ErbiType::Qingsong);
    assert_eq!(ResultSortType::from_index(99), ResultSortType::Default);
}

// ---- DG-R5.a：Rime 输出编码类型 ----

#[test]
fn rime_code_type_maps_to_export_options() {
    let expected = [
        (RimeCodeType::Pinyin, CodeType::Pinyin),
        (RimeCodeType::Wubi, CodeType::Wubi86),
        (RimeCodeType::Zhuyin, CodeType::TerraPinyin),
        (RimeCodeType::Cangjie, CodeType::Cangjie5),
        (RimeCodeType::Other, CodeType::Unknown),
    ];
    assert_eq!(RIME_CODE_TYPE_LABELS.len(), expected.len());
    for (selected, code_type) in expected {
        let mut config = RimeConfig::default();
        config.set_index(selected.index());
        assert_eq!(config.index(), selected.index());
        assert_eq!(selected.code_type(), code_type);
        let mut options = ConversionOptions::default();
        config.apply_to(&mut options);
        assert_eq!(options.export.target_code_type, code_type);
        assert_eq!(options.code_generation.target_code_type, code_type);
    }
}

// ---- DG-R5.b/c：自定义格式与自定义码表 ----

#[test]
fn default_custom_format_spec_is_valid() {
    let spec = parse_custom_format(Some(DEFAULT_CUSTOM_FORMAT_SPEC))
        .unwrap()
        .unwrap();
    assert_eq!(spec.raw, DEFAULT_CUSTOM_FORMAT_SPEC);
    assert_eq!(spec.order_spec, "213");
    assert_eq!(spec.pinyin_separator, ' ');
    assert_eq!(spec.field_separator, ',');
    assert_eq!(spec.position, 'n');
    assert!(spec.show_pinyin);
    assert!(spec.show_word);
}

#[test]
fn custom_format_dialog_maps_format_spec_and_import_encoding() {
    let mut config = SelfDefiningConfig::default();
    assert_eq!(config.text_encoding(), None);
    config.text_encoding_index = 4; // GBK
    assert_eq!(config.text_encoding(), Some("GBK"));
    assert_eq!(text_encoding_name(AUTO_DETECT_ENCODING_INDEX), None);
    assert_eq!(text_encoding_name(TEXT_ENCODINGS.len()), None);

    let mut params = RequestParams::default();
    let mut options = ConversionOptions::default();
    config.apply_to(&mut params, &mut options);
    assert_eq!(
        params.custom_format.as_deref(),
        Some(DEFAULT_CUSTOM_FORMAT_SPEC)
    );
    assert_eq!(params.code_file, None);
    assert_eq!(params.multi_code, None);
    assert_eq!(options.import.encoding_name.as_deref(), Some("GBK"));
    assert_eq!(options.code_generation.code_file_path, None);
    assert_eq!(options.code_generation.multi_code_format, None);
    assert_eq!(options.code_generation.target_code_type, CodeType::NoCode);

    // 清空格式规范与导入编码后不写入选项。
    config.format_spec.clear();
    config.text_encoding_index = AUTO_DETECT_ENCODING_INDEX;
    config.apply_to(&mut params, &mut options);
    assert_eq!(params.custom_format, None);
    assert_eq!(options.import.encoding_name, None);
}

#[test]
fn custom_code_table_dialog_maps_file_and_multi_code_format() {
    let config = SelfDefiningConfig {
        code_file: Some(PathBuf::from("tables").join("my.txt")),
        multi_code_format: DEFAULT_MULTI_CODE_FORMAT.to_string(),
        text_encoding_index: 1, // UTF-8
        ..SelfDefiningConfig::default()
    };

    let mut params = RequestParams::default();
    let mut options = ConversionOptions::default();
    config.apply_to(&mut params, &mut options);
    assert_eq!(
        params.code_file.as_deref(),
        Some(
            PathBuf::from("tables")
                .join("my.txt")
                .to_string_lossy()
                .as_ref()
        )
    );
    assert_eq!(
        params.multi_code.as_deref(),
        Some(DEFAULT_MULTI_CODE_FORMAT)
    );
    assert_eq!(options.code_generation.code_file_path, params.code_file);
    assert_eq!(options.code_generation.multi_code_format, params.multi_code);
    assert_eq!(options.import.encoding_name.as_deref(), Some("UTF-8"));
    assert_eq!(
        options.code_generation.target_code_type,
        CodeType::UserDefine
    );
    assert_eq!(options.export.target_code_type, CodeType::UserDefine);
}

#[test]
fn self_defining_params_flow_through_shared_factory() {
    let config = SelfDefiningConfig {
        multi_code_format: DEFAULT_MULTI_CODE_FORMAT.to_string(),
        ..SelfDefiningConfig::default()
    };
    let mut params = RequestParams::default();
    let mut options = ConversionOptions::default();
    config.apply_to(&mut params, &mut options);
    params.input_format = Some("self".to_string());
    params.output_format = Some("sgpy".to_string());
    params.input_files = vec![existing_input()];
    params.stream_output = true;

    let factory = ConversionRequestFactory::create(&params).unwrap();
    assert_eq!(
        factory.custom_format.unwrap().raw,
        DEFAULT_CUSTOM_FORMAT_SPEC
    );
    assert_eq!(
        factory.request.options.code_generation.multi_code_format,
        params.multi_code
    );
    assert_eq!(factory.request.options.import.encoding_name, None);
}

#[test]
fn code_file_forces_user_define_code_type_in_shared_factory() {
    let config = SelfDefiningConfig {
        code_file: Some(PathBuf::from("my.txt")),
        ..SelfDefiningConfig::default()
    };
    let mut params = RequestParams::default();
    let mut options = ConversionOptions::default();
    config.apply_to(&mut params, &mut options);
    params.input_format = Some("sgpy".to_string());
    params.output_format = Some("sgpy".to_string());
    params.input_files = vec![existing_input()];
    params.stream_output = true;

    let factory = ConversionRequestFactory::create(&params).unwrap();
    assert_eq!(
        factory.request.options.code_generation.target_code_type,
        CodeType::UserDefine
    );
    assert_eq!(
        factory.request.options.export.target_code_type,
        CodeType::UserDefine
    );
}

// ---- DG-R5.d / DG-S10：二笔类型 ----

#[test]
fn erbi_types_map_to_code_types() {
    let expected = [
        (ErbiType::Qingsong, CodeType::QingsongErbi),
        (ErbiType::Chaoqiang, CodeType::ChaoqiangErbi),
        (ErbiType::Xiandai, CodeType::XiandaiErbi),
        (ErbiType::Yinxing, CodeType::YinxingErbi),
    ];
    assert_eq!(ERBI_TYPE_LABELS.len(), expected.len());
    assert_eq!(ERBI_TYPE_LABELS[1], "超强二笔");
    for (selected, code_type) in expected {
        let mut config = ErbiConfig::default();
        config.set_index(selected.index());
        assert_eq!(selected.code_type(), code_type);
        let mut options = ConversionOptions::default();
        config.apply_to(&mut options);
        assert_eq!(options.export.target_code_type, code_type);
        assert_eq!(options.code_generation.target_code_type, code_type);
    }
}

#[test]
fn selecting_chaoqiang_erbi_uses_its_code_table_rules() {
    let mut config = ErbiConfig::default();
    config.set_index(ErbiType::Chaoqiang.index());
    let mut options = ConversionOptions::default();
    config.apply_to(&mut options);

    let service =
        imewl_core::code_generation::CodeGenerationService::new(&options.code_generation).unwrap();
    assert_eq!(service.target_code_type(), CodeType::ChaoqiangErbi);
    let entry = WordEntry::new("中");
    let generated = service.generate_entries(vec![entry]).pop().unwrap();
    assert_eq!(generated.code_type, CodeType::ChaoqiangErbi);
    assert_eq!(
        generated.primary_code().unwrap_or_default(),
        service
            .generate_code("中", CodeType::ChaoqiangErbi)
            .get_primary_code()
    );
    // 超强与青松使用 Erbi.txt 的不同列，编码生成结果不同。
    assert!(
        ["阿", "哀", "埃", "挨", "中", "国", "文"]
            .iter()
            .any(|word| {
                service.generate_code(word, CodeType::ChaoqiangErbi)
                    != service.generate_code(word, CodeType::QingsongErbi)
            })
    );
}

// ---- DG-R5.e：小小输入法编码类型 ----

#[test]
fn xiaoxiao_code_types_map_to_code_types() {
    let expected = [
        (XiaoxiaoCodeType::Pinyin, CodeType::Pinyin),
        (XiaoxiaoCodeType::Wubi, CodeType::Wubi86),
        (XiaoxiaoCodeType::Erbi, CodeType::QingsongErbi),
        (XiaoxiaoCodeType::English, CodeType::English),
        (XiaoxiaoCodeType::Yong, CodeType::Yong),
        (XiaoxiaoCodeType::Zhengma, CodeType::Zhengma),
        (XiaoxiaoCodeType::InnerCode, CodeType::InnerCode),
        (XiaoxiaoCodeType::Other, CodeType::Unknown),
    ];
    assert_eq!(XIAOXIAO_CODE_TYPE_LABELS.len(), expected.len());
    for (selected, code_type) in expected {
        let mut config = XiaoxiaoConfig::default();
        config.set_index(selected.index());
        let mut options = ConversionOptions::default();
        config.apply_to(&mut options);
        assert_eq!(options.export.target_code_type, code_type);
        assert_eq!(options.code_generation.target_code_type, code_type);
    }
}

// ---- DG-R5.f：短语格式预设或自定义 ----

#[test]
fn phrase_presets_and_custom_format() {
    let expected = [
        (PhrasePreset::Sougou, "{1},{2}={0}"),
        (PhrasePreset::Qq, "{1}={2},{0}"),
        (PhrasePreset::Baidu, "{2},{1}={0}"),
    ];
    for (preset, format) in expected {
        let config = PhraseConfig {
            preset,
            ..PhraseConfig::default()
        };
        assert_eq!(preset.format(), format);
        assert_eq!(config.phrase_format(), format);
    }
    let config = PhraseConfig {
        preset: PhrasePreset::Custom,
        ..PhraseConfig::default()
    };
    assert_eq!(config.user_format, DEFAULT_PHRASE_USER_FORMAT);
    assert_eq!(config.phrase_format(), "{1}<{2}>{0}");
}

#[test]
fn phrase_code_type_maps_to_target_code_type() {
    let expected = [
        (PhraseCodeType::UserDefinePhrase, CodeType::UserDefinePhrase),
        (PhraseCodeType::Pinyin, CodeType::Pinyin),
        (PhraseCodeType::PinyinInitial, CodeType::Pinyin),
        (PhraseCodeType::Wubi, CodeType::Wubi98),
    ];
    assert_eq!(PHRASE_CODE_TYPE_LABELS.len(), expected.len());
    for (selected, code_type) in expected {
        let config = PhraseConfig {
            code_type: selected,
            ..PhraseConfig::default()
        };
        assert_eq!(config.is_short_code(), selected.is_short_code());
        let mut options = ConversionOptions::default();
        config.apply_to(&mut options);
        assert_eq!(options.export.target_code_type, code_type);
        assert_eq!(options.code_generation.target_code_type, code_type);
    }
}

// ---- DG-R5.g：ld2 导入编码 ----

#[test]
fn ld2_encoding_maps_to_import_options() {
    let config = Ld2EncodingConfig::default();
    assert_eq!(config.encoding_index, DEFAULT_LD2_ENCODING_INDEX);
    assert_eq!(config.encoding_name(), Some("UTF-8"));
    let mut options = ConversionOptions::default();
    config.apply_to(&mut options);
    assert_eq!(options.import.encoding_name.as_deref(), Some("UTF-8"));

    let mut config = Ld2EncodingConfig::default();
    config.set_index(AUTO_DETECT_ENCODING_INDEX);
    assert_eq!(config.encoding_name(), None);
    config.apply_to(&mut options);
    assert_eq!(options.import.encoding_name, None);

    config.set_index(5); // GB18030
    config.apply_to(&mut options);
    assert_eq!(options.import.encoding_name.as_deref(), Some("GB18030"));
}

// ---- DG-R5.h / DG-S11：结果词库排序 ----

#[test]
fn result_sort_maps_to_export_options() {
    let expected = [
        (ResultSortType::Default, SortType::Default),
        (ResultSortType::ByCode, SortType::ByCode),
        (ResultSortType::ByWord, SortType::ByWord),
        (ResultSortType::ByRank, SortType::ByRank),
    ];
    assert_eq!(SORT_TYPE_LABELS.len(), expected.len());
    for (sort, sort_type) in expected {
        let mut config = ResultSortConfig::default();
        config.set_index(sort.index());
        config.descending = true;
        assert_eq!(sort.sort_type(), sort_type);
        let mut options = ConversionOptions::default();
        config.apply_to(&mut options);
        assert_eq!(options.export.sort_type, sort_type);
        assert_eq!(
            options.export.sort_descending,
            sort != ResultSortType::Default
        );
    }
}

#[test]
fn sorting_by_code_descending_maps_to_pipeline_consumed_options() {
    let config = ResultSortConfig {
        sort: ResultSortType::ByCode,
        descending: true,
    };
    assert_eq!(SORT_TYPE_LABELS[config.index() as usize], "按编码顺序");
    let mut options = ConversionOptions::default();
    config.apply_to(&mut options);
    // 管道 sort_entries 消费这两个字段，实现「导出词条按编码降序」。
    assert_eq!(options.export.sort_type, SortType::ByCode);
    assert!(options.export.sort_descending);
}

// ---- 聚合入口 ----

#[test]
fn aggregate_applies_dialog_for_output_format() {
    let mut config = FormatEncodingConfig::default();
    config.erbi.set_index(ErbiType::Chaoqiang.index());
    config.result_sort = ResultSortConfig {
        sort: ResultSortType::ByCode,
        descending: true,
    };
    config.rime.set_index(RimeCodeType::Wubi.index());
    let mut params = RequestParams::default();
    let mut request = conversion_request("erbi");
    config.apply_to(&mut params, &mut request);

    assert_eq!(
        request.options.code_generation.target_code_type,
        CodeType::ChaoqiangErbi
    );
    assert_eq!(request.options.export.sort_type, SortType::ByCode);
    assert!(request.options.export.sort_descending);
    // 非当前格式的对话框不覆盖编码类型，也不写自定义格式参数。
    assert_eq!(params.custom_format, None);
    assert_eq!(params.code_file, None);
}

#[test]
fn aggregate_applies_dialog_for_input_format() {
    let mut config = FormatEncodingConfig::default();
    config.ld2.set_index(4); // GBK
    let mut params = RequestParams::default();
    let mut request = ConversionRequest::new("ld2", "sgpy", ["in.ld2"]);
    config.apply_to(&mut params, &mut request);
    assert_eq!(request.options.import.encoding_name.as_deref(), Some("GBK"));
}

#[test]
fn aggregate_applies_self_defining_and_phrase_formats() {
    let mut config = FormatEncodingConfig::default();
    config.phrase.code_type = PhraseCodeType::Wubi;
    let mut params = RequestParams::default();
    let mut request = conversion_request("qqdy");
    config.apply_to(&mut params, &mut request);
    assert_eq!(request.options.export.target_code_type, CodeType::Wubi98);

    let mut request = conversion_request("self");
    config.apply_to(&mut params, &mut request);
    assert_eq!(
        params.custom_format.as_deref(),
        Some(DEFAULT_CUSTOM_FORMAT_SPEC)
    );
    // 编码类型推断仍由共享工厂负责（不重复实现转换逻辑）。
    let spec = parse_custom_format(params.custom_format.as_deref())
        .unwrap()
        .unwrap();
    assert_eq!(
        imewl_app::request_factory::infer_code_type("self", Some(&spec)),
        CodeType::Pinyin
    );
}

#[test]
fn aggregate_without_dialog_only_applies_global_sort() {
    let config = FormatEncodingConfig {
        result_sort: ResultSortConfig {
            sort: ResultSortType::ByRank,
            descending: false,
        },
        ..FormatEncodingConfig::default()
    };
    let mut params = RequestParams::default();
    let mut request = conversion_request("sgpy");
    config.apply_to(&mut params, &mut request);
    assert_eq!(request.options.export.sort_type, SortType::ByRank);
    assert!(!request.options.export.sort_descending);
    assert_eq!(request.options, config_result_sort_only());
}

fn config_result_sort_only() -> ConversionOptions {
    let mut options = ConversionOptions::default();
    options.export.sort_type = SortType::ByRank;
    options
}

// ---- 输入/输出对话框解耦（#8）----

#[test]
fn ld2_input_encoding_survives_dialog_output_format() {
    let mut config = FormatEncodingConfig::default();
    config.ld2.set_index(4); // GBK
    config.rime.set_index(RimeCodeType::Wubi.index());
    let mut params = RequestParams::default();
    let mut request = ConversionRequest::new("ld2", "rime", ["in.ld2"]);
    config.apply_to(&mut params, &mut request);

    assert_eq!(request.options.import.encoding_name.as_deref(), Some("GBK"));
    assert_eq!(request.options.export.target_code_type, CodeType::Wubi86);
}

#[test]
fn self_input_encoding_and_spec_survive_dialog_output_format() {
    let mut config = FormatEncodingConfig::default();
    config.self_defining.text_encoding_index = 4; // GBK
    config.rime.set_index(RimeCodeType::Wubi.index());
    let mut params = RequestParams::default();
    let mut request = ConversionRequest::new("self", "rime", ["in.txt"]);
    config.apply_to(&mut params, &mut request);

    assert_eq!(request.options.import.encoding_name.as_deref(), Some("GBK"));
    assert_eq!(
        params.custom_format.as_deref(),
        Some(DEFAULT_CUSTOM_FORMAT_SPEC)
    );
    assert_eq!(request.options.export.target_code_type, CodeType::Wubi86);
}

#[test]
fn self_output_does_not_overwrite_import_side_encoding() {
    let mut config = FormatEncodingConfig::default();
    config.self_defining.text_encoding_index = 4; // 即便 self 对话框选了 GBK，也不能覆盖导入侧编码
    config.self_defining.code_file = Some(PathBuf::from("codes.txt"));
    let mut params = RequestParams::default();
    let mut request = ConversionRequest::new("sgpy", "self", ["in.txt"]);
    request.options.import.encoding_name = Some("GB18030".to_string());
    config.apply_to(&mut params, &mut request);

    assert_eq!(
        request.options.import.encoding_name.as_deref(),
        Some("GB18030")
    );
    assert_eq!(
        params.custom_format.as_deref(),
        Some(DEFAULT_CUSTOM_FORMAT_SPEC)
    );
    assert_eq!(
        request.options.code_generation.target_code_type,
        CodeType::UserDefine
    );
}

#[test]
fn self_as_both_input_and_output_keeps_both_directions() {
    let mut config = FormatEncodingConfig::default();
    config.self_defining.text_encoding_index = 6; // Big5
    let mut params = RequestParams::default();
    let mut request = ConversionRequest::new("self", "self", ["in.txt"]);
    config.apply_to(&mut params, &mut request);

    assert_eq!(
        request.options.import.encoding_name.as_deref(),
        Some("Big5")
    );
    assert_eq!(
        params.custom_format.as_deref(),
        Some(DEFAULT_CUSTOM_FORMAT_SPEC)
    );
}
