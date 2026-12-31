// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 编码生成器、目标编码类型推断、多字词规则与编码后处理。
//!
//! 全部码表查询走 `imewl_codedata` 的只读内嵌表；本模块只持有由这些表派生出的
//! 不可变查找结构，不引入静态可变状态、不访问网络。唯一的文件读取是
//! `-c/--code-file` 指定的自定义码表（系统边界）。
//!
//! 阶段约定：管道按 `CodeGen → Shuangpin → RemoveEmpty` 调用，故
//! [`CodeGenerationService::generate_entries`] 只做生成与后处理，空编码词条由
//! [`remove_empty_code_entries`] 单独移除。

use std::collections::HashMap;
use std::fs;

use imewl_codedata::{cangjie5, chaoyin, chinese_code, erbi, pinyin, zhengma, zhuyin};

use crate::error::{CoreError, Result};
use crate::model::{CodeType, WordCode, WordEntry};
use crate::options::CodeGenerationOptions;

// ---------------------------------------------------------------------------
// 目标编码类型推断与覆盖
// ---------------------------------------------------------------------------

/// 未显式指定编码类型时按输出格式推断目标编码类型。
pub fn infer_from_output_format(output_format_id: &str) -> CodeType {
    match output_format_id {
        "wb86" => CodeType::Wubi86,
        "wb98" => CodeType::Wubi98,
        "wbnewage" => CodeType::WubiNewAge,
        "jd" | "qqwb" | "xywb" => CodeType::Wubi86,
        "jdzm" => CodeType::Zhengma,
        "cjpt" => CodeType::Cangjie5,
        // 万象拼音字典的编码列是带声调符号的拼音。
        "wanxiang" => CodeType::WanxiangPinyin,
        // QQ 自定义短语的编码列是字面编码，原样保留。
        "qqdy" => CodeType::UserDefinePhrase,
        "word" => CodeType::NoCode,
        _ => CodeType::Pinyin,
    }
}

/// 显式指定的编码类型覆盖推断结果；`None` 表示未指定。
pub fn resolve_target_code_type(explicit: Option<CodeType>, output_format_id: &str) -> CodeType {
    explicit.unwrap_or_else(|| infer_from_output_format(output_format_id))
}

/// 有内置生成器的编码类型；`UserDefine` 还需 `-c` 提供码表文件。
pub const SUPPORTED_CODE_TYPES: &[CodeType] = &[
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
];

/// 可生成的编码类型清单。
pub fn supported_code_types() -> &'static [CodeType] {
    SUPPORTED_CODE_TYPES
}

/// 某编码类型是否有生成器；无生成器的类型保留导入编码不变。
pub fn is_supported_code_type(code_type: CodeType) -> bool {
    SUPPORTED_CODE_TYPES.contains(&code_type)
}

// ---------------------------------------------------------------------------
// 通用辅助：单字默认拼音、声调、注音、词组注音、笛卡尔积
// ---------------------------------------------------------------------------

/// 单字默认（不带声调）拼音：ASCII 字母/数字原样，其余取 `ChineseCode.txt` 首个读音。
fn default_pinyin(c: char) -> Option<String> {
    if c.is_ascii_alphabetic() {
        return Some(c.to_ascii_lowercase().to_string());
    }
    if c.is_ascii_digit() {
        return Some(c.to_string());
    }
    let first = chinese_code().get(c)?.pinyins.split([',', ';']).next()?;
    let mut bare: String = first.to_string();
    bare.pop()?; // 去掉声调数字
    Some(bare)
}

/// 给不带声调的拼音补上该字的声调数字；查不到时按声调 1 兜底。
fn add_tone(c: char, bare_pinyin: &str) -> String {
    if let Some(entry) = chinese_code().get(c) {
        for group in entry.pinyins.split(';') {
            for py in group.split(',') {
                let last = py.chars().last();
                if py.chars().count() == bare_pinyin.chars().count() + 1
                    && py.starts_with(bare_pinyin)
                    && last.is_some_and(|t| ('0'..='5').contains(&t))
                {
                    return py.to_string();
                }
            }
        }
    }
    format!("{bare_pinyin}1")
}

/// 声调符号表（`a e i o u ü n m` × 四声）。
fn tone_marks(c: char) -> Option<[&'static str; 4]> {
    match c {
        'a' => Some(["ā", "á", "ǎ", "à"]),
        'e' => Some(["ē", "é", "ě", "è"]),
        'i' => Some(["ī", "í", "ǐ", "ì"]),
        'o' => Some(["ō", "ó", "ǒ", "ò"]),
        'u' => Some(["ū", "ú", "ǔ", "ù"]),
        'ü' => Some(["ǖ", "ǘ", "ǚ", "ǜ"]),
        'n' => Some(["n", "ń", "ň", "ǹ"]),
        'm' => Some(["m\u{0304}", "ḿ", "m\u{030c}", "m\u{0300}"]),
        _ => None,
    }
}

fn normalize_umlaut(syllable: &str) -> String {
    let mut chars: Vec<char> = syllable
        .chars()
        .map(|c| if c == 'v' || c == 'V' { 'ü' } else { c })
        .collect();
    // 数据中 lue/nue 表示 lüe/nüe；jue/que/xue/yue 仍保持 u 写法。
    if chars.len() >= 3
        && matches!(chars[0], 'l' | 'L' | 'n' | 'N')
        && matches!(chars[1], 'u' | 'U')
        && matches!(chars[2], 'e' | 'E')
    {
        chars[1] = 'ü';
    }
    chars.into_iter().collect()
}

fn find_tone_vowel(chars: &[char]) -> Option<usize> {
    if let Some(i) = chars.iter().position(|c| matches!(c, 'a' | 'A')) {
        return Some(i);
    }
    if let Some(i) = chars.iter().position(|c| matches!(c, 'e' | 'E')) {
        return Some(i);
    }
    for i in 0..chars.len().saturating_sub(1) {
        if matches!(chars[i], 'o' | 'O') && matches!(chars[i + 1], 'u' | 'U') {
            return Some(i);
        }
    }
    for (i, c) in chars.iter().enumerate().rev() {
        if matches!(c.to_ascii_lowercase(), 'i' | 'o' | 'u' | 'ü') {
            return Some(i);
        }
    }
    // m / n / ng 等无元音音节，声调标在首字母上。
    if matches!(
        chars.first().map(|c| c.to_ascii_lowercase()),
        Some('m' | 'n')
    ) {
        return Some(0);
    }
    None
}

/// 把带数字声调的拼音（zhong1、lv4）转为带声调符号的拼音（zhōng、lǜ）。
fn to_tone_marked(numbered_pinyin: &str) -> String {
    if numbered_pinyin.is_empty() {
        return String::new();
    }
    let mut syllable = numbered_pinyin.to_string();
    let mut tone = 0usize;
    if let Some(t) = syllable.chars().last().and_then(|c| c.to_digit(10))
        && (1..=5).contains(&t)
    {
        tone = t as usize;
        syllable.pop();
    }
    let syllable = normalize_umlaut(&syllable);
    if tone == 0 || tone == 5 || syllable.is_empty() {
        return syllable;
    }
    let chars: Vec<char> = syllable.chars().collect();
    let Some(index) = find_tone_vowel(&chars) else {
        return syllable;
    };
    let Some(marks) = tone_marks(chars[index].to_ascii_lowercase()) else {
        return syllable;
    };
    let mut result = String::new();
    for (i, c) in chars.iter().enumerate() {
        if i == index {
            result.push_str(marks[tone - 1]);
        } else {
            result.push(*c);
        }
    }
    result
}

fn is_han_bmp(c: char) -> bool {
    let u = c as u32;
    (0x3400..=0x9FFF).contains(&u) || (0xF900..=0xFAFF).contains(&u) || u == 0x3007
}

/// 带数字声调的拼音 → 注音符号（含声调标记）。
fn zhuyin_of_toned(pinyin: &str) -> String {
    let tone_suffix = pinyin.chars().last().is_some_and(|c| c.is_ascii_digit())
        && pinyin.chars().count() > 1
        && pinyin[..pinyin.len() - 1]
            .chars()
            .all(|c| c.is_ascii_alphabetic());
    let (bare, tone) = if tone_suffix {
        let t = pinyin
            .chars()
            .last()
            .and_then(|c| c.to_digit(10))
            .unwrap_or(10);
        (&pinyin[..pinyin.len() - 1], t)
    } else {
        (pinyin, 10)
    };
    let Some(base) = zhuyin().zhuyin_of(bare) else {
        return String::new();
    };
    let mark = match tone {
        2 => "ˊ",
        3 => "ˇ",
        4 => "ˋ",
        5 => "·",
        _ => "",
    };
    format!("{base}{mark}")
}

/// 词组拼音词典（WordPinyin.txt 派生）：按词长降序的键 + 词→音节表。
#[derive(Clone, Debug, Default)]
struct PhrasePinyin {
    keys: Vec<&'static str>,
    values: HashMap<&'static str, Vec<&'static str>>,
}

impl PhrasePinyin {
    fn load() -> Self {
        let mut keys = Vec::new();
        let mut values: HashMap<&'static str, Vec<&'static str>> = HashMap::new();
        for row in pinyin().rows() {
            if values.contains_key(row.word) {
                continue; // 首次出现优先
            }
            values.insert(
                row.word,
                row.pinyin.split('\'').filter(|s| !s.is_empty()).collect(),
            );
            keys.push(row.word);
        }
        // 稳定排序：同长度按键在文件中的顺序。
        keys.sort_by_key(|key| std::cmp::Reverse(key.chars().count()));
        Self { keys, values }
    }

    /// 词的任意长度 ≥2 的子串是否命中词组词典。
    fn contains_phrase(&self, chars: &[char]) -> bool {
        for len in (2..=chars.len()).rev() {
            for start in 0..=chars.len() - len {
                let candidate: String = chars[start..start + len].iter().collect();
                if self.values.contains_key(candidate.as_str()) {
                    return true;
                }
            }
        }
        false
    }

    /// 贪心最长匹配词组注音；被较长词组占用的位置不再参与较短匹配。
    fn greedy(&self, chars: &[char]) -> Vec<Option<String>> {
        let mut pinyins = vec![None; chars.len()];
        let mut matched = vec![false; chars.len()];
        for key in &self.keys {
            let key_chars: Vec<char> = key.chars().collect();
            if key_chars.len() > chars.len() {
                continue;
            }
            for start in 0..=chars.len() - key_chars.len() {
                if chars[start..start + key_chars.len()] != key_chars[..] {
                    continue;
                }
                if matched[start..start + key_chars.len()].iter().any(|m| *m) {
                    continue;
                }
                if let Some(values) = self.values.get(key) {
                    for (i, value) in values.iter().enumerate() {
                        if let Some(slot) = pinyins.get_mut(start + i) {
                            *slot = Some((*value).to_string());
                        }
                        if let Some(slot) = matched.get_mut(start + i) {
                            *slot = true;
                        }
                    }
                }
            }
        }
        pinyins
    }
}

/// 多组候选码的笛卡尔积（按顺序拼接，空组导致无结果）。
fn cartesian_product(groups: &[Vec<String>]) -> Vec<String> {
    let mut result = vec![String::new()];
    for group in groups {
        let mut next = Vec::with_capacity(result.len() * group.len());
        for prefix in &result {
            for item in group {
                next.push(format!("{prefix}{item}"));
            }
        }
        result = next;
    }
    result
}

fn first_char(s: &str) -> Option<char> {
    s.chars().next()
}

fn prefix_chars(s: &str, n: usize) -> Option<String> {
    let chars: Vec<char> = s.chars().collect();
    (chars.len() >= n).then(|| chars[..n].iter().collect())
}

/// 一词一码生成器的统一出口：空结果表示不生成编码。
fn single_code(code: Option<String>) -> WordCode {
    match code {
        Some(code) if !code.is_empty() => WordCode::new(vec![vec![code]]),
        _ => WordCode::default(),
    }
}

// ---------------------------------------------------------------------------
// 内置生成器
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WubiVariant {
    Wubi86,
    Wubi98,
    NewAge,
}

impl WubiVariant {
    fn code_of(self, word: char) -> Option<&'static str> {
        let entry = chinese_code().get(word)?;
        Some(match self {
            Self::Wubi86 => entry.wubi86,
            Self::Wubi98 => entry.wubi98,
            Self::NewAge => entry.wubi_newage,
        })
    }
}

/// 五笔 86/98/新世纪：单字全码，二字词 2+2，三字词 1+1+2，四字及以上前三末一。
fn wubi_code(word: &str, variant: WubiVariant) -> WordCode {
    single_code(wubi_code_string(word, variant))
}

fn wubi_code_string(word: &str, variant: WubiVariant) -> Option<String> {
    let codes: Option<Vec<&'static str>> = word.chars().map(|c| variant.code_of(c)).collect();
    let codes = codes?;
    let n = codes.len();
    match n {
        0 => None,
        1 => Some(codes[0].to_string()),
        2 => Some(format!(
            "{}{}",
            prefix_chars(codes[0], 2)?,
            prefix_chars(codes[1], 2)?
        )),
        3 => Some(format!(
            "{}{}{}",
            first_char(codes[0])?,
            first_char(codes[1])?,
            prefix_chars(codes[2], 2)?
        )),
        _ => Some(format!(
            "{}{}{}{}",
            first_char(codes[0])?,
            first_char(codes[1])?,
            first_char(codes[2])?,
            first_char(codes[n - 1])?
        )),
    }
}

/// 郑码：单字返回全部编码，二字词短码 2+2，三字词 1+2+1，四字及以上前四字首码。
fn zhengma_code(word: &str) -> WordCode {
    let chars: Vec<char> = word.chars().collect();
    if chars.is_empty() {
        return WordCode::default();
    }
    let short: Option<Vec<&'static str>> = chars
        .iter()
        .map(|&c| zhengma().codes_of(c).first().copied())
        .collect();
    let Some(short) = short else {
        return WordCode::default();
    };
    if chars.len() == 1 {
        let codes: Vec<String> = zhengma()
            .codes_of(chars[0])
            .iter()
            .map(|c| (*c).to_string())
            .collect();
        return WordCode::new(vec![codes]);
    }
    let build = || -> Option<String> {
        match short.len() {
            2 => Some(format!("{}{}", short[0], short[1])),
            3 => Some(format!(
                "{}{}{}",
                first_char(short[0])?,
                short[1],
                first_char(short[2])?
            )),
            _ => Some(format!(
                "{}{}{}{}",
                first_char(short[0])?,
                first_char(short[1])?,
                first_char(short[2])?,
                first_char(short[3])?
            )),
        }
    };
    single_code(build())
}

/// 仓颉五代字母对应的一码字。
fn cangjie_one_code(c: char) -> Option<&'static str> {
    match c {
        '日' | '曰' => Some("a"),
        '月' => Some("b"),
        '金' | '八' | '儿' => Some("c"),
        '木' => Some("d"),
        '水' | '又' => Some("e"),
        '火' | '小' => Some("f"),
        '土' | '士' => Some("g"),
        '竹' => Some("h"),
        '戈' | '广' => Some("i"),
        '十' => Some("j"),
        '大' => Some("k"),
        '中' => Some("l"),
        '一' | '厂' | '工' => Some("m"),
        '弓' | '乙' => Some("n"),
        '人' | '入' => Some("o"),
        '心' | '匕' | '七' => Some("p"),
        '手' => Some("q"),
        '口' => Some("r"),
        '尸' => Some("s"),
        '廿' => Some("t"),
        '山' => Some("u"),
        '女' => Some("v"),
        '田' => Some("w"),
        '卜' => Some("y"),
        _ => None,
    }
}

fn split_code_last_char(split_code: &'static str) -> Option<char> {
    split_code.split('\'').next()?.chars().last()
}

fn push_unique(result: &mut Vec<String>, value: String) {
    if !result.contains(&value) {
        result.push(value);
    }
}

fn cangjie_last_code(c: char) -> Vec<String> {
    if let Some(one) = cangjie_one_code(c) {
        return vec![one.to_string()];
    }
    let mut result = Vec::new();
    for entry in cangjie5().entries_of(c) {
        let last = match entry.alt_code {
            Some(split) => split_code_last_char(split),
            None => entry.code.chars().last(),
        };
        if let Some(ch) = last {
            push_unique(&mut result, ch.to_string());
        }
    }
    result
}

fn cangjie_first_code(c: char) -> Vec<String> {
    if let Some(one) = cangjie_one_code(c) {
        return vec![one.to_string()];
    }
    let mut result = Vec::new();
    for entry in cangjie5().entries_of(c) {
        if let Some(ch) = entry.code.chars().next() {
            push_unique(&mut result, ch.to_string());
        }
    }
    result
}

fn cangjie_first_and_last(c: char) -> Vec<String> {
    if let Some(one) = cangjie_one_code(c) {
        return vec![one.to_string()];
    }
    let mut result = Vec::new();
    for entry in cangjie5().entries_of(c) {
        let (Some(first), mut last) = (entry.code.chars().next(), entry.code.chars().last()) else {
            continue;
        };
        if let Some(split) = entry.alt_code {
            let head = split.split('\'').next().unwrap_or("");
            if head.chars().count() > 1 {
                last = head.chars().last();
            }
        }
        if let Some(last) = last {
            push_unique(&mut result, format!("{first}{last}"));
        }
    }
    result
}

fn cangjie_first_second_last(c: char) -> Vec<String> {
    if let Some(one) = cangjie_one_code(c) {
        return vec![one.to_string()];
    }
    let mut result = Vec::new();
    for entry in cangjie5().entries_of(c) {
        let chars: Vec<char> = entry.code.chars().collect();
        if chars.len() == 1 {
            push_unique(&mut result, entry.code.to_string());
            continue;
        }
        let mut code = format!("{}{}", chars[0], chars[1]);
        if chars.len() > 2 {
            let mut last = chars[chars.len() - 1];
            if let Some(split) = entry.alt_code {
                let head = split.split('\'').next().unwrap_or("");
                if head.chars().count() > 2 {
                    last = head.chars().last().unwrap_or(last);
                }
            }
            code.push(last);
        }
        push_unique(&mut result, code);
    }
    result
}

/// 仓颉五代：按字长取各字的首/尾/次码，再对候选码做笛卡尔积。
fn cangjie5_code(word: &str) -> WordCode {
    let chars: Vec<char> = word.chars().collect();
    if chars.is_empty() {
        return WordCode::default();
    }
    if chars
        .iter()
        .any(|&c| cangjie5().entries_of(c).next().is_none())
    {
        return WordCode::default();
    }
    if chars.len() == 1 {
        let codes: Vec<String> = cangjie5()
            .entries_of(chars[0])
            .map(|e| e.code.to_string())
            .collect();
        return WordCode::new(vec![codes]);
    }
    let mut groups: Vec<Vec<String>> = Vec::new();
    match chars.len() {
        2 => {
            groups.push(cangjie_first_and_last(chars[0]));
            groups.push(cangjie_first_second_last(chars[1]));
        }
        3 => {
            groups.push(cangjie_first_and_last(chars[0]));
            let second = cangjie_first_and_last(chars[1]);
            let one_code = second.first().is_some_and(|s| s.chars().count() == 1);
            groups.push(second);
            groups.push(if one_code {
                cangjie_first_and_last(chars[2])
            } else {
                cangjie_last_code(chars[2])
            });
        }
        4 => {
            groups.push(cangjie_first_code(chars[0]));
            groups.push(cangjie_last_code(chars[1]));
            let third = cangjie_first_and_last(chars[2]);
            let one_code = third.first().is_some_and(|s| s.chars().count() == 1);
            groups.push(third);
            groups.push(if one_code {
                cangjie_first_and_last(chars[3])
            } else {
                cangjie_last_code(chars[3])
            });
        }
        _ => {
            let n = chars.len();
            groups.push(cangjie_first_code(chars[0]));
            groups.push(cangjie_last_code(chars[1]));
            groups.push(cangjie_first_code(chars[2]));
            groups.push(cangjie_last_code(chars[n - 2]));
            groups.push(cangjie_last_code(chars[n - 1]));
        }
    }
    let codes = cartesian_product(&groups);
    if codes.is_empty() {
        WordCode::default()
    } else {
        WordCode::new(vec![codes])
    }
}

/// Erbi.txt 的四列（scheme 0..3）依次对应现代二笔/音形（隐形）/超强/青松二笔。
fn erbi_scheme(code_type: CodeType) -> Option<usize> {
    match code_type {
        CodeType::XiandaiErbi => Some(0),
        CodeType::YinxingErbi => Some(1),
        CodeType::ChaoqiangErbi => Some(2),
        CodeType::QingsongErbi => Some(3),
        _ => None,
    }
}

fn erbi_one_char_code(c: char, py: &str, scheme: usize) -> Vec<String> {
    let Some(first) = py.chars().next() else {
        return Vec::new();
    };
    let column = erbi().code_of(c, scheme).or_else(|| erbi().code_of(c, 0));
    let Some(column) = column else {
        return vec![first.to_string()];
    };
    column
        .split(' ')
        .filter(|s| !s.is_empty())
        .filter_map(|form| form.chars().next().map(|ch| format!("{first}{ch}")))
        .collect()
}

/// 二笔：单字拼音首字母 + 形码；现代二笔每字取 2 码，其余按词长取码规则。
fn erbi_code(word: &str, code_type: CodeType) -> WordCode {
    let Some(scheme) = erbi_scheme(code_type) else {
        return WordCode::default();
    };
    let chars: Vec<char> = word.chars().collect();
    if chars.is_empty() {
        return WordCode::default();
    }
    let Some(pinyins) = chars
        .iter()
        .map(|&c| default_pinyin(c))
        .collect::<Option<Vec<_>>>()
    else {
        return WordCode::default();
    };
    let first_letters = |i: usize| pinyins.get(i).and_then(|py| py.chars().next());
    let build = || -> Option<Vec<Vec<String>>> {
        let mut groups: Vec<Vec<String>> = Vec::new();
        if code_type == CodeType::XiandaiErbi {
            for (i, &c) in chars.iter().enumerate() {
                groups.push(erbi_one_char_code(c, &pinyins[i], scheme));
            }
        } else {
            match chars.len() {
                1 => groups.push(erbi_one_char_code(chars[0], &pinyins[0], scheme)),
                2 => {
                    groups.push(erbi_one_char_code(chars[0], &pinyins[0], scheme));
                    groups.push(erbi_one_char_code(chars[1], &pinyins[1], scheme));
                }
                3 => {
                    groups.push(erbi_one_char_code(chars[0], &pinyins[0], scheme));
                    groups.push(vec![first_letters(1)?.to_string()]);
                    groups.push(vec![first_letters(2)?.to_string()]);
                }
                n => groups.push(vec![format!(
                    "{}{}{}{}",
                    first_letters(0)?,
                    first_letters(1)?,
                    first_letters(2)?,
                    first_letters(n - 1)?
                )]),
            }
        }
        Some(groups)
    };
    let Some(groups) = build() else {
        return WordCode::default();
    };
    let codes = cartesian_product(&groups);
    if codes.is_empty() {
        WordCode::default()
    } else {
        WordCode::new(vec![codes])
    }
}

/// 超音：按音节数取码（含声母 Y 的 `;`/`'` 后缀规则）。
fn chaoyin_word_code(pinyins: &[String]) -> Option<String> {
    let table = chaoyin();
    let codes: Option<Vec<&'static str>> = pinyins.iter().map(|p| table.code_of(p)).collect();
    let n = pinyins.len();
    if n == 1 {
        return Some(codes.map(|c| c[0].to_string()).unwrap_or_default());
    }
    let codes = codes?;
    let first = |i: usize| codes.get(i).and_then(|c| c.chars().next());
    let shenmu_y = |i: usize| table.is_shenmu_y(&pinyins[i]);
    let result = match n {
        2 => format!(
            "{}{}{}",
            codes[0],
            codes[1],
            if shenmu_y(1) { ";" } else { "" }
        ),
        3 => format!(
            "{}{}{}{}",
            first(0)?,
            first(1)?,
            codes[2],
            if shenmu_y(2) { "'" } else { ";" }
        ),
        4 => {
            let mut s = format!("{}{}{}", first(0)?, first(1)?, first(2)?);
            if shenmu_y(3) {
                s.push(first(3)?);
                s.push(first(3)?);
            } else {
                s.push_str(codes[3]);
            }
            s
        }
        5 => format!(
            "{}{}{}{}{}",
            first(0)?,
            first(1)?,
            first(2)?,
            first(3)?,
            first(4)?
        ),
        _ => format!(
            "{}{}{}{}{}",
            first(0)?,
            first(1)?,
            first(2)?,
            first(3)?,
            first(n - 1)?
        ),
    };
    Some(result)
}

/// 短语编码：以单字默认拼音为字码，按词长取码（2+2 / 2+1+1 / 1+1+1+1 / 前三末一）。
fn phrase_code(word: &str) -> WordCode {
    single_code(phrase_code_string(word))
}

fn phrase_code_string(word: &str) -> Option<String> {
    let codes: Option<Vec<String>> = word.chars().map(default_pinyin).collect();
    let codes = codes?;
    let take2 = |s: &str| -> String { s.chars().take(2).collect() };
    let first = |s: &str| -> Option<char> { s.chars().next() };
    match codes.len() {
        0 => None,
        1 => Some(codes[0].clone()),
        2 => Some(format!("{}{}", take2(&codes[0]), take2(&codes[1]))),
        3 => Some(format!(
            "{}{}{}",
            take2(&codes[0]),
            first(&codes[1])?,
            first(&codes[2])?
        )),
        4 => Some(format!(
            "{}{}{}{}",
            first(&codes[0])?,
            first(&codes[1])?,
            first(&codes[2])?,
            first(&codes[3])?
        )),
        n => Some(format!(
            "{}{}{}{}",
            first(&codes[0])?,
            first(&codes[1])?,
            first(&codes[2])?,
            first(&codes[n - 1])?
        )),
    }
}

// ---------------------------------------------------------------------------
// 自定义码表与多字词规则
// ---------------------------------------------------------------------------

/// Tab 分隔的汉字→编码映射；同一汉字可有多个编码（按文件顺序）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomCodeMap(HashMap<char, Vec<String>>);

impl CustomCodeMap {
    /// 从 `-c/--code-file` 指定的 UTF-8 文件加载。
    pub fn load(path: &str) -> Result<Self> {
        let content = fs::read_to_string(path)?;
        Self::parse(&content)
    }

    /// 解析码表文本；每行必须恰好是两个 Tab 分隔字段。
    pub fn parse(content: &str) -> Result<Self> {
        let mut map: HashMap<char, Vec<String>> = HashMap::new();
        for raw_line in content.strip_prefix('\u{feff}').unwrap_or(content).lines() {
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            if line.is_empty() {
                continue;
            }
            let columns: Vec<&str> = line.split('\t').collect();
            if columns.len() != 2 {
                return Err(CoreError::CodeGeneration(format!(
                    "无效的自定义编码格式：{line}"
                )));
            }
            let Some(c) = columns[0].chars().next() else {
                return Err(CoreError::CodeGeneration(format!(
                    "无效的自定义编码格式：{line}"
                )));
            };
            map.entry(c).or_default().push(columns[1].to_string());
        }
        Ok(Self(map))
    }

    /// 某汉字的全部编码。
    pub fn get(&self, c: char) -> Option<&Vec<String>> {
        self.0.get(&c)
    }
}

/// 多字词规则：优先 `e{词长}`，否则取最大的 `a{n}`（n ≤ 词长）。
#[derive(Clone, Debug, Default)]
struct MultiWordRules(HashMap<String, String>);

impl MultiWordRules {
    fn parse(format: Option<&str>) -> Self {
        let mut rules = HashMap::new();
        if let Some(format) = format {
            for line in format.replace(',', "\n").lines() {
                let Some((key, value)) = line.split_once('=') else {
                    continue;
                };
                let key = key.strip_prefix("code_").unwrap_or(key);
                rules
                    .entry(key.to_string())
                    .or_insert_with(|| value.to_string());
            }
        }
        Self(rules)
    }

    fn rule_for(&self, len: usize) -> Option<&str> {
        if let Some(rule) = self.0.get(&format!("e{len}")) {
            return Some(rule);
        }
        for i in (1..=len).rev() {
            if let Some(rule) = self.0.get(&format!("a{i}")) {
                return Some(rule.as_str());
            }
        }
        None
    }
}

/// 自定义编码生成：一字一码模式每字一段；一词一码模式按多字词规则拼接。
pub fn generate_custom_code(
    map: &CustomCodeMap,
    format: Option<&str>,
    word: &str,
    one_char_one_code: bool,
) -> WordCode {
    let chars: Vec<char> = word.chars().collect();
    if chars.is_empty() {
        return WordCode::default();
    }
    if one_char_one_code {
        let segments = chars
            .iter()
            .map(|&c| map.get(c).cloned().unwrap_or_default())
            .collect();
        return WordCode::new(segments);
    }
    let rules = MultiWordRules::parse(format);
    let Some(rule) = rules.rule_for(chars.len()) else {
        return WordCode::default();
    };
    let mut result = String::new();
    for token in rule.split('+') {
        let parts: Vec<char> = token.chars().collect();
        if parts.len() < 3 {
            continue;
        }
        let (Some(char_index), Some(code_index)) = (
            parts[1].to_digit(10).map(|v| v as usize),
            parts[2].to_digit(10).map(|v| v as usize),
        ) else {
            continue;
        };
        let c = match parts[0] {
            'p' => char_index
                .checked_sub(1)
                .and_then(|i| chars.get(i))
                .copied(),
            'n' => chars
                .len()
                .checked_sub(char_index)
                .and_then(|i| chars.get(i))
                .copied(),
            _ => continue,
        };
        let Some(c) = c else {
            continue;
        };
        let Some(code) = map.get(c).and_then(|codes| codes.first()) else {
            continue;
        };
        if let Some(index) = code_index.checked_sub(1)
            && let Some(ch) = code.chars().nth(index)
        {
            result.push(ch);
        }
    }
    if result.is_empty() {
        WordCode::default()
    } else {
        WordCode::new(vec![vec![result]])
    }
}

// ---------------------------------------------------------------------------
// 编码后处理
// ---------------------------------------------------------------------------

const CHINESE_DIGITS: [char; 10] = ['零', '一', '二', '三', '四', '五', '六', '七', '八', '九'];

fn is_cjk(c: char) -> bool {
    let u = c as u32;
    (0x3400..=0x4DBF).contains(&u)
        || (0x4E00..=0x9FFF).contains(&u)
        || (0x2E80..=0x2FDF).contains(&u)
        || (0x31C0..=0x31EF).contains(&u)
        || (0x3200..=0x33FF).contains(&u)
        || (0xE000..=0xF8FF).contains(&u)
        || (0xF900..=0xFAFF).contains(&u)
        || (0x1F200..=0x1F2FF).contains(&u)
        || (0x20000..=0x2FA1F).contains(&u)
        || (0x30000..=0x323AF).contains(&u)
        || u == 0x3007
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

/// 非中文、非英文、非数字、非空白的字符视为标点/符号。
fn is_punctuation_or_symbol(c: char) -> bool {
    !is_cjk(c) && !c.is_ascii_alphabetic() && !is_digit(c) && !c.is_whitespace()
}

fn full_width_to_half(s: &str) -> String {
    s.chars()
        .map(|c| {
            let u = c as u32;
            if (0xFF01..=0xFF5E).contains(&u) {
                char::from_u32(u - 0xFEE0).unwrap_or(c)
            } else if c == '\u{3000}' {
                ' '
            } else {
                c
            }
        })
        .collect()
}

fn postprocess_is_noop(options: &CodeGenerationOptions) -> bool {
    options.keep_english_in_code
        && options.keep_number_in_code
        && options.keep_punctuation_in_code
        && !options.prefix_english_with_underscore
        && !options.translate_numbers_to_chinese
        && !options.convert_full_width
}

/// 按选项对已生成编码的词条做后处理（保留/清除英文数字标点、下划线、数字转中文、全角转半角）。
pub fn postprocess_entries(
    options: &CodeGenerationOptions,
    entries: Vec<WordEntry>,
) -> Vec<WordEntry> {
    if postprocess_is_noop(options) {
        return entries;
    }
    entries
        .into_iter()
        .map(|entry| postprocess_one(entry, options))
        .collect()
}

fn postprocess_one(entry: WordEntry, options: &CodeGenerationOptions) -> WordEntry {
    let Some(code) = entry.code.as_ref() else {
        return entry;
    };
    let segments = code.segments();
    if segments.is_empty() {
        return entry;
    }
    let chars: Vec<char> = entry.word.chars().collect();
    // 部分导入格式省略标点/符号的编码，此时标点不占用 segment。
    let skip_punctuation = chars.len() != segments.len()
        && chars
            .iter()
            .filter(|&&c| !is_punctuation_or_symbol(c))
            .count()
            == segments.len();
    let mut new_segments: Vec<Vec<String>> = Vec::with_capacity(segments.len());
    let mut seg_index = 0usize;
    let mut modified = false;
    for c in &chars {
        if seg_index >= segments.len() {
            break;
        }
        if skip_punctuation && is_punctuation_or_symbol(*c) {
            continue;
        }
        let seg = &segments[seg_index];
        let replacement: Option<Vec<String>> = if is_digit(*c) {
            if !options.keep_number_in_code {
                Some(Vec::new())
            } else if options.translate_numbers_to_chinese {
                Some(vec![
                    CHINESE_DIGITS[(*c as u32 - '0' as u32) as usize].to_string(),
                ])
            } else {
                None
            }
        } else if c.is_ascii_alphabetic() {
            if !options.keep_english_in_code {
                Some(Vec::new())
            } else if options.prefix_english_with_underscore && !seg.is_empty() {
                Some(seg.iter().map(|s| format!("_{s}")).collect())
            } else {
                None
            }
        } else if is_punctuation_or_symbol(*c) && !options.keep_punctuation_in_code {
            Some(Vec::new())
        } else if options.convert_full_width && !seg.is_empty() {
            let converted: Vec<String> = seg.iter().map(|s| full_width_to_half(s)).collect();
            (converted != *seg).then_some(converted)
        } else {
            None
        };
        if let Some(replacement) = replacement {
            new_segments.push(replacement);
            modified = true;
        } else {
            new_segments.push(seg.clone());
        }
        seg_index += 1;
    }
    for seg in &segments[seg_index..] {
        new_segments.push(seg.clone());
    }
    if !modified {
        return entry;
    }
    WordEntry {
        code: Some(WordCode::new(new_segments)),
        ..entry
    }
}

/// 编码有效性判定：至少一个非空编码串（供管道 RemoveEmpty 阶段使用）。
pub fn has_valid_code(entry: &WordEntry) -> bool {
    entry
        .code
        .as_ref()
        .is_some_and(|code| code.segments().iter().flatten().any(|s| !s.is_empty()))
}

/// 移除编码生成后为空的词条；管道应在双拼替换之后调用。
pub fn remove_empty_code_entries(entries: Vec<WordEntry>) -> Vec<WordEntry> {
    entries.into_iter().filter(has_valid_code).collect()
}

// ---------------------------------------------------------------------------
// 编码生成服务
// ---------------------------------------------------------------------------

/// 编码生成服务：按目标编码类型分派到内置生成器，并对结果做后处理。
#[derive(Clone, Debug)]
pub struct CodeGenerationService {
    options: CodeGenerationOptions,
    phrase: PhrasePinyin,
    custom: Option<CustomCodeMap>,
}

impl CodeGenerationService {
    /// 由选项装配；`code_file_path` 存在时从文件系统加载自定义码表。
    pub fn new(options: &CodeGenerationOptions) -> Result<Self> {
        let custom = if options.target_code_type == CodeType::UserDefine {
            options
                .code_file_path
                .as_deref()
                .map(CustomCodeMap::load)
                .transpose()?
        } else {
            None
        };
        Ok(Self {
            options: options.clone(),
            phrase: PhrasePinyin::load(),
            custom,
        })
    }

    pub fn is_supported(code_type: CodeType) -> bool {
        is_supported_code_type(code_type)
    }

    pub fn target_code_type(&self) -> CodeType {
        self.options.target_code_type
    }

    /// 按编码类型为词文本生成编码；不支持的类型返回空编码（词条应保留导入编码）。
    pub fn generate_code(&self, word: &str, code_type: CodeType) -> WordCode {
        match code_type {
            CodeType::Pinyin => self.pinyin_code(word),
            CodeType::TerraPinyin => self.terra_pinyin_code(word),
            CodeType::WanxiangPinyin => self.wanxiang_pinyin_code(word),
            CodeType::Zhuyin => self.zhuyin_code(word),
            CodeType::Chaoyin => self.chaoyin_code(word),
            CodeType::Wubi86 => wubi_code(word, WubiVariant::Wubi86),
            CodeType::Wubi98 => wubi_code(word, WubiVariant::Wubi98),
            CodeType::WubiNewAge => wubi_code(word, WubiVariant::NewAge),
            CodeType::Zhengma => zhengma_code(word),
            CodeType::Cangjie5 => cangjie5_code(word),
            CodeType::QingsongErbi
            | CodeType::ChaoqiangErbi
            | CodeType::XiandaiErbi
            | CodeType::YinxingErbi => erbi_code(word, code_type),
            CodeType::Phrase => phrase_code(word),
            CodeType::UserDefine => self.custom.as_ref().map_or_else(WordCode::default, |map| {
                generate_custom_code(map, self.options.multi_code_format.as_deref(), word, false)
            }),
            _ => WordCode::default(),
        }
    }

    /// 生成单条词条编码；已有同类型有效编码时原样保留（导入的拼音/双拼编码不被覆盖）。
    pub fn generate_entry(&self, entry: WordEntry, code_type: CodeType) -> WordEntry {
        if entry.code_type == code_type
            && entry
                .code
                .as_ref()
                .is_some_and(|c| !c.segments().is_empty())
        {
            return entry;
        }
        let code = self.generate_code(&entry.word, code_type);
        WordEntry {
            code: Some(code),
            code_type,
            ..entry
        }
    }

    /// 批量生成 + 后处理；NoCode、无生成器类型与缺少码表的 UserDefine 保留导入编码。
    /// 不做空编码移除，由管道在双拼阶段之后调用 [`remove_empty_code_entries`]。
    pub fn generate_entries(&self, entries: Vec<WordEntry>) -> Vec<WordEntry> {
        let target = self.options.target_code_type;
        if target == CodeType::NoCode || !Self::is_supported(target) {
            return entries;
        }
        if target == CodeType::UserDefine && self.custom.is_none() {
            return entries;
        }
        let generated: Vec<WordEntry> = entries
            .into_iter()
            .map(|entry| self.generate_entry(entry, target))
            .collect();
        postprocess_entries(&self.options, generated)
    }

    // -- 拼音系生成器 -------------------------------------------------------

    fn pinyin_code(&self, word: &str) -> WordCode {
        let chars: Vec<char> = word.chars().collect();
        if chars.is_empty() {
            return WordCode::default();
        }
        let phrase = self
            .phrase
            .contains_phrase(&chars)
            .then(|| self.phrase.greedy(&chars));
        let segments: Vec<Vec<String>> = chars
            .iter()
            .enumerate()
            .map(|(i, &c)| {
                let py = phrase
                    .as_ref()
                    .and_then(|p| p.get(i).cloned().flatten())
                    .or_else(|| default_pinyin(c))
                    .unwrap_or_default();
                vec![py]
            })
            .collect();
        WordCode::new(segments)
    }

    fn terra_pinyin_code(&self, word: &str) -> WordCode {
        let bare = self.pinyin_code(word);
        let segments: Vec<Vec<String>> = word
            .chars()
            .enumerate()
            .map(|(i, c)| {
                let py = bare.segments().get(i).and_then(|seg| seg.first());
                vec![py.map_or_else(String::new, |p| add_tone(c, p))]
            })
            .collect();
        WordCode::new(segments)
    }

    fn wanxiang_pinyin_code(&self, word: &str) -> WordCode {
        let bare = self.pinyin_code(word);
        let segments: Vec<Vec<String>> = word
            .chars()
            .enumerate()
            .map(|(i, c)| {
                let py = bare
                    .segments()
                    .get(i)
                    .and_then(|seg| seg.first())
                    .cloned()
                    .unwrap_or_default();
                let py = if !py.is_empty() && is_han_bmp(c) {
                    to_tone_marked(&add_tone(c, &py))
                } else {
                    py
                };
                vec![py]
            })
            .collect();
        WordCode::new(segments)
    }

    fn zhuyin_code(&self, word: &str) -> WordCode {
        let terra = self.terra_pinyin_code(word);
        let segments: Vec<Vec<String>> = terra
            .segments()
            .iter()
            .map(|seg| {
                let py = seg.first().map(String::as_str).unwrap_or("");
                vec![if py.is_empty() {
                    String::new()
                } else {
                    zhuyin_of_toned(py)
                }]
            })
            .collect();
        WordCode::new(segments)
    }

    fn chaoyin_code(&self, word: &str) -> WordCode {
        let bare = self.pinyin_code(word);
        let pinyins: Vec<String> = bare
            .segments()
            .iter()
            .filter_map(|seg| seg.first())
            .filter(|py| !py.is_empty())
            .cloned()
            .collect();
        if pinyins.is_empty() {
            return WordCode::default();
        }
        chaoyin_word_code(&pinyins)
            .filter(|code| !code.is_empty())
            .map(|code| WordCode::new(vec![vec![code]]))
            .unwrap_or_default()
    }
}
