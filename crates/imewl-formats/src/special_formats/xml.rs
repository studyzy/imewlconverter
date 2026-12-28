// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! XML 格式：微软拼音 `mspy`（带命名空间前缀）、Mac 简体拼音 `plist`（XML plist）。
//!
//! 写入用 `quick-xml` 按期望节点顺序/命名空间序列化，以便与金样逐字节比对。

use std::sync::atomic::{AtomicU64, Ordering};

use imewl_core::error::Result;
use imewl_core::model::{CodeType, WordCode, WordEntry};
use imewl_core::options::{ExportOptions, ImportOptions};
use quick_xml::events::{BytesDecl, BytesText, Event};
use quick_xml::{Reader, Writer};

use crate::special_formats::{decode_text, export_error, import_error};
use crate::traits::ExportOutcome;

// ---------------------------------------------------------------------------
// 读取公共件
// ---------------------------------------------------------------------------

fn tag_name(name: &str) -> String {
    name.to_string()
}

fn text_of(event: &BytesText<'_>) -> Result<String> {
    Ok(event.xml10_content().into_owned())
}

/// 顺序读取事件；XML 语法错误或意外 EOF 一律转为明确错误。
fn read_events(text: &str, id: &str) -> Result<Vec<(String, String)>> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().check_end_names = true;
    let mut events = Vec::new();
    let mut open_tags: Vec<String> = Vec::new();
    loop {
        match reader.read_event() {
            Ok(Event::Eof) => {
                if let Some(tag) = open_tags.last() {
                    return Err(import_error(id, format!("XML 标签未闭合: {tag}")));
                }
                break;
            }
            Ok(Event::Start(e)) => {
                let name = tag_name(e.name().as_ref());
                open_tags.push(name.clone());
                events.push((format!("<{name}"), String::new()));
            }
            Ok(Event::Empty(e)) => {
                events.push((format!("<{}/", tag_name(e.name().as_ref())), String::new()))
            }
            Ok(Event::End(e)) => {
                let name = tag_name(e.name().as_ref());
                if open_tags.pop().as_deref() != Some(name.as_str()) {
                    return Err(import_error(id, format!("XML 标签不匹配: {name}")));
                }
                events.push((format!("</{name}"), String::new()));
            }
            Ok(Event::Text(e)) => events.push(("<text>".to_string(), text_of(&e)?)),
            Ok(Event::CData(e)) => events.push(("<text>".to_string(), e.as_ref().to_string())),
            Ok(_) => {}
            Err(e) => return Err(import_error(id, format!("XML 解析失败: {e}"))),
        }
    }
    Ok(events)
}

// ---------------------------------------------------------------------------
// mspy 导入
// ---------------------------------------------------------------------------

/// 微软拼音 XML：每个 `ns1:DictionaryEntry` 的 `InputString`（带声调数字）与 `OutputString`。
pub fn parse_mspy(input: &[u8], options: &ImportOptions) -> Result<Vec<WordEntry>> {
    let text = decode_text(input, options)?;
    let events = read_events(&text, "mspy")?;
    let mut entries = Vec::new();
    let mut in_entry = false;
    let mut field: Option<&str> = None;
    let mut input_string = String::new();
    let mut output_string = String::new();

    for (tag, value) in &events {
        match tag.as_str() {
            "<ns1:DictionaryEntry" => {
                in_entry = true;
                input_string.clear();
                output_string.clear();
            }
            "</ns1:DictionaryEntry" => {
                if in_entry && !output_string.is_empty() {
                    // 去掉声调数字：C# 用空格与 1/2/3/4 分割并丢弃空项。
                    let segments: Vec<String> = input_string
                        .split(|c: char| c == ' ' || ('1'..='4').contains(&c))
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect();
                    entries.push(
                        WordEntry::new(&output_string)
                            .with_rank(1)
                            .with_code(WordCode::from_single(segments))
                            .with_code_type(CodeType::Pinyin),
                    );
                }
                in_entry = false;
            }
            "<ns1:InputString" => field = in_entry.then_some("input"),
            "<ns1:OutputString" => field = in_entry.then_some("output"),
            "</ns1:InputString" | "</ns1:OutputString" => field = None,
            "<text>" => match field {
                Some("input") => input_string.push_str(value),
                Some("output") => output_string.push_str(value),
                _ => {}
            },
            _ => {}
        }
    }
    Ok(entries)
}

// ---------------------------------------------------------------------------
// plist 导入
// ---------------------------------------------------------------------------

/// Mac plist：每个 `<dict>` 的前两个 `<string>` 依次为词面与快捷码。
pub fn parse_plist(input: &[u8], options: &ImportOptions) -> Result<Vec<WordEntry>> {
    let text = decode_text(input, options)?;
    let events = read_events(&text, "plist")?;
    let mut entries = Vec::new();
    let mut strings: Vec<String> = Vec::new();
    let mut in_dict = false;
    let mut in_string = false;

    for (tag, value) in &events {
        match tag.as_str() {
            "<dict" => {
                in_dict = true;
                strings.clear();
            }
            "</dict" => {
                if in_dict && strings.len() >= 2 {
                    let segments: Vec<String> = strings[1]
                        .split(' ')
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect();
                    entries.push(
                        WordEntry::new(&strings[0])
                            .with_rank(1)
                            .with_code(WordCode::from_single(segments))
                            .with_code_type(CodeType::Pinyin),
                    );
                }
                in_dict = false;
            }
            "<string" if in_dict => {
                in_string = true;
                strings.push(String::new());
            }
            "</string" => in_string = false,
            "<text>" if in_string => {
                if let Some(last) = strings.last_mut() {
                    last.push_str(value);
                }
            }
            _ => {}
        }
    }
    Ok(entries)
}

// ---------------------------------------------------------------------------
// 写入公共件
// ---------------------------------------------------------------------------

fn write_event(writer: &mut Writer<Vec<u8>>, event: Event<'_>, id: &str) -> Result<()> {
    writer
        .write_event(event)
        .map_err(|e| export_error(id, format!("XML 写入失败: {e}")))
}

/// 由 quick-xml 写出 BOM、XML 声明与可选 DOCTYPE，节点顺序与期望一致。
fn xml_prefix(decl: Event<'_>, doctype: Option<Event<'_>>, id: &str) -> Result<Vec<u8>> {
    let mut writer = Writer::new(Vec::<u8>::new());
    writer
        .write_bom()
        .map_err(|e| export_error(id, format!("XML 写入失败: {e}")))?;
    write_event(&mut writer, decl, id)?;
    if let Some(event) = doctype {
        write_event(&mut writer, event, id)?;
    }
    Ok(writer.into_inner())
}

fn escaped(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

/// 生成小写 `{xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx}` 形式的 GUID；
/// 由时间/进程/原子计数混合，避免引入新依赖且每次导出不同。
fn new_guid() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id() as u64;
    let mut bytes = [0u8; 16];
    for (i, chunk) in bytes.chunks_mut(8).enumerate() {
        let mixed = nanos.rotate_left(17 + i as u32 * 7)
            ^ (pid << 32)
            ^ seq.wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (0xD1B5_4A32_D192_ED03u64).rotate_left(i as u32 * 11);
        chunk.copy_from_slice(&mixed.to_le_bytes());
    }
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{{{}-{}-{}-{}-{}}}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// 汉字 + 无调拼音 → 带声调数字的拼音；查不到时补 1。
fn add_tone(ch: char, bare: &str) -> String {
    if let Some(row) = imewl_codedata::chinese_code().get(ch) {
        for py in row.pinyins.split(',') {
            let py = py.trim();
            if py.len() == bare.len() + 1
                && py.starts_with(bare)
                && py
                    .as_bytes()
                    .last()
                    .is_some_and(|b| (b'0'..=b'5').contains(b))
            {
                return py.to_string();
            }
        }
    }
    format!("{bare}1")
}

// ---------------------------------------------------------------------------
// mspy 导出
// ---------------------------------------------------------------------------

const MSPY_HEADER: &str = concat!(
    "<ns1:DictionaryHeader>\r\n",
    "    <ns1:DictionaryGUID>{*}</ns1:DictionaryGUID>\r\n",
    "    <ns1:DictionaryLanguage>zh-cn</ns1:DictionaryLanguage>\r\n",
    "    <ns1:FormatVersion>0</ns1:FormatVersion>\r\n",
    "    <ns1:DictionaryVersion>1</ns1:DictionaryVersion>\r\n",
    "    <ns1:DictionaryInfo Language=\"zh-cn\">\r\n",
    "      <ns1:ShortName>深蓝词库</ns1:ShortName>\r\n",
    "      <ns1:LongName>深蓝词库转换而成</ns1:LongName>\r\n",
    "      <ns1:Description>Dictionary for IME</ns1:Description>\r\n",
    "      <ns1:Copyright>深蓝词库转换</ns1:Copyright>\r\n",
    "      <ns1:CommentHeader1>CommentTitle1</ns1:CommentHeader1>\r\n",
    "      <ns1:CommentHeader2>CommentTitle1</ns1:CommentHeader2>\r\n",
    "      <ns1:CommentHeader3>CommentTitle1</ns1:CommentHeader3>\r\n",
    "    </ns1:DictionaryInfo>\r\n",
    "    <ns1:DictionaryInfo Language=\"en-us\">\r\n",
    "      <ns1:ShortName>Shenlan</ns1:ShortName>\r\n",
    "      <ns1:LongName>Shenlan</ns1:LongName>\r\n",
    "      <ns1:Description>Shenlan</ns1:Description>\r\n",
    "      <ns1:Copyright>Shenlan</ns1:Copyright>\r\n",
    "      <ns1:CommentHeader1>CommentTitle1</ns1:CommentHeader1>\r\n",
    "      <ns1:CommentHeader2>CommentTitle1</ns1:CommentHeader2>\r\n",
    "      <ns1:CommentHeader3>CommentTitle1</ns1:CommentHeader3>\r\n",
    "    </ns1:DictionaryInfo>\r\n",
    "    <ns1:ContentCategory>Genral</ns1:ContentCategory>\r\n",
    "    <ns1:DictionaryType>Conversion</ns1:DictionaryType>\r\n",
    "    <ns1:SourceURL>\r\n",
    "    </ns1:SourceURL>\r\n",
    "    <ns1:CommentInsertion>true</ns1:CommentInsertion>\r\n",
    "    <ns1:IconID>25</ns1:IconID>\r\n",
    "  </ns1:DictionaryHeader>\r\n",
);

pub fn export_mspy(entries: &[WordEntry], _options: &ExportOptions) -> Result<ExportOutcome> {
    let mut out = xml_prefix(
        Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), Some("yes"))),
        None,
        "mspy",
    )?;
    // 参考实现：XML 声明后的换行用 CRLF，DictionaryHeader 内用 LF。
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(b"<ns1:Dictionary xmlns:ns1=\"http://www.microsoft.com/ime/dctx\">");
    out.extend_from_slice(
        MSPY_HEADER
            .replace("{*}", &new_guid())
            .replace("\r\n", "\n")
            .as_bytes(),
    );

    let mut count = 0usize;
    for entry in entries {
        let syllables: Vec<String> = entry
            .code
            .as_ref()
            .map(|c| {
                c.segments()
                    .iter()
                    .map(|seg| seg.first().cloned().unwrap_or_default())
                    .collect()
            })
            .unwrap_or_default();
        if syllables.is_empty() {
            continue;
        }
        let char_count = entry.word.chars().count();
        let mut toned: Vec<String> = entry
            .word
            .chars()
            .enumerate()
            .filter_map(|(i, ch)| {
                let py = syllables.get(i).map(String::as_str).unwrap_or("");
                (!py.is_empty()).then(|| add_tone(ch, py))
            })
            .collect();
        toned.extend(syllables.iter().skip(char_count).map(|py| format!("{py}1")));
        out.extend_from_slice(b"<ns1:DictionaryEntry>\r\n<ns1:InputString>");
        out.extend_from_slice(escaped(&toned.join(" ")).as_bytes());
        out.extend_from_slice(b"</ns1:InputString>\r\n<ns1:OutputString>");
        out.extend_from_slice(escaped(&entry.word).as_bytes());
        out.extend_from_slice(
            b"</ns1:OutputString>\r\n<ns1:Exist>1</ns1:Exist>\r\n</ns1:DictionaryEntry>\r\n",
        );
        count += 1;
    }
    out.extend_from_slice(b"</ns1:Dictionary>");
    Ok(ExportOutcome {
        entry_count: count,
        bytes: out,
    })
}

// ---------------------------------------------------------------------------
// plist 导出
// ---------------------------------------------------------------------------

pub fn export_plist(entries: &[WordEntry], _options: &ExportOptions) -> Result<ExportOutcome> {
    let mut out = xml_prefix(
        Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)),
        Some(Event::DocType(BytesText::from_escaped(
            "plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\"",
        ))),
        "plist",
    )?;
    out.extend_from_slice(b"<plist version=\"1.0\"><array>");

    let mut count = 0usize;
    for entry in entries {
        let py = entry
            .code
            .as_ref()
            .map(|c| c.get_primary_code_with(""))
            .unwrap_or_default();
        if py.is_empty() {
            continue;
        }
        out.extend_from_slice(b"<dict><key>phrase</key><string>");
        out.extend_from_slice(escaped(&entry.word).as_bytes());
        out.extend_from_slice(b"</string><key>shortcut</key><string>");
        out.extend_from_slice(escaped(&py).as_bytes());
        out.extend_from_slice(b"</string></dict>");
        count += 1;
    }
    out.extend_from_slice(b"</array></plist>");
    Ok(ExportOutcome {
        entry_count: count,
        bytes: out,
    })
}
