// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! Fcitx5 / libime 二进制拼音词库（`.dict`）。
//!
//! 文件布局：`[be32 magic][be32 version=2][libime zstd 压缩链路输出]`，压缩前是
//! `DATrie<float>` 序列化数据（tail、array、ninfo、block 全部大端）。
//! zstd 链路逐字节复刻 libime 的 `ZSTD_initCStream(0)` + checksumFlag、128B 外层缓冲
//! 与 4096B 过滤器输出缓冲以及 close 时的 flush 循环（含数据相关的尾部空帧）。

#[path = "pinyin_data.rs"]
mod pinyin_data;

use std::collections::BTreeMap;

use imewl_core::error::Result;
use imewl_core::model::{CodeType, WordCode, WordEntry};
use imewl_core::options::{ExportOptions, ImportOptions};
use zstd::stream::raw::{CParameter, Encoder, InBuffer, Operation, OutBuffer};

use crate::special_formats::line::{libime_rank_from_weight, libime_weight_from_rank};
use crate::special_formats::{export_error, import_error};
use crate::traits::ExportOutcome;

pub const LIBIME_MAGIC: u32 = 0x000f_c613;
pub const LIBIME_VERSION: u32 = 2;
pub const LIBIME_LEGACY_VERSION: u32 = 1;
const NO_VALUE: i32 = 0x7fc0_0001_u32 as i32;
const VALUE_SIZE: usize = 4;
const HANZI_SEPARATOR: u8 = b'!';

// ---------------------------------------------------------------------------
// 拼音音节表
// ---------------------------------------------------------------------------

fn pinyin_map() -> &'static BTreeMap<&'static str, (u8, u8)> {
    static MAP: std::sync::OnceLock<BTreeMap<&'static str, (u8, u8)>> = std::sync::OnceLock::new();
    MAP.get_or_init(|| {
        let mut map = BTreeMap::new();
        for token in pinyin_data::PINYIN_DATA.split(',') {
            if token.is_empty() {
                continue;
            }
            let parts: Vec<&str> = token.split(':').collect();
            if parts.len() != 3 {
                continue;
            }
            if let (Ok(initial), Ok(final_)) = (parts[1].parse::<u8>(), parts[2].parse::<u8>()) {
                map.insert(parts[0], (initial, final_));
            }
        }
        map
    })
}

fn encode_syllable(syllable: &str) -> Option<(u8, u8)> {
    if let Some(&pair) = pinyin_map().get(syllable) {
        return Some(pair);
    }
    // VE_UE 模糊别名：lue/nue 与 lve/nve 同码。
    if let Some(stem) = syllable.strip_suffix("ue") {
        let canonical = format!("{stem}ve");
        return pinyin_map().get(canonical.as_str()).copied();
    }
    None
}

fn decode_syllable(initial: u8, final_: u8) -> Option<String> {
    let i = initial.checked_sub(65)? as usize;
    let f = final_.checked_sub(65)? as usize;
    let initial_name = pinyin_data::INITIAL_NAMES.get(i)?;
    let final_name = pinyin_data::FINAL_NAMES.get(f)?;
    Some(format!("{initial_name}{final_name}"))
}

/// 每音节 2 字节 → `'` 分隔拼音；任一音节无法解码时返回 None。
fn decode_full_pinyin(data: &[u8]) -> Option<String> {
    if data.is_empty() || !data.len().is_multiple_of(2) {
        return None;
    }
    let mut syllables = Vec::with_capacity(data.len() / 2);
    for pair in data.as_chunks::<2>().0 {
        let syllable = decode_syllable(pair[0], pair[1])?;
        if syllable.is_empty() {
            return None;
        }
        syllables.push(syllable);
    }
    Some(syllables.join("'"))
}

// ---------------------------------------------------------------------------
// DATrie<float> 序列化数据
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct Block {
    prev: i32,
    next: i32,
    num: i16,
    reject: i16,
    trial: i32,
    ehead: i32,
}

/// libime `DATrie<float>` 的原始结构；load/save 保持字段逐字节对称。
#[derive(Clone, Debug)]
pub struct LibimeTrie {
    tail: Vec<u8>,
    base: Vec<i32>,
    check: Vec<i32>,
    bhead_f: i32,
    bhead_c: i32,
    bhead_o: i32,
    sibling: Vec<u8>,
    child: Vec<u8>,
    blocks: Vec<Block>,
}

fn be_u32(data: &[u8], offset: usize) -> Result<u32> {
    let bytes = data
        .get(offset..offset.saturating_add(4))
        .ok_or_else(|| import_error("libimebin", format!("libime trie 数据截断于偏移 {offset}")))?;
    Ok(u32::from_be_bytes(bytes.try_into().expect("4 bytes")))
}

fn be_i32(data: &[u8], offset: usize) -> Result<i32> {
    Ok(be_u32(data, offset)? as i32)
}

fn be_i16(data: &[u8], offset: usize) -> Result<i16> {
    let bytes = data
        .get(offset..offset.saturating_add(2))
        .ok_or_else(|| import_error("libimebin", format!("libime trie 数据截断于偏移 {offset}")))?;
    Ok(i16::from_be_bytes(bytes.try_into().expect("2 bytes")))
}

impl LibimeTrie {
    /// 从解压后的 trie 字节流读入（不含 magic/version 外壳）。
    pub fn load(data: &[u8]) -> Result<Self> {
        let tail_len = be_u32(data, 0)? as usize;
        let size = be_u32(data, 4)? as usize;
        if size == 0 || !size.is_multiple_of(256) {
            return Err(import_error("libimebin", "libime trie 节点数无效"));
        }
        let mut offset: usize = 8;
        let tail = data
            .get(offset..offset.saturating_add(tail_len))
            .ok_or_else(|| import_error("libimebin", "libime trie tail 数据截断"))?
            .to_vec();
        offset += tail_len;
        let mut base = Vec::with_capacity(size);
        let mut check = Vec::with_capacity(size);
        for _ in 0..size {
            base.push(be_i32(data, offset)?);
            check.push(be_i32(data, offset + 4)?);
            offset += 8;
        }
        let bhead_f = be_i32(data, offset)?;
        let bhead_c = be_i32(data, offset + 4)?;
        let bhead_o = be_i32(data, offset + 8)?;
        offset += 12;
        let mut sibling = Vec::with_capacity(size);
        let mut child = Vec::with_capacity(size);
        for _ in 0..size {
            let pair = data
                .get(offset..offset + 2)
                .ok_or_else(|| import_error("libimebin", "libime trie ninfo 数据截断"))?;
            sibling.push(pair[0]);
            child.push(pair[1]);
            offset += 2;
        }
        let mut blocks = Vec::with_capacity(size >> 8);
        for _ in 0..(size >> 8) {
            blocks.push(Block {
                prev: be_i32(data, offset)?,
                next: be_i32(data, offset + 4)?,
                num: be_i16(data, offset + 8)?,
                reject: be_i16(data, offset + 10)?,
                trial: be_i32(data, offset + 12)?,
                ehead: be_i32(data, offset + 16)?,
            });
            offset += 20;
        }
        if offset != data.len() {
            return Err(import_error("libimebin", "libime trie 数据长度与结构不符"));
        }
        Ok(Self {
            tail,
            base,
            check,
            bhead_f,
            bhead_c,
            bhead_o,
            sibling,
            child,
            blocks,
        })
    }

    /// 序列化为 libime `DATrie<float>` 字节流（不含外壳）。
    pub fn save(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(
            8 + self.tail.len()
                + 8 * self.base.len()
                + 12
                + 2 * self.base.len()
                + 20 * self.blocks.len(),
        );
        out.extend_from_slice(&(self.tail.len() as u32).to_be_bytes());
        out.extend_from_slice(&(self.base.len() as u32).to_be_bytes());
        out.extend_from_slice(&self.tail);
        for i in 0..self.base.len() {
            out.extend_from_slice(&self.base[i].to_be_bytes());
            out.extend_from_slice(&self.check[i].to_be_bytes());
        }
        out.extend_from_slice(&self.bhead_f.to_be_bytes());
        out.extend_from_slice(&self.bhead_c.to_be_bytes());
        out.extend_from_slice(&self.bhead_o.to_be_bytes());
        for i in 0..self.base.len() {
            out.push(self.sibling[i]);
            out.push(self.child[i]);
        }
        for block in &self.blocks {
            out.extend_from_slice(&block.prev.to_be_bytes());
            out.extend_from_slice(&block.next.to_be_bytes());
            out.extend_from_slice(&block.num.to_be_bytes());
            out.extend_from_slice(&block.reject.to_be_bytes());
            out.extend_from_slice(&block.trial.to_be_bytes());
            out.extend_from_slice(&block.ehead.to_be_bytes());
        }
        out
    }

    /// 从节点的 check 链还原根到该节点的路径字节。
    fn key_of(&self, index: usize) -> Option<Vec<u8>> {
        let mut key = Vec::new();
        let mut current = index;
        let mut guard = 0;
        while current != 0 && guard < 4096 {
            guard += 1;
            let parent = usize::try_from(self.check.get(current).copied()?).ok()?;
            let parent_base = i64::from(*self.base.get(parent)?);
            if parent_base < 0 {
                return None;
            }
            key.push((parent_base ^ current as i64) as u8);
            current = parent;
        }
        (current == 0).then(|| {
            key.reverse();
            key
        })
    }

    /// 枚举全部键值对（节点值与 tail 值两种存储形态）。
    pub fn enumerate(&self) -> Vec<(Vec<u8>, f32)> {
        let mut out = Vec::new();
        for i in 0..self.base.len() {
            if self.check[i] < 0 {
                continue;
            }
            let Some(mut key) = self.key_of(i) else {
                continue;
            };
            if self.base[i] >= 0 {
                // cedar 中带节点值的 trie 节点 child 标签为 0；据此区别于普通内部节点。
                if self.child[i] != 0 {
                    continue;
                }
                let value_index = self.base[i] as usize;
                if value_index >= self.base.len() || self.check[value_index] != i as i32 {
                    continue;
                }
                let bits = self.base[value_index];
                if bits != NO_VALUE {
                    out.push((key, f32::from_bits(bits as u32)));
                }
            } else {
                let offset = (-self.base[i]) as usize;
                let mut len = 0;
                while offset + len < self.tail.len() && self.tail[offset + len] != 0 {
                    len += 1;
                }
                let value_offset = offset + len + 1;
                let Some(bytes) = self.tail.get(value_offset..value_offset + VALUE_SIZE) else {
                    continue;
                };
                key.extend_from_slice(&self.tail[offset..offset + len]);
                let bits = i32::from_le_bytes(bytes.try_into().expect("4 bytes"));
                out.push((key, f32::from_bits(bits as u32)));
            }
        }
        out
    }

    /// 以 cedar 的插入顺序构造 trie，序列化布局与 libime `DATrie<float>` 一致。
    pub fn build(pairs: &[(Vec<u8>, f32)]) -> Result<Self> {
        let mut cedar = CedarBuilder::new();
        for (key, value) in pairs {
            cedar.set(key, *value);
        }
        cedar.shrink_tail();
        Ok(cedar.into_trie())
    }
}

// ---------------------------------------------------------------------------
// cedar 双数组 Trie 构建期状态与算法
// ---------------------------------------------------------------------------

const MAX_ALLOC_SIZE: usize = 1 << 16;
const MAX_TRIAL: i32 = 1;

#[derive(Clone, Copy, Default)]
struct ArrayNode {
    base: i32,
    check: i32,
}

#[derive(Clone, Copy, Default)]
struct NinfoNode {
    sibling: u8,
    child: u8,
}

#[derive(Clone, Copy)]
enum Head {
    F,
    C,
    O,
}

/// 构建期的可变状态；`shrink_tail` 后转为只读的 `LibimeTrie` 序列化视图。
struct CedarBuilder {
    array: Vec<ArrayNode>,
    array_len: usize,
    tail: Vec<u8>,
    tail_len: usize,
    tail0: Vec<i32>,
    ninfo: Vec<NinfoNode>,
    ninfo_len: usize,
    block: Vec<Block>,
    block_len: usize,
    bhead_f: i32,
    bhead_c: i32,
    bhead_o: i32,
    reject: [i32; 257],
}

impl CedarBuilder {
    fn new() -> Self {
        let mut builder = Self {
            array: Vec::new(),
            array_len: 0,
            tail: Vec::new(),
            tail_len: 0,
            tail0: Vec::new(),
            ninfo: Vec::new(),
            ninfo_len: 0,
            block: Vec::new(),
            block_len: 0,
            bhead_f: 0,
            bhead_c: 0,
            bhead_o: 0,
            reject: [0; 257],
        };
        builder.init();
        builder
    }

    fn size(&self) -> usize {
        self.ninfo_len
    }

    fn capacity(&self) -> usize {
        self.array_len
    }

    fn init(&mut self) {
        self.bhead_f = 0;
        self.bhead_c = 0;
        self.bhead_o = 0;
        self.tail0.clear();
        self.array_resize(256);
        self.array[0] = ArrayNode { base: 0, check: -1 };
        for (i, node) in self.array.iter_mut().enumerate().take(256).skip(1) {
            *node = ArrayNode {
                base: if i == 1 { -255 } else { -(i as i32 - 1) },
                check: if i == 255 { -1 } else { -(i as i32 + 1) },
            };
        }
        self.ninfo_resize(256);
        self.block_resize(1);
        self.block[0].ehead = 1;
        self.tail_resize(0);
        self.tail_resize(VALUE_SIZE);
        for (i, reject) in self.reject.iter_mut().enumerate() {
            *reject = i as i32 + 1;
        }
    }

    fn array_resize(&mut self, new_len: usize) {
        self.array.resize(new_len, ArrayNode::default());
        self.array_len = new_len;
    }

    fn ninfo_resize(&mut self, new_len: usize) {
        self.ninfo.resize(new_len, NinfoNode::default());
        self.ninfo_len = new_len;
    }

    fn block_resize(&mut self, new_len: usize) {
        self.block.resize(
            new_len,
            Block {
                prev: 0,
                next: 0,
                num: 256,
                reject: 257,
                trial: 0,
                ehead: 0,
            },
        );
        self.block_len = new_len;
    }

    fn tail_resize(&mut self, new_len: usize) {
        self.tail.resize(new_len, 0);
        self.tail_len = new_len;
    }

    /// 越过 `tail_len` 的读按 cedar 的清零物理缓冲语义返回 0。
    fn tail_byte(&self, index: usize) -> u8 {
        self.tail.get(index).copied().unwrap_or(0)
    }

    fn store_tail_value(&mut self, offset: usize, value: f32) {
        self.tail[offset..offset + VALUE_SIZE].copy_from_slice(&value.to_bits().to_le_bytes());
    }

    fn load_tail_value(&self, offset: usize) -> i32 {
        let mut bytes = [0u8; VALUE_SIZE];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = self.tail_byte(offset + i);
        }
        i32::from_le_bytes(bytes)
    }

    // -------------------------------------------------------------- 插入

    fn set(&mut self, key: &[u8], value: f32) {
        let mut from = 0usize;
        let mut offset = 0i64;
        let mut pos = 0usize;
        self.update(key, &mut from, &mut offset, &mut pos, value);
    }

    fn update(
        &mut self,
        key: &[u8],
        from: &mut usize,
        offset: &mut i64,
        pos: &mut usize,
        value: f32,
    ) {
        let len = key.len();
        let had_traversal_offset = *offset != 0;
        if *offset == 0 {
            loop {
                if self.array[*from].base < 0 {
                    break;
                }
                if *pos == len {
                    let to = self.follow(from, 0);
                    self.array[to].base = value.to_bits() as i32;
                    return;
                }
                *from = self.follow(from, key[*pos]);
                *pos += 1;
            }
            *offset = -i64::from(self.array[*from].base);
        }

        if *offset >= VALUE_SIZE as i64 {
            let pos_orig = *pos;
            let tail_base = *offset - pos_orig as i64;
            let tail_index = |pos: usize| (tail_base + pos as i64) as usize;
            while *pos < len && key[*pos] == self.tail_byte(tail_index(*pos)) {
                *pos += 1;
            }
            if *pos == len && self.tail_byte(tail_index(*pos)) == 0 {
                self.store_tail_value(tail_index(len) + 1, value);
                return;
            }

            if had_traversal_offset {
                let mut offset2 = -i64::from(self.array[*from].base);
                while offset2 < *offset {
                    *from = self.follow(from, self.tail_byte(offset2 as usize));
                    offset2 += 1;
                }
            }
            for &byte in &key[pos_orig..*pos].to_vec() {
                *from = self.follow(from, byte);
            }

            let mut moved = (*pos - pos_orig) as i64;
            if self.tail_byte(tail_index(*pos)) != 0 {
                let to_old = self.follow(from, self.tail_byte(tail_index(*pos)));
                moved += 1;
                self.array[to_old].base = -((*offset + moved) as i32);
                moved -= 1 + VALUE_SIZE as i64;
            }
            moved += *offset;
            let mut i = *offset;
            while i <= moved {
                self.tail0.push(i as i32);
                i += 1 + VALUE_SIZE as i64;
            }

            if *pos == len || self.tail_byte(tail_index(*pos)) == 0 {
                let to = self.follow(from, 0);
                if *pos == len {
                    self.array[to].base = value.to_bits() as i32;
                    return;
                }
                self.array[to].base = self.load_tail_value(tail_index(*pos) + 1);
            }
            *from = self.follow(from, key[*pos]);
            *pos += 1;
        }

        let needed = len - *pos + 1 + VALUE_SIZE;
        if *pos == len && !self.tail0.is_empty() {
            let offset0 = self.tail0.pop().expect("tail0 非空") as usize;
            self.tail[offset0] = 0;
            self.array[*from].base = -(offset0 as i32);
            self.store_tail_value(offset0 + 1, value);
            return;
        }

        self.array[*from].base = -(self.tail_len as i32);
        let old_length = self.tail_len;
        let write_pos = *pos;
        self.tail_resize(self.tail_len + needed);
        while *pos < len {
            self.tail[old_length + *pos - write_pos] = key[*pos];
            *pos += 1;
        }
        self.store_tail_value(old_length - write_pos + len + 1, value);
    }

    /// 沿标签下行；必要时新建节点或搬迁冲突子树。
    fn follow(&mut self, from: &mut usize, label: u8) -> usize {
        let node_base = self.array[*from].base;
        if node_base < 0 {
            let to = self.pop_enode(node_base, label, *from);
            self.push_sibling(*from, to ^ label as usize, label, false);
            return to;
        }
        let slot = (node_base as usize) ^ (label as usize);
        if self.array[slot].check < 0 {
            let to = self.pop_enode(node_base, label, *from);
            self.push_sibling(*from, to ^ label as usize, label, true);
            to
        } else if self.array[slot].check != *from as i32 {
            self.resolve(from, node_base, label)
        } else {
            slot
        }
    }

    // -------------------------------------------------------------- 空闲槽

    fn head(&self, head: Head) -> i32 {
        match head {
            Head::F => self.bhead_f,
            Head::C => self.bhead_c,
            Head::O => self.bhead_o,
        }
    }

    fn set_head(&mut self, head: Head, value: i32) {
        match head {
            Head::F => self.bhead_f = value,
            Head::C => self.bhead_c = value,
            Head::O => self.bhead_o = value,
        }
    }

    fn pop_block(&mut self, bi: usize, head_in: Head, last: bool) {
        if last {
            self.set_head(head_in, 0);
        } else {
            let prev = self.block[bi].prev as usize;
            let next = self.block[bi].next as usize;
            self.block[prev].next = next as i32;
            self.block[next].prev = prev as i32;
            if bi as i32 == self.head(head_in) {
                self.set_head(head_in, next as i32);
            }
        }
    }

    fn push_block(&mut self, bi: usize, head_out: Head, empty: bool) {
        if empty {
            self.block[bi].prev = bi as i32;
            self.block[bi].next = bi as i32;
            self.set_head(head_out, bi as i32);
        } else {
            let head = self.head(head_out) as usize;
            let tail_out = self.block[head].prev as usize;
            self.block[bi].prev = tail_out as i32;
            self.block[bi].next = head as i32;
            self.block[tail_out].next = bi as i32;
            self.block[head].prev = bi as i32;
            self.set_head(head_out, bi as i32);
        }
    }

    fn transfer_block(&mut self, bi: usize, head_in: Head, head_out: Head) {
        let last = bi == self.block[bi].next as usize;
        self.pop_block(bi, head_in, last);
        let empty = self.head(head_out) == 0 && self.block[bi].num != 0;
        self.push_block(bi, head_out, empty);
    }

    fn find_place(&mut self) -> i32 {
        if self.bhead_c != 0 {
            return self.block[self.bhead_c as usize].ehead;
        }
        if self.bhead_o != 0 {
            return self.block[self.bhead_o as usize].ehead;
        }
        self.add_block() << 8
    }

    fn find_place_labels(&mut self, child: &[u8], first: usize, last: usize) -> i32 {
        if self.bhead_o != 0 {
            let mut bi = self.bhead_o as usize;
            let bz = self.block[self.bhead_o as usize].prev as usize;
            let nc = (last - first) as i16;
            loop {
                if self.block[bi].num >= nc && nc < self.block[bi].reject {
                    let mut e = self.block[bi].ehead;
                    loop {
                        let base_index = (e as usize) ^ (child[first] as usize);
                        let mut p = first;
                        loop {
                            p += 1;
                            if self.array[base_index ^ (child[p] as usize)].check >= 0 {
                                break;
                            }
                            if p + 1 == last {
                                self.block[bi].ehead = e;
                                return self.block[bi].ehead;
                            }
                        }
                        e = -self.array[e as usize].check;
                        if e == self.block[bi].ehead {
                            break;
                        }
                    }
                }
                self.block[bi].reject = nc;
                if i32::from(self.block[bi].reject) < self.reject[self.block[bi].num as usize] {
                    self.reject[self.block[bi].num as usize] = i32::from(self.block[bi].reject);
                }
                let bi_next = self.block[bi].next as usize;
                self.block[bi].trial += 1;
                if self.block[bi].trial == MAX_TRIAL {
                    self.transfer_block(bi, Head::O, Head::C);
                }
                if bi == bz {
                    break;
                }
                bi = bi_next;
            }
        }
        self.add_block() << 8
    }

    fn add_block(&mut self) -> i32 {
        let size = self.size();
        if size == self.capacity() {
            let new_capacity = self.capacity()
                + if size >= MAX_ALLOC_SIZE {
                    MAX_ALLOC_SIZE
                } else {
                    size
                };
            self.array_resize(new_capacity);
            self.block_resize(size >> 8);
        }
        self.block_resize(self.block_len + 1);
        self.block[size >> 8].ehead = size as i32;
        self.array[size].base = -((size + 255) as i32);
        self.array[size].check = -((size + 1) as i32);
        for (i, node) in self
            .array
            .iter_mut()
            .enumerate()
            .take(size + 255)
            .skip(size + 1)
        {
            node.base = -(i as i32 - 1);
            node.check = -(i as i32 + 1);
        }
        self.array[size + 255].base = -((size + 254) as i32);
        self.array[size + 255].check = -(size as i32);
        let empty = self.bhead_o == 0;
        self.push_block(size >> 8, Head::O, empty);
        self.ninfo_resize(size + 256);
        (self.size() >> 8) as i32 - 1
    }

    fn pop_enode(&mut self, node_base: i32, label: u8, from: usize) -> usize {
        let e = if node_base < 0 {
            self.find_place() as usize
        } else {
            (node_base as usize) ^ (label as usize)
        };
        let bi = e >> 8;
        self.block[bi].num -= 1;
        if self.block[bi].num == 0 {
            if bi != 0 {
                self.transfer_block(bi, Head::C, Head::F);
            }
        } else {
            let eb = self.array[e].base;
            let ec = self.array[e].check;
            self.array[(-eb) as usize].check = ec;
            self.array[(-ec) as usize].base = eb;
            if e as i32 == self.block[bi].ehead {
                self.block[bi].ehead = -ec;
            }
            if bi != 0 && self.block[bi].num == 1 && self.block[bi].trial != MAX_TRIAL {
                self.transfer_block(bi, Head::O, Head::C);
            }
        }
        self.array[e].base = if label != 0 { -1 } else { 0 };
        self.array[e].check = from as i32;
        if node_base < 0 {
            self.array[from].base = (e ^ (label as usize)) as i32;
        }
        e
    }

    fn push_enode(&mut self, e: usize) {
        let bi = e >> 8;
        self.block[bi].num += 1;
        if self.block[bi].num == 1 {
            self.block[bi].ehead = e as i32;
            self.array[e].base = -(e as i32);
            self.array[e].check = -(e as i32);
            if bi != 0 {
                self.transfer_block(bi, Head::F, Head::C);
            }
        } else {
            let prev = self.block[bi].ehead as usize;
            let next = (-self.array[prev].check) as usize;
            self.array[e].base = -(prev as i32);
            self.array[e].check = -(next as i32);
            self.array[prev].check = -(e as i32);
            self.array[next].base = -(e as i32);
            if (self.block[bi].num == 2 || self.block[bi].trial == MAX_TRIAL) && bi != 0 {
                self.transfer_block(bi, Head::C, Head::O);
            }
            self.block[bi].trial = 0;
        }
        if i32::from(self.block[bi].reject) < self.reject[self.block[bi].num as usize] {
            self.block[bi].reject = self.reject[self.block[bi].num as usize] as i16;
        }
        self.ninfo[e] = NinfoNode::default();
    }

    fn push_sibling(&mut self, from: usize, node_base: usize, label: u8, flag: bool) {
        let mut use_child = true;
        let mut index = from;
        let mut c = self.ninfo[from].child;
        if flag && label > c {
            loop {
                use_child = false;
                index = node_base ^ (c as usize);
                c = self.ninfo[index].sibling;
                if c == 0 || c >= label {
                    break;
                }
            }
        }
        self.ninfo[node_base ^ (label as usize)].sibling = c;
        if use_child {
            self.ninfo[index].child = label;
        } else {
            self.ninfo[index].sibling = label;
        }
    }

    fn consult(&self, base_n: i32, base_p: i32, mut c_n: u8, mut c_p: u8) -> bool {
        loop {
            c_n = self.ninfo[(base_n as usize) ^ (c_n as usize)].sibling;
            c_p = self.ninfo[(base_p as usize) ^ (c_p as usize)].sibling;
            if c_n == 0 || c_p == 0 {
                break;
            }
        }
        c_p != 0
    }

    fn set_child(
        &self,
        p: &mut [u8; 256],
        mut index: usize,
        node_base: i32,
        mut c: u8,
        label: u8,
        has_label: bool,
    ) -> usize {
        if c == 0 {
            p[index] = c;
            index += 1;
            c = self.ninfo[(node_base as usize) ^ (c as usize)].sibling;
        }
        if has_label {
            while c != 0 && c < label {
                p[index] = c;
                index += 1;
                c = self.ninfo[(node_base as usize) ^ (c as usize)].sibling;
            }
            p[index] = label;
            index += 1;
        }
        while c != 0 {
            p[index] = c;
            index += 1;
            c = self.ninfo[(node_base as usize) ^ (c as usize)].sibling;
        }
        index
    }

    fn resolve(&mut self, from_n: &mut usize, base_n: i32, label_n: u8) -> usize {
        let to_pn = (base_n as usize) ^ (label_n as usize);
        let from_p = self.array[to_pn].check as usize;
        let base_p = self.array[from_p].base;
        let flag = self.consult(
            base_n,
            base_p,
            self.ninfo[*from_n].child,
            self.ninfo[from_p].child,
        );
        let mut child = [0u8; 256];
        let first = 0usize;
        let last = if flag {
            self.set_child(
                &mut child,
                first,
                base_n,
                self.ninfo[*from_n].child,
                label_n,
                true,
            )
        } else {
            self.set_child(
                &mut child,
                first,
                base_p,
                self.ninfo[from_p].child,
                0,
                false,
            )
        };
        let place = if first + 1 == last {
            self.find_place()
        } else {
            self.find_place_labels(&child, first, last)
        };
        let new_base = (place as usize) ^ (child[first] as usize);
        let from = if flag { *from_n } else { from_p };
        let old_base = if flag { base_n } else { base_p };
        if flag && child[first] == label_n {
            self.ninfo[from].child = label_n;
        }
        self.array[from].base = new_base as i32;
        for pi in first..last {
            let to = self.pop_enode(new_base as i32, child[pi], from);
            let to_old = (old_base as usize) ^ (child[pi] as usize);
            self.ninfo[to].sibling = if pi + 1 == last { 0 } else { child[pi + 1] };
            if flag && to_old == to_pn {
                continue;
            }
            self.array[to].base = self.array[to_old].base;
            if self.array[to].base > 0 && child[pi] != 0 {
                let mut c = self.ninfo[to_old].child;
                self.ninfo[to].child = c;
                loop {
                    let slot = (self.array[to].base as usize) ^ (c as usize);
                    self.array[slot].check = to as i32;
                    c = self.ninfo[slot].sibling;
                    if c == 0 {
                        break;
                    }
                }
            }
            if !flag && to_old == *from_n {
                *from_n = to;
            }
            if !flag && to_old == to_pn {
                self.push_sibling(*from_n, to_pn ^ (label_n as usize), label_n, true);
                self.ninfo[to_old].child = 0;
                self.array[to_old].base = if label_n != 0 { -1 } else { 0 };
                self.array[to_old].check = *from_n as i32;
            } else {
                self.push_enode(to_old);
            }
        }
        if flag {
            new_base ^ (label_n as usize)
        } else {
            to_pn
        }
    }

    // -------------------------------------------------------------- 序列化

    /// 压缩 tail 区：按节点序重建 suffix + 值，丢弃历史空洞。
    fn shrink_tail(&mut self) {
        let mut compact = vec![0u8; VALUE_SIZE];
        for to in 0..self.size() {
            if self.array[to].check < 0
                || self.array[self.array[to].check as usize].base == to as i32
                || self.array[to].base >= 0
            {
                continue;
            }
            let source = (-self.array[to].base) as usize;
            self.array[to].base = -(compact.len() as i32);
            let mut i = 0usize;
            loop {
                let byte = self.tail_byte(source + i);
                compact.push(byte);
                i += 1;
                if byte == 0 {
                    break;
                }
            }
            compact.extend_from_slice(&self.load_tail_value(source + i).to_le_bytes());
        }
        self.tail_len = compact.len();
        self.tail = compact;
        self.tail0.clear();
    }

    fn into_trie(self) -> LibimeTrie {
        // array 按容量倍增，而序列化只写出 ninfo 的逻辑长度（Size）。
        let size = self.ninfo_len;
        LibimeTrie {
            tail: self.tail,
            base: self.array[..size].iter().map(|node| node.base).collect(),
            check: self.array[..size].iter().map(|node| node.check).collect(),
            bhead_f: self.bhead_f,
            bhead_c: self.bhead_c,
            bhead_o: self.bhead_o,
            sibling: self.ninfo[..size].iter().map(|node| node.sibling).collect(),
            child: self.ninfo[..size].iter().map(|node| node.child).collect(),
            blocks: self.block[..self.block_len].to_vec(),
        }
    }
}

// ---------------------------------------------------------------------------
// libime zstd 压缩链路（128B 外层 / 4096B 过滤器缓冲）
// ---------------------------------------------------------------------------

const FILTER_BUFFER_SIZE: usize = 4096;
const OUTER_BUFFER_SIZE: usize = 128;

struct LibimeZstdWriter {
    encoder: Encoder<'static>,
    sink: Vec<u8>,
    filter: [u8; FILTER_BUFFER_SIZE],
    filter_ptr: usize,
    filter_eptr: usize,
    outer: [u8; OUTER_BUFFER_SIZE],
    outer_count: usize,
    write_started: bool,
    eof: bool,
}

impl LibimeZstdWriter {
    fn new() -> Result<Self> {
        let mut encoder = Encoder::new(0)
            .map_err(|e| export_error("libimebin", format!("无法创建 zstd 压缩上下文: {e}")))?;
        encoder
            .set_parameter(CParameter::ChecksumFlag(true))
            .map_err(|e| export_error("libimebin", format!("zstd 校验和参数设置失败: {e}")))?;
        Ok(Self {
            encoder,
            sink: Vec::new(),
            filter: [0; FILTER_BUFFER_SIZE],
            filter_ptr: 0,
            filter_eptr: 0,
            outer: [0; OUTER_BUFFER_SIZE],
            outer_count: 0,
            write_started: false,
            eof: false,
        })
    }

    fn write(&mut self, mut data: &[u8]) -> Result<()> {
        while !data.is_empty() {
            let n = data.len().min(OUTER_BUFFER_SIZE - self.outer_count);
            self.outer[self.outer_count..self.outer_count + n].copy_from_slice(&data[..n]);
            self.outer_count += n;
            data = &data[n..];
            if self.outer_count == OUTER_BUFFER_SIZE {
                self.flush_outer()?;
            }
        }
        Ok(())
    }

    fn flush_outer(&mut self) -> Result<()> {
        if self.outer_count == 0 {
            return Ok(());
        }
        let count = self.outer_count;
        self.outer_count = 0;
        let pending = self.outer[..count].to_vec();
        self.symmetric_write(&pending)
    }

    fn symmetric_write(&mut self, input: &[u8]) -> Result<()> {
        self.begin_write();
        let mut offset = 0usize;
        while offset < input.len() {
            if self.filter_ptr == self.filter_eptr && !self.flush_filter() {
                break;
            }
            let (again, consumed) = self.filter(&input[offset..], false)?;
            if !again {
                self.flush_filter();
                break;
            }
            offset += consumed;
            if consumed == 0 {
                self.flush_filter();
                break;
            }
        }
        Ok(())
    }

    fn begin_write(&mut self) {
        if !self.write_started {
            self.write_started = true;
            self.filter_ptr = 0;
            self.filter_eptr = self.filter.len();
        }
    }

    fn flush_filter(&mut self) -> bool {
        let count = self.filter_ptr;
        if count > 0 {
            self.sink.extend_from_slice(&self.filter[..count]);
        }
        self.filter_ptr = 0;
        self.filter_eptr = self.filter.len();
        count != 0
    }

    /// 返回（是否需继续调用，消费的输入字节数）。
    fn filter(&mut self, input: &[u8], finish: bool) -> Result<(bool, usize)> {
        if self.eof && input.is_empty() {
            return Ok((false, 0));
        }
        let mut in_buf = InBuffer::around(input);
        let produced;
        {
            let mut out_buf =
                OutBuffer::around(&mut self.filter[self.filter_ptr..self.filter_eptr]);
            self.encoder
                .run(&mut in_buf, &mut out_buf)
                .map_err(|e| export_error("libimebin", format!("libime 词库压缩失败: {e}")))?;
            if finish {
                let remaining = self.encoder.finish(&mut out_buf, false).map_err(|e| {
                    export_error("libimebin", format!("libime 词库压缩收尾失败: {e}"))
                })?;
                self.eof = remaining == 0;
            }
            produced = out_buf.pos();
        }
        self.filter_ptr += produced;
        let again = if finish { !self.eof } else { true };
        Ok((again, in_buf.pos()))
    }

    fn close(&mut self) -> Result<()> {
        self.flush_outer()?;
        self.begin_write();
        let mut again = true;
        while again {
            if self.filter_ptr != self.filter_eptr {
                again = self.filter(&[], true)?.0;
            }
            self.flush_filter();
        }
        Ok(())
    }
}

/// 以 libime 的压缩链路压缩任意字节流（供 golden bytes 校验与导出复用）。
pub fn libime_zstd_compress(data: &[u8]) -> Result<Vec<u8>> {
    let mut writer = LibimeZstdWriter::new()?;
    writer.write(data)?;
    writer.close()?;
    Ok(writer.sink)
}

fn decompress_libime(data: &[u8]) -> Result<Vec<u8>> {
    zstd::stream::decode_all(data)
        .map_err(|e| import_error("libimebin", format!("libime zstd 解压失败: {e}")))
}

fn header_and_trie(input: &[u8]) -> Result<(u32, Vec<u8>)> {
    if input.len() < 8 {
        return Err(import_error(
            "libimebin",
            "libime 二进制词库过短，缺少文件头",
        ));
    }
    let magic = be_u32(input, 0)?;
    if magic != LIBIME_MAGIC {
        return Err(import_error(
            "libimebin",
            format!("不是 libime 二进制词库: magic=0x{magic:08x}"),
        ));
    }
    let version = be_u32(input, 4)?;
    let raw = match version {
        LIBIME_LEGACY_VERSION => input[8..].to_vec(),
        LIBIME_VERSION => decompress_libime(&input[8..])?,
        other => {
            return Err(import_error(
                "libimebin",
                format!("不支持的 libime 二进制版本: {other}"),
            ));
        }
    };
    Ok((version, raw))
}

/// 读入参考输出后原样写出：锁定文件头、zstd 参数与 trie 序列化（字节级校验入口）。
pub fn recompress_libime_dict(input: &[u8]) -> Result<Vec<u8>> {
    let (version, raw) = header_and_trie(input)?;
    let trie = LibimeTrie::load(&raw)?;
    let compressed = if version == LIBIME_LEGACY_VERSION {
        trie.save()
    } else {
        libime_zstd_compress(&trie.save())?
    };
    let mut out = Vec::with_capacity(8 + compressed.len());
    out.extend_from_slice(&LIBIME_MAGIC.to_be_bytes());
    out.extend_from_slice(&version.to_be_bytes());
    out.extend_from_slice(&compressed);
    Ok(out)
}

// ---------------------------------------------------------------------------
// 导入 / 导出
// ---------------------------------------------------------------------------

fn build_key(entry: &WordEntry) -> Option<Vec<u8>> {
    if entry.word.is_empty() {
        return None;
    }
    let pinyin = entry.code.as_ref()?.get_primary_code_with("'");
    if pinyin.is_empty() {
        return None;
    }
    let mut key = Vec::with_capacity(pinyin.len() + entry.word.len() + 1);
    for syllable in pinyin.split('\'').filter(|s| !s.is_empty()) {
        let (initial, final_) = encode_syllable(syllable)?;
        key.push(initial);
        key.push(final_);
    }
    key.push(HANZI_SEPARATOR);
    key.extend_from_slice(entry.word.as_bytes());
    Some(key)
}

pub fn parse_libimebin(input: &[u8], _options: &ImportOptions) -> Result<Vec<WordEntry>> {
    let (_, raw) = header_and_trie(input)?;
    let trie = LibimeTrie::load(&raw)?;
    let mut entries = Vec::new();
    for (key, value) in trie.enumerate() {
        let Some(separator) = key.iter().position(|&b| b == HANZI_SEPARATOR) else {
            continue;
        };
        if separator == 0 || separator % 2 != 0 || separator == key.len() - 1 {
            continue;
        }
        let word = String::from_utf8_lossy(&key[separator + 1..]).into_owned();
        let Some(pinyin) = decode_full_pinyin(&key[..separator]) else {
            continue;
        };
        let syllables: Vec<String> = pinyin.split('\'').map(str::to_string).collect();
        entries.push(
            WordEntry::new(word)
                .with_rank(libime_rank_from_weight(value))
                .with_code(WordCode::from_single(syllables))
                .with_code_type(CodeType::Pinyin),
        );
    }
    Ok(entries)
}

pub fn export_libimebin(entries: &[WordEntry], _options: &ExportOptions) -> Result<ExportOutcome> {
    let mut pairs = Vec::new();
    for entry in entries {
        if let Some(key) = build_key(entry) {
            pairs.push((key, libime_weight_from_rank(entry.rank)));
        }
    }
    if pairs.is_empty() {
        return Err(export_error(
            "libimebin",
            "没有可导出的词条: 全部缺少拼音或无法编码。请确认使用了拼音编码生成器。",
        ));
    }
    let trie = LibimeTrie::build(&pairs)?;
    let compressed = libime_zstd_compress(&trie.save())?;
    let mut bytes = Vec::with_capacity(8 + compressed.len());
    bytes.extend_from_slice(&LIBIME_MAGIC.to_be_bytes());
    bytes.extend_from_slice(&LIBIME_VERSION.to_be_bytes());
    bytes.extend_from_slice(&compressed);
    Ok(ExportOutcome {
        entry_count: pairs.len(),
        bytes,
    })
}
