// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 微信输入法（wetype）目录型 LevelDB 词库。
//!
//! 该格式是目录而非字节流，故不走 `crate::traits` 的 `FormatImporter` / `FormatExporter`，
//! 而是提供目录型专用 API：`import_from_dir` / `export_to_dir`，由管道层按
//! `registry` 的 `is_directory` 元数据路由。
//!
//! 支持 WeType 3.0.4+ `user_kv_encrypted_v1` 加密目录：`.ldb`/`.log`/`CURRENT`/`MANIFEST`
//! 外层为 `WXKVENC1` 容器（`wxime_db.enc` 解包主密钥 + HKDF-SHA256 派生文件密钥 +
//! HMAC-SHA256 完整性校验 + AES-256-GCM 帧加解密），解密后仍是标准 LevelDB 文件格式。
//!
//! 纯 Rust 自实现 LevelDB 风格表（`.ldb`/`.sst`）与写前日志（`.log`）读写、
//! 键值与词条值编解码、Snappy 块解压（`snap`）与 CRC32C 校验（`crc32c`），
//! 不依赖原生 LevelDB；写入以追加 WriteBatch 到当前 WAL 的方式完成，
//! 保持与现有 WeType 目录词库的字节布局兼容。

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use imewl_core::error::{CoreError, Result};
use imewl_core::model::{CodeType, ExistingDataMode, WordCode, WordEntry};
use imewl_core::options::{ExportOptions, ImportOptions};
use sysinfo::{ProcessesToUpdate, System};

/// 与 `registry` 中登记的稳定格式 ID 一致。
pub const FORMAT_ID: &str = "wetype";

/// 值编码整体位移（解码减 6，编码加 6）。
const VALUE_SHIFT: u8 = 6;
const UDP_PREFIX: &[u8] = b"!u_d_v_p!";
const V2U_PREFIX: &[u8] = b"!v2u!";
const EN_FE_PREFIX: &[u8] = b"!en_fe!";
/// 解码后记录的固定 7 字节尾部魔数。
const FOOTER_MAGIC: [u8; 7] = [0xFA, 0xFA, 0xFA, 0x54, 0x9F, 0x54, 0x9F];
/// `v2u` / `en_fe` 无模板时的中间统计区长度。
const MINIMAL_BODY_LENGTH: usize = 40;
/// `u_d_v_p` 值载荷长度（不含 8 字节尾部）。
const INDEX_PAYLOAD_LENGTH: usize = 65;

const TABLE_MAGIC: u64 = 0xDB47_7524_8B80_FB57;
const FOOTER_SIZE: usize = 48;
const BLOCK_TRAILER_SIZE: usize = 5;
const BLOCK_SIZE: usize = 32768;

const LOG_FULL: u8 = 1;
const LOG_FIRST: u8 = 2;
const LOG_MIDDLE: u8 = 3;
const LOG_LAST: u8 = 4;

const CURRENT_FILE: &str = "CURRENT";
const LOCK_FILE: &str = "LOCK";

/// 微信输入法进程名（用于读写前的互斥检查）。
const IME_PROCESS_NAMES: &[&str] = &["WeType", "wetype_server", "WeTypeServer", "WeTypeSettings"];

type Database = BTreeMap<Vec<u8>, Vec<u8>>;

fn import_error(message: impl Into<String>) -> CoreError {
    CoreError::Import {
        file: FORMAT_ID.to_string(),
        message: message.into(),
        exception_type: None,
    }
}

fn export_error(message: impl Into<String>) -> CoreError {
    CoreError::Export {
        file: FORMAT_ID.to_string(),
        message: message.into(),
        exception_type: None,
    }
}

/// 目录型导入结果。
#[derive(Clone, Debug, Default)]
pub struct DirectoryImportOutcome {
    pub entries: Vec<WordEntry>,
    /// 单键解析失败的可读原因；不中断整体导入。
    pub errors: Vec<String>,
}

/// 目录型导出统计。
#[derive(Clone, Debug, Default)]
pub struct DirectoryExportOutcome {
    /// 实际参与写入的词条数（总词条数减去跳过数）。
    pub entry_count: usize,
    pub added: usize,
    pub updated: usize,
    pub deleted: usize,
    pub skipped: usize,
    /// 写入前创建的备份目录（同级 `{name}_backup_{stamp}`）。
    pub backup_directory: PathBuf,
}

// ---------------------------------------------------------------- varint / CRC32C

/// LevelDB 变长整数（最多 10 字节，越界与截断均报错）。
fn read_varint(data: &[u8], pos: &mut usize) -> Result<u64> {
    let mut result = 0u64;
    let mut shift = 0;
    loop {
        let byte = *data
            .get(*pos)
            .ok_or_else(|| import_error("LevelDB 变长整数被截断"))?;
        *pos += 1;
        result |= u64::from(byte & 0x7F) << shift;
        if byte & 0x80 == 0 {
            return Ok(result);
        }
        shift += 7;
        if shift >= 64 {
            return Err(import_error("LevelDB 变长整数溢出"));
        }
    }
}

fn write_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn read_u32_le(data: &[u8], at: usize) -> Result<u32> {
    let bytes = data
        .get(at..at + 4)
        .ok_or_else(|| import_error("LevelDB 数据被截断（u32）"))?;
    Ok(u32::from_le_bytes(bytes.try_into().expect("slice len 4")))
}

fn read_u64_le(data: &[u8], at: usize) -> Result<u64> {
    let bytes = data
        .get(at..at + 8)
        .ok_or_else(|| import_error("LevelDB 数据被截断（u64）"))?;
    Ok(u64::from_le_bytes(bytes.try_into().expect("slice len 8")))
}

/// LevelDB 对日志/块 CRC 的掩码：`((crc >> 15) | (crc << 17)) + 0xA282EAD8`。
pub fn crc32c_mask(crc: u32) -> u32 {
    (crc >> 15 | crc.wrapping_shl(17)).wrapping_add(0xA282_EAD8)
}

/// 带 LevelDB 掩码的 CRC32C（Castagnoli）。
pub fn masked_crc32c(data: &[u8]) -> u32 {
    crc32c_mask(crc32c::crc32c(data))
}

// ---------------------------------------------------------------- WXKVENC1 加密容器（WeType 3.0.4+）

/// 微信输入法 3.0.4+ user_kv_encrypted_v1 目录的加密文件容器编解码。
///
/// - wxime_db.enc：WXKVKEY1/2/3 头 + 16 字节 key_id + u32 块长 + WXKVBK01 包裹块
///   （固定密钥 KEK 的 AES-256-GCM，AAD 为 BK_MAGIC + key_id），解出 32 字节库主密钥；
///   尾部 28 字节为 metadata HKDF 子密钥对全前缀（空明文）的 GCM 校验标签。
/// - 每个数据文件为 WXKVENC1 容器：64 字节参数头（含 32 字节随机文件盐）+ 32 字节头 HMAC，
///   后续为若干 FRM1 帧（24 字节字段 + 12 字节随机 IV + 32 字节帧 HMAC + 密文 + 16 字节 GCM tag）。
///   文件 AES 密钥取 data HKDF 分支，HMAC 密钥取 metadata HKDF 分支（salt 为文件盐、info 后缀 key_id）。
pub mod crypto {
    use std::fs;
    use std::path::Path;

    use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
    use ring::hmac::{self, Context, HMAC_SHA256, Key, sign};
    use ring::rand::{SecureRandom, SystemRandom};

    use imewl_core::error::{CoreError, Result};

    pub const KEY_FILE_NAME: &str = "wxime_db.enc";
    const ENC_MAGIC: &[u8; 8] = b"WXKVENC1";
    const FRAME_MAGIC: &[u8; 4] = b"FRM1";
    const BK_MAGIC: &[u8; 12] = b"WXKVBK01\x01\x00\x00\x00";
    const FILE_HEADER_LEN: usize = 96;
    const FILE_PREFIX_LEN: usize = 64;
    const FRAME_PREFIX_LEN: usize = 36;
    const FRAME_HEADER_LEN: usize = 68;
    const TAG_LEN: usize = 16;
    const KEY_FILE_TAIL_LEN: usize = 28;

    /// BuiltinUserDbKeyProvider 解包 WXKVBK01 块使用的 32 字节 AES-256 密钥。
    const STATIC_WRAP_KEY: [u8; 32] = [
        0x90, 0xbd, 0x33, 0x59, 0x2f, 0xe3, 0xd6, 0xa9, 0x9b, 0xea, 0x97, 0x80, 0xdc, 0x0d, 0x4d,
        0x3b, 0xd7, 0x8a, 0x73, 0x4b, 0x27, 0x3c, 0xf8, 0xab, 0x9d, 0xf0, 0xc0, 0xb4, 0xfa, 0xa5,
        0xb6, 0xd9,
    ];

    const DATA_LABEL: &[u8] = b"wxime/kv/env/v1/data";
    const META_LABEL: &[u8] = b"wxime/kv/env/v1/metadata";
    const METADATA_KEY_INFO: &[u8] = b"wxime-user-db-metadata-v1";

    fn enc_err(message: impl Into<String>) -> CoreError {
        CoreError::Import {
            file: "wetype".to_string(),
            message: message.into(),
            exception_type: None,
        }
    }

    fn hkdf_sha256(ikm: &[u8], salt: &[u8], info: &[u8], out_len: usize) -> Vec<u8> {
        let prk = sign(&Key::new(HMAC_SHA256, salt), ikm);
        let prk_key = Key::new(HMAC_SHA256, prk.as_ref());
        let mut out = Vec::with_capacity(out_len);
        let mut prev: Vec<u8> = Vec::new();
        let mut counter = 1u8;
        while out.len() < out_len {
            let mut ctx = Context::with_key(&prk_key);
            ctx.update(&prev);
            ctx.update(info);
            ctx.update(&[counter]);
            prev = ctx.sign().as_ref().to_vec();
            out.extend_from_slice(&prev);
            counter = counter.wrapping_add(1);
        }
        out.truncate(out_len);
        out
    }

    fn aead_key(key: &[u8]) -> Result<LessSafeKey> {
        let unbound =
            UnboundKey::new(&AES_256_GCM, key).map_err(|_| enc_err("无效的 AES-256 密钥长度"))?;
        Ok(LessSafeKey::new(unbound))
    }

    fn nonce12(iv: &[u8]) -> Result<Nonce> {
        let bytes: [u8; 12] = iv
            .try_into()
            .map_err(|_| enc_err("加密容器 IV 长度不是 12 字节"))?;
        Ok(Nonce::assume_unique_for_key(bytes))
    }

    fn concat(parts: &[&[u8]]) -> Vec<u8> {
        let cap = parts.iter().map(|p| p.len()).sum();
        let mut out = Vec::with_capacity(cap);
        for part in parts {
            out.extend_from_slice(part);
        }
        out
    }

    fn hmac_tag(key: &[u8], parts: &[&[u8]]) -> Vec<u8> {
        let msg = concat(parts);
        sign(&Key::new(HMAC_SHA256, key), &msg).as_ref().to_vec()
    }

    fn hmac_check(key: &[u8], parts: &[&[u8]], tag: &[u8]) -> Result<()> {
        let msg = concat(parts);
        hmac::verify(&Key::new(HMAC_SHA256, key), &msg, tag)
            .map_err(|_| enc_err("加密文件 HMAC 校验失败"))
    }

    fn random_bytes(buf: &mut [u8]) -> Result<()> {
        SystemRandom::new()
            .fill(buf)
            .map_err(|_| enc_err("生成加密随机数失败"))
    }

    fn seal_gcm(key: &[u8], iv: &[u8], aad: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
        let lk = aead_key(key)?;
        let mut buf = plain.to_vec();
        lk.seal_in_place_append_tag(nonce12(iv)?, Aad::from(aad), &mut buf)
            .map_err(|_| enc_err("AES-GCM 加密失败"))?;
        Ok(buf)
    }

    fn open_gcm(key: &[u8], iv: &[u8], aad: &[u8], ct_and_tag: &[u8]) -> Result<Vec<u8>> {
        let lk = aead_key(key)?;
        let mut buf = ct_and_tag.to_vec();
        let plain = lk
            .open_in_place(nonce12(iv)?, Aad::from(aad), &mut buf)
            .map_err(|_| enc_err("AES-GCM 认证解密失败（密钥或数据不匹配）"))?;
        Ok(plain.to_vec())
    }

    fn file_keys(master_key: &[u8; 32], salt: &[u8], key_id: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let data_info = concat(&[DATA_LABEL, key_id]);
        let meta_info = concat(&[META_LABEL, key_id]);
        (
            hkdf_sha256(master_key, salt, &data_info, 32),
            hkdf_sha256(master_key, salt, &meta_info, 32),
        )
    }

    /// 一个加密词库目录的主密钥（来自 wxime_db.enc）。
    #[derive(Clone, Debug)]
    pub struct UserDbCrypto {
        master_key: [u8; 32],
        pub key_id: [u8; 16],
    }

    /// 加密 WAL 当前末尾状态（用于追加新加密帧）。
    #[derive(Clone, Debug)]
    pub struct LogTail {
        pub header64: Vec<u8>,
        pub max_frame: u32,
        pub next_frame_idx: u64,
        pub plain_len: u64,
    }

    pub fn is_encrypted(data: &[u8]) -> bool {
        data.starts_with(ENC_MAGIC)
    }

    impl UserDbCrypto {
        pub fn master_key(&self) -> &[u8; 32] {
            &self.master_key
        }

        /// 若目录存在 wxime_db.enc 则解出主密钥，否则返回 None（明文 LevelDB 目录）。
        pub fn from_db_dir(dir: &Path) -> Result<Option<Self>> {
            let path = dir.join(KEY_FILE_NAME);
            if !path.is_file() {
                return Ok(None);
            }
            let bytes = fs::read(&path)
                .map_err(|e| enc_err(format!("读取密钥文件 {} 失败: {e}", path.display())))?;
            Self::from_key_file_bytes(&bytes).map(Some)
        }

        pub fn from_key_file_bytes(bytes: &[u8]) -> Result<Self> {
            if bytes.len() < 28 {
                return Err(enc_err("wxime_db.enc 文件太短"));
            }
            let extra = match &bytes[..8] {
                b"WXKVKEY3" => 2usize,
                b"WXKVKEY2" => 1,
                b"WXKVKEY1" => 0,
                _ => return Err(enc_err("wxime_db.enc 不是 WXKVKEY1/2/3 密钥文件")),
            };
            let mut key_id = [0u8; 16];
            key_id.copy_from_slice(&bytes[8..24]);
            let block_len = u32::from_le_bytes(bytes[24..28].try_into().expect("4 bytes")) as usize;
            if !(1..=0x1000).contains(&block_len) {
                return Err(enc_err("wxime_db.enc 包裹块长度越界"));
            }
            let block_start = 28 + extra;
            let total = block_start + block_len + KEY_FILE_TAIL_LEN;
            if block_len != 72 || bytes.len() != total {
                return Err(enc_err(format!(
                    "wxime_db.enc 长度或包裹块大小不符合预期（文件 {}，预期 {total}）",
                    bytes.len()
                )));
            }
            let wrapped = &bytes[block_start..block_start + block_len];
            if &wrapped[..12] != BK_MAGIC {
                return Err(enc_err("wxime_db.enc 包裹块头不是 WXKVBK01 v1"));
            }
            let aad = concat(&[BK_MAGIC, &key_id]);
            let master_pt = open_gcm(&STATIC_WRAP_KEY, &wrapped[12..24], &aad, &wrapped[24..72])?;
            let master_key: [u8; 32] = master_pt
                .try_into()
                .map_err(|_| enc_err("wxime_db.enc 解出的主密钥长度不是 32 字节"))?;

            // 校验尾部 metadata 子密钥 GCM 认证标签（空明文，AAD 为前缀全部字节）
            let meta_key = hkdf_sha256(&master_key, &key_id, METADATA_KEY_INFO, 32);
            let tail_iv = &bytes[block_start + block_len..block_start + block_len + 12];
            let tail_tag = &bytes[total - TAG_LEN..total];
            let mut tag_buf = tail_tag.to_vec();
            let lk = aead_key(&meta_key)?;
            lk.open_in_place(
                nonce12(tail_iv)?,
                Aad::from(&bytes[..block_start + block_len]),
                &mut tag_buf,
            )
            .map_err(|_| enc_err("wxime_db.enc 完整性校验失败（尾部 GCM tag 不匹配）"))?;

            Ok(Self { master_key, key_id })
        }

        /// 生成一个 WXKVKEY3 密钥文件（测试/重建用）。
        pub fn encrypt_key_file(master_key: &[u8; 32], key_id: &[u8; 16]) -> Result<Vec<u8>> {
            let mut iv = [0u8; 12];
            random_bytes(&mut iv)?;
            let aad = concat(&[BK_MAGIC, key_id]);
            let mut block = Vec::with_capacity(72);
            block.extend_from_slice(BK_MAGIC);
            block.extend_from_slice(&iv);
            block.extend_from_slice(&seal_gcm(&STATIC_WRAP_KEY, &iv, &aad, master_key)?);

            let mut prefix = Vec::with_capacity(30);
            prefix.extend_from_slice(b"WXKVKEY3");
            prefix.extend_from_slice(key_id);
            prefix.extend_from_slice(&72u32.to_le_bytes());
            prefix.push(2);
            prefix.push(1);

            let mut meta_input = concat(&[&prefix, &block]);
            let meta_key = hkdf_sha256(master_key, key_id, METADATA_KEY_INFO, 32);
            let mut tail_iv = [0u8; 12];
            random_bytes(&mut tail_iv)?;
            let meta_tag = seal_gcm(&meta_key, &tail_iv, &meta_input, &[])?;
            meta_input.extend_from_slice(&tail_iv);
            meta_input.extend_from_slice(&meta_tag);
            Ok(meta_input)
        }

        /// 解密一个完整的 WXKVENC1 文件为明文字节流；明文文件不经过此函数。
        pub fn decrypt_file(&self, data: &[u8], path: &Path) -> Result<Vec<u8>> {
            if data.len() < FILE_HEADER_LEN || !is_encrypted(data) {
                return Err(enc_err(format!(
                    "{} 不是有效的 WXKVENC1 加密文件",
                    path.display()
                )));
            }
            let header64 = &data[..FILE_PREFIX_LEN];
            let (k_data, k_meta) = file_keys(&self.master_key, &data[32..64], &data[16..32]);
            hmac_check(
                &k_meta,
                &[b"header-v1", header64],
                &data[FILE_PREFIX_LEN..FILE_HEADER_LEN],
            )
            .map_err(|e| enc_err(format!("{} 文件头校验失败: {e}", path.display())))?;

            let max_frame = u32::from_le_bytes(header64[12..16].try_into().expect("4 bytes"));
            if max_frame == 0 {
                return Err(enc_err(format!("{} 帧长度上限为 0", path.display())));
            }
            let mut out = Vec::new();
            let mut pos = FILE_HEADER_LEN;
            while pos < data.len() {
                if data[pos..].iter().all(|b| *b == 0) {
                    break;
                }
                if pos + FRAME_HEADER_LEN > data.len() {
                    return Err(enc_err(format!(
                        "{} 末尾帧头不完整（偏移 {pos}）",
                        path.display()
                    )));
                }
                if &data[pos..pos + 4] != FRAME_MAGIC {
                    return Err(enc_err(format!(
                        "{} 偏移 {pos} 缺少 FRM1 帧魔数",
                        path.display()
                    )));
                }
                let pt_len =
                    u32::from_le_bytes(data[pos + 20..pos + 24].try_into().expect("4 bytes"))
                        as usize;
                let frame_end = pos + FRAME_HEADER_LEN + pt_len + TAG_LEN;
                if frame_end > data.len() {
                    return Err(enc_err(format!(
                        "{} 加密帧被截断（偏移 {pos}）",
                        path.display()
                    )));
                }
                let fh36 = &data[pos..pos + FRAME_PREFIX_LEN];
                hmac_check(
                    &k_meta,
                    &[b"frame-v1", header64, fh36],
                    &data[pos + 36..pos + 68],
                )
                .map_err(|e| enc_err(format!("{} 数据帧 HMAC 失败: {e}", path.display())))?;
                let iv = &data[pos + 24..pos + 36];
                let aad = concat(&[header64, fh36]);
                let pt = open_gcm(&k_data, iv, &aad, &data[pos + 68..frame_end])
                    .map_err(|e| enc_err(format!("{} 数据帧解密失败: {e}", path.display())))?;
                out.extend_from_slice(&pt);
                pos = frame_end;
            }
            Ok(out)
        }

        /// 扫描加密日志文件的帧头（不解密载荷），返回追加所需的末尾状态并校验头 HMAC。
        pub fn scan_log_tail(&self, data: &[u8]) -> Result<LogTail> {
            if data.len() < FILE_HEADER_LEN || !is_encrypted(data) {
                return Err(enc_err("日志不是 WXKVENC1 加密文件，无法扫描帧"));
            }
            let header64 = data[..FILE_PREFIX_LEN].to_vec();
            let (.., k_meta) = file_keys(&self.master_key, &data[32..64], &data[16..32]);
            hmac_check(&k_meta, &[b"header-v1", &header64], &data[64..96])?;
            let max_frame = u32::from_le_bytes(header64[12..16].try_into().expect("4 bytes"));
            if max_frame == 0 {
                return Err(enc_err("日志最大帧长为 0"));
            }
            let mut pos = FILE_HEADER_LEN;
            let mut plain_len = 0u64;
            let mut next_idx = 0u64;
            while pos < data.len() {
                if data[pos..].iter().all(|b| *b == 0) {
                    break;
                }
                if pos + FRAME_HEADER_LEN > data.len() || &data[pos..pos + 4] != FRAME_MAGIC {
                    return Err(enc_err("日志末尾存在不完整的加密帧，拒绝追加"));
                }
                let pt_len =
                    u32::from_le_bytes(data[pos + 20..pos + 24].try_into().expect("4 bytes"))
                        as u64;
                let end = pos + FRAME_HEADER_LEN + pt_len as usize + TAG_LEN;
                if end > data.len() {
                    return Err(enc_err("日志末尾加密帧被截断，拒绝追加"));
                }
                let f_idx =
                    u64::from_le_bytes(data[pos + 4..pos + 12].try_into().expect("8 bytes"));
                let f_off =
                    u64::from_le_bytes(data[pos + 12..pos + 20].try_into().expect("8 bytes"));
                plain_len = f_off + pt_len;
                next_idx = f_idx.saturating_add(1);
                pos = end;
            }
            Ok(LogTail {
                header64,
                max_frame,
                next_frame_idx: next_idx,
                plain_len,
            })
        }

        /// 把一段连续明文字节流编码为若干追加帧（不改变已有帧，调用方负责写到文件末尾）。
        pub fn encode_append_frames(&self, tail: &LogTail, plain: &[u8]) -> Result<Vec<u8>> {
            let mut out = Vec::new();
            if plain.is_empty() {
                return Ok(out);
            }
            let (k_data, k_meta) = file_keys(
                &self.master_key,
                &tail.header64[32..64],
                &tail.header64[16..32],
            );
            let max_frame = (tail.max_frame as usize).clamp(1, 1024 * 1024);
            let mut offset = tail.plain_len;
            for (frame_idx, chunk) in (tail.next_frame_idx..).zip(plain.chunks(max_frame)) {
                let mut fh24 = Vec::with_capacity(24);
                fh24.extend_from_slice(FRAME_MAGIC);
                fh24.extend_from_slice(&frame_idx.to_le_bytes());
                fh24.extend_from_slice(&offset.to_le_bytes());
                fh24.extend_from_slice(&(chunk.len() as u32).to_le_bytes());
                let mut iv = [0u8; 12];
                random_bytes(&mut iv)?;
                let mut fh36 = fh24;
                fh36.extend_from_slice(&iv);
                let fhmac = hmac_tag(&k_meta, &[b"frame-v1", &tail.header64, &fh36]);
                let aad = concat(&[&tail.header64, &fh36]);
                let ct_tag = seal_gcm(&k_data, &iv, &aad, chunk)?;
                out.extend_from_slice(&fh36);
                out.extend_from_slice(&fhmac);
                out.extend_from_slice(&ct_tag);
                offset += chunk.len() as u64;
            }
            Ok(out)
        }

        /// 从零生成一个完整加密文件（随机新文件盐）。
        pub fn encrypt_container(&self, plain: &[u8], max_frame: u32) -> Result<Vec<u8>> {
            let mut salt = [0u8; 32];
            random_bytes(&mut salt)?;
            let mut header64 = Vec::with_capacity(FILE_PREFIX_LEN);
            header64.extend_from_slice(ENC_MAGIC);
            header64.extend_from_slice(&1u32.to_le_bytes());
            header64.extend_from_slice(&max_frame.max(1).to_le_bytes());
            header64.extend_from_slice(&self.key_id);
            header64.extend_from_slice(&salt);
            let (.., k_meta) = file_keys(&self.master_key, &salt, &self.key_id);
            let hdrmac = hmac_tag(&k_meta, &[b"header-v1", &header64]);
            let tail = LogTail {
                header64: header64.clone(),
                max_frame: max_frame.max(1),
                next_frame_idx: 0,
                plain_len: 0,
            };
            let mut out = header64;
            out.extend_from_slice(&hdrmac);
            out.extend_from_slice(&self.encode_append_frames(&tail, plain)?);
            Ok(out)
        }
    }
}

/// 读取 LevelDB 文件字节；若为 WXKVENC1 加密文件则使用同目录 wxime_db.enc 主密钥透明解密。
fn read_plain_file(path: &Path) -> Result<Vec<u8>> {
    let data =
        fs::read(path).map_err(|e| import_error(format!("读取 {} 失败: {e}", path.display())))?;
    if !crypto::is_encrypted(&data) {
        return Ok(data);
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let key = crypto::UserDbCrypto::from_db_dir(parent)?.ok_or_else(|| {
        import_error(format!(
            "{} 是加密的微信输入法词库文件（WXKVENC1），但同目录缺少密钥文件 {}",
            path.display(),
            crypto::KEY_FILE_NAME
        ))
    })?;
    key.decrypt_file(&data, path)
}

// ---------------------------------------------------------------- LevelDB 读取

/// 一条 LevelDB 内部记录。
#[derive(Clone, Debug)]
pub struct LogRecord {
    pub key: Vec<u8>,
    pub sequence: u64,
    /// 1 = 值，0 = 删除。
    pub record_type: u8,
    pub value: Vec<u8>,
}

/// 最小 LevelDB 读取器：SSTable（Snappy 块）+ 写前日志（WriteBatch）。
pub struct LevelDbReader;

impl LevelDbReader {
    /// 合并所有表与日志，按 sequence 取最新值，只保留未被删除的键。
    pub fn read_database(directory: &Path) -> Result<Database> {
        let mut latest: BTreeMap<Vec<u8>, LogRecord> = BTreeMap::new();
        for path in enumerate_files(directory, &[".ldb", ".sst"])? {
            for record in Self::read_table(&path)? {
                let replace = latest
                    .get(&record.key)
                    .is_none_or(|current| record.sequence > current.sequence);
                if replace {
                    latest.insert(record.key.clone(), record);
                }
            }
        }
        for path in enumerate_files(directory, &[".log"])? {
            for record in Self::read_log(&path)? {
                let replace = latest
                    .get(&record.key)
                    .is_none_or(|current| record.sequence >= current.sequence);
                if replace {
                    latest.insert(record.key.clone(), record);
                }
            }
        }
        Ok(latest
            .into_iter()
            .filter(|(_, record)| record.record_type == 1)
            .map(|(key, record)| (key, record.value))
            .collect())
    }

    /// 当前最大 sequence（含已删除记录）。
    pub fn max_sequence(directory: &Path) -> Result<u64> {
        let mut max = 0;
        for path in enumerate_files(directory, &[".ldb", ".sst"])? {
            for record in Self::read_table(&path)? {
                max = max.max(record.sequence);
            }
        }
        for path in enumerate_files(directory, &[".log"])? {
            for record in Self::read_log(&path)? {
                max = max.max(record.sequence);
            }
        }
        Ok(max)
    }

    /// 读取一个 SSTable：footer → index block → data blocks。
    pub fn read_table(path: &Path) -> Result<Vec<LogRecord>> {
        let data = read_plain_file(path)?;
        if data.len() < FOOTER_SIZE {
            return Ok(Vec::new());
        }
        let footer = &data[data.len() - FOOTER_SIZE..];
        if read_u64_le(footer, FOOTER_SIZE - 8)? != TABLE_MAGIC {
            return Err(import_error(format!(
                "{}: 不是有效的 LevelDB SSTable（magic 不匹配）",
                path.display()
            )));
        }
        let mut pos = 0;
        let _metaindex_offset = read_varint(footer, &mut pos)?;
        let _metaindex_size = read_varint(footer, &mut pos)?;
        let index_offset = usize::try_from(read_varint(footer, &mut pos)?)
            .map_err(|_| import_error("LevelDB footer 偏移溢出"))?;
        let index_size = usize::try_from(read_varint(footer, &mut pos)?)
            .map_err(|_| import_error("LevelDB footer 长度溢出"))?;
        let index_block = Self::read_block(&data, index_offset, index_size)?;

        let mut records = Vec::new();
        for (_, handle) in Self::parse_block(&index_block)? {
            let mut p = 0;
            let offset = usize::try_from(read_varint(&handle, &mut p)?)
                .map_err(|_| import_error("LevelDB 块句柄偏移溢出"))?;
            let size = usize::try_from(read_varint(&handle, &mut p)?)
                .map_err(|_| import_error("LevelDB 块句柄长度溢出"))?;
            let block = Self::read_block(&data, offset, size)?;
            for (internal_key, value) in Self::parse_block(&block)? {
                records.push(Self::parse_internal_key(&internal_key, value)?);
            }
        }
        Ok(records)
    }

    /// 读取一个 WAL：按 32KB 块重组碎片记录并解析 WriteBatch。
    pub fn read_log(path: &Path) -> Result<Vec<LogRecord>> {
        let data = read_plain_file(path)?;
        let mut records = Vec::new();
        let mut pending: Vec<u8> = Vec::new();
        let mut pos = 0;
        while pos < data.len() {
            let block_left = BLOCK_SIZE - pos % BLOCK_SIZE;
            if block_left < 7 {
                pos += block_left;
                continue;
            }
            if pos + 7 > data.len() {
                break;
            }
            let crc = read_u32_le(&data, pos)?;
            let length = u16::from_le_bytes([data[pos + 4], data[pos + 5]]) as usize;
            let record_type = data[pos + 6];
            pos += 7;
            if length == 0 && record_type == 0 {
                pos += block_left - 7;
                continue;
            }
            let chunk = data
                .get(pos..pos + length)
                .ok_or_else(|| import_error("LevelDB 日志记录被截断"))?;
            pos += length;

            // CRC 覆盖「记录类型字节 + payload」（不含长度字段）；0 视为未写入校验的占位值。
            let mut check = Vec::with_capacity(1 + chunk.len());
            check.push(record_type);
            check.extend_from_slice(chunk);
            if crc != 0 && crc != masked_crc32c(&check) {
                pending.clear();
                continue;
            }

            match record_type {
                LOG_FULL => {
                    records.extend(Self::parse_batch(chunk)?);
                    pending.clear();
                }
                LOG_FIRST => pending = chunk.to_vec(),
                LOG_MIDDLE => pending.extend_from_slice(chunk),
                LOG_LAST => {
                    pending.extend_from_slice(chunk);
                    records.extend(Self::parse_batch(&pending)?);
                    pending.clear();
                }
                _ => pending.clear(),
            }
        }
        Ok(records)
    }

    fn read_block(data: &[u8], offset: usize, size: usize) -> Result<Vec<u8>> {
        let content = data
            .get(offset..offset + size)
            .ok_or_else(|| import_error("LevelDB 块内容越界"))?;
        let trailer = data
            .get(offset + size..offset + size + BLOCK_TRAILER_SIZE)
            .ok_or_else(|| import_error("LevelDB 块尾越界"))?;
        let crc = u32::from_le_bytes(trailer[1..5].try_into().expect("slice len 4"));
        let mut check = content.to_vec();
        check.push(trailer[0]);
        if crc != 0 && crc != masked_crc32c(&check) {
            return Err(import_error("LevelDB 块 CRC32C 校验失败"));
        }
        match trailer[0] {
            0 => Ok(content.to_vec()),
            1 => snap::raw::Decoder::new()
                .decompress_vec(content)
                .map_err(|e| import_error(format!("Snappy 解压失败: {e}"))),
            other => Err(import_error(format!(
                "不支持的 LevelDB 块压缩类型：{other}"
            ))),
        }
    }

    fn parse_block(content: &[u8]) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        if content.len() < 4 {
            return Ok(Vec::new());
        }
        let restart_count = read_u32_le(content, content.len() - 4)? as usize;
        let end = content
            .len()
            .checked_sub(4)
            .and_then(|n| n.checked_sub(restart_count.saturating_mul(4)))
            .ok_or_else(|| import_error("LevelDB 块重启数组越界"))?;
        let mut pos = 0;
        let mut key: Vec<u8> = Vec::new();
        let mut entries = Vec::new();
        while pos < end {
            let shared = usize::try_from(read_varint(content, &mut pos)?)
                .map_err(|_| import_error("LevelDB 块共享前缀溢出"))?;
            let non_shared = usize::try_from(read_varint(content, &mut pos)?)
                .map_err(|_| import_error("LevelDB 块键长度溢出"))?;
            let value_length = usize::try_from(read_varint(content, &mut pos)?)
                .map_err(|_| import_error("LevelDB 块值长度溢出"))?;
            if shared > key.len() {
                return Err(import_error("LevelDB 块共享前缀越界"));
            }
            let suffix = content
                .get(pos..pos + non_shared)
                .ok_or_else(|| import_error("LevelDB 块键被截断"))?;
            let mut next_key = key[..shared].to_vec();
            next_key.extend_from_slice(suffix);
            pos += non_shared;
            key = next_key;
            let value = content
                .get(pos..pos + value_length)
                .ok_or_else(|| import_error("LevelDB 块值被截断"))?
                .to_vec();
            pos += value_length;
            entries.push((key.clone(), value));
        }
        Ok(entries)
    }

    fn parse_internal_key(internal_key: &[u8], value: Vec<u8>) -> Result<LogRecord> {
        if internal_key.len() < 8 {
            return Err(import_error("LevelDB 内部键长度不足"));
        }
        let tag = read_u64_le(internal_key, internal_key.len() - 8)?;
        Ok(LogRecord {
            key: internal_key[..internal_key.len() - 8].to_vec(),
            sequence: tag >> 8,
            record_type: (tag & 0xFF) as u8,
            value,
        })
    }

    fn parse_batch(payload: &[u8]) -> Result<Vec<LogRecord>> {
        if payload.len() < 12 {
            return Ok(Vec::new());
        }
        let sequence = read_u64_le(payload, 0)?;
        let count = read_u32_le(payload, 8)?;
        let mut pos = 12;
        let mut current = sequence;
        let mut records = Vec::new();
        for _ in 0..count {
            if pos >= payload.len() {
                break;
            }
            let tag = payload[pos];
            pos += 1;
            let key_length = usize::try_from(read_varint(payload, &mut pos)?)
                .map_err(|_| import_error("WriteBatch 键长度溢出"))?;
            let key = payload
                .get(pos..pos + key_length)
                .ok_or_else(|| import_error("WriteBatch 键被截断"))?
                .to_vec();
            pos += key_length;
            let value = if tag == 1 {
                let length = usize::try_from(read_varint(payload, &mut pos)?)
                    .map_err(|_| import_error("WriteBatch 值长度溢出"))?;
                let bytes = payload
                    .get(pos..pos + length)
                    .ok_or_else(|| import_error("WriteBatch 值被截断"))?
                    .to_vec();
                pos += length;
                Some(bytes)
            } else if tag == 0 {
                Some(Vec::new())
            } else {
                break;
            };
            let Some(value) = value else { break };
            records.push(LogRecord {
                key,
                sequence: current,
                record_type: if tag == 1 { 1 } else { 0 },
                value,
            });
            current = current.saturating_add(1);
        }
        Ok(records)
    }
}

fn enumerate_files(directory: &Path, extensions: &[&str]) -> Result<Vec<PathBuf>> {
    let entries = fs::read_dir(directory)
        .map_err(|e| import_error(format!("读取目录 {} 失败: {e}", directory.display())))?;
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| import_error(format!("读取目录项失败: {e}")))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = path.to_string_lossy().to_lowercase();
        if extensions.iter().any(|ext| name.ends_with(ext)) {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

// ---------------------------------------------------------------- LevelDB 写入

/// 一个 WriteBatch 操作：`value` 为 None 表示删除键。
#[derive(Clone, Debug)]
pub struct BatchOperation {
    pub key: Vec<u8>,
    pub value: Option<Vec<u8>>,
}

/// 最小 LevelDB 写入器：只向当前 WAL 追加 WriteBatch，不改写 SSTable / MANIFEST，
/// 由引擎下次启动自行 compaction。
pub struct LevelDbWriter;

impl LevelDbWriter {
    pub fn encode_batch(sequence: u64, operations: &[BatchOperation]) -> Vec<u8> {
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&sequence.to_le_bytes());
        buffer.extend_from_slice(&(operations.len() as u32).to_le_bytes());
        for operation in operations {
            if let Some(value) = &operation.value {
                buffer.push(1);
                write_varint(&mut buffer, operation.key.len() as u64);
                buffer.extend_from_slice(&operation.key);
                write_varint(&mut buffer, value.len() as u64);
                buffer.extend_from_slice(value);
            } else {
                buffer.push(0);
                write_varint(&mut buffer, operation.key.len() as u64);
                buffer.extend_from_slice(&operation.key);
            }
        }
        buffer
    }

    /// 按 32KB 块的 FULL / FIRST / MIDDLE / LAST 规则追加物理记录，CRC32C 使用 LevelDB 掩码。
    /// 若目标是 WXKVENC1 加密日志（或加密库中的空日志），把物理记录流封装为新加密帧追加到文件尾。
    pub fn append_log(path: &Path, payload: &[u8]) -> Result<()> {
        let existing = fs::read(path)
            .map_err(|e| export_error(format!("读取日志 {} 失败: {e}", path.display())))?;
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let crypto = if crypto::is_encrypted(&existing) || existing.is_empty() {
            crypto::UserDbCrypto::from_db_dir(parent)?
        } else {
            None
        };
        if crypto::is_encrypted(&existing) {
            let crypto = crypto.expect("上面已加载 wxime_db.enc");
            let tail = crypto.scan_log_tail(&existing)?;
            let plain_records = encode_wal_records(tail.plain_len as usize, payload);
            let new_frames = crypto.encode_append_frames(&tail, &plain_records)?;
            let mut stream = OpenOptions::new()
                .append(true)
                .open(path)
                .map_err(|e| export_error(format!("打开加密日志 {} 失败: {e}", path.display())))?;
            stream
                .write_all(&new_frames)
                .map_err(|e| export_error(format!("追加加密日志 {} 失败: {e}", path.display())))?;
            return Ok(());
        }
        if let Some(crypto) = crypto {
            // 加密库中尚未写入头部的空日志：直接生成完整加密文件
            let plain_records = encode_wal_records(0, payload);
            let container = crypto.encrypt_container(&plain_records, 32768)?;
            fs::write(path, container).map_err(|e| {
                export_error(format!("初始化加密日志 {} 失败: {e}", path.display()))
            })?;
            return Ok(());
        }

        let position = existing.len();
        let bytes = encode_wal_records(position, payload);
        let mut stream = OpenOptions::new()
            .append(true)
            .open(path)
            .map_err(|e| export_error(format!("打开日志 {} 失败: {e}", path.display())))?;
        stream
            .write_all(&bytes)
            .map_err(|e| export_error(format!("追加日志 {} 失败: {e}", path.display())))?;
        Ok(())
    }

    /// 选择当前 WAL：文件名最大的 `.log`。
    pub fn current_log(directory: &Path) -> Result<PathBuf> {
        let logs = enumerate_files(directory, &[".log"])?;
        logs.last()
            .cloned()
            .ok_or_else(|| export_error(format!("目录中没有 .log 文件：{}", directory.display())))
    }
}

/// 从明文偏移 start_position 开始编码 LevelDB WAL 物理记录（32KB 块对齐与 CRC 规则与 LevelDB 一致）。
fn encode_wal_records(start_position: usize, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 64);
    let mut position = start_position;
    let mut remaining = payload;
    let mut first = true;
    while first || !remaining.is_empty() {
        let block_left = BLOCK_SIZE - position % BLOCK_SIZE;
        if block_left < 7 {
            out.extend(std::iter::repeat_n(0u8, block_left));
            position += block_left;
            continue;
        }
        let take = remaining.len().min(block_left - 7);
        let (chunk, rest) = remaining.split_at(take);
        remaining = rest;
        let record_type = if first && remaining.is_empty() {
            LOG_FULL
        } else if first {
            LOG_FIRST
        } else if !remaining.is_empty() {
            LOG_MIDDLE
        } else {
            LOG_LAST
        };
        let mut check = Vec::with_capacity(1 + chunk.len());
        check.push(record_type);
        check.extend_from_slice(chunk);
        out.extend_from_slice(&masked_crc32c(&check).to_le_bytes());
        out.extend_from_slice(&(chunk.len() as u16).to_le_bytes());
        out.push(record_type);
        out.extend_from_slice(chunk);
        position += 7 + take;
        first = false;
    }
    out
}

// ---------------------------------------------------------------- 键编解码

/// 微信输入法个人词库在 macOS / Windows 下的键布局差异。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeTypeVariant {
    MacOS,
    Windows,
}

const SEPARATOR: u8 = 0x01;
const WINDOWS_TAIL_LENGTH: usize = 7;

/// 解析后的 `!u_d_v_p!` 键。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexKey {
    pub pinyin: String,
    pub word: String,
    /// Windows 键尾部自带的词频；macOS 为 0。
    pub frequency: u8,
    /// Windows 词条 ID；macOS 为 0。
    pub word_id: u32,
}

pub fn build_v2u_key(pinyin: &str) -> Vec<u8> {
    let mut key = V2U_PREFIX.to_vec();
    key.extend_from_slice(pinyin.as_bytes());
    key
}

pub fn build_en_fe_key(word: &str) -> Vec<u8> {
    let mut key = EN_FE_PREFIX.to_vec();
    key.extend_from_slice(word.to_lowercase().as_bytes());
    key
}

pub fn parse_v2u_key(key: &[u8]) -> Option<String> {
    let body = slice_after_prefix(key, V2U_PREFIX)?;
    let text = std::str::from_utf8(body).ok()?;
    if text.is_ascii() {
        Some(text.to_string())
    } else {
        None
    }
}

pub fn parse_en_fe_key(key: &[u8]) -> Option<String> {
    let body = slice_after_prefix(key, EN_FE_PREFIX)?;
    std::str::from_utf8(body).ok().map(str::to_string)
}

/// 构造 `!u_d_v_p!` 键；Windows 追加 `\x01` + 7 字节 `[u8 频次][u32 ID][u16 pad]`。
pub fn build_index_key(
    pinyin: &str,
    word: &str,
    variant: WeTypeVariant,
    frequency: u8,
    word_id: u32,
) -> Vec<u8> {
    let mut key = UDP_PREFIX.to_vec();
    key.extend_from_slice(pinyin.as_bytes());
    key.push(SEPARATOR);
    key.extend_from_slice(word.as_bytes());
    if variant == WeTypeVariant::Windows {
        key.push(SEPARATOR);
        key.push(frequency);
        key.extend_from_slice(&word_id.to_le_bytes());
        key.extend_from_slice(&[0, 0]);
    }
    key
}

/// 解析 `!u_d_v_p!` 键；Windows 先固定剥掉末尾 7 字节再按 `\x01` 切分。
pub fn parse_index_key(key: &[u8], variant: WeTypeVariant) -> Option<IndexKey> {
    let mut body = slice_after_prefix(key, UDP_PREFIX)?;
    let mut frequency = 0;
    let mut word_id = 0;
    if variant == WeTypeVariant::Windows {
        if body.len() <= WINDOWS_TAIL_LENGTH {
            return None;
        }
        let tail = &body[body.len() - WINDOWS_TAIL_LENGTH..];
        if tail[5] != 0 || tail[6] != 0 {
            return None;
        }
        frequency = tail[0];
        word_id = u32::from_le_bytes(tail[1..5].try_into().ok()?);
        body = &body[..body.len() - WINDOWS_TAIL_LENGTH];
        if body.last() == Some(&SEPARATOR) {
            body = &body[..body.len() - 1];
        }
    }
    let separator = body.iter().position(|byte| *byte == SEPARATOR)?;
    if separator == 0 || separator >= body.len() - 1 {
        return None;
    }
    Some(IndexKey {
        pinyin: std::str::from_utf8(&body[..separator]).ok()?.to_string(),
        word: std::str::from_utf8(&body[separator + 1..])
            .ok()?
            .to_string(),
        frequency,
        word_id,
    })
}

/// 按键形状判定平台变体：多数 `!u_d_v_p!` 键满足 Windows 尾部即视为 Windows。
pub fn detect_variant<'a>(
    keys: impl Iterator<Item = &'a [u8]>,
    directory: Option<&Path>,
) -> WeTypeVariant {
    let mut windows = 0;
    let mut mac = 0;
    for key in keys {
        if !key.starts_with(UDP_PREFIX) {
            continue;
        }
        if parse_index_key(key, WeTypeVariant::Windows).is_some() {
            windows += 1;
        } else if parse_index_key(key, WeTypeVariant::MacOS).is_some() {
            mac += 1;
        }
    }
    if windows == 0 && mac == 0 {
        if let Some(directory) = directory {
            let normalized = directory.to_string_lossy().replace('\\', "/");
            if normalized.to_lowercase().contains("/dictdir2/") {
                return WeTypeVariant::Windows;
            }
        }
        return WeTypeVariant::MacOS;
    }
    if windows > 0 && windows >= mac {
        WeTypeVariant::Windows
    } else {
        WeTypeVariant::MacOS
    }
}

fn slice_after_prefix<'a>(key: &'a [u8], prefix: &[u8]) -> Option<&'a [u8]> {
    if !key.starts_with(prefix) {
        return None;
    }
    let body = &key[prefix.len()..];
    if body.is_empty() { None } else { Some(body) }
}

// ---------------------------------------------------------------- 值编解码

/// 解析后的 `!v2u!` / `!en_fe!` 记录。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordRecord {
    pub word: String,
    pub count: u32,
    pub timestamp: u32,
    pub secondary: u32,
}

pub fn decode_value(stored: &[u8]) -> Vec<u8> {
    stored
        .iter()
        .map(|byte| byte.wrapping_sub(VALUE_SHIFT))
        .collect()
}

pub fn encode_value(plain: &[u8]) -> Vec<u8> {
    plain
        .iter()
        .map(|byte| byte.wrapping_add(VALUE_SHIFT))
        .collect()
}

/// 校验解码后记录的固定 8 字节尾部。
pub fn is_record(decoded: &[u8]) -> bool {
    if decoded.len() < 14 {
        return false;
    }
    let len = decoded.len();
    decoded[len - 4..] == FOOTER_MAGIC[3..]
        && decoded[len - 7..len - 4] == FOOTER_MAGIC[..3]
        && decoded[len - 8] == (len - 14) as u8
}

pub fn parse_word_record(decoded: &[u8]) -> Option<WordRecord> {
    if decoded.len() < 16 || decoded[0] != 0 || !is_record(decoded) {
        return None;
    }
    let word_length = decoded[1] as usize;
    let word_offset = decoded.len().checked_sub(8)?.checked_sub(word_length)?;
    if word_offset < 15 {
        return None;
    }
    let word = std::str::from_utf8(&decoded[word_offset..word_offset + word_length])
        .ok()?
        .to_string();
    Some(WordRecord {
        word,
        count: u32::from_le_bytes(decoded[3..7].try_into().ok()?),
        timestamp: u32::from_le_bytes(decoded[7..11].try_into().ok()?),
        secondary: u32::from_le_bytes(decoded[11..15].try_into().ok()?),
    })
}

pub fn parse_index_frequency(decoded: &[u8]) -> Option<u8> {
    if decoded.len() < INDEX_PAYLOAD_LENGTH + 8 || decoded[0] != 1 || !is_record(decoded) {
        return None;
    }
    Some(decoded[1])
}

/// 构造 `!v2u!` / `!en_fe!` 记录：优先克隆同表模板（仅替换计数/时间/词面/长度），
/// 无模板时使用 40 字节零统计区；未知统计区不做字节级猜测。
pub fn build_word_value(
    template: &[u8],
    word: &str,
    count: u32,
    timestamp: u32,
) -> Result<Vec<u8>> {
    let word_bytes = word.as_bytes();
    if word_bytes.is_empty() || word_bytes.len() > u8::MAX as usize {
        return Err(export_error(format!(
            "词面长度超出一个字节：{}",
            word_bytes.len()
        )));
    }
    let mut body = if template.len() >= 19 && is_record(template) {
        let old_word_length = template[1] as usize;
        let body_end = template
            .len()
            .checked_sub(8)
            .and_then(|n| n.checked_sub(old_word_length))
            .filter(|end| *end >= 11);
        match body_end {
            Some(body_end) => {
                let mut clone = template[11..body_end].to_vec();
                let delta = word_bytes.len() as isize - old_word_length as isize;
                if delta > 0 {
                    clone.resize(clone.len() + delta as usize, 0);
                } else {
                    clone.truncate(clone.len().saturating_sub(delta.unsigned_abs()));
                }
                clone
            }
            None => vec![0; MINIMAL_BODY_LENGTH],
        }
    } else {
        vec![0; MINIMAL_BODY_LENGTH]
    };
    if body.len() >= 4 {
        body[..4].fill(0); // 副计数归零，避免继承模板的词频
    }
    let mut decoded = vec![0u8; 11 + body.len() + word_bytes.len() + 8];
    decoded[0] = 0;
    decoded[1] = word_bytes.len() as u8;
    decoded[3..7].copy_from_slice(&count.to_le_bytes());
    decoded[7..11].copy_from_slice(&timestamp.to_le_bytes());
    decoded[11..11 + body.len()].copy_from_slice(&body);
    let word_at = 11 + body.len();
    decoded[word_at..word_at + word_bytes.len()].copy_from_slice(word_bytes);
    write_footer(&mut decoded, word_at + word_bytes.len());
    Ok(encode_value(&decoded))
}

/// 构造 `!u_d_v_p!` 记录（65 字节载荷 + 尾部），词频写入载荷第 2 字节。
pub fn build_index_value(frequency: u8, template: &[u8]) -> Vec<u8> {
    let mut payload = if template.len() >= INDEX_PAYLOAD_LENGTH + 8 && is_record(template) {
        template[..INDEX_PAYLOAD_LENGTH].to_vec()
    } else {
        vec![0; INDEX_PAYLOAD_LENGTH]
    };
    payload[0] = 1;
    payload[1] = frequency;
    let mut decoded = vec![0u8; payload.len() + 8];
    decoded[..payload.len()].copy_from_slice(&payload);
    write_footer(&mut decoded, payload.len());
    encode_value(&decoded)
}

fn write_footer(decoded: &mut [u8], payload_length: usize) {
    decoded[payload_length] = (decoded.len() - 14) as u8;
    decoded[payload_length + 1..].copy_from_slice(&FOOTER_MAGIC);
}

// ---------------------------------------------------------------- 路径解析

/// 当前平台的微信输入法数据根目录（Windows / macOS；其他平台返回可读错误）。
pub fn default_root() -> Result<PathBuf> {
    if cfg!(windows) {
        let profile = std::env::var_os("USERPROFILE")
            .ok_or_else(|| import_error("无法取得 USERPROFILE 环境变量"))?;
        Ok(PathBuf::from(profile)
            .join("AppData")
            .join("LocalLow")
            .join("TENCENT")
            .join("WeType"))
    } else if cfg!(target_os = "macos") {
        let home =
            std::env::var_os("HOME").ok_or_else(|| import_error("无法取得 HOME 环境变量"))?;
        Ok(PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("WeType"))
    } else {
        Err(import_error("微信输入法仅支持 macOS / Windows"))
    }
}

/// 目录内存在 `CURRENT` 且不是备份目录即视为 LevelDB 账户库。
pub fn is_database_directory(path: &Path) -> bool {
    path.is_dir()
        && path.join(CURRENT_FILE).is_file()
        && !path
            .file_name()
            .is_some_and(|name| is_backup_directory_name(&name.to_string_lossy()))
}

/// 匹配 `create_backup` 的 `{name}_backup_{yyyyMMdd_HHmmss}`（含可选 `_N` 后缀）目录名。
fn is_backup_directory_name(name: &str) -> bool {
    fn digits(s: &str, len: usize) -> bool {
        s.len() == len && s.bytes().all(|b| b.is_ascii_digit())
    }
    name.rsplit_once("_backup_").is_some_and(|(_, stamp)| {
        let parts: Vec<&str> = stamp.split('_').collect();
        match parts.as_slice() {
            [d, t] => digits(d, 8) && digits(t, 6),
            [d, t, n] => {
                digits(d, 8)
                    && digits(t, 6)
                    && !n.is_empty()
                    && n.bytes().all(|b| b.is_ascii_digit())
            }
            _ => false,
        }
    })
}

const KNOWN_SUB_PATHS: &[&[&str]] = &[
    &["userDict", "v5"],
    &["DictDir2", "v5"],
    &["user_kv_encrypted_v1", "words"],
    &["DictDir2", "user_kv_encrypted_v1", "words"],
    &["userDict"],
    &["DictDir2"],
    &["v5"],
];

/// 解析数据根、`v5` 目录或具体账户目录，返回所有账户库（排序去重）。
pub fn resolve_database_directories(path: &Path) -> Result<Vec<PathBuf>> {
    if !path.is_dir() {
        return Err(import_error(format!(
            "未找到微信输入法数据目录：{}",
            path.display()
        )));
    }
    if is_database_directory(path) {
        return Ok(vec![path.to_path_buf()]);
    }
    if let Some(active) = active_generation_dir(path) {
        return Ok(vec![active]);
    }
    let mut found = BTreeSet::new();
    for parts in KNOWN_SUB_PATHS {
        let mut candidate = path.to_path_buf();
        for part in *parts {
            candidate.push(part);
        }
        if !candidate.is_dir() {
            continue;
        }
        if let Some(active) = active_generation_dir(&candidate) {
            found.insert(active);
            continue;
        }
        if is_database_directory(&candidate) {
            found.insert(candidate.clone());
        }
        for child in child_directories(&candidate) {
            if let Some(active) = active_generation_dir(&child) {
                found.insert(active);
            } else if is_database_directory(&child) {
                found.insert(child);
            }
        }
    }
    if found.is_empty() {
        for directory in enumerate_bounded(path, 5) {
            if is_database_directory(&directory) && !is_superseded_generation(&directory) {
                found.insert(directory);
            }
        }
    }
    if found.is_empty() {
        return Err(import_error(format!(
            "未在 {} 下找到微信输入法用户词库（需要包含 {CURRENT_FILE} 的 LevelDB 目录）",
            path.display()
        )));
    }
    Ok(found.into_iter().collect())
}

/// 若 root 是含 active.conf 的代际容器（如 user_kv_encrypted_v1/words），返回其指向的当前生效代目录。
/// active.conf 内容必须是单纯的子目录名（拒绝路径分隔符与 ..），且子目录本身是 LevelDB 目录。
fn active_generation_dir(root: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(root.join("active.conf")).ok()?;
    let name = text.trim();
    if name.is_empty() {
        return None;
    }
    let mut comps = Path::new(name).components();
    let only = comps.next()?;
    if comps.next().is_some() || !matches!(only, Component::Normal(_)) {
        return None;
    }
    let candidate = root.join(name);
    if is_database_directory(&candidate) {
        Some(candidate)
    } else {
        None
    }
}

/// 某目录位于一个带 active.conf 的代际容器内、且不是 active.conf 指向的当前代。
fn is_superseded_generation(path: &Path) -> bool {
    for ancestor in path.ancestors().skip(1) {
        if let Some(active) = active_generation_dir(ancestor) {
            return !path.starts_with(&active);
        }
    }
    false
}

/// 热词缓存目录（hot_words / user_hot_word 及其 import_xxx 代目录），不算独立用户账户词库。
fn is_hot_word_directory(path: &Path) -> bool {
    path.components().rev().take(3).any(|c| match c {
        Component::Normal(name) => {
            let name = name.to_string_lossy();
            name.eq_ignore_ascii_case("hot_words") || name.eq_ignore_ascii_case("user_hot_word")
        }
        _ => false,
    })
}

/// 导出目标必须唯一：多个账户库时要求调用方指定具体目录。
/// 热词缓存目录不会被误判为用户账户，因此 user_kv_encrypted_v1 下 words + hot_words 不会误报多账户。
pub fn resolve_export_directory(path: &Path) -> Result<PathBuf> {
    let directories = resolve_database_directories(path)?;
    if directories.len() == 1 {
        return Ok(directories[0].clone());
    }
    let non_hot: Vec<_> = directories
        .iter()
        .filter(|directory| !is_hot_word_directory(directory))
        .cloned()
        .collect();
    let candidates = if non_hot.is_empty() {
        &directories
    } else {
        &non_hot
    };
    if candidates.len() == 1 {
        return Ok(candidates[0].clone());
    }
    let accounts: Vec<_> = candidates
        .iter()
        .filter(|directory| {
            directory
                .parent()
                .and_then(Path::file_name)
                .is_some_and(|name| name.eq_ignore_ascii_case("v5"))
        })
        .cloned()
        .collect();
    if accounts.len() == 1 {
        return Ok(accounts[0].clone());
    }
    let listed = candidates
        .iter()
        .map(|directory| directory.display().to_string())
        .collect::<Vec<_>>()
        .join("、");
    Err(export_error(format!(
        "找到 {} 个微信输入法账户词库，请指定具体目录：{listed}",
        candidates.len()
    )))
}

fn child_directories(path: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(path) else {
        return Vec::new();
    };
    let mut children: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|child| child.is_dir())
        .collect();
    children.sort();
    children
}

fn enumerate_bounded(root: &Path, max_depth: usize) -> Vec<PathBuf> {
    let mut result = Vec::new();
    let mut queue = VecDeque::from([(root.to_path_buf(), 0)]);
    while let Some((current, depth)) = queue.pop_front() {
        result.push(current.clone());
        if depth >= max_depth {
            continue;
        }
        for child in child_directories(&current) {
            queue.push_back((child, depth + 1));
        }
    }
    result
}

/// 目标是否位于当前平台真实数据根之下（进程保护的范围判定，避免测试目录误伤）。
pub fn is_under_default_root(path: &Path) -> bool {
    let Ok(root) = default_root() else {
        return false;
    };
    let root = fs::canonicalize(&root).unwrap_or(root);
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let root_parts: Vec<_> = root.components().collect();
    let target_parts: Vec<_> = target.components().collect();
    if target_parts.len() < root_parts.len() {
        return false;
    }
    root_parts
        .iter()
        .zip(&target_parts)
        .all(|(a, b)| match (a, b) {
            (Component::Normal(x), Component::Normal(y)) => {
                if cfg!(windows) {
                    x.to_string_lossy()
                        .eq_ignore_ascii_case(&y.to_string_lossy())
                } else {
                    x == y
                }
            }
            _ => a == b,
        })
}

// ---------------------------------------------------------------- 锁与进程保护

/// 独占打开 LevelDB `LOCK`（`File::try_lock` 在 Unix 用 flock、Windows 用 LockFileEx），
/// 持有期间其它进程无法写入；释放由 RAII 完成。
pub struct WriteLockGuard {
    file: File,
}

impl WriteLockGuard {
    pub fn acquire(directory: &Path) -> Result<Self> {
        let path = directory.join(LOCK_FILE);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|e| lock_error(&path, &e.to_string()))?;
        file.try_lock()
            .map_err(|e| lock_error(&path, &e.to_string()))?;
        Ok(Self { file })
    }
}

impl Drop for WriteLockGuard {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

fn lock_error(path: &Path, detail: &str) -> CoreError {
    export_error(format!(
        "词库被占用，无法写入：{}。请关闭微信输入法进程后重试\
         （或允许自动结束其进程 / 指定 --kill-ime）。{detail}",
        path.display()
    ))
}

/// 当前运行的微信输入法进程名（去重排序）。
pub fn ime_process_names() -> Vec<String> {
    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::All, true);
    let mut names = BTreeSet::new();
    for name in IME_PROCESS_NAMES {
        for process in system.processes_by_name(OsStr::new(name)) {
            names.insert(process.name().to_string_lossy().into_owned());
        }
    }
    names.into_iter().collect()
}

/// 结束所有匹配到的输入法进程（`sysinfo`）；仅真实数据根下生效。
pub fn terminate_ime_processes() -> Result<usize> {
    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::All, true);
    let mut terminated = 0;
    let mut failures = Vec::new();
    for name in IME_PROCESS_NAMES {
        for process in system.processes_by_name(OsStr::new(name)) {
            if process.kill() {
                terminated += 1;
            } else {
                failures.push(process.name().to_string_lossy().into_owned());
            }
        }
    }
    if !failures.is_empty() {
        return Err(export_error(format!(
            "无法结束微信输入法进程：{}",
            failures.join("、")
        )));
    }
    Ok(terminated)
}

/// 访问词库前确保输入法进程已退出；`allow_termination` 为 false 时给出可读错误。
pub fn ensure_stopped(directory: &Path, allow_termination: bool) -> Result<usize> {
    if !is_under_default_root(directory) {
        return Ok(0);
    }
    let running = ime_process_names();
    if running.is_empty() {
        return Ok(0);
    }
    if !allow_termination {
        return Err(export_error(
            "微信输入法正在运行，访问词库前请先退出微信输入法（或允许自动结束其进程）",
        ));
    }
    terminate_ime_processes()
}

fn acquire_lock(directory: &Path, options: &ExportOptions) -> Result<WriteLockGuard> {
    match WriteLockGuard::acquire(directory) {
        Ok(guard) => Ok(guard),
        Err(error) => {
            if let Some(resolver) = &options.write_lock_resolver {
                if (resolver.0)(directory) {
                    return WriteLockGuard::acquire(directory);
                }
                return Err(error);
            }
            if options.allow_process_termination {
                ensure_stopped(directory, true)?;
                return WriteLockGuard::acquire(directory);
            }
            Err(error)
        }
    }
}

// ---------------------------------------------------------------- 备份

/// 复制账户库（跳过 `LOCK`）到同级 `{name}_backup_{stamp}`，返回备份目录。
pub fn create_backup(directory: &Path) -> Result<PathBuf> {
    let parent = directory
        .parent()
        .ok_or_else(|| export_error(format!("无法确定词库父目录：{}", directory.display())))?;
    let name = directory
        .file_name()
        .ok_or_else(|| export_error(format!("无法确定词库目录名：{}", directory.display())))?
        .to_string_lossy();
    let stamp = timestamp_stamp();
    let mut backup = parent.join(format!("{name}_backup_{stamp}"));
    let mut suffix = 1;
    while backup.exists() {
        backup = parent.join(format!("{name}_backup_{stamp}_{suffix}"));
        suffix += 1;
    }
    fs::create_dir(&backup).map_err(|e| export_error(format!("创建备份目录失败: {e}")))?;
    for path in top_level_files(directory)? {
        if is_lock_file(&path) {
            continue;
        }
        let target = backup.join(path.file_name().expect("文件有文件名"));
        fs::copy(&path, &target)
            .map_err(|e| export_error(format!("备份 {} 失败: {e}", path.display())))?;
    }
    Ok(backup)
}

/// 写入失败时用备份回滚（跳过 `LOCK`）；失败时保留备份目录避免进一步破坏用户数据。
pub fn restore_backup(directory: &Path, backup: &Path) {
    let Ok(paths) = top_level_files(directory) else {
        return;
    };
    for path in paths {
        if !is_lock_file(&path) {
            let _ = fs::remove_file(path);
        }
    }
    let Ok(files) = top_level_files(backup) else {
        return;
    };
    for path in files {
        let target = directory.join(path.file_name().expect("文件有文件名"));
        let _ = fs::copy(&path, &target);
    }
}

fn top_level_files(directory: &Path) -> Result<Vec<PathBuf>> {
    let entries = fs::read_dir(directory)
        .map_err(|e| export_error(format!("读取目录 {} 失败: {e}", directory.display())))?;
    let mut paths: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    paths.sort();
    Ok(paths)
}

fn is_lock_file(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(LOCK_FILE))
}

/// UTC 时间戳格式化为 `yyyyMMdd_HHmmss`（无需额外时间库）。
fn timestamp_stamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = seconds.div_euclid(86400);
    let day_seconds = seconds.rem_euclid(86400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}{month:02}{day:02}_{:02}{:02}{:02}",
        day_seconds / 3600,
        day_seconds % 3600 / 60,
        day_seconds % 60
    )
}

/// Howard Hinnant 的 days-from-civil 逆变换（1970-01-01 为 0）。
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    (year, month, day)
}

fn now_timestamp() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .min(u32::MAX as u64) as u32
}

// ---------------------------------------------------------------- 目录型导入

/// 目录型导入入口（读取前不允许结束输入法进程）。
pub fn import_from_dir(
    directory: &Path,
    options: &ImportOptions,
) -> Result<DirectoryImportOutcome> {
    import_from_dir_with_guard(directory, options, false)
}

/// 目录型导入；`allow_process_termination` 供 GUI 在询问用户后开启。
pub fn import_from_dir_with_guard(
    directory: &Path,
    _options: &ImportOptions,
    allow_process_termination: bool,
) -> Result<DirectoryImportOutcome> {
    let directories = resolve_database_directories(directory)?;
    ensure_stopped(directory, allow_process_termination)?;
    let mut chinese: BTreeMap<(String, String), i32> = BTreeMap::new();
    let mut english: BTreeMap<String, i32> = BTreeMap::new();
    let mut errors = Vec::new();

    for db_directory in &directories {
        let database = LevelDbReader::read_database(db_directory)?;
        let variant = detect_variant(database.keys().map(Vec::as_slice), Some(db_directory));
        read_v2u_records(&database, &mut chinese, &mut errors);
        read_index_records(&database, variant, &mut chinese, &mut errors);
        read_english_records(&database, &mut english, &mut errors);
    }

    let mut entries = Vec::with_capacity(chinese.len() + english.len());
    for ((pinyin, word), rank) in chinese {
        let segments: Vec<String> = pinyin
            .split(',')
            .filter(|segment| !segment.is_empty())
            .map(str::to_string)
            .collect();
        if segments.is_empty() {
            errors.push(format!("拼音为空：{word}"));
            continue;
        }
        entries.push(
            WordEntry::new(word)
                .with_rank(rank)
                .with_code(WordCode::from_single(segments))
                .with_code_type(CodeType::Pinyin),
        );
    }
    for (word, rank) in english {
        entries.push(
            WordEntry::new(word)
                .with_rank(rank)
                .with_code_type(CodeType::NoCode),
        );
    }
    Ok(DirectoryImportOutcome { entries, errors })
}

fn read_v2u_records(
    database: &Database,
    chinese: &mut BTreeMap<(String, String), i32>,
    errors: &mut Vec<String>,
) {
    for (key, stored) in database {
        let Some(pinyin) = parse_v2u_key(key) else {
            continue;
        };
        let record = parse_word_record(&decode_value(stored));
        let Some(record) = record else {
            errors.push(format!("无法解析 !v2u! 记录：{pinyin}"));
            continue;
        };
        merge_max(chinese, (pinyin, record.word), to_rank(record.count));
    }
}

fn read_index_records(
    database: &Database,
    variant: WeTypeVariant,
    chinese: &mut BTreeMap<(String, String), i32>,
    errors: &mut Vec<String>,
) {
    for (key, stored) in database {
        if !key.starts_with(UDP_PREFIX) {
            continue;
        }
        let Some(parsed) = parse_index_key(key, variant) else {
            errors.push("无法解析 !u_d_v_p! 键".to_string());
            continue;
        };
        let frequency = if variant == WeTypeVariant::Windows {
            parsed.frequency as i32
        } else {
            parse_index_frequency(&decode_value(stored)).unwrap_or(0) as i32
        };
        // v2u 的词频是拼音级计数，优先保留；索引条目只补缺。
        chinese
            .entry((parsed.pinyin, parsed.word))
            .or_insert(frequency);
    }
}

fn read_english_records(
    database: &Database,
    english: &mut BTreeMap<String, i32>,
    errors: &mut Vec<String>,
) {
    for (key, stored) in database {
        let Some(key_word) = parse_en_fe_key(key) else {
            continue;
        };
        let Some(record) = parse_word_record(&decode_value(stored)) else {
            errors.push(format!("无法解析 !en_fe! 记录：{key_word}"));
            continue;
        };
        merge_max(english, record.word, to_rank(record.count));
    }
}

fn merge_max<K: Ord>(map: &mut BTreeMap<K, i32>, key: K, value: i32) {
    map.entry(key)
        .and_modify(|existing| *existing = (*existing).max(value))
        .or_insert(value);
}

fn to_rank(value: u32) -> i32 {
    value.min(i32::MAX as u32) as i32
}

// ---------------------------------------------------------------- 目录型导出

/// 目录型导出入口：进程保护 → 独占 LOCK → 备份 → 追加 WAL；失败自动回滚。
pub fn export_to_dir(
    entries: &[WordEntry],
    directory: &Path,
    options: &ExportOptions,
) -> Result<DirectoryExportOutcome> {
    let db_directory = resolve_export_directory(directory)?;
    ensure_stopped(&db_directory, options.allow_process_termination)?;
    let _lock = acquire_lock(&db_directory, options)?;
    let backup = create_backup(&db_directory)?;
    let outcome = write_entries(entries, &db_directory, options, &backup);
    if outcome.is_err() {
        restore_backup(&db_directory, &backup);
    }
    outcome
}

fn write_entries(
    entries: &[WordEntry],
    db_directory: &Path,
    options: &ExportOptions,
    backup: &Path,
) -> Result<DirectoryExportOutcome> {
    let database = LevelDbReader::read_database(db_directory)?;
    let variant = detect_variant(database.keys().map(Vec::as_slice), Some(db_directory));
    let (operations, skipped) =
        build_operations(entries, &database, variant, options.existing_data_mode)?;
    let mut added = 0;
    let mut updated = 0;
    let mut deleted = 0;
    for operation in &operations {
        if operation.value.is_none() {
            deleted += 1;
        } else if database.contains_key(&operation.key) {
            updated += 1;
        } else {
            added += 1;
        }
    }
    if !operations.is_empty() {
        let sequence = LevelDbReader::max_sequence(db_directory)? + 1;
        let payload = LevelDbWriter::encode_batch(sequence, &operations);
        LevelDbWriter::append_log(&LevelDbWriter::current_log(db_directory)?, &payload)?;
    }
    Ok(DirectoryExportOutcome {
        entry_count: entries.len() - skipped,
        added,
        updated,
        deleted,
        skipped,
        backup_directory: backup.to_path_buf(),
    })
}

#[derive(Clone, Debug)]
struct IndexEntry {
    id: u32,
    frequency: i32,
    stored: Vec<u8>,
}

struct ExportContext<'a> {
    database: &'a Database,
    variant: WeTypeVariant,
    mode: ExistingDataMode,
    timestamp: u32,
    existing_ids: BTreeMap<Vec<u8>, IndexEntry>,
    planned_v2u: BTreeMap<String, (String, u32)>,
    next_word_id: u32,
    operations: Vec<BatchOperation>,
    skipped: usize,
}

impl<'a> ExportContext<'a> {
    fn new(database: &'a Database, variant: WeTypeVariant, mode: ExistingDataMode) -> Self {
        let existing_ids = read_index_entries(database, variant);
        let next_word_id = existing_ids
            .values()
            .map(|entry| entry.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        Self {
            database,
            variant,
            mode,
            timestamp: now_timestamp(),
            existing_ids,
            planned_v2u: BTreeMap::new(),
            next_word_id,
            operations: Vec::new(),
            skipped: 0,
        }
    }

    fn push(&mut self, key: Vec<u8>, value: Vec<u8>) {
        self.operations.push(BatchOperation {
            key,
            value: Some(value),
        });
    }

    fn add_english(&mut self, word: &str, count: u32) -> Result<()> {
        let key = build_en_fe_key(word);
        let stored = self.database.get(&key);
        let existing_count = stored
            .and_then(|value| parse_word_record(&decode_value(value)))
            .map_or(0, |record| record.count);
        if self.mode == ExistingDataMode::Merge && stored.is_some() && existing_count >= count {
            return Ok(());
        }
        let template = match stored {
            Some(value) => decode_value(value),
            None => find_word_template(self.database, EN_FE_PREFIX, word.len()),
        };
        let value = build_word_value(&template, word, count, self.timestamp)?;
        self.push(key, value);
        Ok(())
    }

    fn add_chinese(&mut self, pinyin: &str, word: &str, count: u32) -> Result<()> {
        let identity = build_index_key(pinyin, word, WeTypeVariant::MacOS, 0, 0);
        let index = self.existing_ids.get(&identity);
        let word_id = match index {
            Some(entry) => entry.id,
            None => {
                let id = self.next_word_id;
                self.next_word_id = self.next_word_id.saturating_add(1);
                id
            }
        };
        let old_frequency = index.map_or(-1, |entry| entry.frequency);
        let should_write_index =
            self.mode == ExistingDataMode::Replace || i64::from(old_frequency) < i64::from(count);
        if should_write_index {
            let frequency = count.min(u8::MAX as u32) as u8;
            let key = build_index_key(pinyin, word, self.variant, frequency, word_id);
            let template = match index {
                Some(entry) => decode_value(&entry.stored),
                None => find_index_template(self.database),
            };
            let value = build_index_value(frequency, &template);
            self.push(key, value);
        }
        if self.variant != WeTypeVariant::MacOS {
            return Ok(());
        }
        let v2u_key = build_v2u_key(pinyin);
        let existing_count = self
            .database
            .get(&v2u_key)
            .and_then(|value| parse_word_record(&decode_value(value)))
            .map_or(0, |record| record.count);
        if self.mode == ExistingDataMode::Merge
            && self.database.contains_key(&v2u_key)
            && existing_count >= count
        {
            return Ok(());
        }
        // 同一拼音在 macOS 的 !v2u! 里只能有一个首选词：批内取词频最大者。
        let replace = self
            .planned_v2u
            .get(pinyin)
            .is_none_or(|(_, planned)| count > *planned);
        if replace {
            self.planned_v2u
                .insert(pinyin.to_string(), (word.to_string(), count));
        }
        Ok(())
    }

    fn finalize_v2u(&mut self) -> Result<()> {
        let planned: Vec<_> = self
            .planned_v2u
            .iter()
            .map(|(pinyin, (word, count))| (pinyin.clone(), word.clone(), *count))
            .collect();
        for (pinyin, word, count) in planned {
            let key = build_v2u_key(&pinyin);
            let template = match self.database.get(&key) {
                Some(value) => decode_value(value),
                None => find_word_template(self.database, V2U_PREFIX, word.len()),
            };
            let value = build_word_value(&template, &word, count, self.timestamp)?;
            self.push(key, value);
        }
        Ok(())
    }
}

fn build_operations(
    entries: &[WordEntry],
    database: &Database,
    variant: WeTypeVariant,
    mode: ExistingDataMode,
) -> Result<(Vec<BatchOperation>, usize)> {
    let mut context = ExportContext::new(database, variant, mode);
    if mode == ExistingDataMode::Replace {
        for key in database.keys() {
            if is_personal_entry(key) {
                context.operations.push(BatchOperation {
                    key: key.clone(),
                    value: None,
                });
            }
        }
    }
    for entry in entries {
        if entry.word.trim().is_empty() {
            context.skipped += 1;
            continue;
        }
        let word = entry.word.as_str();
        let raw_pinyin = entry
            .code
            .as_ref()
            .map(|code| code.get_primary_code_with(","))
            .unwrap_or_default();
        let pinyin = normalize_pinyin(&raw_pinyin);
        let count = entry.rank.max(0) as u32;
        if word.chars().all(|ch| (ch as u32) < 128) {
            context.add_english(word, count)?;
            continue;
        }
        if pinyin.is_empty() {
            // 无拼音的中文词条无法归属到 v2u/u_d_v_p，跳过而不是污染英文词库
            context.skipped += 1;
            continue;
        }
        context.add_chinese(&pinyin, word, count)?;
    }
    context.finalize_v2u()?;
    Ok((context.operations, context.skipped))
}

fn read_index_entries(
    database: &Database,
    variant: WeTypeVariant,
) -> BTreeMap<Vec<u8>, IndexEntry> {
    let mut entries = BTreeMap::new();
    for (key, stored) in database {
        if !key.starts_with(UDP_PREFIX) {
            continue;
        }
        let Some(parsed) = parse_index_key(key, variant) else {
            continue;
        };
        let frequency = if variant == WeTypeVariant::Windows {
            parsed.frequency as i32
        } else {
            parse_index_frequency(&decode_value(stored)).map_or(-1, i32::from)
        };
        let identity = build_index_key(&parsed.pinyin, &parsed.word, WeTypeVariant::MacOS, 0, 0);
        let replace = entries
            .get(&identity)
            .is_none_or(|existing: &IndexEntry| existing.frequency < frequency);
        if replace {
            entries.insert(
                identity,
                IndexEntry {
                    id: parsed.word_id,
                    frequency,
                    stored: stored.clone(),
                },
            );
        }
    }
    entries
}

fn find_word_template(database: &Database, prefix: &[u8], word_byte_length: usize) -> Vec<u8> {
    let mut fallback = None;
    for (key, stored) in database {
        if !key.starts_with(prefix) {
            continue;
        }
        let decoded = decode_value(stored);
        if parse_word_record(&decoded).is_none() {
            continue;
        }
        if decoded[1] as usize == word_byte_length {
            return decoded;
        }
        fallback.get_or_insert(decoded);
    }
    fallback.unwrap_or_default()
}

fn find_index_template(database: &Database) -> Vec<u8> {
    for (key, stored) in database {
        if !key.starts_with(UDP_PREFIX) {
            continue;
        }
        let decoded = decode_value(stored);
        if parse_index_frequency(&decoded).is_some() {
            return decoded;
        }
    }
    Vec::new()
}

fn is_personal_entry(key: &[u8]) -> bool {
    key.starts_with(V2U_PREFIX) || key.starts_with(UDP_PREFIX) || key.starts_with(EN_FE_PREFIX)
}

fn normalize_pinyin(pinyin: &str) -> String {
    pinyin
        .replace([' ', '\''], ",")
        .trim_matches(',')
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn backup_name_matching_requires_timestamp_shape() {
        assert!(is_backup_directory_name("acc_backup_20261229_153000"));
        assert!(is_backup_directory_name("acc_backup_20261229_153000_12"));
        assert!(!is_backup_directory_name("acc_backup_123"));
        assert!(!is_backup_directory_name("acc_backup__"));
        assert!(!is_backup_directory_name("acc_backup_20261229_1530"));
    }

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("imewl-wetype-discover-{}-{id}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn make_account(dir: &Path) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(CURRENT_FILE), b"MANIFEST-000001\n").unwrap();
        fs::write(dir.join("000001.log"), b"old-entry").unwrap();
    }

    #[test]
    fn backup_directories_are_excluded_from_account_discovery() {
        let temp = TempDir::new();
        let v5 = temp.0.join("userDict").join("v5");
        let account = v5.join("account1");
        make_account(&account);
        let backup = create_backup(&account).unwrap();
        assert!(backup.join(CURRENT_FILE).is_file());

        let found = resolve_database_directories(&temp.0).unwrap();
        assert_eq!(found, vec![account.clone()], "备份目录不应被识别为账户");
        assert_eq!(resolve_export_directory(&v5).unwrap(), account);
        assert_eq!(resolve_database_directories(&temp.0).unwrap().len(), 1);

        // 非标准子路径触发 enumerate_bounded 回退扫描时同样排除备份。
        let custom_root = temp.0.join("custom_root");
        let custom_account = custom_root.join("nested").join("acc");
        make_account(&custom_account);
        create_backup(&custom_account).unwrap();
        let fallback_found = resolve_database_directories(&custom_root).unwrap();
        assert_eq!(fallback_found, vec![custom_account]);

        // 显式传备份目录也不应作为账户库返回。
        assert!(resolve_database_directories(&backup).is_err());
    }
}
