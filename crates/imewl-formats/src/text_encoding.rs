// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 文本格式共用的字符编码检测与编解码。
//!
//! 检测顺序（format-support 规格「文本格式导入导出与字符编码」）：
//! 1. BOM / UTF 合法性：`EF BB BF` → UTF-8、`FF FE` → UTF-16LE、`FE FF` → UTF-16BE；
//!    无 BOM 时先按既有判定规则识别 UTF-16（零字节分布），再验证 UTF-8 合法性。
//! 2. 既有判定规则仍无法确定时交给 `chardetng`，其猜测映射到本模块支持的编码；
//!    猜测为其他 Latin/日文系编码时按中文输入法词库惯例回退 GB18030。
//!
//! 导入支持 UTF-8（含/不含 BOM）、UTF-16LE/BE、GBK/GB2312/GB18030、Big5；
//! 导出由各格式显式声明的默认编码与 BOM 决定，可用 `encoding_name` 覆盖。

use encoding_rs::{BIG5, GB18030, GBK, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};
use imewl_core::error::{CoreError, Result};

const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];
const UTF16LE_BOM: &[u8] = &[0xFF, 0xFE];
const UTF16BE_BOM: &[u8] = &[0xFE, 0xFF];

/// 文本编码及其 BOM 策略。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextEncoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16LeBom,
    Utf16Be,
    Utf16BeBom,
    Gbk,
    Gb2312,
    Gb18030,
    Big5,
    Ascii,
}

impl TextEncoding {
    /// 稳定编码名，供错误信息与显式编码名比较。
    pub const fn name(self) -> &'static str {
        match self {
            TextEncoding::Utf8 | TextEncoding::Utf8Bom => "UTF-8",
            TextEncoding::Utf16Le | TextEncoding::Utf16LeBom => "UTF-16LE",
            TextEncoding::Utf16Be | TextEncoding::Utf16BeBom => "UTF-16BE",
            TextEncoding::Gbk => "GBK",
            TextEncoding::Gb2312 => "GB2312",
            TextEncoding::Gb18030 => "GB18030",
            TextEncoding::Big5 => "Big5",
            TextEncoding::Ascii => "ASCII",
        }
    }

    pub const fn has_bom(self) -> bool {
        matches!(
            self,
            TextEncoding::Utf8Bom | TextEncoding::Utf16LeBom | TextEncoding::Utf16BeBom
        )
    }

    const fn bom(self) -> &'static [u8] {
        match self {
            TextEncoding::Utf8Bom => UTF8_BOM,
            TextEncoding::Utf16LeBom => UTF16LE_BOM,
            TextEncoding::Utf16BeBom => UTF16BE_BOM,
            _ => &[],
        }
    }

    const fn codec(self) -> &'static encoding_rs::Encoding {
        match self {
            TextEncoding::Utf8 | TextEncoding::Utf8Bom => UTF_8,
            TextEncoding::Utf16Le | TextEncoding::Utf16LeBom => UTF_16LE,
            TextEncoding::Utf16Be | TextEncoding::Utf16BeBom => UTF_16BE,
            // GB2312 是 GBK 的子集，GBK 解码器覆盖二者。
            TextEncoding::Gbk | TextEncoding::Gb2312 => GBK,
            TextEncoding::Gb18030 => GB18030,
            TextEncoding::Big5 => BIG5,
            TextEncoding::Ascii => WINDOWS_1252,
        }
    }

    /// 解码完整字节；自动剥除任意 UTF BOM（含与声明编码不一致的 BOM）。
    pub fn decode(self, input: &[u8]) -> String {
        let body = strip_bom(input);
        let (text, _, _) = self.codec().decode(body);
        text.into_owned()
    }

    /// 编码文本并写出声明的 BOM；不可映射字符按 encoding_rs 的数字字符引用处理。
    ///
    /// UTF-16 需手写码元序列化：encoding_rs 的 `Encoding::encode`/`new_encoder`
    /// 对 UTF-16LE/BE 返回 UTF-8 字节，不产出 UTF-16 码元。
    pub fn encode(self, text: &str) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(self.bom());
        match self {
            TextEncoding::Utf16Le | TextEncoding::Utf16LeBom => {
                for unit in text.encode_utf16() {
                    out.extend_from_slice(&unit.to_le_bytes());
                }
            }
            TextEncoding::Utf16Be | TextEncoding::Utf16BeBom => {
                for unit in text.encode_utf16() {
                    out.extend_from_slice(&unit.to_be_bytes());
                }
            }
            _ => {
                let (encoded, _, _) = self.codec().encode(text);
                out.extend_from_slice(&encoded);
            }
        }
        out
    }
}

fn strip_bom(input: &[u8]) -> &[u8] {
    for bom in [UTF8_BOM, UTF16LE_BOM, UTF16BE_BOM] {
        if input.starts_with(bom) {
            return &input[bom.len()..];
        }
    }
    input
}

/// 按名称解析编码（大小写、`-`/`_`/空格不敏感）；`None` 表示未知名称。
pub fn resolve(name: &str) -> Option<TextEncoding> {
    let normalized: String = name
        .chars()
        .filter(|c| !matches!(c, '-' | '_' | ' '))
        .flat_map(char::to_uppercase)
        .collect();
    match normalized.as_str() {
        "UTF8" | "UTF8N" | "UTF8NOBOM" => Some(TextEncoding::Utf8),
        "UTF8BOM" | "UTF8SIG" => Some(TextEncoding::Utf8Bom),
        "UTF16LE" | "UNICODE" | "UTF16LENOBOM" => Some(TextEncoding::Utf16Le),
        "UTF16" | "UTF16LEBOM" | "UNICODEBOM" => Some(TextEncoding::Utf16LeBom),
        "UTF16BE" | "UTF16BENOBOM" => Some(TextEncoding::Utf16Be),
        "UTF16BEBOM" | "BIGENDIANUNICODE" => Some(TextEncoding::Utf16BeBom),
        "GBK" | "CP936" | "GB2312BOM" => Some(TextEncoding::Gbk),
        "GB2312" => Some(TextEncoding::Gb2312),
        "GB18030" | "CP54936" => Some(TextEncoding::Gb18030),
        "BIG5" | "BIG5HKSCS" | "CP950" => Some(TextEncoding::Big5),
        "ASCII" | "USASCII" => Some(TextEncoding::Ascii),
        _ => None,
    }
}

/// 无 BOM 的 UTF-16 判定：ASCII 字符在 LE 下高位为 0（奇数位），BE 下低位为 0（偶数位）。
fn utf16_without_bom(input: &[u8]) -> Option<TextEncoding> {
    if input.len() < 4 || !input.len().is_multiple_of(2) {
        return None;
    }
    let pairs = input.len() / 2;
    let mut odd_zero = 0usize;
    let mut even_zero = 0usize;
    for pair in input.as_chunks::<2>().0 {
        if pair[0] == 0 {
            even_zero += 1;
        }
        if pair[1] == 0 {
            odd_zero += 1;
        }
    }
    // 至少两个零字节且占比足够；对侧零字节不超过两成，避免误判含 NUL 的 UTF-8，同时容忍少量低字节为 0 的汉字。
    if odd_zero >= 2 && odd_zero * 4 >= pairs && even_zero * 5 <= pairs {
        return Some(TextEncoding::Utf16Le);
    }
    if even_zero >= 2 && even_zero * 4 >= pairs && odd_zero * 5 <= pairs {
        return Some(TextEncoding::Utf16Be);
    }
    None
}

/// 自动检测输入编码。
pub fn detect(input: &[u8]) -> TextEncoding {
    if input.starts_with(UTF8_BOM) {
        return TextEncoding::Utf8Bom;
    }
    if input.starts_with(UTF16LE_BOM) {
        return TextEncoding::Utf16LeBom;
    }
    if input.starts_with(UTF16BE_BOM) {
        return TextEncoding::Utf16BeBom;
    }
    if let Some(enc) = utf16_without_bom(input) {
        return enc;
    }
    if std::str::from_utf8(input).is_ok() {
        return TextEncoding::Utf8;
    }

    let mut detector = chardetng::EncodingDetector::new();
    detector.feed(input, true);
    let guess = detector.guess(None, true);
    if guess == GBK || guess == GB18030 {
        return TextEncoding::Gb18030;
    }
    if guess == BIG5 {
        return TextEncoding::Big5;
    }
    if guess == UTF_8 {
        return TextEncoding::Utf8;
    }
    if guess == UTF_16LE {
        return TextEncoding::Utf16Le;
    }
    if guess == UTF_16BE {
        return TextEncoding::Utf16Be;
    }
    // 中文输入法词库：其他猜测（Latin/日文系）按 GB18030 兜底。
    TextEncoding::Gb18030
}

/// 解码文本；`encoding_name` 为显式编码名，`None` 表示自动检测。
pub fn decode(input: &[u8], encoding_name: Option<&str>) -> Result<String> {
    let (text, _) = decode_with_encoding(input, encoding_name)?;
    Ok(text)
}

/// 解码文本并同时返回实际使用的编码，供「沿用输入编码」类格式使用。
pub fn decode_with_encoding(
    input: &[u8],
    encoding_name: Option<&str>,
) -> Result<(String, TextEncoding)> {
    let encoding = match encoding_name {
        Some(name) if !name.trim().is_empty() => {
            resolve(name).ok_or_else(|| CoreError::Import {
                file: String::new(),
                message: format!("未知的文本编码: {name}"),
                exception_type: None,
            })?
        }
        _ => detect(input),
    };
    Ok((encoding.decode(input), encoding))
}

/// 按显式编码名（或默认编码）编码文本。
pub fn encode_with_name(
    text: &str,
    encoding_name: Option<&str>,
    default: TextEncoding,
) -> Result<Vec<u8>> {
    let encoding = match encoding_name {
        Some(name) if !name.trim().is_empty() => {
            resolve(name).ok_or_else(|| CoreError::Export {
                file: String::new(),
                message: format!("未知的文本编码: {name}"),
                exception_type: None,
            })?
        }
        _ => default,
    };
    Ok(encoding.encode(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bom_detection() {
        assert_eq!(detect(UTF8_BOM), TextEncoding::Utf8Bom);
        assert_eq!(detect(UTF16LE_BOM), TextEncoding::Utf16LeBom);
        assert_eq!(detect(UTF16BE_BOM), TextEncoding::Utf16BeBom);
    }

    #[test]
    fn utf16_without_bom_roundtrip() {
        let bytes = TextEncoding::Utf16Le.encode("你好\nabc\r\n");
        assert_eq!(detect(&bytes), TextEncoding::Utf16Le);
        assert_eq!(TextEncoding::Utf16Le.decode(&bytes), "你好\nabc\r\n");
        assert_eq!(decode(&bytes, None).unwrap(), "你好\nabc\r\n");
    }

    #[test]
    fn utf8_and_bom_roundtrip() {
        assert_eq!(detect("深蓝词库".as_bytes()), TextEncoding::Utf8);
        let bytes = TextEncoding::Utf8Bom.encode("深蓝词库");
        assert!(bytes.starts_with(UTF8_BOM));
        assert_eq!(decode(&bytes, None).unwrap(), "深蓝词库");
        assert_eq!(decode(&bytes, Some("utf-8")).unwrap(), "深蓝词库");
    }

    #[test]
    fn gbk_roundtrip_and_detection() {
        let bytes = TextEncoding::Gbk.encode("深蓝词库转换器");
        assert!(!bytes.starts_with(UTF8_BOM));
        assert_eq!(TextEncoding::Gbk.decode(&bytes), "深蓝词库转换器");
        assert_eq!(decode(&bytes, Some("GBK")).unwrap(), "深蓝词库转换器");
        // 自动检测：GBK 字节不是合法 UTF-8，交给 chardetng 兜底。
        let detected = detect(&bytes);
        assert!(matches!(
            detected,
            TextEncoding::Gb18030 | TextEncoding::Gbk | TextEncoding::Big5
        ));
    }

    #[test]
    fn big5_roundtrip() {
        let bytes = TextEncoding::Big5.encode("深藍詞庫");
        assert_eq!(decode(&bytes, Some("big5")).unwrap(), "深藍詞庫");
    }

    #[test]
    fn detect_big5_utf16be_and_gb18030() {
        let big5 = TextEncoding::Big5.encode("深藍詞庫轉換器");
        assert_eq!(detect(&big5), TextEncoding::Big5);
        assert_eq!(decode(&big5, None).unwrap(), "深藍詞庫轉換器");

        let utf16be = TextEncoding::Utf16Be.encode("你好\nabc\r\n");
        assert_eq!(detect(&utf16be), TextEncoding::Utf16Be);
        assert_eq!(decode(&utf16be, None).unwrap(), "你好\nabc\r\n");

        let gb18030 = TextEncoding::Gb18030.encode("深蓝词库转换器");
        assert_eq!(detect(&gb18030), TextEncoding::Gb18030);
        assert_eq!(decode(&gb18030, None).unwrap(), "深蓝词库转换器");
    }

    #[test]
    fn unknown_encoding_name_is_error() {
        assert!(decode("abc".as_bytes(), Some("not-an-encoding")).is_err());
        assert!(encode_with_name("abc", Some("not-an-encoding"), TextEncoding::Utf8).is_err());
    }

    #[test]
    fn resolve_is_case_and_separator_insensitive() {
        assert_eq!(resolve("utf-16le"), Some(TextEncoding::Utf16Le));
        assert_eq!(resolve("GB_18030"), Some(TextEncoding::Gb18030));
        assert_eq!(resolve("UTF 8 BOM"), Some(TextEncoding::Utf8Bom));
    }

    #[test]
    fn utf16_without_bom_allows_occasional_opposite_zero_byte() {
        let text = "你好\n最\r\n";
        let le = TextEncoding::Utf16Le.encode(text);
        assert_eq!(detect(&le), TextEncoding::Utf16Le);
        assert_eq!(decode(&le, None).unwrap(), text);

        let be = TextEncoding::Utf16Be.encode(text);
        assert_eq!(detect(&be), TextEncoding::Utf16Be);
        assert_eq!(decode(&be, None).unwrap(), text);
    }
}
