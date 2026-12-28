// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 编译内嵌的只读码表与简繁映射（`include_str!` + `OnceLock`，无全局可变状态）。
//!
//! 10 份数据资产在编译期嵌入二进制，运行时不读取任何外部文件、不访问网络。
//! 每张表由 `OnceLock::get_or_init` 惰性构建一次，构建完成后只暴露 `&'static` 只读查询；
//! 表内字符串均为指向内嵌文本的 `&'static str` 切片，不复制数据文件。
//!
//! 各表 API 形状按 `data/codetables/` 实际文件格式设计：
//! - `WordPinyin.txt`：`'py'py <词>`，空格分隔 → [`PinyinTable`]
//! - `Shuangpin.txt`：表头「全拼」+ 9 个方案名，每列一套音节映射 → [`ShuangpinTable`]
//! - `Zhuyin.txt`：`注音\t拼音` → [`ZhuyinTable`]
//! - `ChaoyinCodeMapping.txt`：`拼音\t超音码\t是否声母Y` → [`ChaoyinTable`]
//! - `ChineseCode.txt`：`U+码位\t字\t五笔86\t五笔98\t新世纪\t拼音\t字频` → [`ChineseCodeTable`]
//! - `Cangjie5.txt`：`字\t主码[\t次码]` → [`Cangjie5Table`]
//! - `Zhengma.txt`：`字\t6 列编码（可空）` → [`ZhengmaTable`]
//! - `Erbi.txt`：`字\t4 套二笔方案编码（可空）` → [`ErbiTable`]
//! - `S2T.txt` / `T2S.txt`：`字\t映射字` → [`CharMap`]

#![allow(dead_code)] // 由 lib.rs 统一接线；此处仅通过 #[path] 引入测试

use std::collections::HashMap;
use std::sync::OnceLock;

const WORD_PINYIN: &str = include_str!("../../../data/codetables/WordPinyin.txt");
const SHUANGPIN: &str = include_str!("../../../data/codetables/Shuangpin.txt");
const ZHUYIN: &str = include_str!("../../../data/codetables/Zhuyin.txt");
const CHAOYIN: &str = include_str!("../../../data/codetables/ChaoyinCodeMapping.txt");
const CHINESE_CODE: &str = include_str!("../../../data/codetables/ChineseCode.txt");
const CANGJIE5: &str = include_str!("../../../data/codetables/Cangjie5.txt");
const ZHENGMA: &str = include_str!("../../../data/codetables/Zhengma.txt");
const ERBI: &str = include_str!("../../../data/codetables/Erbi.txt");
const S2T: &str = include_str!("../../../data/codetables/S2T.txt");
const T2S: &str = include_str!("../../../data/codetables/T2S.txt");

/// 去掉 UTF-8 BOM 与 CR，跳过空行；返回的切片仍指向编译期内嵌文本。
fn data_lines(raw: &'static str) -> impl Iterator<Item = &'static str> {
    raw.strip_prefix('\u{feff}')
        .unwrap_or(raw)
        .lines()
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .filter(|line| !line.is_empty())
}

// ---------------------------------------------------------------------------
// WordPinyin.txt：词组拼音
// ---------------------------------------------------------------------------

/// `'jiao'gai 校改` 形式的原始行。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinyinRow {
    /// 带 `'` 分隔的拼音串，如 `'jiao'gai`。
    pub pinyin: &'static str,
    /// 对应的词，如 `校改`。
    pub word: &'static str,
}

/// 词组拼音只读表。
#[derive(Debug)]
pub struct PinyinTable {
    rows: Vec<PinyinRow>,
    by_word: HashMap<&'static str, usize>,
}

impl PinyinTable {
    /// 原始行数。
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// 按文件顺序的全部行。
    pub fn rows(&self) -> &[PinyinRow] {
        &self.rows
    }

    /// 原样拼音串（首次出现优先，与数据文件的 `TryAdd` 语义一致）。
    pub fn raw_pinyin_of(&self, word: &str) -> Option<&'static str> {
        self.by_word.get(word).map(|&i| self.rows[i].pinyin)
    }

    /// 按 `'` 拆分的音节列表，如 `校改` → `["jiao", "gai"]`。
    pub fn pinyin_of(&self, word: &str) -> Option<Vec<&'static str>> {
        self.raw_pinyin_of(word)
            .map(|py| py.split('\'').filter(|s| !s.is_empty()).collect())
    }
}

static PINYIN: OnceLock<PinyinTable> = OnceLock::new();

/// 词组拼音表（WordPinyin.txt）。
pub fn pinyin() -> &'static PinyinTable {
    PINYIN.get_or_init(|| {
        let mut rows = Vec::new();
        let mut by_word = HashMap::new();
        for line in data_lines(WORD_PINYIN) {
            let mut parts = line.split(' ');
            let pinyin = match parts.next() {
                Some(p) => p,
                None => continue,
            };
            let word = match parts.next() {
                Some(w) if !w.is_empty() => w,
                _ => continue,
            };
            let idx = rows.len();
            rows.push(PinyinRow { pinyin, word });
            by_word.entry(word).or_insert(idx);
        }
        PinyinTable { rows, by_word }
    })
}

// ---------------------------------------------------------------------------
// Shuangpin.txt：9 种双拼方案
// ---------------------------------------------------------------------------

/// 双拼方案映射只读表：表头第 2 列起为方案名，数据行第 1 列为全拼音节。
#[derive(Debug)]
pub struct ShuangpinTable {
    schemes: Vec<&'static str>,
    syllables: Vec<&'static str>,
    mappings: Vec<HashMap<&'static str, &'static str>>,
}

impl ShuangpinTable {
    /// 全拼音节数（数据行数，不含表头）。
    pub fn len(&self) -> usize {
        self.syllables.len()
    }

    pub fn is_empty(&self) -> bool {
        self.syllables.is_empty()
    }

    /// 方案名，顺序与表头一致（不含「全拼」）。
    pub fn schemes(&self) -> &[&'static str] {
        &self.schemes
    }

    /// 全拼音节，按文件顺序。
    pub fn syllables(&self) -> &[&'static str] {
        &self.syllables
    }

    /// 某方案的 `音节 → 双拼码` 只读映射。
    pub fn mapping(&self, scheme: &str) -> Option<&HashMap<&'static str, &'static str>> {
        self.schemes
            .iter()
            .position(|&s| s == scheme)
            .map(|i| &self.mappings[i])
    }

    /// 某方案下某音节的双拼码。
    pub fn code(&self, scheme: &str, syllable: &str) -> Option<&'static str> {
        self.mapping(scheme)?.get(syllable).copied()
    }
}

static SHUANGPIN_TABLE: OnceLock<ShuangpinTable> = OnceLock::new();

/// 双拼方案表（Shuangpin.txt）。
pub fn shuangpin() -> &'static ShuangpinTable {
    SHUANGPIN_TABLE.get_or_init(|| {
        let mut lines = data_lines(SHUANGPIN);
        let header: Vec<&'static str> = match lines.next() {
            Some(h) => h.split('\t').collect(),
            None => Vec::new(),
        };
        // 第 1 列是「全拼」，其余每列为一个方案。
        let schemes: Vec<&'static str> = header.iter().skip(1).copied().collect();
        let mut mappings: Vec<HashMap<&'static str, &'static str>> =
            schemes.iter().map(|_| HashMap::new()).collect();
        let mut syllables = Vec::new();

        for line in lines {
            let columns: Vec<&'static str> = line.split('\t').collect();
            if columns.len() < header.len() {
                continue; // 残缺行跳过，避免取到越界列
            }
            let syllable = columns[0];
            syllables.push(syllable);
            for (i, mapping) in mappings.iter_mut().enumerate() {
                mapping.insert(syllable, columns[i + 1]);
            }
        }
        ShuangpinTable {
            schemes,
            syllables,
            mappings,
        }
    })
}

// ---------------------------------------------------------------------------
// Zhuyin.txt：注音 ↔ 拼音
// ---------------------------------------------------------------------------

/// 注音符号双向只读表。
#[derive(Debug)]
pub struct ZhuyinTable {
    rows: Vec<(&'static str, &'static str)>,
    zhuyin_of_pinyin: HashMap<&'static str, &'static str>,
    pinyin_of_zhuyin: HashMap<&'static str, &'static str>,
}

impl ZhuyinTable {
    /// 原始行数。
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// 按文件顺序的 `(注音, 拼音)` 行。
    pub fn rows(&self) -> &[(&'static str, &'static str)] {
        &self.rows
    }

    /// 拼音 → 注音（重复拼音取首次出现）。
    pub fn zhuyin_of(&self, pinyin: &str) -> Option<&'static str> {
        self.zhuyin_of_pinyin.get(pinyin).copied()
    }

    /// 注音 → 拼音（重复注音取首次出现）。
    pub fn pinyin_of(&self, zhuyin: &str) -> Option<&'static str> {
        self.pinyin_of_zhuyin.get(zhuyin).copied()
    }
}

static ZHUYIN_TABLE: OnceLock<ZhuyinTable> = OnceLock::new();

/// 注音符号表（Zhuyin.txt）。
pub fn zhuyin() -> &'static ZhuyinTable {
    ZHUYIN_TABLE.get_or_init(|| {
        let mut rows = Vec::new();
        let mut zhuyin_of_pinyin = HashMap::new();
        let mut pinyin_of_zhuyin = HashMap::new();
        for line in data_lines(ZHUYIN) {
            let columns: Vec<&'static str> = line.split('\t').collect();
            if columns.len() < 2 {
                continue;
            }
            let (zhuyin, pinyin) = (columns[0], columns[1]);
            rows.push((zhuyin, pinyin));
            zhuyin_of_pinyin.entry(pinyin).or_insert(zhuyin);
            pinyin_of_zhuyin.entry(zhuyin).or_insert(pinyin);
        }
        ZhuyinTable {
            rows,
            zhuyin_of_pinyin,
            pinyin_of_zhuyin,
        }
    })
}

// ---------------------------------------------------------------------------
// ChaoyinCodeMapping.txt：超音码
// ---------------------------------------------------------------------------

/// `拼音\t超音码\t是否声母Y标记` 行。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChaoyinEntry {
    pub pinyin: &'static str,
    pub code: &'static str,
    /// 第 3 列为 `Y` 时表示声母 Y 标记。
    pub shenmu_y: bool,
}

/// 超音码映射只读表。
#[derive(Debug)]
pub struct ChaoyinTable {
    rows: Vec<ChaoyinEntry>,
    by_pinyin: HashMap<&'static str, usize>,
}

impl ChaoyinTable {
    /// 原始行数。
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// 按文件顺序的全部行。
    pub fn rows(&self) -> &[ChaoyinEntry] {
        &self.rows
    }

    /// 拼音 → 超音码。
    pub fn code_of(&self, pinyin: &str) -> Option<&'static str> {
        self.by_pinyin.get(pinyin).map(|&i| self.rows[i].code)
    }

    /// 该拼音是否带声母 Y 标记。
    pub fn is_shenmu_y(&self, pinyin: &str) -> bool {
        self.by_pinyin
            .get(pinyin)
            .is_some_and(|&i| self.rows[i].shenmu_y)
    }

    /// 带声母 Y 标记的拼音数。
    pub fn shenmu_y_count(&self) -> usize {
        self.rows.iter().filter(|e| e.shenmu_y).count()
    }
}

static CHAOYIN_TABLE: OnceLock<ChaoyinTable> = OnceLock::new();

/// 超音码映射表（ChaoyinCodeMapping.txt）。
pub fn chaoyin() -> &'static ChaoyinTable {
    CHAOYIN_TABLE.get_or_init(|| {
        let mut rows = Vec::new();
        let mut by_pinyin = HashMap::new();
        for line in data_lines(CHAOYIN) {
            let columns: Vec<&'static str> = line.split('\t').collect();
            if columns.len() < 2 {
                continue;
            }
            let idx = rows.len();
            rows.push(ChaoyinEntry {
                pinyin: columns[0],
                code: columns[1],
                shenmu_y: columns.get(2) == Some(&"Y"),
            });
            by_pinyin.insert(columns[0], idx);
        }
        ChaoyinTable { rows, by_pinyin }
    })
}

// ---------------------------------------------------------------------------
// ChineseCode.txt：汉字编码信息（五笔 86/98/新世纪、拼音、字频）
// ---------------------------------------------------------------------------

/// `U+码位\t字\t五笔86\t五笔98\t新世纪\t拼音\t字频` 行。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChineseCodeEntry {
    /// 形如 `U+4E00` 的码位。
    pub code: &'static str,
    pub word: char,
    pub wubi86: &'static str,
    pub wubi98: &'static str,
    pub wubi_newage: &'static str,
    /// 逗号分隔的带声调拼音，如 `qie3,ju1`；可为空。
    pub pinyins: &'static str,
    pub freq: f64,
}

/// 汉字编码信息只读表。
#[derive(Debug)]
pub struct ChineseCodeTable {
    rows: Vec<ChineseCodeEntry>,
    by_word: HashMap<char, usize>,
}

impl ChineseCodeTable {
    /// 原始行数。
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// 按文件顺序的全部行。
    pub fn rows(&self) -> &[ChineseCodeEntry] {
        &self.rows
    }

    /// 按汉字查询（重复字取最后一行，与数据文件覆盖语义一致）。
    pub fn get(&self, word: char) -> Option<&ChineseCodeEntry> {
        self.by_word.get(&word).map(|&i| &self.rows[i])
    }
}

static CHINESE_CODE_TABLE: OnceLock<ChineseCodeTable> = OnceLock::new();

/// 汉字编码信息表（ChineseCode.txt）。
pub fn chinese_code() -> &'static ChineseCodeTable {
    CHINESE_CODE_TABLE.get_or_init(|| {
        let mut rows = Vec::new();
        let mut by_word = HashMap::new();
        for line in data_lines(CHINESE_CODE) {
            let c: Vec<&'static str> = line.split('\t').collect();
            if c.len() < 7 {
                continue;
            }
            let word = match c[1].chars().next() {
                Some(w) => w,
                None => continue,
            };
            let freq = c[6]
                .parse::<f64>()
                .expect("ChineseCode.txt 字频字段应为合法数值");
            let idx = rows.len();
            rows.push(ChineseCodeEntry {
                code: c[0],
                word,
                wubi86: c[2],
                wubi98: c[3],
                wubi_newage: c[4],
                pinyins: c[5],
                freq,
            });
            by_word.insert(word, idx);
        }
        ChineseCodeTable { rows, by_word }
    })
}

// ---------------------------------------------------------------------------
// Cangjie5.txt：仓颉五代
// ---------------------------------------------------------------------------

/// `字\t主码[\t次码]` 行，同一字可有多行。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CangjieEntry {
    pub word: char,
    pub code: &'static str,
    pub alt_code: Option<&'static str>,
}

/// 仓颉五代编码只读表。
#[derive(Debug)]
pub struct Cangjie5Table {
    rows: Vec<CangjieEntry>,
    by_word: HashMap<char, Vec<usize>>,
}

impl Cangjie5Table {
    /// 原始行数。
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// 按文件顺序的全部行。
    pub fn rows(&self) -> &[CangjieEntry] {
        &self.rows
    }

    /// 某字的全部编码行（按文件顺序）。
    pub fn entries_of(&self, word: char) -> impl Iterator<Item = &CangjieEntry> + '_ {
        self.by_word
            .get(&word)
            .into_iter()
            .flatten()
            .map(|&i| &self.rows[i])
    }

    /// 某字的全部编码（主码优先，含可选次码）。
    pub fn codes_of(&self, word: char) -> Vec<&'static str> {
        self.entries_of(word)
            .flat_map(|e| std::iter::once(e.code).chain(e.alt_code))
            .collect()
    }
}

static CANGJIE5_TABLE: OnceLock<Cangjie5Table> = OnceLock::new();

/// 仓颉五代编码表（Cangjie5.txt）。
pub fn cangjie5() -> &'static Cangjie5Table {
    CANGJIE5_TABLE.get_or_init(|| {
        let mut rows = Vec::new();
        let mut by_word: HashMap<char, Vec<usize>> = HashMap::new();
        for line in data_lines(CANGJIE5) {
            let c: Vec<&'static str> = line.split('\t').collect();
            let word = match c.first().and_then(|s| s.chars().next()) {
                Some(w) => w,
                None => continue,
            };
            if c.len() < 2 {
                continue;
            }
            let idx = rows.len();
            rows.push(CangjieEntry {
                word,
                code: c[1],
                alt_code: c.get(2).copied().filter(|s| !s.is_empty()),
            });
            by_word.entry(word).or_default().push(idx);
        }
        Cangjie5Table { rows, by_word }
    })
}

// ---------------------------------------------------------------------------
// Zhengma.txt：郑码
// ---------------------------------------------------------------------------

/// `字\t6 列编码` 行，编码已 trim，仅保留非空项。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZhengmaEntry {
    pub word: char,
    pub codes: Vec<&'static str>,
}

/// 郑码编码只读表；源文件 3 行无字空行（仅制表符）按数据语义跳过。
#[derive(Debug)]
pub struct ZhengmaTable {
    rows: Vec<ZhengmaEntry>,
    by_word: HashMap<char, usize>,
}

impl ZhengmaTable {
    /// 原始行数。
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// 按文件顺序的全部行。
    pub fn rows(&self) -> &[ZhengmaEntry] {
        &self.rows
    }

    /// 按汉字查询（重复字取最后一行，与数据文件覆盖语义一致）。
    pub fn get(&self, word: char) -> Option<&ZhengmaEntry> {
        self.by_word.get(&word).map(|&i| &self.rows[i])
    }

    /// 某字的非空编码列表（按列顺序）；无该字时为空切片。
    pub fn codes_of(&self, word: char) -> &[&'static str] {
        self.get(word).map(|e| e.codes.as_slice()).unwrap_or(&[])
    }
}

static ZHENGMA_TABLE: OnceLock<ZhengmaTable> = OnceLock::new();

/// 郑码编码表（Zhengma.txt）。
pub fn zhengma() -> &'static ZhengmaTable {
    ZHENGMA_TABLE.get_or_init(|| {
        let mut rows = Vec::new();
        let mut by_word = HashMap::new();
        for line in data_lines(ZHENGMA) {
            let c: Vec<&'static str> = line.split('\t').collect();
            let word = match c.first().and_then(|s| s.chars().next()) {
                Some(w) => w,
                None => continue,
            };
            let codes = c
                .iter()
                .skip(1)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            let idx = rows.len();
            rows.push(ZhengmaEntry { word, codes });
            by_word.insert(word, idx);
        }
        ZhengmaTable { rows, by_word }
    })
}

// ---------------------------------------------------------------------------
// Erbi.txt：四种二笔方案
// ---------------------------------------------------------------------------

/// `Erbi.txt` 的编码列数（青松/超强/现代/隐形），空列表示该方案无编码。
pub const ERBI_SCHEME_COUNT: usize = 4;

/// `字\t4 套二笔编码` 行；编码已 trim，空串表示该方案无编码。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErbiEntry {
    pub word: char,
    pub codes: [&'static str; ERBI_SCHEME_COUNT],
}

/// 二笔编码只读表。
#[derive(Debug)]
pub struct ErbiTable {
    rows: Vec<ErbiEntry>,
    by_word: HashMap<char, usize>,
}

impl ErbiTable {
    /// 原始行数。
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// 按文件顺序的全部行。
    pub fn rows(&self) -> &[ErbiEntry] {
        &self.rows
    }

    pub fn get(&self, word: char) -> Option<&ErbiEntry> {
        self.by_word.get(&word).map(|&i| &self.rows[i])
    }

    /// 某字在指定方案列（0..4）的编码；列为空时返回 `None`。
    pub fn code_of(&self, word: char, scheme: usize) -> Option<&'static str> {
        let code = self.get(word)?.codes.get(scheme).copied()?;
        (!code.is_empty()).then_some(code)
    }
}

static ERBI_TABLE: OnceLock<ErbiTable> = OnceLock::new();

/// 二笔编码表（Erbi.txt）。
pub fn erbi() -> &'static ErbiTable {
    ERBI_TABLE.get_or_init(|| {
        let mut rows = Vec::new();
        let mut by_word = HashMap::new();
        for line in data_lines(ERBI) {
            let c: Vec<&'static str> = line.split('\t').collect();
            let word = match c.first().and_then(|s| s.chars().next()) {
                Some(w) => w,
                None => continue,
            };
            let mut codes = [""; ERBI_SCHEME_COUNT];
            for (i, slot) in codes.iter_mut().enumerate() {
                if let Some(s) = c.get(i + 1) {
                    *slot = s.trim();
                }
            }
            let idx = rows.len();
            rows.push(ErbiEntry { word, codes });
            by_word.insert(word, idx);
        }
        ErbiTable { rows, by_word }
    })
}

// ---------------------------------------------------------------------------
// S2T.txt / T2S.txt：单字简繁映射
// ---------------------------------------------------------------------------

/// `字\t映射字` 形式的单字映射只读表（映射目标保留为字符串，兼容一对多映射）。
#[derive(Debug)]
pub struct CharMap {
    rows: Vec<(char, &'static str)>,
    by_char: HashMap<char, &'static str>,
}

impl CharMap {
    /// 原始行数。
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// 按文件顺序的 `(源字, 目标字串)` 行。
    pub fn rows(&self) -> &[(char, &'static str)] {
        &self.rows
    }

    /// 源字 → 目标字串。
    pub fn get(&self, word: char) -> Option<&'static str> {
        self.by_char.get(&word).copied()
    }
}

fn load_char_map(raw: &'static str) -> CharMap {
    let mut rows = Vec::new();
    let mut by_char = HashMap::new();
    for line in data_lines(raw) {
        let c: Vec<&'static str> = line.split('\t').collect();
        let source = match c.first().and_then(|s| s.chars().next()) {
            Some(w) => w,
            None => continue,
        };
        let target = c.get(1).copied().unwrap_or("");
        rows.push((source, target));
        by_char.insert(source, target);
    }
    CharMap { rows, by_char }
}

static S2T_MAP: OnceLock<CharMap> = OnceLock::new();
static T2S_MAP: OnceLock<CharMap> = OnceLock::new();

/// 简→繁映射（S2T.txt）。
pub fn s2t() -> &'static CharMap {
    S2T_MAP.get_or_init(|| load_char_map(S2T))
}

/// 繁→简映射（T2S.txt）。
pub fn t2s() -> &'static CharMap {
    T2S_MAP.get_or_init(|| load_char_map(T2S))
}
