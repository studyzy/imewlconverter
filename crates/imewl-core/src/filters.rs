// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 词条过滤器与替换变换：由 `FilterConfig` 注册式装配出 `FilterPipeline`。
//!
//! 装配清单对应参考实现的 `DefaultFilterModules.Create()` 顺序（9 个模块）；
//! 执行顺序固定为：单条移除类过滤 → 替换类变换 → 批量过滤。

use crate::model::WordEntry;
use crate::options::FilterConfig;

/// 单条移除类过滤器：判定整条词条是否保留。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SingleFilter {
    English,
    FirstCjk,
    Length { min: i32, max: i32 },
    Rank { min: i32, max: i32 },
    Space,
    ChinesePunctuation,
    EnglishPunctuation,
    Number,
    AlphabetCode,
}

impl SingleFilter {
    fn should_keep(&self, entry: &WordEntry) -> bool {
        match *self {
            Self::English => !entry.word.chars().any(|c| c.is_ascii_alphabetic()),
            Self::FirstCjk => is_cjk_first_char(&entry.word),
            Self::Length { min, max } => {
                let len = entry.word.chars().count() as i32;
                len >= min && len <= max
            }
            Self::Rank { min, max } => entry.rank >= min && entry.rank <= max,
            Self::Space => !entry.word.contains(' '),
            Self::ChinesePunctuation => !entry.word.chars().any(is_chinese_punctuation),
            Self::EnglishPunctuation => !entry.word.chars().any(is_english_punctuation),
            Self::Number => !entry.word.chars().any(is_number_char),
            Self::AlphabetCode => has_only_lowercase_alphabet_code(entry),
        }
    }
}

/// 替换类变换：只改 Word 文本，保留编码、词频与编码类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReplaceTransform {
    English,
    Space,
    EnglishPunctuation,
    ChinesePunctuation,
    Number,
}

impl ReplaceTransform {
    fn removes(&self, c: char) -> bool {
        match self {
            Self::English => c.is_ascii_alphabetic(),
            Self::Space => c.is_whitespace(),
            Self::EnglishPunctuation => is_english_punctuation(c),
            Self::ChinesePunctuation => is_chinese_punctuation(c),
            Self::Number => is_number_char(c),
        }
    }

    fn transform(&self, entry: WordEntry) -> Option<WordEntry> {
        let word: String = entry.word.chars().filter(|&c| !self.removes(c)).collect();
        (!word.is_empty()).then(|| entry.with_word(word))
    }
}

/// 批量过滤器：作用于整批词条。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BatchFilter {
    RankPercentage(i32),
}

impl BatchFilter {
    fn filter(&self, entries: Vec<WordEntry>) -> Vec<WordEntry> {
        match *self {
            Self::RankPercentage(percentage) => rank_percentage_keep(entries, percentage),
        }
    }
}

/// 首字符是否为 CJK（含 CJK 部首/汉字基本区与扩展 B-F 区）。
pub fn is_cjk_first_char(word: &str) -> bool {
    word.chars().next().is_some_and(|c| {
        ('\u{2e80}'..='\u{9fff}').contains(&c) || ('\u{20000}'..='\u{2ffff}').contains(&c)
    })
}

/// 编码是否全为小写字母（无编码或空编码视为保留）。
pub fn has_only_lowercase_alphabet_code(entry: &WordEntry) -> bool {
    match &entry.code {
        None => true,
        Some(code) => code
            .segments()
            .iter()
            .flatten()
            .all(|code| code.chars().all(|c| c.is_ascii_lowercase())),
    }
}

/// 按词频降序保留前 `条数 × 百分比 / 100`（向下取整）条；100 及以上不过滤。
pub fn rank_percentage_keep(mut entries: Vec<WordEntry>, percentage: i32) -> Vec<WordEntry> {
    if percentage >= 100 {
        return entries;
    }
    let keep = (entries.len() as i64 * percentage as i64 / 100).max(0) as usize;
    // sort_by_key 为稳定排序，词频相同者保持原顺序。
    entries.sort_by_key(|e| std::cmp::Reverse(e.rank));
    entries.truncate(keep);
    entries
}

fn is_number_char(c: char) -> bool {
    c.is_numeric()
}

fn is_chinese_punctuation(c: char) -> bool {
    matches!(
        c,
        '\u{3002}'
            | '\u{ff1b}'
            | '\u{ff0c}'
            | '\u{ff1a}'
            | '\u{201c}'
            | '\u{201d}'
            | '\u{ff08}'
            | '\u{ff09}'
            | '\u{3001}'
            | '\u{ff1f}'
            | '\u{300a}'
            | '\u{300b}'
    )
}

fn is_english_punctuation(c: char) -> bool {
    matches!(
        c,
        '-' | ','
            | '~'
            | '.'
            | '?'
            | ':'
            | ';'
            | '\''
            | '"'
            | '!'
            | '`'
            | '('
            | ')'
            | '{'
            | '}'
            | '['
            | ']'
            | '^'
    )
}

#[derive(Default)]
struct FilterPipelineBuilder {
    single_filters: Vec<SingleFilter>,
    transforms: Vec<ReplaceTransform>,
    batch_filters: Vec<BatchFilter>,
}

impl FilterPipelineBuilder {
    fn add_filter(&mut self, filter: SingleFilter) {
        self.single_filters.push(filter);
    }

    fn add_transform(&mut self, transform: ReplaceTransform) {
        self.transforms.push(transform);
    }

    fn add_batch_filter(&mut self, filter: BatchFilter) {
        self.batch_filters.push(filter);
    }

    fn build(self) -> FilterPipeline {
        FilterPipeline {
            single_filters: self.single_filters,
            transforms: self.transforms,
            batch_filters: self.batch_filters,
        }
    }
}

/// 模块装配函数：按 `FilterConfig` 向 builder 贡献过滤器/变换/批量过滤器。
type ModuleFn = fn(&FilterConfig, &mut FilterPipelineBuilder);

fn english_module(config: &FilterConfig, builder: &mut FilterPipelineBuilder) {
    if config.ignore_english {
        builder.add_filter(SingleFilter::English);
    }
    if config.replace_english {
        builder.add_transform(ReplaceTransform::English);
    }
}

fn first_cjk_module(config: &FilterConfig, builder: &mut FilterPipelineBuilder) {
    if config.ignore_first_cjk {
        builder.add_filter(SingleFilter::FirstCjk);
    }
}

fn length_module(config: &FilterConfig, builder: &mut FilterPipelineBuilder) {
    if config.word_length_from > 1 || config.word_length_to < 9999 {
        builder.add_filter(SingleFilter::Length {
            min: config.word_length_from,
            max: config.word_length_to,
        });
    }
}

fn rank_module(config: &FilterConfig, builder: &mut FilterPipelineBuilder) {
    if config.word_rank_from > 1 || config.word_rank_to < 999999 {
        builder.add_filter(SingleFilter::Rank {
            min: config.word_rank_from,
            max: config.word_rank_to,
        });
    }
}

fn space_module(config: &FilterConfig, builder: &mut FilterPipelineBuilder) {
    if config.ignore_space {
        builder.add_filter(SingleFilter::Space);
    }
    if config.replace_space {
        builder.add_transform(ReplaceTransform::Space);
    }
}

fn punctuation_module(config: &FilterConfig, builder: &mut FilterPipelineBuilder) {
    if config.ignore_punctuation {
        builder.add_filter(SingleFilter::ChinesePunctuation);
        builder.add_filter(SingleFilter::EnglishPunctuation);
    }
    if config.replace_punctuation {
        builder.add_transform(ReplaceTransform::EnglishPunctuation);
        builder.add_transform(ReplaceTransform::ChinesePunctuation);
    }
}

fn number_module(config: &FilterConfig, builder: &mut FilterPipelineBuilder) {
    if config.ignore_number {
        builder.add_filter(SingleFilter::Number);
    }
    if config.replace_number {
        builder.add_transform(ReplaceTransform::Number);
    }
}

fn alphabet_code_module(config: &FilterConfig, builder: &mut FilterPipelineBuilder) {
    if config.ignore_no_alphabet_code {
        builder.add_filter(SingleFilter::AlphabetCode);
    }
}

fn rank_percentage_module(config: &FilterConfig, builder: &mut FilterPipelineBuilder) {
    if config.word_rank_percentage < 100 {
        builder.add_batch_filter(BatchFilter::RankPercentage(config.word_rank_percentage));
    }
}

/// 内置模块清单（装配顺序即执行顺序来源）。
const DEFAULT_MODULES: &[(&str, ModuleFn)] = &[
    ("English", english_module),
    ("FirstCjk", first_cjk_module),
    ("Length", length_module),
    ("Rank", rank_module),
    ("Space", space_module),
    ("Punctuation", punctuation_module),
    ("Number", number_module),
    ("AlphabetCode", alphabet_code_module),
    ("RankPercentage", rank_percentage_module),
];

/// 内置模块名（按装配顺序），用于核对 9 个模块注册清单。
pub fn default_module_names() -> Vec<&'static str> {
    DEFAULT_MODULES.iter().map(|(name, _)| *name).collect()
}

/// 由配置装配的过滤器链。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilterPipeline {
    single_filters: Vec<SingleFilter>,
    transforms: Vec<ReplaceTransform>,
    batch_filters: Vec<BatchFilter>,
}

impl FilterPipeline {
    /// 按 `FilterConfig` 装配 9 个模块；NoFilter 或全默认配置时装配为空链。
    pub fn new(config: &FilterConfig) -> Self {
        if config.is_noop() {
            return Self::default();
        }
        let mut builder = FilterPipelineBuilder::default();
        for (_, contribute) in DEFAULT_MODULES {
            contribute(config, &mut builder);
        }
        builder.build()
    }

    /// 链上没有任何过滤器、变换或批量过滤器。
    pub fn is_noop(&self) -> bool {
        self.single_filters.is_empty()
            && self.transforms.is_empty()
            && self.batch_filters.is_empty()
    }

    /// 单条过滤 → 替换变换 → 批量过滤。
    pub fn apply(&self, entries: Vec<WordEntry>) -> Vec<WordEntry> {
        if self.is_noop() {
            return entries;
        }
        let mut result: Vec<WordEntry> = entries
            .into_iter()
            .filter(|entry| self.single_filters.iter().all(|f| f.should_keep(entry)))
            .filter_map(|entry| {
                self.transforms
                    .iter()
                    .try_fold(entry, |current, t| t.transform(current))
            })
            .filter(|entry| !entry.word.is_empty())
            .collect();
        for batch in &self.batch_filters {
            result = batch.filter(result);
        }
        result
    }
}

/// 便利入口：按配置过滤一批词条。
pub fn filter_entries(config: &FilterConfig, entries: Vec<WordEntry>) -> Vec<WordEntry> {
    FilterPipeline::new(config).apply(entries)
}
