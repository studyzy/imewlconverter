// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 词频生成阶段：默认补零、自定义值补零、固定数字覆盖与 LLM 批量生成。
//!
//! LLM 路径按 50 条一批、仅对词频为 0 的词条请求 OpenAI 兼容的 Chat Completion API；
//! 失败以 `CoreError::WordRank` 传播（分类为 internal-error / 退出码 4），不静默降级。
//! 请求日志只经 `tracing::debug!` 输出端点、模型与批次条数，API Key 仅用于认证头。

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::sync::OnceLock;
use std::time::Duration;

use regex::Regex;
use tracing::debug;

use crate::error::{CliError, CoreError, ErrorCode, Result};
use crate::model::WordEntry;

/// 未指定生成器时为词频 0 的词条填充的默认词频（与参考行为一致）。
pub const DEFAULT_RANK: i32 = 1;
/// LLM 词频批次大小。
pub const LLM_BATCH_SIZE: usize = 50;

pub const DEFAULT_LLM_ENDPOINT: &str = "https://api.openai.com/v1/chat/completions";
pub const DEFAULT_LLM_MODEL: &str = "gpt-3.5-turbo";

/// 内置系统提示词：角色定义、任务目标与分值范围。
pub const SYSTEM_PROMPT: &str = "你是一个语言专家。用户会提供一批词语，请为每个词语提供一个常用的词频评分（1-1000000 之间的整数）。评分越高表示词语越常用。";

/// 内置用户提示词模板，要求仅返回词语→评分数字的 JSON。
pub const USER_PROMPT_TEMPLATE: &str =
    "请为以下词语生成词频评分，仅返回 JSON 格式，Key 是词语，Value 是评分数字：\n{words}";

/// 词频生成器选择。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RankGenerator {
    /// 未指定：保留已有词频，仅为词频 0 的词条填入 [`DEFAULT_RANK`]。
    #[default]
    Default,
    /// 固定数字：覆盖所有词条词频。
    Fixed(i32),
    /// 自定义补零：保留非零词频，仅为词频 0 的词条填入指定词频。
    FillZero(i32),
    /// LLM：仅对词频 0 的词条按批异步请求。
    Llm(LlmConfig),
}

/// LLM 调用配置；`api_key` 由调用方（CLI/GUI 层）解析后传入。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LlmConfig {
    pub endpoint: String,
    /// 已解析的 API Key；None 或空白表示缺少 Key。
    pub api_key: Option<String>,
    pub model: String,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            endpoint: DEFAULT_LLM_ENDPOINT.to_string(),
            api_key: None,
            model: DEFAULT_LLM_MODEL.to_string(),
        }
    }
}

/// 一次 LLM 批次请求的可观察描述（不含 API Key，可安全打日志/断言）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LlmBatch {
    pub endpoint: String,
    pub model: String,
    /// 本批待评分词语，顺序对应词频为 0 的词条索引。
    pub words: Vec<String>,
    /// 由 [`USER_PROMPT_TEMPLATE`] 填充后的用户提示词。
    pub user_prompt: String,
    /// OpenAI 兼容的请求体 JSON。
    pub body: String,
}

/// LLM 批次请求的可替换点：测试用 stub 实现，不真发网络请求。
pub trait LlmClient {
    fn complete(&self, batch: &LlmBatch) -> impl Future<Output = Result<String>> + Send;
}

/// 词频阶段入口；LLM 模式使用 [`ReqwestLlmClient`]。
pub async fn generate_ranks(
    generator: &RankGenerator,
    entries: Vec<WordEntry>,
) -> Result<Vec<WordEntry>> {
    match generator {
        RankGenerator::Llm(config) => {
            let client = ReqwestLlmClient::new(config);
            generate_ranks_with(generator, &client, entries).await
        }
        _ => apply_non_llm(generator, entries),
    }
}

/// 词频阶段入口（可注入 LLM 客户端，供测试与自定义调用方使用）。
pub async fn generate_ranks_with<C: LlmClient + Sync>(
    generator: &RankGenerator,
    client: &C,
    entries: Vec<WordEntry>,
) -> Result<Vec<WordEntry>> {
    match generator {
        RankGenerator::Llm(config) => llm_ranks(config, client, entries).await,
        _ => apply_non_llm(generator, entries),
    }
}

fn apply_non_llm(generator: &RankGenerator, entries: Vec<WordEntry>) -> Result<Vec<WordEntry>> {
    Ok(match *generator {
        RankGenerator::Fixed(rank) => entries
            .into_iter()
            .map(|entry| entry.with_rank(rank))
            .collect(),
        RankGenerator::FillZero(rank) => entries
            .into_iter()
            .map(|entry| {
                if entry.rank == 0 {
                    entry.with_rank(rank)
                } else {
                    entry
                }
            })
            .collect(),
        RankGenerator::Default | RankGenerator::Llm(_) => entries
            .into_iter()
            .map(|entry| {
                if entry.rank == 0 {
                    entry.with_rank(DEFAULT_RANK)
                } else {
                    entry
                }
            })
            .collect(),
    })
}

/// 构造一批请求：词语换行拼接进内置提示词，请求体用 serde_json 序列化。
pub fn build_batch(config: &LlmConfig, words: &[String]) -> Result<LlmBatch> {
    let user_prompt = USER_PROMPT_TEMPLATE.replace("{words}", &words.join("\n"));
    let body = serde_json::to_string(&serde_json::json!({
        "model": config.model,
        "messages": [
            {"role": "system", "content": SYSTEM_PROMPT},
            {"role": "user", "content": user_prompt},
        ],
        "temperature": 0.3,
        "response_format": {"type": "json_object"},
    }))
    .map_err(|err| CoreError::WordRank(format!("LLM 请求体序列化失败: {err}")))?;
    Ok(LlmBatch {
        endpoint: config.endpoint.clone(),
        model: config.model.clone(),
        words: words.to_vec(),
        user_prompt,
        body,
    })
}

async fn llm_ranks<C: LlmClient + Sync>(
    config: &LlmConfig,
    client: &C,
    entries: Vec<WordEntry>,
) -> Result<Vec<WordEntry>> {
    let zero_indices: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.rank == 0)
        .map(|(i, _)| i)
        .collect();
    // 无零值词条时无需调用 LLM，缺少 Key 也不该报错。
    if zero_indices.is_empty() {
        return Ok(entries);
    }
    let has_key = config
        .api_key
        .as_deref()
        .is_some_and(|key| !key.trim().is_empty());
    if !has_key {
        return Err(missing_api_key());
    }

    let mut result = entries;
    for chunk in zero_indices.chunks(LLM_BATCH_SIZE) {
        let words: Vec<String> = chunk.iter().map(|&i| result[i].word.clone()).collect();
        let batch = build_batch(config, &words)?;
        debug!(
            endpoint = %config.endpoint,
            model = %config.model,
            batch_size = words.len(),
            "LLM 词频批次请求"
        );
        let response = client
            .complete(&batch)
            .await
            .map_err(|err| llm_failure(config, words.len(), &err))?;
        let ranks = parse_ranks(&response);
        if ranks.is_empty() {
            return Err(CoreError::WordRank(format!(
                "{}：未能解析 LLM 返回的词频数据",
                llm_context(config, words.len())
            )));
        }
        for &i in chunk {
            if let Some(&rank) = ranks.get(&result[i].word) {
                result[i] = result[i].clone().with_rank(rank);
            }
        }
    }
    Ok(result)
}

fn missing_api_key() -> CoreError {
    CoreError::Cli(CliError::with_target(
        ErrorCode::InvalidRank,
        "--rank-generator",
        "-r llm 需要 LLM API Key：请通过 --llm-key 或环境变量 IMEWL_LLM_KEY 提供",
    ))
}

fn llm_context(config: &LlmConfig, batch_size: usize) -> String {
    format!(
        "LLM 词频生成失败（端点: {}，模型: {}，批次 {batch_size} 条）",
        config.endpoint, config.model
    )
}

fn llm_failure(config: &LlmConfig, batch_size: usize, err: &CoreError) -> CoreError {
    CoreError::WordRank(format!("{}: {err}", llm_context(config, batch_size)))
}

/// 解析 OpenAI 兼容响应中 `choices[0].message.content` 的词频映射。
///
/// 优先把 content 当 JSON 对象（值可为数字或数字字符串）；解析失败时回退到
/// `"词语": 数字` 的正则提取。无法解析时返回空映射，由调用方按失败处理。
pub fn parse_ranks(response_json: &str) -> HashMap<String, i32> {
    let Ok(root) = serde_json::from_str::<serde_json::Value>(response_json) else {
        return HashMap::new();
    };
    let Some(content) = root
        .get("choices")
        .and_then(|value| value.get(0))
        .and_then(|value| value.get("message"))
        .and_then(|value| value.get("content"))
        .and_then(serde_json::Value::as_str)
    else {
        return HashMap::new();
    };
    if let Ok(map) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(content) {
        let ranks: HashMap<String, i32> = map
            .iter()
            .filter_map(|(word, value)| rank_value(value).map(|rank| (word.clone(), rank)))
            .collect();
        if !ranks.is_empty() {
            return ranks;
        }
    }
    rank_pattern()
        .captures_iter(content)
        .filter_map(|captures| {
            let word = captures.get(1)?.as_str().to_string();
            let rank = captures.get(2)?.as_str().parse::<i32>().ok()?;
            Some((word, rank))
        })
        .collect()
}

fn rank_value(value: &serde_json::Value) -> Option<i32> {
    let number = match value {
        serde_json::Value::Number(number) => number.as_i64(),
        serde_json::Value::String(text) => text.trim().parse::<i64>().ok(),
        _ => None,
    }?;
    i32::try_from(number).ok()
}

static RANK_PATTERN: OnceLock<Regex> = OnceLock::new();

fn rank_pattern() -> &'static Regex {
    RANK_PATTERN
        .get_or_init(|| Regex::new(r#""([^"]+)":\s*(\d+)"#).expect("内置词频正则应为合法表达式"))
}

/// 连接超时：避免不可达端点长时间挂起。
const LLM_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// 整体请求超时：单批 50 个词的 LLM 生成通常数十秒内完成，60 秒兜底防无限等待。
const LLM_REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
/// 响应体字节数上限（10 MiB），防止异常响应耗尽内存。
const MAX_LLM_RESPONSE_BYTES: usize = 10 * 1024 * 1024;

/// 基于 reqwest 的默认客户端；API Key 只进 Authorization 头，不进日志或请求体。
pub struct ReqwestLlmClient {
    client: reqwest::Client,
    api_key: String,
}

impl ReqwestLlmClient {
    pub fn new(config: &LlmConfig) -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(LLM_CONNECT_TIMEOUT)
            .timeout(LLM_REQUEST_TIMEOUT)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            client,
            api_key: config.api_key.clone().unwrap_or_default(),
        }
    }
}

/// 校验端点 scheme：仅允许 https，或指向 loopback 主机的 http（防明文泄露 API Key）。
fn validate_llm_endpoint(endpoint: &str) -> Result<()> {
    let url = reqwest::Url::parse(endpoint)
        .map_err(|err| CoreError::WordRank(format!("LLM 端点 URL 无效: {err}")))?;
    match url.scheme() {
        "https" => Ok(()),
        "http" if is_loopback_host(url.host_str().unwrap_or_default()) => Ok(()),
        "http" => Err(CoreError::WordRank(
            "非本机 LLM 端点必须使用 https，禁止通过明文 http 传输 API Key".to_string(),
        )),
        scheme => Err(CoreError::WordRank(format!(
            "LLM 端点仅支持 http/https scheme，实际为: {scheme}"
        ))),
    }
}

fn is_loopback_host(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    bare.parse::<std::net::IpAddr>()
        .is_ok_and(|ip| ip.is_loopback())
}

impl fmt::Debug for ReqwestLlmClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ReqwestLlmClient(<api key hidden>)")
    }
}

impl LlmClient for ReqwestLlmClient {
    async fn complete(&self, batch: &LlmBatch) -> Result<String> {
        validate_llm_endpoint(&batch.endpoint)?;
        let response = self
            .client
            .post(&batch.endpoint)
            .bearer_auth(&self.api_key)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(batch.body.clone())
            .send()
            .await
            .map_err(|err| CoreError::WordRank(format!("LLM 请求发送失败: {err}")))?;
        let status = response.status();
        if !status.is_success() {
            return Err(CoreError::WordRank(format!("LLM API 返回 HTTP {status}")));
        }
        let mut response = response;
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|err| CoreError::WordRank(format!("LLM 响应读取失败: {err}")))?
        {
            if bytes.len() + chunk.len() > MAX_LLM_RESPONSE_BYTES {
                return Err(CoreError::WordRank(
                    "LLM 响应体过大，超过 10 MiB 上限".to_string(),
                ));
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}
