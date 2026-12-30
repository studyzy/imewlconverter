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

/// 标准普通话拼音音节表（含 v 与 ü 的 ASCII 写法），用于把 plist 无空格 shortcut 拆回音节。
const PLIST_SYLLABLES: &str = "a ai an ang ao ba bai ban bang bao bei ben beng bi bian biao bie bin bing bo bu ca cai can cang cao ce ceng cha chai chan chang chao che chen cheng chi chong chou chu chuan chuang chui chun ci cong cou cu cui cun cuo da dai dan dang dao de dei deng di dian diao die ding diu dong dou du duan dui dun duo e ei en er fa fan fang fei fen feng fo fou fu ga gai gan gang gao ge gei gen geng gong gou gu gua guai guan guang gui gun guo ha hai han hang hao he hei hen heng hong hou hu hua huai huan huang hui hun huo ji jia jian jiang jiao jie jin jing jiong jiu ju juan jue jun jve ka kai kan kang kao ke ken keng kong kou ku kua kuai kuan kuang kui kun kuo la lai lan lang lao le lei leng li lian liang liao lie lin ling liu long lou lu luan lue lun luo lv lve ma mai man mang mao me mei men meng mi mian miao mie min ming miu mo mou mu na nai nan nang nao ne nei nen neng ni nian niang niao nie nin ning niu nong nou nu nuan nue nve nv o ou pa pai pan pang pao pei pen peng pi pian piao pie pin ping po pou pu qi qia qian qiang qiao qie qin qing qiong qiu qu quan que qun qve ran rang rao re ren reng ri rong rou ru ruan rui run ruo sa sai san sang sao se sen seng sha shai shan shang shao she shei shen sheng shi shou shu shua shuai shuang shui shun shuo si song sou su suan sui sun suo ta tai tan tang tao te teng ti tian tiao tie ting tong tou tu tuan tui tun tuo wa wai wan wang wei wen weng wo wu xi xia xian xiang xiao xie xin xing xiong xiu xu xuan xue xun xve ya yan yang yao ye yi yin ying yo yong you yu yuan yue yun yve za zai zan zang zao ze zei zen zeng zha zhai zhan zhang zhao zhe zhen zheng zhi zhong zhou zhu zhua zhuai zhuan zhuang zhui zhun zhuo zi zong zou zu zuan zui zun zuo";

/// plist shortcut 约定为无空格连写；优先按词字数切回多音节，失败时回退空格切分或原串。
fn split_plist_shortcut(shortcut: &str, char_count: usize) -> Vec<String> {
    let tokens: Vec<&str> = shortcut.split(' ').filter(|s| !s.is_empty()).collect();
    let mut segments = Vec::new();
    for token in &tokens {
        if tokens.len() == 1
            && !token.is_empty()
            && token.bytes().all(|b| b.is_ascii_lowercase())
            && let Some(parts) = split_syllables_exact(token, char_count)
        {
            return parts;
        }
        segments.push(token.to_string());
    }
    segments
}

/// 已知目标音节数时把连写拼音串切成音节（动态规划可达性 + 长音节优先回溯）。
fn split_syllables_exact(joined: &str, count: usize) -> Option<Vec<String>> {
    if count == 0 || count > 256 || joined.is_empty() {
        return None;
    }
    let mut by_length: Vec<&str> = PLIST_SYLLABLES.split_whitespace().collect();
    by_length.sort_by_key(|s| std::cmp::Reverse(s.len()));
    let n = joined.len();
    let mut reachable = vec![vec![false; count + 1]; n + 1];
    reachable[0][0] = true;
    for i in 0..n {
        for k in 0..count {
            if !reachable[i][k] {
                continue;
            }
            for syllable in &by_length {
                if i + syllable.len() <= n && &joined[i..i + syllable.len()] == *syllable {
                    reachable[i + syllable.len()][k + 1] = true;
                }
            }
        }
    }
    if !reachable[n][count] {
        return None;
    }
    let mut result = Vec::with_capacity(count);
    let (mut pos, mut left) = (n, count);
    while pos > 0 && left > 0 {
        let mut matched = false;
        for syllable in &by_length {
            let Some(start) = pos.checked_sub(syllable.len()) else {
                continue;
            };
            if &joined[start..pos] == *syllable && reachable[start][left - 1] {
                result.push(joined[start..pos].to_string());
                pos = start;
                left -= 1;
                matched = true;
                break;
            }
        }
        if !matched {
            return None;
        }
    }
    (left == 0 && pos == 0).then(|| {
        result.reverse();
        result
    })
}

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
                    let segments = split_plist_shortcut(&strings[1], strings[0].chars().count());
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

#[cfg(test)]
mod tests {
    use super::*;

    fn plist_of(pairs: &[(&str, &str)]) -> Vec<u8> {
        let mut xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><array>",
        );
        for (word, shortcut) in pairs {
            xml.push_str(&format!(
                "<dict><key>phrase</key><string>{word}</string><key>shortcut</key><string>{shortcut}</string></dict>"
            ));
        }
        xml.push_str("</array></plist>");
        xml.into_bytes()
    }

    #[test]
    fn plist_round_trip_preserves_syllable_segments() {
        let entries = parse_plist(
            &plist_of(&[
                ("你好", "nihao"),
                ("西安", "xian"),
                ("深蓝", "shen lan"),
                ("hello", "hello"),
            ]),
            &ImportOptions::default(),
        )
        .unwrap();
        let segs: Vec<Vec<&str>> = entries
            .iter()
            .map(|e| {
                e.code
                    .as_ref()
                    .unwrap()
                    .segments()
                    .iter()
                    .map(|s| s[0].as_str())
                    .collect()
            })
            .collect();
        assert_eq!(
            segs,
            vec![
                vec!["ni", "hao"],
                vec!["xi", "an"],
                vec!["shen", "lan"],
                vec!["hello"],
            ]
        );

        // 导出仍写无空格 shortcut，再次导入后音节边界不丢失。
        let exported = export_plist(&entries, &ExportOptions::default()).unwrap();
        let text = String::from_utf8(exported.bytes.clone()).unwrap();
        assert!(text.contains("<string>nihao</string>"));
        assert!(!text.contains("<string>ni hao</string>"));
        let reimported = parse_plist(&exported.bytes, &ImportOptions::default()).unwrap();
        assert_eq!(reimported, entries);

        // 转微软拼音导出时逐字音节数与字数一致，不丢失边界。
        let mspy = export_mspy(&entries[..1], &ExportOptions::default()).unwrap();
        let mspy_text = String::from_utf8(mspy.bytes).unwrap();
        assert!(mspy_text.contains("<ns1:InputString>ni"));
        assert!(mspy_text.contains("hao"));
    }
}
