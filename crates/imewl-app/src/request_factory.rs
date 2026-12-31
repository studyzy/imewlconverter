// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 参数映射与 `ConversionRequestFactory`：clap 层原始参数 → `ConversionRequest`。
//!
//! 纯映射与校验，不执行转换、不读写词库文件（文件存在性由 CLI 校验层负责）。
//! 参数错误统一返回 `CliError`，错误码/定位/文案与 `--json` 失败输出金样一致。

use std::path::{Path, PathBuf};

use imewl_core::error::{CliError, ErrorCode};
use imewl_core::model::{ChineseConversionMode, CodeType, ExistingDataMode, SortType};
use imewl_core::options::{
    CodeGenerationOptions, ConversionOptions, DedupMode, ExportOptions, ImportOptions,
};
use imewl_core::request::ConversionRequest;
use imewl_formats::registry;

use crate::filter_spec::parse_filter_spec;

/// `--llm-key` 缺省使用的环境变量（cli-output-contract 规格）。
pub const LLM_KEY_ENV: &str = "IMEWL_LLM_KEY";
pub const DEFAULT_LLM_ENDPOINT: &str = "https://api.openai.com/v1/chat/completions";
pub const DEFAULT_LLM_MODEL: &str = "gpt-3.5-turbo";

/// `Shuangpin.txt` 表头中的 9 种方案（第 1 列「全拼」除外）。
pub const SHUANGPIN_SCHEMES: [&str; 9] = [
    "小鹤双拼",
    "自然码",
    "微软双拼",
    "智能ABC",
    "紫光拼音",
    "拼音加加",
    "星空键道",
    "大牛双拼",
    "小浪双拼",
];

/// 别名 → 表头名；空串表示不转换（全拼）。
const SHUANGPIN_ALIASES: [(&str, &str); 24] = [
    ("full", ""),
    ("quanpin", ""),
    ("全拼", ""),
    ("xiaohe", "小鹤双拼"),
    ("小鹤", "小鹤双拼"),
    ("ziranma", "自然码"),
    ("自然码", "自然码"),
    ("microsoft", "微软双拼"),
    ("ms", "微软双拼"),
    ("微软", "微软双拼"),
    ("微软双拼", "微软双拼"),
    ("abc", "智能ABC"),
    ("zhinengabc", "智能ABC"),
    ("智能ABC", "智能ABC"),
    ("ziguang", "紫光拼音"),
    ("紫光拼音", "紫光拼音"),
    ("pyjj", "拼音加加"),
    ("拼音加加", "拼音加加"),
    ("xingkong", "星空键道"),
    ("星空键道", "星空键道"),
    ("daniu", "大牛双拼"),
    ("大牛双拼", "大牛双拼"),
    ("xiaolang", "小浪双拼"),
    ("小浪双拼", "小浪双拼"),
];

const SHUANGPIN_USAGE: &str = "full, xiaohe, ziranma, microsoft, abc, ziguang, pyjj, xingkong, daniu, xiaolang，或 Shuangpin.txt 表头中文名";

/// clap 层原始参数；`None` 表示未指定。GUI 预览可显式指定 `stream_output`。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestParams {
    pub input_format: Option<String>,
    pub output_format: Option<String>,
    /// `-O/--output`：文件路径或以分隔符结尾的目录路径。
    pub output: Option<String>,
    /// `<input-files>...` 位置参数。
    pub input_files: Vec<String>,
    pub filter: Option<String>,
    pub dedup: Option<String>,
    pub sort: Option<String>,
    pub custom_format: Option<String>,
    pub code_type: Option<String>,
    pub code_file: Option<String>,
    pub multi_code: Option<String>,
    pub shuangpin: Option<String>,
    pub rank_generator: Option<String>,
    pub llm_endpoint: Option<String>,
    pub llm_key: Option<String>,
    pub llm_model: Option<String>,
    pub dict_id: Option<String>,
    pub dict_name: Option<String>,
    pub dict_category: Option<String>,
    pub dict_description: Option<String>,
    pub wetype_mode: Option<String>,
    pub kill_ime: bool,
    /// 导出到内存流供 GUI 预览；此时不需要 `--output`。
    pub stream_output: bool,
}

/// `self` 自定义格式规范（`213 ,nyyy`）：3 位字段顺序 + 分隔符 + 位置 + 显示开关。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomFormatSpec {
    pub raw: String,
    pub order_spec: String,
    pub pinyin_separator: char,
    pub field_separator: char,
    /// 分隔符位置指示（l/r/b/n），由导入/导出实现各自解释。
    pub position: char,
    pub show_pinyin: bool,
    pub show_word: bool,
    pub show_rank: bool,
}

/// 词频生成器选择；`ConversionOptions` 无对应字段，故随工厂产物一起返回。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RankGenerator {
    /// 未指定：保留已有词频，仅补零值。
    #[default]
    Default,
    /// 固定数字：强制覆盖所有词条。
    Fixed(i32),
    /// LLM：仅对词频为 0 的词条分批请求。
    Llm,
}

/// LLM 调用配置；仅 `RankGenerator::Llm` 时使用。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LlmConfig {
    /// 已补全 `/v1/chat/completions` 后缀的完整端点。
    pub endpoint: String,
    /// `--llm-key` 优先，其次 `IMEWL_LLM_KEY`。
    pub api_key: Option<String>,
    pub model: String,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            endpoint: DEFAULT_LLM_ENDPOINT.to_string(),
            api_key: None,
            model: DEFAULT_LLM_MODEL.to_string(),
        }
    }
}

/// 工厂产物：转换请求 + 不进入 `ConversionRequest` 的映射结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FactoryOutput {
    pub request: ConversionRequest,
    pub rank_generator: RankGenerator,
    pub llm: LlmConfig,
    /// 供 `self` 格式导入/导出器应用的规范。
    pub custom_format: Option<CustomFormatSpec>,
}

/// CLI 参数 → 转换请求的单一事实来源。
pub struct ConversionRequestFactory;

impl ConversionRequestFactory {
    pub fn create(params: &RequestParams) -> Result<FactoryOutput, CliError> {
        let input_format = required(params.input_format.as_deref(), "--input-format")?;
        let output_format = required(params.output_format.as_deref(), "--output-format")?;
        let filter = parse_filter_spec(params.filter.as_deref())?;
        let (sort_type, sort_descending) = parse_sort(params.sort.as_deref())?;
        let custom_format = parse_custom_format(params.custom_format.as_deref())?;
        let dedup = parse_dedup(
            params.dedup.as_deref(),
            &output_format,
            custom_format.as_ref(),
        )?;
        let shuangpin_scheme = normalize_shuangpin(params.shuangpin.as_deref())?;
        let rank_generator = parse_rank_generator(params.rank_generator.as_deref())?;
        let llm = llm_config(params);
        if rank_generator == RankGenerator::Llm && llm.api_key.is_none() {
            return Err(invalid_rank(
                "-r llm 需要 LLM API Key：请通过 --llm-key 或环境变量 IMEWL_LLM_KEY 提供",
            ));
        }

        if !known_format(&input_format, registry::Direction::Import) {
            return Err(CliError::with_target(
                ErrorCode::UnknownFormat,
                "--input-format",
                format!("未知的输入格式: {input_format}"),
            ));
        }
        if !known_format(&output_format, registry::Direction::Export) {
            return Err(CliError::with_target(
                ErrorCode::UnknownFormat,
                "--output-format",
                format!("未知的输出格式: {output_format}"),
            ));
        }
        if !params.stream_output && params.output.is_none() {
            return Err(CliError::with_target(
                ErrorCode::MissingOption,
                "--output",
                "缺少必填选项 --output",
            ));
        }
        if params.input_files.is_empty() {
            return Err(CliError::new(ErrorCode::MissingOption, "未指定输入文件"));
        }
        validate_input_files(&input_format, &params.input_files)?;

        let target_code_type = resolve_code_type(params, custom_format.as_ref(), &output_format);
        // 双拼只作用于拼音编码；NoCode 不算冲突（源词库可能自带拼音编码）。
        if shuangpin_scheme.is_some()
            && !target_code_type.is_pinyin_like()
            && target_code_type != CodeType::NoCode
        {
            return Err(CliError::new(
                ErrorCode::InvalidSpec,
                format!(
                    "--shuangpin 仅适用于拼音编码，但当前编码类型为 {target_code_type:?}（由 -t/--code-type 或输出格式推断）。请改用 -t pinyin 或去掉 --shuangpin。"
                ),
            ));
        }
        let existing_data_mode = parse_existing_data_mode(params.wetype_mode.as_deref())?;
        let (output_path, output_directory) = output_paths(params, &output_format);

        let mut request =
            ConversionRequest::new(input_format, output_format, params.input_files.clone());
        request.output_path = output_path;
        request.output_directory = output_directory;
        request.merge_to_one_file = request.output_directory.is_none();
        request.stream_output = params.stream_output;
        request.filter_config = Some(filter);
        request.options = ConversionOptions {
            import: ImportOptions {
                source_code_type: CodeType::Pinyin,
                encoding_name: None,
            },
            export: ExportOptions {
                target_code_type,
                encoding_name: None,
                sort_type,
                sort_descending,
                dictionary_id: params.dict_id.clone(),
                dictionary_name: params.dict_name.clone(),
                dictionary_category: params.dict_category.clone(),
                dictionary_description: params.dict_description.clone(),
                source_file_name: None,
                existing_data_mode,
                allow_process_termination: params.kill_ime,
                write_lock_resolver: None,
            },
            code_generation: CodeGenerationOptions {
                target_code_type,
                code_file_path: params.code_file.clone(),
                multi_code_format: params.multi_code.clone(),
                ..CodeGenerationOptions::default()
            },
            chinese_conversion: ChineseConversionMode::None,
            shuangpin_scheme,
            dedup,
        };

        Ok(FactoryOutput {
            request,
            rank_generator,
            llm,
            custom_format,
        })
    }
}

fn parse_dedup(
    spec: Option<&str>,
    output_format: &str,
    custom_format: Option<&CustomFormatSpec>,
) -> Result<Option<DedupMode>, CliError> {
    let Some(spec) = spec else {
        return Ok(None);
    };
    let omits_code = matches!(output_format, "word" | "ifly" | "qqpye" | "bdsje")
        || (output_format == "self" && custom_format.is_some_and(|s| !s.show_pinyin));
    match spec.trim().to_ascii_lowercase().as_str() {
        "auto" if omits_code => Ok(Some(DedupMode::Word)),
        "auto" | "word-code" => Ok(Some(DedupMode::WordCode)),
        "word" => Ok(Some(DedupMode::Word)),
        _ => Err(CliError::with_target(
            ErrorCode::InvalidSpec,
            "--dedup",
            format!("无效的去重方式 \"{spec}\"，请使用 auto、word 或 word-code"),
        )),
    }
}

fn parse_sort(spec: Option<&str>) -> Result<(SortType, bool), CliError> {
    let Some(spec) = spec else {
        return Ok((SortType::Default, false));
    };
    let invalid = || {
        CliError::with_target(
            ErrorCode::InvalidSpec,
            "--sort",
            format!("无效的排序规则 \"{spec}\"，请使用 word、code 或 rank，可加 :asc 或 :desc"),
        )
    };
    let rule = spec.trim().to_ascii_lowercase();
    let (key, direction) = rule.split_once(':').unwrap_or((&rule, "asc"));
    let sort_type = match key {
        "word" => SortType::ByWord,
        "code" => SortType::ByCode,
        "rank" => SortType::ByRank,
        _ => return Err(invalid()),
    };
    let descending = match direction {
        "asc" => false,
        "desc" => true,
        _ => return Err(invalid()),
    };
    Ok((sort_type, descending))
}

fn required(value: Option<&str>, option: &str) -> Result<String, CliError> {
    match value.filter(|v| !v.is_empty()) {
        Some(value) => Ok(value.to_string()),
        None => Err(CliError::with_target(
            ErrorCode::MissingOption,
            option,
            format!("缺少必填选项 {option}"),
        )),
    }
}

fn known_format(id: &str, direction: registry::Direction) -> bool {
    registry::find(id).is_some_and(|meta| match direction {
        registry::Direction::Import => meta.can_import(),
        registry::Direction::Export => meta.can_export(),
    })
}

/// 转换前校验输入存在性：目录型输入格式按目录检查，其余按文件检查。
/// 不存在的输入直接失败（`input-not-found`，退出码 2），不进入逐文件错误累积。
fn validate_input_files(input_format: &str, input_files: &[String]) -> Result<(), CliError> {
    let directory_format = registry::find(input_format).is_some_and(|meta| meta.is_directory);
    if let Some(missing) = input_files.iter().find(|file| {
        let path = Path::new(file);
        if directory_format {
            !path.is_dir()
        } else {
            !path.is_file()
        }
    }) {
        let label = if directory_format {
            "输入目录不存在"
        } else {
            "输入文件不存在"
        };
        return Err(CliError::new(
            ErrorCode::InputNotFound,
            format!("{label}: {missing}"),
        ));
    }
    Ok(())
}

/// 解析 `-t/--code-type`；未知值返回 NoCode，由调用方按输出格式推断覆盖。
pub fn parse_code_type(spec: Option<&str>) -> CodeType {
    match spec
        .map(str::trim)
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "pinyin" => CodeType::Pinyin,
        "wubi" | "wubi86" => CodeType::Wubi86,
        "wubi98" => CodeType::Wubi98,
        "wubinage" | "wubi_newage" => CodeType::WubiNewAge,
        "zhengma" => CodeType::Zhengma,
        "cangjie" | "cangjie5" => CodeType::Cangjie5,
        "zhuyin" => CodeType::Zhuyin,
        "terra" | "terra_pinyin" => CodeType::TerraPinyin,
        "wanxiang" | "wanxiang_pinyin" => CodeType::WanxiangPinyin,
        "userdefine" | "user_define" | "custom" => CodeType::UserDefine,
        _ => CodeType::NoCode,
    }
}

/// 未显式指定编码类型时按输出格式推断；显式指定覆盖推断结果。
pub fn infer_code_type(output_format: &str, custom_format: Option<&CustomFormatSpec>) -> CodeType {
    // `self` 格式第 7 位为 'y' 表示要求显示拼音。
    if output_format == "self" && custom_format.is_some_and(|spec| spec.show_pinyin) {
        return CodeType::Pinyin;
    }
    match output_format {
        "wb86" => CodeType::Wubi86,
        "wb98" => CodeType::Wubi98,
        "wbnewage" => CodeType::WubiNewAge,
        "jd" | "qqwb" | "xywb" => CodeType::Wubi86,
        "jdzm" => CodeType::Zhengma,
        "cjpt" => CodeType::Cangjie5,
        "wanxiang" => CodeType::WanxiangPinyin,
        "qqdy" => CodeType::UserDefinePhrase,
        "word" => CodeType::NoCode,
        _ => CodeType::Pinyin,
    }
}

fn resolve_code_type(
    params: &RequestParams,
    custom_format: Option<&CustomFormatSpec>,
    output_format: &str,
) -> CodeType {
    let mut code_type = parse_code_type(params.code_type.as_deref());
    // 提供码表文件时强制自定义编码。
    if params
        .code_file
        .as_deref()
        .is_some_and(|path| !path.is_empty())
    {
        code_type = CodeType::UserDefine;
    }
    if code_type == CodeType::NoCode {
        code_type = infer_code_type(output_format, custom_format);
    }
    code_type
}

/// 解析 `-F/--custom-format`；至少 7 个字符，否则 invalid-spec。
/// 参考解析只按位置取字符、不校验字段顺序；格式层的 `SelfDefiningSpec::parse` 还会
/// 校验顺序，故非法顺序时把交给格式层的 `raw` 归一为「合法顺序 + 全部字段不显示」，
/// 保留分隔符与位置指示，使两侧都不产生可见字段（导入/导出为空）。
pub fn parse_custom_format(spec: Option<&str>) -> Result<Option<CustomFormatSpec>, CliError> {
    let Some(spec) = spec.filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let chars: Vec<char> = spec.chars().collect();
    if chars.len() < 7 {
        return Err(CliError::new(
            ErrorCode::InvalidSpec,
            format!("无效的自定义格式: \"{spec}\"（至少需要 7 个字符，如 \"213 ,nyyy\"）"),
        ));
    }
    let valid_order = imewl_formats::text_formats::SelfDefiningSpec::parse(spec).is_ok();
    let order_spec: String = chars[..3].iter().collect();
    let (raw, order_spec, show_pinyin, show_word, show_rank) = if valid_order {
        (
            spec.to_string(),
            order_spec,
            chars[6] == 'y',
            chars.get(7) == Some(&'y'),
            chars.get(8) == Some(&'y'),
        )
    } else {
        let mut raw = String::from("123");
        raw.extend(chars[3..6].iter());
        raw.push_str("nnn");
        (raw, "123".to_string(), false, false, false)
    };
    Ok(Some(CustomFormatSpec {
        raw,
        order_spec,
        pinyin_separator: chars[3],
        field_separator: chars[4],
        position: chars[5],
        show_pinyin,
        show_word,
        show_rank,
    }))
}

/// 解析 `-r/--rank-generator`：固定正数字或 llm。
pub fn parse_rank_generator(spec: Option<&str>) -> Result<RankGenerator, CliError> {
    let Some(spec) = spec else {
        return Ok(RankGenerator::Default);
    };
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err(invalid_rank(
            "无效的词频生成器: \"\"（请指定固定词频数字（例如 -r 100）或 llm）",
        ));
    }
    if trimmed.eq_ignore_ascii_case("llm") {
        return Ok(RankGenerator::Llm);
    }
    match trimmed.parse::<i32>() {
        Ok(rank) if rank > 0 => Ok(RankGenerator::Fixed(rank)),
        _ => Err(invalid_rank(format!(
            "无效的词频生成器: \"{trimmed}\"（当前支持固定词频数字（例如 -r 100）或 llm（LLM 生成词频，需配合 --llm-key））"
        ))),
    }
}

fn invalid_rank(message: impl Into<String>) -> CliError {
    CliError::with_target(ErrorCode::InvalidRank, "--rank-generator", message)
}

/// 别名白名单 / 中文表头名 → `Shuangpin.txt` 表头名；全拼返回 None。
pub fn normalize_shuangpin(spec: Option<&str>) -> Result<Option<String>, CliError> {
    let Some(spec) = spec else {
        return Ok(None);
    };
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    for (alias, name) in SHUANGPIN_ALIASES {
        if trimmed.eq_ignore_ascii_case(alias) {
            return Ok((!name.is_empty()).then(|| name.to_string()));
        }
    }
    if SHUANGPIN_SCHEMES.contains(&trimmed) {
        return Ok(Some(trimmed.to_string()));
    }
    Err(CliError::with_target(
        ErrorCode::InvalidShuangpin,
        "--shuangpin",
        format!("未知双拼方案: \"{trimmed}\"（可用: {SHUANGPIN_USAGE}）"),
    ))
}

/// `--wetype-mode` → `ExistingDataMode`；merge 为默认。
pub fn parse_existing_data_mode(value: Option<&str>) -> Result<ExistingDataMode, CliError> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(ExistingDataMode::Merge);
    };
    match value.to_ascii_lowercase().as_str() {
        "merge" => Ok(ExistingDataMode::Merge),
        "replace" | "overwrite" => Ok(ExistingDataMode::Replace),
        _ => Err(CliError::new(
            ErrorCode::InvalidSpec,
            format!("--wetype-mode 只接受 merge 或 replace，实际为：{value}"),
        )),
    }
}

/// 端点自动补全 `/v1/chat/completions` 后缀。
pub fn normalize_llm_endpoint(endpoint: &str) -> String {
    let endpoint = endpoint.trim();
    if endpoint.is_empty() {
        return String::new();
    }
    if endpoint.ends_with("/v1/chat/completions") || endpoint.ends_with("/v1/chat/completions/") {
        return endpoint.to_string();
    }
    let base = endpoint.trim_end_matches('/');
    if base.ends_with("/v1") {
        format!("{base}/chat/completions")
    } else {
        format!("{base}/v1/chat/completions")
    }
}

fn llm_config(params: &RequestParams) -> LlmConfig {
    LlmConfig {
        endpoint: normalize_llm_endpoint(
            params
                .llm_endpoint
                .as_deref()
                .unwrap_or(DEFAULT_LLM_ENDPOINT),
        ),
        api_key: params
            .llm_key
            .clone()
            .or_else(|| std::env::var(LLM_KEY_ENV).ok())
            .filter(|key| !key.trim().is_empty()),
        model: params
            .llm_model
            .clone()
            .unwrap_or_else(|| DEFAULT_LLM_MODEL.to_string()),
    }
}

/// 输出路径以路径分隔符结尾时按目录逐文件导出；目录型格式本身例外。
fn output_paths(params: &RequestParams, output_format: &str) -> (Option<PathBuf>, Option<PathBuf>) {
    let Some(path) = params.output.as_deref() else {
        return (None, None);
    };
    if params.stream_output {
        return (None, None);
    }
    let path = PathBuf::from(path);
    if is_directory_format(output_format) || !is_directory_path(&path) {
        return (Some(path), None);
    }
    (None, Some(path))
}

fn is_directory_format(output_format: &str) -> bool {
    registry::find(output_format).is_some_and(|meta| meta.is_directory)
}

fn is_directory_path(path: &Path) -> bool {
    // 通过 std::path::is_separator 判定，不硬编码平台分隔符。
    path.as_os_str()
        .to_string_lossy()
        .chars()
        .last()
        .is_some_and(std::path::is_separator)
}
