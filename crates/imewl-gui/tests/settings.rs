// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 任务 6.3 配置持久化与对话框状态模型单元测试：`lib.rs` 接线完成前用 `#[path]` 直接包含源码。
//! 所有写操作都落在隔离的临时目录，绝不写真实用户配置目录。

#![allow(dead_code)]

#[path = "../src/settings.rs"]
mod settings;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use imewl_app::request_factory::{ConversionRequestFactory, RankGenerator, RequestParams};
use imewl_core::model::ChineseConversionMode;
use imewl_core::options::FilterConfig;
use imewl_core::request::ConversionRequest;
use serde_json::Value;
#[allow(unused_imports)]
use settings::{
    CHINESE_CONVERSION_LABELS, CONFIG_APPLICATION, CONFIG_FILE_NAME, CONFIG_ORGANIZATION,
    CONFIG_QUALIFIER, DEFAULT_FIXED_RANK, GuiSettings, LlmSettings, MASK_LEN, MASKED_KEY,
    RANK_MODE_LABELS, RankMode, RankSettings, SettingsError, config_dir, config_path,
    config_path_in, is_masked, mask_api_key,
};

struct TestConfigDir(PathBuf);

impl TestConfigDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "imewl-gui-settings-{}-{nanos}-{}-{tag}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).expect("创建临时配置目录");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestConfigDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// 共享工厂在转换前校验输入存在性，测试参数使用仓库内真实文件。
fn existing_input() -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("Cargo.toml")
        .to_string_lossy()
        .into_owned()
}

fn fully_enabled_filter() -> FilterConfig {
    FilterConfig {
        no_filter: true,
        word_length_from: 2,
        word_length_to: 10,
        word_rank_from: 5,
        word_rank_to: 800,
        word_rank_percentage: 75,
        ignore_english: true,
        ignore_number: true,
        ignore_space: true,
        ignore_punctuation: true,
        ignore_no_alphabet_code: true,
        ignore_first_cjk: true,
        replace_english: true,
        replace_number: true,
        replace_space: true,
        replace_punctuation: true,
    }
}

fn custom_settings() -> GuiSettings {
    GuiSettings {
        filter: fully_enabled_filter(),
        chinese_conversion: ChineseConversionMode::TraditionalToSimplified,
        rank: RankSettings {
            mode: RankMode::Llm,
            fixed_rank: 12345,
            force_overwrite: true,
        },
        llm: LlmSettings {
            endpoint: "https://example.invalid/v1/chat/completions".to_string(),
            api_key: "sk-test-secret-value".to_string(),
            model: "test-model".to_string(),
        },
    }
}

#[test]
fn config_dir_resolution_uses_platform_env_and_fixed_file_name() {
    let expected = expected_config_dir_from_env();
    assert_eq!(config_dir(), expected);
    assert_eq!(
        config_path(),
        expected.map(|dir| dir.join(CONFIG_FILE_NAME))
    );

    let dir = TestConfigDir::new("resolve");
    assert_eq!(
        config_path_in(dir.path()),
        dir.path().join(CONFIG_FILE_NAME)
    );
    if let Some(path) = config_path() {
        assert!(path.is_absolute());
        assert_eq!(
            path.file_name().and_then(|n| n.to_str()),
            Some(CONFIG_FILE_NAME)
        );
    }
}

fn expected_config_dir_from_env() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var_os("APPDATA")
            .filter(|value| !value.is_empty())
            .or_else(|| std::env::var_os("LOCALAPPDATA").filter(|value| !value.is_empty()))?;
        Some(
            PathBuf::from(base)
                .join(CONFIG_ORGANIZATION)
                .join(CONFIG_APPLICATION)
                .join("config"),
        )
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME").filter(|value| !value.is_empty())?;
        Some(
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join(format!(
                    "{CONFIG_QUALIFIER}.{CONFIG_ORGANIZATION}.{CONFIG_APPLICATION}"
                )),
        )
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let xdg = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute());
        let base = match xdg {
            Some(path) => path,
            None => PathBuf::from(std::env::var_os("HOME").filter(|value| !value.is_empty())?)
                .join(".config"),
        };
        Some(base.join(CONFIG_APPLICATION.to_ascii_lowercase()))
    }
}

#[test]
fn default_settings_are_neutral() {
    let settings = GuiSettings::default();
    assert_eq!(settings.filter, FilterConfig::default());
    assert!(settings.filter.is_noop());
    assert_eq!(settings.chinese_conversion, ChineseConversionMode::None);
    assert_eq!(settings.rank.mode, RankMode::Default);
    assert_eq!(settings.rank.fixed_rank, DEFAULT_FIXED_RANK);
    assert!(!settings.rank.force_overwrite);
    assert_eq!(settings.llm.api_key, "");
    assert!(!settings.llm.has_api_key());
    assert_eq!(
        settings.llm.endpoint,
        imewl_app::request_factory::DEFAULT_LLM_ENDPOINT
    );
    assert_eq!(
        settings.llm.model,
        imewl_app::request_factory::DEFAULT_LLM_MODEL
    );
    assert_eq!(settings.llm, LlmSettings::default());
}

#[test]
fn missing_config_file_loads_defaults() {
    let dir = TestConfigDir::new("missing");
    assert_eq!(
        GuiSettings::load_from(dir.path()).unwrap(),
        GuiSettings::default()
    );
    assert!(!config_path_in(dir.path()).exists());
}

#[test]
fn json_storage_restores_all_dialog_settings_after_restart() {
    let dir = TestConfigDir::new("roundtrip");
    let saved = custom_settings();
    let path = saved.save_to(dir.path()).expect("保存配置");
    assert_eq!(path, config_path_in(dir.path()));
    assert!(path.exists());

    let text = fs::read_to_string(&path).expect("读取配置文件");
    let json: Value = serde_json::from_str(&text).expect("配置文件是合法 JSON");
    assert_eq!(
        json["llm"]["endpoint"],
        "https://example.invalid/v1/chat/completions"
    );
    assert_eq!(json["llm"]["apiKey"], "sk-test-secret-value");
    assert_eq!(json["llm"]["model"], "test-model");
    assert_eq!(json["rank"]["mode"], "llm");
    assert_eq!(json["rank"]["fixedRank"], 12345);
    assert_eq!(json["rank"]["forceOverwrite"], true);
    assert_eq!(json["chineseConversion"], "traditionalToSimplified");
    // FilterConfig 的 serde 字段名沿用 imewl-core 的 snake_case 契约。
    assert_eq!(json["filter"]["word_length_from"], 2);
    assert_eq!(json["filter"]["word_length_to"], 10);
    assert_eq!(json["filter"]["word_rank_from"], 5);
    assert_eq!(json["filter"]["word_rank_to"], 800);
    assert_eq!(json["filter"]["word_rank_percentage"], 75);
    assert_eq!(json["filter"]["ignore_english"], true);
    assert_eq!(json["filter"]["replace_punctuation"], true);

    // 模拟重启：新实例从同一目录加载，FilterConfig 全部开关与区间/百分比一致。
    let restored = GuiSettings::load_from(dir.path()).expect("重启后加载配置");
    assert_eq!(restored, saved);
    assert_eq!(restored.filter, fully_enabled_filter());
    assert_eq!(restored.llm.masked_key(), MASKED_KEY);
}

#[test]
fn partial_json_falls_back_to_defaults() {
    let dir = TestConfigDir::new("partial");
    fs::write(
        config_path_in(dir.path()),
        r#"{"llm":{"model":"partial-model"},"rank":{"mode":"fixed"}}"#,
    )
    .expect("写入部分配置");
    let loaded = GuiSettings::load_from(dir.path()).expect("加载部分配置");
    assert_eq!(loaded.llm.model, "partial-model");
    assert_eq!(
        loaded.llm.endpoint,
        imewl_app::request_factory::DEFAULT_LLM_ENDPOINT
    );
    assert_eq!(loaded.llm.api_key, "");
    assert_eq!(loaded.rank.mode, RankMode::Fixed);
    assert_eq!(loaded.rank.fixed_rank, DEFAULT_FIXED_RANK);
    assert_eq!(loaded.filter, FilterConfig::default());
    assert_eq!(loaded.chinese_conversion, ChineseConversionMode::None);
}

#[test]
fn api_key_is_masked_in_display_and_debug() {
    let secret = "sk-very-secret-value";
    assert_eq!(mask_api_key(""), "");
    assert_eq!(mask_api_key("  "), "");
    assert_eq!(mask_api_key(secret), MASKED_KEY);
    assert_eq!(MASKED_KEY.len(), MASK_LEN);
    assert!(is_masked(MASKED_KEY));
    assert!(is_masked("****"));
    assert!(!is_masked(""));
    assert!(!is_masked(secret));

    let llm = LlmSettings {
        endpoint: "https://example.invalid/v1".to_string(),
        api_key: secret.to_string(),
        model: "m".to_string(),
    };
    assert_eq!(llm.masked_key(), MASKED_KEY);
    let debug = format!("{llm:?}");
    assert!(debug.contains(MASKED_KEY));
    assert!(!debug.contains(secret));
    assert!(!debug.contains("sk-"));
    assert_eq!(
        format!("{:?}", custom_settings()),
        format!("{:?}", custom_settings())
    );
    let settings_debug = format!("{:?}", custom_settings());
    assert!(!settings_debug.contains("sk-test-secret-value"));
}

#[test]
fn masked_dialog_input_keeps_saved_key() {
    let dir = TestConfigDir::new("masked-input");
    let saved = custom_settings();
    saved.save_to(dir.path()).expect("保存配置");
    let mut restored = GuiSettings::load_from(dir.path()).expect("重启后加载配置");

    // 视图回显掩码、用户未修改直接确认：明文 Key 保留。
    let shown = restored.llm.masked_key();
    assert_eq!(shown, MASKED_KEY);
    restored.llm.update_api_key_from_dialog(&shown);
    assert_eq!(restored.llm.api_key, "sk-test-secret-value");

    // 用户输入新 Key（明文）则替换；清空则删除。
    restored.llm.update_api_key_from_dialog("  sk-new-key  ");
    assert_eq!(restored.llm.api_key, "sk-new-key");
    restored.llm.update_api_key_from_dialog("");
    assert_eq!(restored.llm.api_key, "");

    // 掩码值本身永远不被写回磁盘。
    let mut other = custom_settings();
    other.llm.update_api_key_from_dialog(MASKED_KEY);
    other.save_to(dir.path()).expect("再次保存");
    assert_eq!(
        GuiSettings::load_from(dir.path()).unwrap().llm.api_key,
        "sk-test-secret-value"
    );
}

#[test]
fn corrupted_config_reports_readable_error_without_key_content() {
    let dir = TestConfigDir::new("corrupted");
    let path = config_path_in(dir.path());
    fs::write(&path, "{\"llm\": {\"apiKey\": \"sk-leak-in-broken-file\", ").expect("写入损坏 JSON");
    let error = GuiSettings::load_from(dir.path()).unwrap_err();
    match &error {
        SettingsError::Parse {
            path: reported,
            line,
            column,
            category,
        } => {
            assert_eq!(reported, &path);
            assert_eq!(*line, 1);
            assert!(*column > 0);
            assert!(!category.is_empty());
        }
        other => panic!("应为 Parse 错误，实际为 {other:?}"),
    }
    let message = error.to_string();
    assert!(message.contains("不是合法的配置 JSON"));
    assert!(message.contains("settings.json"));
    assert!(!message.contains("sk-leak-in-broken-file"));

    // 类型错误也是可读的 Parse 错误，且不回显字段内容。
    fs::write(&path, "{\"llm\": \"sk-another-secret\"}").expect("写入类型错误 JSON");
    let type_error = GuiSettings::load_from(dir.path()).unwrap_err();
    assert!(matches!(type_error, SettingsError::Parse { .. }));
    assert!(!type_error.to_string().contains("sk-another-secret"));
}

#[test]
fn io_failures_report_readable_errors() {
    let dir = TestConfigDir::new("io");
    let path = config_path_in(dir.path());
    fs::create_dir_all(&path).expect("把配置文件位置变成目录");
    let error = GuiSettings::load_from(dir.path()).unwrap_err();
    assert!(matches!(error, SettingsError::Read { .. }));
    assert!(error.to_string().contains("读取配置文件"));

    let blocker = dir.path().join("not-a-dir");
    fs::write(&blocker, "x").expect("创建占位文件");
    let write_error = custom_settings().save_to(&blocker).unwrap_err();
    assert!(matches!(write_error, SettingsError::Write { .. }));
    assert!(write_error.to_string().contains("失败"));
    assert!(!write_error.to_string().contains("sk-test-secret-value"));

    assert!(
        SettingsError::NoConfigDir
            .to_string()
            .contains("无法解析用户配置目录")
    );
}

#[test]
fn chinese_conversion_and_rank_dialog_models() {
    let mut settings = GuiSettings::default();
    assert_eq!(
        GuiSettings::chinese_conversion_model(),
        CHINESE_CONVERSION_LABELS
            .iter()
            .map(|s| (*s).to_string())
            .collect::<Vec<_>>()
    );
    assert_eq!(GuiSettings::rank_mode_model().len(), 3);
    assert_eq!(GuiSettings::rank_mode_model()[0], RANK_MODE_LABELS[0]);

    for (index, mode) in [
        (0, ChineseConversionMode::None),
        (1, ChineseConversionMode::SimplifiedToTraditional),
        (2, ChineseConversionMode::TraditionalToSimplified),
    ] {
        settings.set_chinese_conversion_index(index);
        assert_eq!(settings.chinese_conversion, mode);
        assert_eq!(settings.chinese_conversion_index(), index);
    }
    settings.set_chinese_conversion_index(99);
    assert_eq!(settings.chinese_conversion, ChineseConversionMode::None);

    for (index, mode) in [
        (0, RankMode::Default),
        (1, RankMode::Fixed),
        (2, RankMode::Llm),
    ] {
        assert_eq!(RankMode::from_index(index), mode);
        assert_eq!(mode.index(), index);
    }
    assert_eq!(RankMode::from_index(-1), RankMode::Default);
}

#[test]
fn rank_settings_map_to_shared_request_params() {
    let llm = custom_settings().llm;
    let mut params = RequestParams::default();

    RankSettings {
        mode: RankMode::Default,
        fixed_rank: 100,
        force_overwrite: true,
    }
    .apply_to(&mut params, &llm);
    assert_eq!(params.rank_generator, None);
    assert_eq!(params.llm_key, None);

    RankSettings {
        mode: RankMode::Fixed,
        fixed_rank: 100,
        force_overwrite: false,
    }
    .apply_to(&mut params, &llm);
    assert_eq!(params.rank_generator, None);

    RankSettings {
        mode: RankMode::Fixed,
        fixed_rank: 100,
        force_overwrite: true,
    }
    .apply_to(&mut params, &llm);
    assert_eq!(params.rank_generator.as_deref(), Some("100"));
    assert_eq!(params.llm_endpoint, None);
    assert_eq!(params.llm_model, None);

    RankSettings {
        mode: RankMode::Llm,
        fixed_rank: 100,
        force_overwrite: true,
    }
    .apply_to(&mut params, &llm);
    assert_eq!(params.rank_generator.as_deref(), Some("llm"));
    assert_eq!(params.llm_endpoint.as_deref(), Some(llm.endpoint.as_str()));
    assert_eq!(params.llm_model.as_deref(), Some(llm.model.as_str()));
    assert_eq!(params.llm_key.as_deref(), Some("sk-test-secret-value"));

    let output = ConversionRequestFactory::create(&RequestParams {
        input_format: Some("scel".to_string()),
        output_format: Some("sgpy".to_string()),
        input_files: vec![existing_input()],
        output: Some("out.txt".to_string()),
        ..params
    })
    .expect("LLM 词频配置应被共享工厂接受");
    assert_eq!(output.rank_generator, RankGenerator::Llm);
    assert_eq!(output.llm.api_key.as_deref(), Some("sk-test-secret-value"));
    assert_eq!(output.llm.model, "test-model");
}

#[test]
fn fixed_rank_without_overwrite_maps_to_fill_zero_with_custom_value() {
    let fill = GuiSettings {
        rank: RankSettings {
            mode: RankMode::Fixed,
            fixed_rank: 100,
            force_overwrite: false,
        },
        ..GuiSettings::default()
    };
    assert_eq!(
        fill.rank_generator(),
        imewl_core::word_rank::RankGenerator::FillZero(100)
    );

    let overwrite = GuiSettings {
        rank: RankSettings {
            mode: RankMode::Fixed,
            fixed_rank: 100,
            force_overwrite: true,
        },
        ..GuiSettings::default()
    };
    assert_eq!(
        overwrite.rank_generator(),
        imewl_core::word_rank::RankGenerator::Fixed(100)
    );
}

#[test]
fn rank_dialog_input_preserves_force_overwrite_checkbox_choice() {
    let mut rank = RankSettings::default();

    // 固定词频 + 未勾选强制覆盖：保留 false，不被强制改为 true。
    rank.update_from_dialog(1, " 100 ", false);
    assert_eq!(rank.mode, RankMode::Fixed);
    assert_eq!(rank.fixed_rank, 100);
    assert!(!rank.force_overwrite);

    // 勾选强制覆盖。
    rank.update_from_dialog(1, "200", true);
    assert_eq!(rank.fixed_rank, 200);
    assert!(rank.force_overwrite);

    // 非法数字保持原 fixed_rank；模式索引走 from_index。
    rank.update_from_dialog(0, "abc", true);
    assert_eq!(rank.mode, RankMode::Default);
    assert_eq!(rank.fixed_rank, 200);
    assert!(rank.force_overwrite);

    rank.update_from_dialog(2, "50", false);
    assert_eq!(rank.mode, RankMode::Llm);
    assert!(!rank.force_overwrite);
}

#[test]
fn settings_apply_to_conversion_request() {
    let mut settings = custom_settings();
    settings.rank.mode = RankMode::Fixed;
    let mut params = RequestParams::default();
    let mut request = ConversionRequest::new("pinyin", "pinyin", ["in.txt"]);
    settings.apply_to(&mut params, &mut request);

    assert_eq!(params.rank_generator.as_deref(), Some("12345"));
    assert_eq!(request.filter_config, Some(fully_enabled_filter()));
    assert_eq!(
        request.options.chinese_conversion,
        ChineseConversionMode::TraditionalToSimplified
    );
    assert_eq!(params.llm_key, None);
}

#[test]
fn filter_config_round_trips_through_settings() {
    let dir = TestConfigDir::new("filter");
    let settings = GuiSettings {
        filter: fully_enabled_filter(),
        ..GuiSettings::default()
    };
    settings.save_to(dir.path()).expect("保存配置");
    let loaded = GuiSettings::load_from(dir.path()).expect("加载配置");
    assert_eq!(loaded.filter, fully_enabled_filter());
    assert!(loaded.filter.is_noop());
}
