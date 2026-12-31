// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 任务 4.3 的数据夹具 golden bytes / 往返 / 损坏输入测试。

use std::io::Read;

use imewl_core::model::{CodeType, WordCode, WordEntry};
use imewl_core::options::{ExportOptions, ImportOptions};
use imewl_formats::special_formats::{self, EXPORT_IDS, IMPORT_IDS, libime};

const RIME_GOLDEN: &[u8] = include_bytes!("../../../tests/golden/exports/rime.out");
const PLIST_GOLDEN: &[u8] = include_bytes!("../../../tests/golden/exports/plist.out");
const LIBPY_GOLDEN: &[u8] = include_bytes!("../../../tests/golden/exports/libpy.out");
const RIME_EXPECTED: &[u8] = include_bytes!(
    "../../../tests/integration/test-cases/2-exports/expected/e03-csv-to-rime.expected"
);
const PLIST_EXPECTED: &[u8] = include_bytes!(
    "../../../tests/integration/test-cases/2-exports/expected/e16-csv-to-plist.expected"
);
const MSPY_EXPECTED: &[u8] = include_bytes!(
    "../../../tests/integration/test-cases/2-exports/expected/e04-csv-to-mspy.expected"
);

// 上游 libime_pinyindict 写出的 1352 字节小词库（数据夹具，非源码）。
const LIBIME_SMALL_DICT_B64: &str = concat!(
    "AA/GEwAAAAIotS/9BFidKQDqRnwQLhCwK40B6RhHQki1KAr02foz/Sv1RuOTdoMXRKr4kfAP1Hx/KO1BQ9ACQrvSZQoFARgBwAC/",
    "t205fKydGDa6xzrXMXhsdI/N8zfdO6xG93SYQdHK0p5/jVNAPCtTEZEtjKzkc2TDmmtN55iTjF61j5Et5Kse0lUq5lHvIFKhbtE9",
    "1o+RGp1k8yir0MBFKuBh1ZBuCpYmGFeJGJWeNSP5WDh1bF9gZV6aqWCkNDEqbZSbHuaRlllTLXycCt6ROpqZLte2s7K1Fe3ZfIKp",
    "rSvbCn3yDU71Htnnusc41ZOUopHD0pGjErKhNsvWNDGxJxmZXGLV0Y6dG2QX69jl2tmTSThnegZpp+pE5GPf3FUNH9kllDKQ+jVn",
    "yN5FSikDqYt17DLsRpztwj8qXh3bx8j+1bHLMueaAdjstQMLGDRw8ABCBAkTKFSwcAFDBg0blhy4Onj4ACKEiBEkSpg4gSKFihUs",
    "ulq4eAEjhowZNGrYuOHF/AILE2uOkZXhMDtDW9PUnDnW2NqeblAdbzt49PDxA0gQIUOIFDFyBAlcEiVLmDRx8gRKFClTqFSxcgVL",
    "Fi1buHTxEic3R/elzu4OLw+M3l4YMXx9fmPI/JUxA3gmUBBNmkHCQsNDNWsQ2bRJdKP4ZhEOY5zG/4//Hf9Dhl37EXIOnTp2/kv+",
    "j/w/yXZtyck7/yn/4/mvB8i1KfXs4dPHzx9AgQQNIlTI0CFEiRQtYtTI0SNIkSRNolTJ0iVMmTRt4tRJyk6p1UpPn0CFEjWKVClT",
    "p1ClUrWKVStXr2DFevsH7f8Hrv37/Gn/QO0PqP0HtX+La2tdO1D7H8Jrf67LdW0q1x50CFH7LwJs/0SLGDVqf0ht2t9RC0nr2tH2",
    "h3FtQZZItX/XtbP+c7j2lWsvuLaXazNte12769pebP8jceokZafUaluZdW0t/z2BCtX+o9pfVPufav/VNty177X9/t87qv1v+zdt",
    "v1378H+Ba6/XPvC45//WtY04+h/gJrj22LWzrk39v7z22bW3rg3r/y+AAFkCtAYQKLBl4ACCBAoCI66l63tjeV2qofnNT5O5zU6v",
    "nZmHmbYPm9l2A7PX7KaYV5vM61rmJhMKZju/2KBr08zrUxdAgCwBWgMIFNgycABBAgULGDRw8ABCBAkTKFSwcAFDBg0blhy4Onj4",
    "ACKEiBEkSpg4gSKFihUsulq4eAEjhowZNGrYuOHF/AILE2uOkZXhMDtDW9PUnDnW2NqeblAdbzt49PDxA0gQIUOIFDFyBAlcEiVL",
    "mDRx8gRKFClTqFSxcgVLFi1buHTxEic3R/elzu4OLw+M3l4YMXx9fmPI/JUxA3gmUBBNmkHCQsNDNWsQ2bRJdKP4ZhEOY5xGx/aH",
    "ZNH+j5Bz6NRpf8m29rcjGZ28g4cyj549fAKCD6giMJORGpEJCpKklA4CD6SIkw4SQFAg1CVFKf8o1Z8OxxG+looRrVWmdUm4K+US",
    "uzDChz0tOZCOo6Ey9edh0RNP9dLdvFf36m67a3dzn91bbuPjycRvR8chCzs+RI8joyP0kV5SjqO3J85xd0ievOPUGa/nV/hlI71N",
    "Wb2B+TOPepIfDFl0HJVlWeQSbjlvlNmcpWN1ai6do3NxrZyNm2XH7Br2UR3qrtt1LdST6oMno0FTcq65x/I+pC/XcqZvwCEkp5ui",
    "rbDXtKfCQsntcNCwr/wVzvu5DJxw7KkrM5p70R8wgaP4EkA6Pt4O5fvobI+PsW1Zofn9DhFnys4iysMxLsjMFKZw9JjlD4BZMuHi",
    "jCc="
);

// 7 条源词条的 libimebin 参考行为金样（961B，数据夹具，非源码）；锁定 cedar 布局。
const LIBIME_CEDAR_DICT_B64: &str = concat!(
    "AA/GEwAAAAIotS/9BFhlHQBUMAAAAH0AAAIATiHmt7Hok53or43lupPovazmjaLlmagAAACAvwBi",
    "2wXmjaIAs+8yv+a3sQCfnh6+AMu+ywCbIJoAUixjvgAAAAD/Af////7//fz7+vn49/b19PPy8fDv",
    "7u3s6+rp6Ofm5eTj4uHg397d3Nva2djX1tXU09LR0M/OzczLysnIx8bFxMPCwcC/vr28u7q5uLe2",
    "tbSzsrGwrgAAAUiw////rf///67///+sq6qpqKempaSjoqGgn56dnJuamZiXlpWUk5KRkI+OjYyL",
    "iomIh4aFhIOCgYB/fn18e3p5eHd2dXRzcnFwb25tbGtqaWhnZmVkY2JhYF9eXVxbWllYV1ZVVFNS",
    "UVBPTk1MS0pJSEdGRURDQkFAPz49PDs6OTg3NjU0MzIxMC8uLSwrKikoJyYlJCMiISAfHh0cGxoZ",
    "GBcWFRQTEhEQDw4NDAsKCQgHBgUEAwIB/wAAAUkAAABRAAABQQAAAQAAAAFXAAABAQAAAUoAAAEC",
    "AAABTwAAAQMAAAFeAAABBAEFAAABVQAAAQYAAAFCAAABBwgAAAFGAAABCf////wAAAEK///+Af//",
    "/vP///70///+8vHw7+7t7Ovq6ejn5uXk4+Lh4N/e3dzb2tnY19bV1NPS0dDPzs3My8rJyMfGxcTD",
    "wsHAv769vLu6ubi3trW0s7KxsK+urayrqqmop6alpKOioaCfnpz////gAAABCJv+mpb////M/7UA",
    "AAEA////rQAAAQaV/pSTkf///5wAAAEEkP6Pjo2Mi4n///+OAAABAoj+h4aFhIOCgYB/fn18e3p5",
    "eHd2dXRzcnFwb25tbGtqaWhnZmVkY2JhYF9eXVxbWllYV1ZVVFNSUVBPTk1MS0pJSEdGRURDQkFA",
    "Pz49PDs6OTg3NjU0MzIxMC8uLSwrKikoJyYlJCMiISAfHh0cGxoZGBcWFRQTEhEQDw4NDAsKCQgH",
    "BgUEAwIB9AABUQBIIQBDACEATgAhAFgAIQBdSwBNAEgATwBKAFQA/wEBAAAAAAEA7gEMgf+oIcAi",
    "IhIkJUlSagyRB0kKhQ4SQCAg3BUUFCT7/z8H56N5Ck6AycRoQcIQypsgVgY893W2tkPSYp5Pu2PX",
    "+5Ov15c+Vq/4qbah46LXnpbCg7c9x3vmbU+6pnF/dNJrT//W61s+K2+8OvlEtVNExWrI+aMv0xd9",
    "at64VafH0y5tefkJfZT9U/NJn6a37d32GB60Dz9nkr8zidSRnn8wabQfcJwBx5dsuQ=="
);

// 参考仓库 user_dict_3_3 夹具的 zlib 压缩 + base64（数据夹具，非源码）。
const GBOARD_BIN_B64: &str = concat!(
    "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"
);

fn decode_base64(text: &str) -> Vec<u8> {
    fn value(c: u8) -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some(u32::from(c - b'A')),
            b'a'..=b'z' => Some(u32::from(c - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(c - b'0' + 52)),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut bits = 0u32;
    for c in text.bytes() {
        if c == b'=' {
            break;
        }
        let Some(v) = value(c) else { continue };
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1u32 << bits) - 1;
        }
    }
    out
}

fn zlib_decompress(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(data)
        .read_to_end(&mut out)
        .unwrap();
    out
}

fn entry(word: &str, rank: i32, pinyin: &[&str]) -> WordEntry {
    WordEntry::new(word)
        .with_rank(rank)
        .with_code(WordCode::from_single(pinyin.iter().map(|s| s.to_string())))
        .with_code_type(CodeType::Pinyin)
}

/// 7 条源词条（与 2-exports 的 source-data-csv.txt 同序），词频 1..7。
fn source_entries() -> Vec<WordEntry> {
    vec![
        entry(
            "深蓝词库转换器",
            1,
            &["shen", "lan", "ci", "ku", "zhuan", "huan", "qi"],
        ),
        entry(
            "深蓝词库转换",
            2,
            &["shen", "lan", "ci", "ku", "zhuan", "huan"],
        ),
        entry("深蓝词库转", 3, &["shen", "lan", "ci", "ku", "zhuan"]),
        entry("深蓝词库", 4, &["shen", "lan", "ci", "ku"]),
        entry("深蓝词", 5, &["shen", "lan", "ci"]),
        entry("深蓝", 6, &["shen", "lan"]),
        entry("深", 7, &["shen"]),
    ]
}

fn export(id: &str, entries: &[WordEntry]) -> Vec<u8> {
    special_formats::exporter(id)
        .unwrap_or_else(|| panic!("缺少 exporter: {id}"))
        .export(entries, &ExportOptions::default())
        .unwrap()
        .bytes
}

fn import(id: &str, data: &[u8]) -> Vec<WordEntry> {
    special_formats::importer(id)
        .unwrap_or_else(|| panic!("缺少 importer: {id}"))
        .import(data, &ImportOptions::default())
        .unwrap()
        .entries
}

fn normalized(bytes: &[u8]) -> Vec<u8> {
    // 集成期望文件用 LF，参考实现与 XML 输出用 CRLF；按 --strip-trailing-cr 归一化。
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}

fn mask_guid(bytes: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(bytes);
    let start = text.find("<ns1:DictionaryGUID>").unwrap() + "<ns1:DictionaryGUID>".len();
    let end = text[start..].find("</ns1:DictionaryGUID>").unwrap() + start;
    format!("{}{}{}", &text[..start], "{*}", &text[end..]).into_bytes()
}

// ---------------------------------------------------------------------------
// 金样导出
// ---------------------------------------------------------------------------

#[test]
fn rime_export_matches_golden_bytes() {
    assert_eq!(export("rime", &source_entries()), RIME_GOLDEN);
    assert_eq!(export("rime", &source_entries()), RIME_EXPECTED);
}

#[test]
fn plist_export_matches_golden_bytes() {
    assert_eq!(export("plist", &source_entries()), PLIST_GOLDEN);
    assert_eq!(export("plist", &source_entries()), PLIST_EXPECTED);
}

#[test]
fn mspy_export_matches_expected_with_masked_guid() {
    let actual = normalized(&mask_guid(&export("mspy", &source_entries())));
    assert_eq!(actual, normalized(MSPY_EXPECTED));
    // 参考实现：XML 声明与词条块用 CRLF，DictionaryHeader 固定用 LF。
    let bytes = export("mspy", &source_entries());
    assert!(bytes.starts_with(
        b"\xef\xbb\xbf<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n"
    ));
    assert_eq!(bytes.windows(2).filter(|w| *w == b"\r\n").count(), 36);
}

#[test]
fn wanxiang_export_has_yaml_header_and_rime_body() {
    let bytes = export("wanxiang", &source_entries());
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.starts_with("# Rime dictionary\n# encoding: utf-8\n\n---\nname: wanxiang\n"));
    assert!(text.contains("...\n深\tshen\t7\n"));
    assert!(text.ends_with("深蓝词库转换器\tshen lan ci ku zhuan huan qi\t1\n"));
}

#[test]
fn gboard_and_libimetxt_export_are_stable() {
    let gboard = String::from_utf8(export("gboard", &source_entries())).unwrap();
    assert!(gboard.starts_with("# Gboard Dictionary version:1\n"));
    assert!(gboard.contains("shenlancikuzhuanhuanqi\t深蓝词库转换器\tzh-CN\n"));
    assert_eq!(gboard.lines().count(), 8);

    let libimetxt = String::from_utf8(export("libimetxt", &source_entries())).unwrap();
    assert!(libimetxt.starts_with("深蓝词库转换器 shen'lan'ci'ku'zhuan'huan'qi -1\n"));
    assert_eq!(libimetxt.lines().count(), 7);
    assert_ne!(libimetxt.as_bytes(), LIBPY_GOLDEN);
}

// ---------------------------------------------------------------------------
// 金样导入与往返
// ---------------------------------------------------------------------------

#[test]
fn rime_golden_import_and_round_trip() {
    let entries = import("rime", RIME_GOLDEN);
    assert_eq!(entries.len(), 7);
    assert_eq!(entries[0].word, "深");
    assert_eq!(entries[0].rank, 7);
    assert_eq!(entries[0].primary_code().as_deref(), Some("shen"));
    assert_eq!(export("rime", &entries), RIME_GOLDEN);
}

#[test]
fn plist_golden_import_and_round_trip() {
    let entries = import("plist", PLIST_GOLDEN);
    assert_eq!(entries.len(), 7);
    assert_eq!(entries[0].word, "深蓝词库转换器");
    assert_eq!(
        entries[0].primary_code().as_deref(),
        Some("shen'lan'ci'ku'zhuan'huan'qi")
    );
    assert_eq!(export("plist", &entries), PLIST_GOLDEN);
}

#[test]
fn mspy_expected_import_and_round_trip() {
    let entries = import("mspy", MSPY_EXPECTED);
    assert_eq!(entries.len(), 7);
    assert_eq!(entries[0].word, "深蓝词库转换器");
    assert_eq!(
        entries[0].primary_code().as_deref(),
        Some("shen'lan'ci'ku'zhuan'huan'qi")
    );
    assert_eq!(entries[0].rank, 1);
    assert_eq!(
        normalized(&mask_guid(&export("mspy", &entries))),
        normalized(MSPY_EXPECTED)
    );
}

#[test]
fn line_formats_round_trip() {
    let source = source_entries();
    for id in ["gboard", "libimetxt", "rime", "wanxiang"] {
        let imported = import(id, &export(id, &source));
        assert_eq!(imported.len(), source.len(), "{id} 词条数不一致");
        for a in &source {
            let b = imported
                .iter()
                .find(|e| e.word == a.word)
                .unwrap_or_else(|| panic!("{id} 缺少词面 {}", a.word));
            // gboard/rimedb 等把编码存为单段，比较去掉分隔符后的音节串。
            let normalize = |s: String| s.replace(['\'', ' '], "");
            assert_eq!(
                normalize(a.primary_code().unwrap_or_default()),
                normalize(b.primary_code().unwrap_or_default()),
                "{id} 编码不一致"
            );
        }
    }
    // libimetxt 显式写出权重，词频也应逐条往返。
    let imported = import("libimetxt", &export("libimetxt", &source));
    assert_eq!(
        imported.iter().map(|e| e.rank).collect::<Vec<_>>(),
        source.iter().map(|e| e.rank).collect::<Vec<_>>()
    );
}

#[test]
fn wanxiang_yaml_metadata_is_skipped() {
    let text = concat!(
        "# Rime dictionary\n",
        "# encoding: utf-8\n",
        "---\n",
        "name: wanxiang\n",
        "version: \"LTS\"\n",
        "sort: by_weight\n",
        "  - luna_pinyin\n",
        "...\n",
        "中国\tzhong guo\t9\n",
        "单列汉字\n",
        "ascii_scalar\n",
    );
    let entries = import("wanxiang", text.as_bytes());
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].word, "中国");
    assert_eq!(entries[0].primary_code().as_deref(), Some("zhong'guo"));
    assert_eq!(entries[0].rank, 9);
    assert_eq!(entries[0].code_type, CodeType::WanxiangPinyin);
    assert_eq!(entries[1].word, "单列汉字");
}

#[test]
fn rimedb_imports_code_before_word() {
    let entries = import("rimedb", "shen lan\t深蓝\t7\nni hao\t你好\t3\n".as_bytes());
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].word, "深蓝");
    assert_eq!(entries[0].primary_code().as_deref(), Some("shen'lan"));
    assert_eq!(entries[0].code_type, CodeType::Pinyin);
}

// ---------------------------------------------------------------------------
// libimebin：zstd 字节兼容与 trie 往返
// ---------------------------------------------------------------------------

#[test]
fn libime_zstd_chain_reproduces_upstream_bytes() {
    let fixture = decode_base64(LIBIME_SMALL_DICT_B64);
    assert_eq!(
        &fixture[..8],
        &[0x00, 0x0f, 0xc6, 0x13, 0x00, 0x00, 0x00, 0x02]
    );
    assert_eq!(&fixture[8..12], &[0x28, 0xb5, 0x2f, 0xfd]);
    let raw = zstd::stream::decode_all(&fixture[8..]).unwrap();
    assert_eq!(raw.len(), 5665);
    assert_eq!(libime::libime_zstd_compress(&raw).unwrap(), &fixture[8..]);
    // 小词库压缩后不足一个过滤缓冲，尾部不带空帧。
    assert!(!fixture.ends_with(&[
        0x28, 0xb5, 0x2f, 0xfd, 0x24, 0x00, 0x01, 0x00, 0x00, 0x99, 0xe9, 0xd8, 0x51
    ]));
    // 读入 trie 后原样写出，锁定文件头、zstd 参数与 trie 序列化。
    assert_eq!(libime::recompress_libime_dict(&fixture).unwrap(), fixture);
}

#[test]
fn libimebin_cedar_layout_matches_reference() {
    let expected = decode_base64(LIBIME_CEDAR_DICT_B64);
    assert_eq!(expected.len(), 961);
    let bytes = export("libimebin", &source_entries());
    assert_eq!(bytes, expected);

    // 解压后逐字段核对 DATrie<float> 序列化布局（除 tail 内的值外全部大端）。
    let raw = zstd::stream::decode_all(&bytes[8..]).unwrap();
    assert_eq!(raw.len(), 5305);
    let be_i32 = |off: usize| i32::from_be_bytes(raw[off..off + 4].try_into().unwrap());
    let tail_len = be_i32(0) as usize;
    let size = be_i32(4) as usize;
    assert_eq!(tail_len, 125);
    assert_eq!(size, 512);
    assert_eq!(&raw[8..12], &[0, 0, 0, 0]);

    // tail 由 7 段 suffix + 4 字节 LE 权重组成，按 shrink_tail 的节点序紧凑排列。
    let tail = &raw[8..8 + tail_len];
    assert_eq!(&tail[4..6], b"N!");
    let mut offset = 4;
    for rank in [1, 3, 2, 7, 4, 5, 6] {
        while tail[offset] != 0 {
            offset += 1;
        }
        let bits = i32::from_le_bytes(tail[offset + 1..offset + 5].try_into().unwrap());
        assert_eq!(
            f32::from_bits(bits as u32),
            (f64::from(rank).log10() - 1.0) as f32
        );
        offset += 5;
    }
    assert_eq!(offset, tail_len);

    let array_off = 8 + tail_len;
    let nodes: Vec<(i32, i32)> = (0..size)
        .map(|i| (be_i32(array_off + 8 * i), be_i32(array_off + 8 * i + 4)))
        .collect();
    assert_eq!(nodes.iter().filter(|(_, check)| *check >= 0).count(), 19);
    assert_eq!(nodes.iter().filter(|(base, _)| *base >= 0).count(), 13);

    let bhead_off = array_off + 8 * size;
    assert_eq!(
        (
            be_i32(bhead_off),
            be_i32(bhead_off + 4),
            be_i32(bhead_off + 8)
        ),
        (0, 0, 1)
    );
    let block_off = bhead_off + 12 + 2 * size;
    let block = |i: usize| {
        let off = block_off + 20 * i;
        (
            be_i32(off),
            be_i32(off + 4),
            i16::from_be_bytes(raw[off + 8..off + 10].try_into().unwrap()),
            i16::from_be_bytes(raw[off + 10..off + 12].try_into().unwrap()),
            be_i32(off + 12),
            be_i32(off + 16),
        )
    };
    assert_eq!(block(0), (0, 0, 255, 257, 0, 1));
    assert_eq!(block(1), (1, 1, 238, 257, 0, 268));
}

#[test]
fn libimebin_imports_upstream_fixture() {
    let entries = import("libimebin", &decode_base64(LIBIME_SMALL_DICT_B64));
    assert_eq!(entries.len(), 21);
    let first = entries.iter().find(|e| e.word == "兔子先生").unwrap();
    assert_eq!(first.primary_code().as_deref(), Some("tu'zi'xian'sheng"));
    assert!(entries.iter().all(|e| e.code_type == CodeType::Pinyin));
}

#[test]
fn libimebin_export_import_round_trip() {
    let source = vec![
        entry("你好", 5, &["ni", "hao"]),
        entry("小企鹅", 3, &["xiao", "qi", "e"]),
        entry("绿色", 1, &["lv", "se"]),
    ];
    let bytes = export("libimebin", &source);
    assert_eq!(
        &bytes[..8],
        &[0x00, 0x0f, 0xc6, 0x13, 0x00, 0x00, 0x00, 0x02]
    );
    let imported = import("libimebin", &bytes);
    assert_eq!(imported.len(), 3);
    for word in ["你好", "小企鹅", "绿色"] {
        let a = source.iter().find(|e| e.word == word).unwrap();
        let b = imported.iter().find(|e| e.word == word).unwrap();
        assert_eq!(a.primary_code(), b.primary_code(), "{word} 编码不一致");
        assert_eq!(a.rank, b.rank, "{word} 词频不一致");
    }
}

#[test]
fn libimebin_trailing_empty_frame_for_large_dict() {
    // 让压缩主体超过一个 4096B 过滤缓冲，检查尾部 13 字节空帧与可导入性。
    let mut source = Vec::new();
    for i in 0..4000i32 {
        source.push(entry(&format!("词{i}"), i % 100 + 1, &["ci", "ku"]));
    }
    let bytes = export("libimebin", &source);
    assert!(bytes.len() > 8 + 4096);
    // 空帧是否出现由关闭时刻 zstd 积压量决定（与 libime 参考链路一致）。
    let empty_frame: &[u8] = &[
        0x28, 0xb5, 0x2f, 0xfd, 0x24, 0x00, 0x01, 0x00, 0x00, 0x99, 0xe9, 0xd8, 0x51,
    ];
    assert!(
        bytes.ends_with(empty_frame),
        "大词库尾部应带 libime 空 zstd 帧"
    );
    assert_eq!(import("libimebin", &bytes).len(), 4000);
}

// ---------------------------------------------------------------------------
// gboardbin / ld2 二进制夹具
// ---------------------------------------------------------------------------

#[test]
fn gboardbin_imports_reference_fixture() {
    let fixture = zlib_decompress(&decode_base64(GBOARD_BIN_B64));
    let entries = import("gboardbin", &fixture);
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].word, "你好");
    assert_eq!(entries[0].primary_code().as_deref(), Some("ni'hao"));
    assert_eq!(entries[0].rank, 1);
    assert_eq!(entries[1].word, "设置");
    assert_eq!(entries[1].primary_code().as_deref(), Some("she'zhi"));
    assert_eq!(entries[2].word, "世界");
    assert_eq!(entries[2].primary_code().as_deref(), Some("shi'jie"));
}

/// 构造一个只含一个词条的最小 ld2 夹具（索引 + zlib 压缩数据块）。
fn synthetic_ld2(word: &str) -> Vec<u8> {
    let xml = b"<dict><key>hello</key></dict>";
    let mut index = vec![0u8; 20];
    index[10..14].copy_from_slice(&(word.len() as i32).to_le_bytes()); // current_word_offset
    index[14..18].copy_from_slice(&(xml.len() as i32).to_le_bytes()); // current_xml_offset
    let mut inflated = index;
    inflated.extend_from_slice(word.as_bytes());
    inflated.extend_from_slice(xml);
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut encoder, &inflated).unwrap();
    let stream = encoder.finish().unwrap();

    let mut data = vec![0u8; 0xd8 + stream.len()];
    data[0x5c..0x60].copy_from_slice(&0x40i32.to_le_bytes()); // offset_data = 0xa0
    data[0xa0..0xa4].copy_from_slice(&2i32.to_le_bytes()); // dict_type != 3
    data[0xa4..0xa8].copy_from_slice(&0i32.to_le_bytes()); // offset_with_info = 0xac
    let limit = 0xd8 + stream.len();
    data[0xb0..0xb4].copy_from_slice(&((limit - 0xb4) as i32).to_le_bytes());
    data[0xb4..0xb8].copy_from_slice(&0i32.to_le_bytes()); // offset_compressed_header = 0xc8
    data[0xb8..0xbc].copy_from_slice(&20i32.to_le_bytes()); // inflated_words_index_length
    data[0xbc..0xc0].copy_from_slice(&(word.len() as i32).to_le_bytes());
    data[0xc0..0xc4].copy_from_slice(&(xml.len() as i32).to_le_bytes());
    data[0xd0..0xd4].copy_from_slice(&0i32.to_le_bytes());
    data[0xd4..0xd8].copy_from_slice(&(stream.len() as i32).to_le_bytes());
    data[0xd8..].copy_from_slice(&stream);
    data
}

#[test]
fn ld2_imports_synthetic_fixture() {
    let entries = import("ld2", &synthetic_ld2("hello"));
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].word, "hello");
    assert_eq!(entries[0].code_type, CodeType::English);
    assert!(entries[0].is_english);
}

// ---------------------------------------------------------------------------
// 损坏输入明确报错
// ---------------------------------------------------------------------------

fn assert_import_error(id: &str, data: &[u8]) {
    let err = special_formats::importer(id)
        .unwrap()
        .import(data, &ImportOptions::default())
        .expect_err("损坏输入应返回错误");
    let message = err.to_string();
    assert!(!message.is_empty());
}

#[test]
fn corrupted_inputs_return_clear_errors() {
    assert_import_error("libimebin", &[1, 2, 3, 4, 0, 0, 0, 2, 0, 0, 0, 0]);
    assert_import_error("libimebin", &[]);
    assert_import_error("gboardbin", b"not a gboard dict");
    assert_import_error("ld2", &[0u8; 4]);
    assert_import_error("mspy", b"<ns1:Dictionary><bad>");
    assert_import_error("plist", b"<plist><array><dict>");
    let mut broken_zstd = decode_base64(LIBIME_SMALL_DICT_B64);
    broken_zstd.truncate(20);
    assert_import_error("libimebin", &broken_zstd);
}

#[test]
fn registry_ids_are_consistent() {
    for &id in IMPORT_IDS {
        let meta = imewl_formats::registry::find(id).unwrap();
        assert!(meta.can_import(), "{id} 不支持导入");
        assert_eq!(special_formats::importer(id).unwrap().id(), id);
    }
    for &id in EXPORT_IDS {
        let meta = imewl_formats::registry::find(id).unwrap();
        assert!(meta.can_export(), "{id} 不支持导出");
        assert_eq!(special_formats::exporter(id).unwrap().id(), id);
    }
    assert_eq!(special_formats::importers().len(), IMPORT_IDS.len());
    assert_eq!(special_formats::exporters().len(), EXPORT_IDS.len());
}
