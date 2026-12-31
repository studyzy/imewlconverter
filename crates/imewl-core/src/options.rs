// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 转换选项 DTO：三端共享的配置值对象，全部可克隆且字段语义显式。

use std::fmt;
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::model::{ChineseConversionMode, CodeType, ExistingDataMode, SortType};

/// 目录型格式写入前无法取得独占锁时的回调（参数为词库目录）。
/// 返回 true 表示占用已解除可重试写入，false 表示放弃；仅 GUI 交互层提供。
#[derive(Clone)]
pub struct WriteLockResolver(pub Arc<dyn Fn(&Path) -> bool + Send + Sync>);

impl fmt::Debug for WriteLockResolver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WriteLockResolver(<callback>)")
    }
}

impl PartialEq for WriteLockResolver {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for WriteLockResolver {}

/// 词条过滤配置。默认值对应"不启用过滤"，区间上下限与过滤 DSL 的缺省上限一致。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterConfig {
    /// 为 true 时不应用任何过滤器或替换变换。
    pub no_filter: bool,
    pub word_length_from: i32,
    pub word_length_to: i32,
    pub word_rank_from: i32,
    pub word_rank_to: i32,
    /// 批量过滤按词频降序保留的百分比；100 表示不过滤。
    pub word_rank_percentage: i32,
    pub ignore_english: bool,
    pub ignore_number: bool,
    pub ignore_space: bool,
    pub ignore_punctuation: bool,
    pub ignore_no_alphabet_code: bool,
    pub ignore_first_cjk: bool,
    pub replace_english: bool,
    pub replace_number: bool,
    pub replace_space: bool,
    pub replace_punctuation: bool,
}

impl Default for FilterConfig {
    fn default() -> Self {
        Self {
            no_filter: false,
            word_length_from: 1,
            word_length_to: 9999,
            word_rank_from: 1,
            word_rank_to: 999999,
            word_rank_percentage: 100,
            ignore_english: false,
            ignore_number: false,
            ignore_space: false,
            ignore_punctuation: false,
            ignore_no_alphabet_code: false,
            ignore_first_cjk: false,
            replace_english: false,
            replace_number: false,
            replace_space: false,
            replace_punctuation: false,
        }
    }
}

impl FilterConfig {
    pub fn new() -> Self {
        Self::default()
    }

    /// 没有任何过滤/替换开关生效（含 NoFilter）。
    pub fn is_noop(&self) -> bool {
        self.no_filter
            || (self.word_length_from == 1
                && self.word_length_to == 9999
                && self.word_rank_from == 1
                && self.word_rank_to == 999999
                && self.word_rank_percentage == 100
                && !self.ignore_english
                && !self.ignore_number
                && !self.ignore_space
                && !self.ignore_punctuation
                && !self.ignore_no_alphabet_code
                && !self.ignore_first_cjk
                && !self.replace_english
                && !self.replace_number
                && !self.replace_space
                && !self.replace_punctuation)
    }
}

/// 导入选项。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportOptions {
    pub source_code_type: CodeType,
    /// 文本格式的显式编码名（如 "UTF-8"、"GBK"）；None 表示自动检测。
    pub encoding_name: Option<String>,
}

/// 导出选项。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportOptions {
    pub target_code_type: CodeType,
    pub encoding_name: Option<String>,
    pub sort_type: SortType,
    pub sort_descending: bool,
    pub dictionary_id: Option<String>,
    pub dictionary_name: Option<String>,
    pub dictionary_category: Option<String>,
    pub dictionary_description: Option<String>,
    /// 由管道注入的源文件名（不含路径、含扩展名）。
    #[serde(skip)]
    pub source_file_name: Option<String>,
    pub existing_data_mode: ExistingDataMode,
    /// 目标输入法运行且需要独占访问时是否允许结束其进程。
    pub allow_process_termination: bool,
    /// GUI 在锁冲突时的交互回调；不参与序列化与相等性比较。
    #[serde(skip)]
    pub write_lock_resolver: Option<WriteLockResolver>,
}

/// 编码生成选项。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeGenerationOptions {
    /// NoCode 表示跳过编码生成，保留导入编码。
    pub target_code_type: CodeType,
    /// 自定义码表文件（Tab 分隔的汉字→编码映射）。
    pub code_file_path: Option<String>,
    /// 多字词编码规则，如 `code_e2=p11+p12+p21+p22,code_e3=...`。
    pub multi_code_format: Option<String>,
    pub keep_english_in_code: bool,
    pub keep_number_in_code: bool,
    pub keep_punctuation_in_code: bool,
    pub convert_full_width: bool,
    pub translate_numbers_to_chinese: bool,
    pub prefix_english_with_underscore: bool,
}

impl Default for CodeGenerationOptions {
    fn default() -> Self {
        Self {
            target_code_type: CodeType::NoCode,
            code_file_path: None,
            multi_code_format: None,
            keep_english_in_code: true,
            keep_number_in_code: true,
            keep_punctuation_in_code: false,
            convert_full_width: false,
            translate_numbers_to_chinese: false,
            prefix_english_with_underscore: false,
        }
    }
}

/// Key used to identify duplicates after code generation and shuangpin conversion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DedupMode {
    Word,
    WordCode,
}

/// 整条转换管道的选项。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversionOptions {
    pub import: ImportOptions,
    pub export: ExportOptions,
    pub code_generation: CodeGenerationOptions,
    pub chinese_conversion: ChineseConversionMode,
    /// 双拼方案名（Shuangpin.txt 表头名）；None/空/"全拼" 表示不转换，在编码生成之后执行。
    pub shuangpin_scheme: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dedup: Option<DedupMode>,
}
