// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 任务 6.3：GUI 对话框状态模型与配置持久化（纯逻辑、无 UI 依赖，可无头单测）。
//!
//! 配置存到平台用户配置目录中的 `settings.json`（按平台环境变量推导，不引入第三方目录库），
//! 重启后由 [`GuiSettings::load`] 恢复。API Key 明文只存在于内存状态与磁盘 JSON；视图一律经
//! [`mask_api_key`] / [`LlmSettings::masked_key`] 掩码回显，`Debug`、`Display` 与
//! 错误信息都不含明文 Key（视图侧用密码输入类型，见 `ui/llm-settings.slint`）。

use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use imewl_app::request_factory::{DEFAULT_LLM_ENDPOINT, DEFAULT_LLM_MODEL, RequestParams};
use imewl_core::model::ChineseConversionMode;
use imewl_core::options::FilterConfig;
use imewl_core::request::ConversionRequest;
use imewl_core::word_rank::DEFAULT_RANK;
use serde::{Deserialize, Serialize};

/// 平台配置目录标识（保持与既有 `directories::ProjectDirs` 路径兼容的三段标识）。
pub const CONFIG_QUALIFIER: &str = "cool";
pub const CONFIG_ORGANIZATION: &str = "studyzy";
pub const CONFIG_APPLICATION: &str = "imewlconverter";
pub const CONFIG_FILE_NAME: &str = "settings.json";

/// 掩码固定长度，避免通过长度泄露真实 Key 信息。
pub const MASK_LEN: usize = 8;
pub const MASK_CHAR: char = '*';
pub const MASKED_KEY: &str = "********";

pub const CHINESE_CONVERSION_LABELS: [&str; 3] = ["不转换", "简体转繁体", "繁体转简体"];
pub const RANK_MODE_LABELS: [&str; 3] = ["默认词频", "固定词频（强制覆盖）", "LLM 生成词频"];
/// 词频对话框「默认词频值」的初始值，与 `imewl-core` 补零值同源。
pub const DEFAULT_FIXED_RANK: i32 = DEFAULT_RANK;

/// 平台用户配置目录；解析失败时返回 None（如无 HOME/APPDATA 的极简环境）。
///
/// 不使用额外依赖，按平台约定从环境变量推导，并与既有 `directories::ProjectDirs` 路径兼容：
/// - Linux/BSD：`XDG_CONFIG_HOME`（必须为绝对路径）否则 `$HOME/.config`，子目录 `imewlconverter`；
/// - macOS：`$HOME/Library/Application Support/cool.studyzy.imewlconverter`；
/// - Windows：`APPDATA`（缺失时回退 `LOCALAPPDATA`）下的 `studyzy\imewlconverter\config`。
pub fn config_dir() -> Option<PathBuf> {
    config_dir_from(|key| std::env::var_os(key))
}

fn config_dir_from<F>(lookup: F) -> Option<PathBuf>
where
    F: Fn(&str) -> Option<OsString>,
{
    #[cfg(target_os = "windows")]
    {
        let base = lookup("APPDATA")
            .filter(|value| !value.is_empty())
            .or_else(|| lookup("LOCALAPPDATA").filter(|value| !value.is_empty()))?;
        Some(
            PathBuf::from(base)
                .join(CONFIG_ORGANIZATION)
                .join(CONFIG_APPLICATION)
                .join("config"),
        )
    }
    #[cfg(target_os = "macos")]
    {
        let home = lookup("HOME").filter(|value| !value.is_empty())?;
        Some(
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join(format!(
                    "{CONFIG_QUALIFIER}.{CONFIG_ORGANIZATION}.{CONFIG_APPLICATION}"
                )),
        )
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let xdg_config_home = lookup("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute());
        let base = match xdg_config_home {
            Some(path) => path,
            None => {
                PathBuf::from(lookup("HOME").filter(|value| !value.is_empty())?).join(".config")
            }
        };
        Some(base.join(CONFIG_APPLICATION.to_ascii_lowercase()))
    }
}

pub fn config_path() -> Option<PathBuf> {
    config_dir().map(|dir| config_path_in(&dir))
}

/// 配置文件路径解析：目录 + 固定文件名，不在此创建目录。
pub fn config_path_in(dir: &Path) -> PathBuf {
    dir.join(CONFIG_FILE_NAME)
}

/// API Key 的显示形态：空 Key 返回空串，非空返回固定长度星号。
pub fn mask_api_key(key: &str) -> String {
    if key.trim().is_empty() {
        String::new()
    } else {
        MASK_CHAR.to_string().repeat(MASK_LEN)
    }
}

/// 掩码值原样提交时不应覆盖已保存的明文 Key。
pub fn is_masked(value: &str) -> bool {
    !value.is_empty() && value.chars().all(|ch| ch == MASK_CHAR)
}

/// 配置读写错误；只携带路径、行列、错误类别与 IO 消息，绝不携带配置内容。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsError {
    NoConfigDir,
    Read {
        path: PathBuf,
        message: String,
    },
    Parse {
        path: PathBuf,
        line: usize,
        column: usize,
        category: String,
    },
    Encode {
        message: String,
    },
    Write {
        path: PathBuf,
        message: String,
    },
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoConfigDir => f.write_str(
                "无法解析用户配置目录（缺少 HOME/XDG_CONFIG_HOME/APPDATA 等平台环境变量）",
            ),
            Self::Read { path, message } => {
                write!(f, "读取配置文件 {} 失败：{message}", path.display())
            }
            Self::Parse {
                path,
                line,
                column,
                category,
            } => write!(
                f,
                "配置文件 {} 不是合法的配置 JSON（第 {line} 行第 {column} 列，{category}）；请检查或删除该文件后重试（错误信息不包含配置内容）",
                path.display()
            ),
            Self::Encode { message } => write!(f, "序列化配置失败：{message}"),
            Self::Write { path, message } => {
                write!(f, "写入配置文件 {} 失败：{message}", path.display())
            }
        }
    }
}

impl std::error::Error for SettingsError {}

/// 词频生成设置中的 LLM 三项配置；`api_key` 是明文，仅用于内存状态与磁盘存储。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LlmSettings {
    pub endpoint: String,
    pub api_key: String,
    pub model: String,
}

impl Default for LlmSettings {
    fn default() -> Self {
        Self {
            endpoint: DEFAULT_LLM_ENDPOINT.to_string(),
            api_key: String::new(),
            model: DEFAULT_LLM_MODEL.to_string(),
        }
    }
}

impl LlmSettings {
    pub fn has_api_key(&self) -> bool {
        !self.api_key.trim().is_empty()
    }

    /// 供 Slint 密码输入框回显的掩码值，绝不返回明文。
    pub fn masked_key(&self) -> String {
        mask_api_key(&self.api_key)
    }

    /// 对话框提交：掩码原样回传表示未修改，其余输入作为新明文 Key。
    pub fn update_api_key_from_dialog(&mut self, input: &str) {
        if !is_masked(input) {
            self.api_key = input.trim().to_string();
        }
    }

    /// 映射到共享层 `RequestParams` 的 `--llm-*` 参数。
    pub fn apply_to(&self, params: &mut RequestParams) {
        params.llm_endpoint = Some(self.endpoint.clone());
        params.llm_model = Some(self.model.clone());
        params.llm_key = self.has_api_key().then(|| self.api_key.clone());
    }
}

/// `Debug` 也屏蔽 Key，避免日志/调试输出泄露。
impl fmt::Debug for LlmSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LlmSettings")
            .field("endpoint", &self.endpoint)
            .field("api_key", &self.masked_key())
            .field("model", &self.model)
            .finish()
    }
}

/// 词频生成模式（对话框三选一）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RankMode {
    /// 保留已有词频，仅补零值。
    #[default]
    Default,
    /// 固定词频值；由 `force_overwrite` 决定覆盖全部还是仅补零词频。
    Fixed,
    Llm,
}

impl RankMode {
    pub fn index(self) -> i32 {
        match self {
            Self::Default => 0,
            Self::Fixed => 1,
            Self::Llm => 2,
        }
    }

    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Fixed,
            2 => Self::Llm,
            _ => Self::Default,
        }
    }
}

/// 词频生成设置：默认词频值、是否强制覆盖、LLM 模式入口。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RankSettings {
    pub mode: RankMode,
    pub fixed_rank: i32,
    pub force_overwrite: bool,
}

impl Default for RankSettings {
    fn default() -> Self {
        Self {
            mode: RankMode::Default,
            fixed_rank: DEFAULT_FIXED_RANK,
            force_overwrite: false,
        }
    }
}

impl RankSettings {
    /// 映射到 `-r/--rank-generator` 与 `--llm-*`（LLM 模式才带 LLM 参数）。
    pub fn apply_to(&self, params: &mut RequestParams, llm: &LlmSettings) {
        params.rank_generator = match self.mode {
            RankMode::Default => None,
            RankMode::Fixed if self.force_overwrite && self.fixed_rank > 0 => {
                Some(self.fixed_rank.to_string())
            }
            RankMode::Fixed => None,
            RankMode::Llm => Some("llm".to_string()),
        };
        if self.mode == RankMode::Llm {
            llm.apply_to(params);
        } else {
            params.llm_endpoint = None;
            params.llm_key = None;
            params.llm_model = None;
        }
    }

    pub fn update_from_dialog(
        &mut self,
        mode_index: i32,
        fixed_rank_text: &str,
        force_overwrite: bool,
    ) {
        self.mode = RankMode::from_index(mode_index);
        self.fixed_rank = fixed_rank_text.trim().parse().unwrap_or(self.fixed_rank);
        self.force_overwrite = force_overwrite;
    }
}

/// 一次持久化的完整 GUI 配置：过滤、简繁、词频与 LLM 设置同源。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GuiSettings {
    /// 过滤配置对话框：覆盖 `FilterConfig` 全部开关与长度/词频区间/百分比。
    pub filter: FilterConfig,
    pub chinese_conversion: ChineseConversionMode,
    pub rank: RankSettings,
    pub llm: LlmSettings,
}

impl GuiSettings {
    /// 词频生成设置 → 核心 `RankGenerator`（供管道 `with_rank_generator` 注入）。
    pub fn rank_generator(&self) -> imewl_core::word_rank::RankGenerator {
        match self.rank.mode {
            RankMode::Default => imewl_core::word_rank::RankGenerator::Default,
            RankMode::Fixed if self.rank.fixed_rank > 0 => {
                if self.rank.force_overwrite {
                    imewl_core::word_rank::RankGenerator::Fixed(self.rank.fixed_rank)
                } else {
                    imewl_core::word_rank::RankGenerator::FillZero(self.rank.fixed_rank)
                }
            }
            RankMode::Fixed => imewl_core::word_rank::RankGenerator::Default,
            RankMode::Llm => {
                imewl_core::word_rank::RankGenerator::Llm(imewl_core::word_rank::LlmConfig {
                    endpoint: self.llm.endpoint.clone(),
                    api_key: self.llm.has_api_key().then(|| self.llm.api_key.clone()),
                    model: self.llm.model.clone(),
                })
            }
        }
    }

    /// 默认平台配置目录；文件不存在时返回默认值（首次启动）。
    pub fn load() -> Result<Self, SettingsError> {
        let dir = config_dir().ok_or(SettingsError::NoConfigDir)?;
        Self::load_from(&dir)
    }

    pub fn save(&self) -> Result<PathBuf, SettingsError> {
        let dir = config_dir().ok_or(SettingsError::NoConfigDir)?;
        self.save_to(&dir)
    }

    /// 从指定目录读取（重启恢复与测试注入点）；缺文件返回默认值。
    pub fn load_from(dir: &Path) -> Result<Self, SettingsError> {
        let path = config_path_in(dir);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => {
                return Err(SettingsError::Read {
                    path,
                    message: error.to_string(),
                });
            }
        };
        // 只取位置与类别，不取 serde 消息本身（可能回显损坏文件中的内容）。
        serde_json::from_str(&text).map_err(|error| SettingsError::Parse {
            path,
            line: error.line(),
            column: error.column(),
            category: format!("{:?}", error.classify()),
        })
    }

    /// 写入指定目录（自动创建目录），返回实际文件路径。
    pub fn save_to(&self, dir: &Path) -> Result<PathBuf, SettingsError> {
        fs::create_dir_all(dir).map_err(|error| SettingsError::Write {
            path: dir.to_path_buf(),
            message: error.to_string(),
        })?;
        let json = serde_json::to_string_pretty(self).map_err(|error| SettingsError::Encode {
            message: error.to_string(),
        })?;
        let path = config_path_in(dir);
        fs::write(&path, json).map_err(|error| SettingsError::Write {
            path: path.clone(),
            message: error.to_string(),
        })?;
        Ok(path)
    }

    // ---- 对话框下拉模型 ----

    pub fn chinese_conversion_model() -> Vec<String> {
        CHINESE_CONVERSION_LABELS
            .iter()
            .map(|s| (*s).to_string())
            .collect()
    }

    pub fn chinese_conversion_index(&self) -> i32 {
        match self.chinese_conversion {
            ChineseConversionMode::None => 0,
            ChineseConversionMode::SimplifiedToTraditional => 1,
            ChineseConversionMode::TraditionalToSimplified => 2,
        }
    }

    pub fn set_chinese_conversion_index(&mut self, index: i32) {
        self.chinese_conversion = match index {
            1 => ChineseConversionMode::SimplifiedToTraditional,
            2 => ChineseConversionMode::TraditionalToSimplified,
            _ => ChineseConversionMode::None,
        };
    }

    pub fn rank_mode_model() -> Vec<String> {
        RANK_MODE_LABELS.iter().map(|s| (*s).to_string()).collect()
    }

    /// 把对话框选择应用到后续转换：先填 `RequestParams`（供工厂解析），
    /// 再把工厂无法表达的过滤/简繁配置写入产出的 `ConversionRequest`。
    pub fn apply_to(&self, params: &mut RequestParams, request: &mut ConversionRequest) {
        self.rank.apply_to(params, &self.llm);
        request.filter_config = Some(self.filter.clone());
        request.options.chinese_conversion = self.chinese_conversion;
    }
}
