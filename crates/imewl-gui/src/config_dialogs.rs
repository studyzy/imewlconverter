// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 任务 6.4：格式与编码配置对话框的状态模型与选项映射（纯逻辑、无 UI 依赖，可无头测试）。
//!
//! 覆盖 `desktop-gui` 规格「格式与编码配置对话框」与 `gui-checklist.md` DG-R5.a~h、
//! DG-S10、DG-S11：Rime 输出编码类型、自定义格式与自定义码表、二笔类型、小小编码类型、
//! 短语格式、ld2 导入编码、结果词库排序。
//!
//! 每个对话框状态经 `apply_to` 落到共享层选项：`imewl_app::request_factory::RequestParams`
//! 或 `imewl_core::options::ConversionOptions`；本模块不实现任何转换逻辑，校验也由共享层的
//! `ConversionRequestFactory` / `parse_custom_format` 负责。

use std::path::PathBuf;

use imewl_app::request_factory::RequestParams;
use imewl_core::model::{CodeType, SortType};
use imewl_core::options::ConversionOptions;
use imewl_core::request::ConversionRequest;

/// 导入文本编码下拉项；首项「自动检测」表示不显式指定编码名。
pub const TEXT_ENCODINGS: [&str; 8] = [
    "自动检测",
    "UTF-8",
    "UTF-16LE",
    "UTF-16BE",
    "GBK",
    "GB18030",
    "Big5",
    "ASCII",
];
pub const AUTO_DETECT_ENCODING_LABEL: &str = "自动检测";
pub const AUTO_DETECT_ENCODING_INDEX: usize = 0;
/// ld2 导入编码默认值（参考行为基线为 UTF-8）。
pub const DEFAULT_LD2_ENCODING_INDEX: usize = 1;

/// 下拉索引 → `ImportOptions::encoding_name` 的值；自动检测返回 None。
pub fn text_encoding_name(index: usize) -> Option<&'static str> {
    match TEXT_ENCODINGS.get(index).copied() {
        Some(name) if name != AUTO_DETECT_ENCODING_LABEL => Some(name),
        _ => None,
    }
}

/// 与目标格式绑定的配置对话框；结果排序为全局菜单项，不在此映射中。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigDialog {
    Rime,
    SelfDefining,
    Erbi,
    Xiaoxiao,
    Phrase,
    Ld2Encoding,
}

/// 按格式 ID 决定打开哪个配置对话框（DG-R5 汇总）；ld2 仅导入、erbi 仅导出。
pub fn config_dialog_for(format_id: &str) -> Option<ConfigDialog> {
    match format_id {
        "rime" => Some(ConfigDialog::Rime),
        "self" => Some(ConfigDialog::SelfDefining),
        "erbi" => Some(ConfigDialog::Erbi),
        "xiaoxiao" => Some(ConfigDialog::Xiaoxiao),
        "dy" | "qqdy" => Some(ConfigDialog::Phrase),
        "ld2" => Some(ConfigDialog::Ld2Encoding),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// DG-R5.a：Rime 输出编码类型
// ---------------------------------------------------------------------------

pub const RIME_CODE_TYPE_LABELS: [&str; 5] = ["拼音", "五笔", "注音", "仓颉", "其他"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RimeCodeType {
    #[default]
    Pinyin,
    Wubi,
    Zhuyin,
    Cangjie,
    Other,
}

impl RimeCodeType {
    pub fn index(self) -> i32 {
        match self {
            Self::Pinyin => 0,
            Self::Wubi => 1,
            Self::Zhuyin => 2,
            Self::Cangjie => 3,
            Self::Other => 4,
        }
    }

    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Wubi,
            2 => Self::Zhuyin,
            3 => Self::Cangjie,
            4 => Self::Other,
            _ => Self::Pinyin,
        }
    }

    /// 「注音」沿用参考行为基线，对应 Rime 的地球拼音编码类型。
    pub const fn code_type(self) -> CodeType {
        match self {
            Self::Pinyin => CodeType::Pinyin,
            Self::Wubi => CodeType::Wubi86,
            Self::Zhuyin => CodeType::TerraPinyin,
            Self::Cangjie => CodeType::Cangjie5,
            Self::Other => CodeType::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RimeConfig {
    pub code_type: RimeCodeType,
}

impl RimeConfig {
    pub fn index(&self) -> i32 {
        self.code_type.index()
    }

    pub fn set_index(&mut self, index: i32) {
        self.code_type = RimeCodeType::from_index(index);
    }

    /// 映射到导出与编码生成的目标编码类型（DG-R5.a）。
    pub fn apply_to(&self, options: &mut ConversionOptions) {
        set_target_code_type(options, self.code_type.code_type());
    }
}

// ---------------------------------------------------------------------------
// DG-R5.b/c：自定义格式与自定义码表（self 配置对话框）
// ---------------------------------------------------------------------------

/// 默认格式规范：字段顺序 213、拼音分隔符空格、字段分隔符逗号、位置 n、显示拼音与词。
pub const DEFAULT_CUSTOM_FORMAT_SPEC: &str = "213 ,nyy";
/// 「五笔规则」预设的多字词编码格式。
pub const DEFAULT_MULTI_CODE_FORMAT: &str =
    "code_e2=p11+p12+p21+p22\ncode_e3=p11+p21+p31+p32\ncode_a4=p11+p21+p31+n11";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelfDefiningConfig {
    /// 格式规范（`-F/--custom-format`）：字段顺序、分隔符、位置与显示开关。
    pub format_spec: String,
    /// 自定义码表文件路径（文件选择，Tab 分隔的汉字→编码映射）。
    pub code_file: Option<PathBuf>,
    /// 多字词编码规则（格式规范）；空串表示不指定。
    pub multi_code_format: String,
    /// 导入文本编码下拉索引。
    pub text_encoding_index: usize,
}

impl Default for SelfDefiningConfig {
    fn default() -> Self {
        Self {
            format_spec: DEFAULT_CUSTOM_FORMAT_SPEC.to_string(),
            code_file: None,
            multi_code_format: String::new(),
            text_encoding_index: AUTO_DETECT_ENCODING_INDEX,
        }
    }
}

impl SelfDefiningConfig {
    pub fn text_encoding(&self) -> Option<&'static str> {
        text_encoding_name(self.text_encoding_index)
    }

    /// 格式规范与导入文本编码（DG-R5.b）、码表文件与编码规则（DG-R5.c）落到共享层选项。
    pub fn apply_to(&self, params: &mut RequestParams, options: &mut ConversionOptions) {
        self.apply_import(params, options);
        self.apply_export(params, options);
    }

    /// 仅作为输入格式（`self` 导入）时应用导入侧配置，不触碰导出编码类型与码表。
    pub fn apply_import(&self, params: &mut RequestParams, options: &mut ConversionOptions) {
        params.custom_format = non_empty(&self.format_spec);
        options.import.encoding_name = self.text_encoding().map(str::to_string);
    }

    /// 仅作为输出格式（`self` 导出）时应用导出侧配置，不覆盖导入侧已设置的编码。
    pub fn apply_export(&self, params: &mut RequestParams, options: &mut ConversionOptions) {
        params.custom_format = non_empty(&self.format_spec);
        params.code_file = self
            .code_file
            .as_ref()
            .map(|path| path.to_string_lossy().into_owned());
        params.multi_code = non_empty(&self.multi_code_format);
        options.code_generation.code_file_path = params.code_file.clone();
        options.code_generation.multi_code_format = params.multi_code.clone();
        if params.code_file.is_some() {
            // 与 `resolve_code_type` 一致：提供码表文件时强制自定义编码。
            set_target_code_type(options, CodeType::UserDefine);
        }
    }
}

// ---------------------------------------------------------------------------
// DG-R5.d / DG-S10：二笔类型
// ---------------------------------------------------------------------------

pub const ERBI_TYPE_LABELS: [&str; 4] = ["青松二笔", "超强二笔", "现代二笔", "隐形二笔"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ErbiType {
    #[default]
    Qingsong,
    Chaoqiang,
    Xiandai,
    Yinxing,
}

impl ErbiType {
    pub fn index(self) -> i32 {
        match self {
            Self::Qingsong => 0,
            Self::Chaoqiang => 1,
            Self::Xiandai => 2,
            Self::Yinxing => 3,
        }
    }

    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Chaoqiang,
            2 => Self::Xiandai,
            3 => Self::Yinxing,
            _ => Self::Qingsong,
        }
    }

    pub const fn code_type(self) -> CodeType {
        match self {
            Self::Qingsong => CodeType::QingsongErbi,
            Self::Chaoqiang => CodeType::ChaoqiangErbi,
            Self::Xiandai => CodeType::XiandaiErbi,
            Self::Yinxing => CodeType::YinxingErbi,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ErbiConfig {
    pub selected: ErbiType,
}

impl ErbiConfig {
    pub fn index(&self) -> i32 {
        self.selected.index()
    }

    pub fn set_index(&mut self, index: i32) {
        self.selected = ErbiType::from_index(index);
    }

    /// 选择超强二笔后编码生成使用超强二笔码表规则（DG-S10）。
    pub fn apply_to(&self, options: &mut ConversionOptions) {
        set_target_code_type(options, self.selected.code_type());
    }
}

// ---------------------------------------------------------------------------
// DG-R5.e：小小输入法编码类型
// ---------------------------------------------------------------------------

pub const XIAOXIAO_CODE_TYPE_LABELS: [&str; 8] = [
    "拼音", "五笔", "二笔", "英语", "永码", "郑码", "内码", "其他",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum XiaoxiaoCodeType {
    #[default]
    Pinyin,
    Wubi,
    Erbi,
    English,
    Yong,
    Zhengma,
    InnerCode,
    Other,
}

impl XiaoxiaoCodeType {
    pub fn index(self) -> i32 {
        match self {
            Self::Pinyin => 0,
            Self::Wubi => 1,
            Self::Erbi => 2,
            Self::English => 3,
            Self::Yong => 4,
            Self::Zhengma => 5,
            Self::InnerCode => 6,
            Self::Other => 7,
        }
    }

    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Wubi,
            2 => Self::Erbi,
            3 => Self::English,
            4 => Self::Yong,
            5 => Self::Zhengma,
            6 => Self::InnerCode,
            7 => Self::Other,
            _ => Self::Pinyin,
        }
    }

    pub const fn code_type(self) -> CodeType {
        match self {
            Self::Pinyin => CodeType::Pinyin,
            Self::Wubi => CodeType::Wubi86,
            Self::Erbi => CodeType::QingsongErbi,
            Self::English => CodeType::English,
            Self::Yong => CodeType::Yong,
            Self::Zhengma => CodeType::Zhengma,
            Self::InnerCode => CodeType::InnerCode,
            Self::Other => CodeType::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XiaoxiaoConfig {
    pub code_type: XiaoxiaoCodeType,
}

impl XiaoxiaoConfig {
    pub fn index(&self) -> i32 {
        self.code_type.index()
    }

    pub fn set_index(&mut self, index: i32) {
        self.code_type = XiaoxiaoCodeType::from_index(index);
    }

    pub fn apply_to(&self, options: &mut ConversionOptions) {
        set_target_code_type(options, self.code_type.code_type());
    }
}

// ---------------------------------------------------------------------------
// DG-R5.f：短语格式预设或自定义
// ---------------------------------------------------------------------------

pub const PHRASE_PRESET_LABELS: [&str; 4] =
    ["搜狗短语格式", "QQ短语格式", "百度短语格式", "自定义"];
pub const PHRASE_CODE_TYPE_LABELS: [&str; 4] = ["用户自定义短语", "拼音", "拼音首字母", "五笔"];
pub const DEFAULT_PHRASE_USER_FORMAT: &str = "编码<排序位置>短语";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PhrasePreset {
    #[default]
    Sougou,
    Qq,
    Baidu,
    Custom,
}

impl PhrasePreset {
    pub fn index(self) -> i32 {
        match self {
            Self::Sougou => 0,
            Self::Qq => 1,
            Self::Baidu => 2,
            Self::Custom => 3,
        }
    }

    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Qq,
            2 => Self::Baidu,
            3 => Self::Custom,
            _ => Self::Sougou,
        }
    }

    pub const fn format(self) -> &'static str {
        match self {
            Self::Sougou => "{1},{2}={0}",
            Self::Qq => "{1}={2},{0}",
            Self::Baidu => "{2},{1}={0}",
            Self::Custom => "",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PhraseCodeType {
    #[default]
    UserDefinePhrase,
    Pinyin,
    PinyinInitial,
    Wubi,
}

impl PhraseCodeType {
    pub fn index(self) -> i32 {
        match self {
            Self::UserDefinePhrase => 0,
            Self::Pinyin => 1,
            Self::PinyinInitial => 2,
            Self::Wubi => 3,
        }
    }

    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Pinyin,
            2 => Self::PinyinInitial,
            3 => Self::Wubi,
            _ => Self::UserDefinePhrase,
        }
    }

    pub const fn code_type(self) -> CodeType {
        match self {
            Self::UserDefinePhrase => CodeType::UserDefinePhrase,
            Self::Pinyin | Self::PinyinInitial => CodeType::Pinyin,
            Self::Wubi => CodeType::Wubi98,
        }
    }

    pub const fn is_short_code(self) -> bool {
        matches!(self, Self::PinyinInitial)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhraseConfig {
    pub preset: PhrasePreset,
    /// 自定义格式串，中文占位符「短语/编码/排序位置」映射到 {0}/{1}/{2}。
    pub user_format: String,
    pub code_type: PhraseCodeType,
}

impl Default for PhraseConfig {
    fn default() -> Self {
        Self {
            preset: PhrasePreset::default(),
            user_format: DEFAULT_PHRASE_USER_FORMAT.to_string(),
            code_type: PhraseCodeType::default(),
        }
    }
}

impl PhraseConfig {
    /// 预设或自定义格式串；无对应 core 选项字段，供导出格式接线层使用。
    pub fn phrase_format(&self) -> String {
        if self.preset == PhrasePreset::Custom {
            self.user_format
                .replace("短语", "{0}")
                .replace("编码", "{1}")
                .replace("排序位置", "{2}")
        } else {
            self.preset.format().to_string()
        }
    }

    pub fn is_short_code(&self) -> bool {
        self.code_type.is_short_code()
    }

    pub fn apply_to(&self, options: &mut ConversionOptions) {
        set_target_code_type(options, self.code_type.code_type());
    }
}

// ---------------------------------------------------------------------------
// DG-R5.g：Lingoes ld2 导入编码
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ld2EncodingConfig {
    pub encoding_index: usize,
}

impl Default for Ld2EncodingConfig {
    fn default() -> Self {
        Self {
            encoding_index: DEFAULT_LD2_ENCODING_INDEX,
        }
    }
}

impl Ld2EncodingConfig {
    pub fn encoding_name(&self) -> Option<&'static str> {
        text_encoding_name(self.encoding_index)
    }

    pub fn set_index(&mut self, index: usize) {
        self.encoding_index = index;
    }

    /// 映射到 `ImportOptions::encoding_name`（DG-R5.g）。
    pub fn apply_to(&self, options: &mut ConversionOptions) {
        options.import.encoding_name = self.encoding_name().map(str::to_string);
    }
}

// ---------------------------------------------------------------------------
// DG-R5.h / DG-S11：结果词库排序
// ---------------------------------------------------------------------------

pub const SORT_TYPE_LABELS: [&str; 4] = ["默认", "按编码顺序", "按汉字顺序", "按词频顺序"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResultSortType {
    #[default]
    Default,
    ByCode,
    ByWord,
    ByRank,
}

impl ResultSortType {
    pub fn index(self) -> i32 {
        match self {
            Self::Default => 0,
            Self::ByCode => 1,
            Self::ByWord => 2,
            Self::ByRank => 3,
        }
    }

    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::ByCode,
            2 => Self::ByWord,
            3 => Self::ByRank,
            _ => Self::Default,
        }
    }

    pub const fn sort_type(self) -> SortType {
        match self {
            Self::Default => SortType::Default,
            Self::ByCode => SortType::ByCode,
            Self::ByWord => SortType::ByWord,
            Self::ByRank => SortType::ByRank,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResultSortConfig {
    pub sort: ResultSortType,
    pub descending: bool,
}

impl ResultSortConfig {
    pub fn index(&self) -> i32 {
        self.sort.index()
    }

    pub fn set_index(&mut self, index: i32) {
        self.sort = ResultSortType::from_index(index);
    }

    /// 按编码 + 反序 → `SortType::ByCode` 与 `sort_descending = true`（DG-S11）。
    pub fn apply_to(&self, options: &mut ConversionOptions) {
        options.export.sort_type = self.sort.sort_type();
        options.export.sort_descending = self.sort != ResultSortType::Default && self.descending;
    }
}

// ---------------------------------------------------------------------------
// 聚合：主线程接线入口
// ---------------------------------------------------------------------------

/// 7 类配置对话框状态的聚合（与 `settings::GuiSettings` 平行的状态模型）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormatEncodingConfig {
    pub rime: RimeConfig,
    pub self_defining: SelfDefiningConfig,
    pub erbi: ErbiConfig,
    pub xiaoxiao: XiaoxiaoConfig,
    pub phrase: PhraseConfig,
    pub ld2: Ld2EncodingConfig,
    pub result_sort: ResultSortConfig,
}

impl FormatEncodingConfig {
    /// 与 `settings::GuiSettings::apply_to` 同形，在 `ConversionRequestFactory::create` 之后调用。
    /// 结果排序为全局设置；输入侧导入编码配置与输出侧编码类型配置解耦，
    /// 避免输出格式也有配置对话框时吞掉导入侧配置。
    pub fn apply_to(&self, params: &mut RequestParams, request: &mut ConversionRequest) {
        self.result_sort.apply_to(&mut request.options);
        match config_dialog_for(&request.input_format_id) {
            Some(ConfigDialog::SelfDefining) => {
                self.self_defining
                    .apply_import(params, &mut request.options);
            }
            Some(ConfigDialog::Ld2Encoding) => self.ld2.apply_to(&mut request.options),
            _ => {}
        }
        match config_dialog_for(&request.output_format_id) {
            Some(ConfigDialog::Rime) => self.rime.apply_to(&mut request.options),
            Some(ConfigDialog::SelfDefining) => {
                self.self_defining
                    .apply_export(params, &mut request.options);
            }
            Some(ConfigDialog::Erbi) => self.erbi.apply_to(&mut request.options),
            Some(ConfigDialog::Xiaoxiao) => self.xiaoxiao.apply_to(&mut request.options),
            Some(ConfigDialog::Phrase) => self.phrase.apply_to(&mut request.options),
            Some(ConfigDialog::Ld2Encoding) => self.ld2.apply_to(&mut request.options),
            None => {}
        }
    }
}

fn set_target_code_type(options: &mut ConversionOptions, code_type: CodeType) {
    options.export.target_code_type = code_type;
    options.code_generation.target_code_type = code_type;
}

fn non_empty(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_string())
}
