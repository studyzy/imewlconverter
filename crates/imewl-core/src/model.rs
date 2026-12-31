// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 领域模型：词条、分段编码与封闭选项枚举。
//!
//! 封闭选项用枚举 + 模式匹配表达（design 决策 2）；实体为不可变值对象，
//! 转换各阶段通过克隆/重建 `WordEntry` 产生新值。

use serde::{Deserialize, Serialize};

/// 词条编码：按字切分的分段候选码，`segments[i]` 是第 i 个字的所有可能编码。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WordCode(Vec<Vec<String>>);

impl WordCode {
    pub fn new(segments: Vec<Vec<String>>) -> Self {
        Self(segments)
    }

    /// 每个位置只有一个候选码（多数格式的导入形态）。
    pub fn from_single(codes: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self(codes.into_iter().map(|code| vec![code.into()]).collect())
    }

    pub fn segments(&self) -> &[Vec<String>] {
        &self.0
    }

    pub fn into_segments(self) -> Vec<Vec<String>> {
        self.0
    }

    /// 没有任何可用候选码（空 segment 视为无码）。
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|segment| segment.is_empty())
    }

    /// 每段取首个候选码并用 `'` 连接。
    pub fn get_primary_code(&self) -> String {
        self.get_primary_code_with("'")
    }

    /// 每段取首个候选码并用指定分隔符连接；空 segment 按空串处理。
    pub fn get_primary_code_with(&self, separator: &str) -> String {
        self.0
            .iter()
            .map(|segment| segment.first().map(String::as_str).unwrap_or(""))
            .collect::<Vec<_>>()
            .join(separator)
    }
}

/// 一条词库词条。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordEntry {
    pub word: String,
    pub code: Option<WordCode>,
    /// 词频，越大越常用。
    pub rank: i32,
    pub code_type: CodeType,
    pub is_english: bool,
}

impl WordEntry {
    pub fn new(word: impl Into<String>) -> Self {
        Self {
            word: word.into(),
            code: None,
            rank: 0,
            code_type: CodeType::Pinyin,
            is_english: false,
        }
    }

    pub fn with_rank(mut self, rank: i32) -> Self {
        self.rank = rank;
        self
    }

    pub fn with_code(mut self, code: WordCode) -> Self {
        self.code = Some(code);
        self
    }

    pub fn with_code_type(mut self, code_type: CodeType) -> Self {
        self.code_type = code_type;
        self
    }

    /// 简繁转换、替换变换阶段只改文本，保留编码、词频与编码类型。
    pub fn with_word(mut self, word: impl Into<String>) -> Self {
        self.word = word.into();
        self
    }

    pub fn primary_code(&self) -> Option<String> {
        self.code.as_ref().map(WordCode::get_primary_code)
    }
}

/// 编码类型（封闭集合）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CodeType {
    #[default]
    Pinyin,
    Wubi86,
    Wubi98,
    WubiNewAge,
    Zhengma,
    Cangjie5,
    TerraPinyin,
    WanxiangPinyin,
    Zhuyin,
    QingsongErbi,
    ChaoqiangErbi,
    XiandaiErbi,
    YinxingErbi,
    Chaoyin,
    English,
    UserDefine,
    NoCode,
    Phrase,
    Shuangpin,
    Yong,
    InnerCode,
    UserDefinePhrase,
    Unknown,
}

impl CodeType {
    /// 拼音类编码的领域分类（全拼、地球拼音、万象拼音）。
    /// 双拼冲突校验以 `shuangpin::validate_code_type` 为唯一裁决点，仅放行 `Pinyin` 与 `NoCode`。
    pub const fn is_pinyin_like(self) -> bool {
        matches!(
            self,
            CodeType::Pinyin | CodeType::TerraPinyin | CodeType::WanxiangPinyin
        )
    }
}

/// 导出排序策略（封闭集合）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SortType {
    #[default]
    Default,
    ByWord,
    ByCode,
    ByRank,
}

/// 简繁转换模式（封闭集合）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChineseConversionMode {
    #[default]
    None,
    SimplifiedToTraditional,
    TraditionalToSimplified,
}

/// 写入已有词库时对既有数据的处理方式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExistingDataMode {
    #[default]
    Merge,
    Replace,
}
