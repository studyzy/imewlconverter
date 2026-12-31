// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 任务 3.5 验收测试：简繁转换三模式、词频三条路径与 LLM stub（不发网络请求）。
//!
//! `lib.rs` 由主线程统一接线，故沿用仓库惯例用 `#[path]` 直接引入源文件；
//! 模块名与接线名一致，源文件内的 `crate::xxx` 引用可解析。

#![allow(dead_code)]

use std::collections::VecDeque;
use std::future::Future;
use std::sync::Mutex;

#[path = "../src/chinese_convert.rs"]
mod chinese_convert;
#[path = "../src/error.rs"]
mod error;
#[path = "../src/model.rs"]
mod model;
#[path = "../src/word_rank.rs"]
mod word_rank;

use chinese_convert::{convert_entries, convert_text};
use error::{CoreError, ErrorCode, Result};
use imewl_codedata::{s2t, t2s};
use model::{ChineseConversionMode, CodeType, WordCode, WordEntry};
use word_rank::{
    DEFAULT_RANK, LLM_BATCH_SIZE, LlmBatch, LlmClient, LlmConfig, RankGenerator, ReqwestLlmClient,
    SYSTEM_PROMPT, USER_PROMPT_TEMPLATE, build_batch, generate_ranks_with, parse_ranks,
};

// ---------------------------------------------------------------------------
// 简繁转换
// ---------------------------------------------------------------------------

fn entry(word: &str, rank: i32) -> WordEntry {
    WordEntry::new(word)
        .with_rank(rank)
        .with_code(WordCode::from_single(["abc"]))
        .with_code_type(CodeType::Wubi86)
}

#[test]
fn no_conversion_returns_entries_unchanged() {
    let entries = vec![entry("中国", 7), entry("abc", 0)];
    assert_eq!(
        convert_entries(ChineseConversionMode::None, entries.clone()).unwrap(),
        entries
    );
}

#[test]
fn simplified_to_traditional_only_rewrites_word() {
    assert_eq!(convert_text(s2t(), "中国"), "中國");
    let entries = vec![entry("中国", 7)];
    let converted =
        convert_entries(ChineseConversionMode::SimplifiedToTraditional, entries).unwrap();
    assert_eq!(converted, vec![entry("中國", 7)]);
    // 编码、词频、编码类型、英文标记均保持原值。
    assert_eq!(converted[0].primary_code().as_deref(), Some("abc"));
    assert_eq!(converted[0].code_type, CodeType::Wubi86);
}

#[test]
fn traditional_to_simplified_and_unmapped_chars() {
    assert_eq!(convert_text(t2s(), "中國"), "中国");
    let converted = convert_entries(
        ChineseConversionMode::TraditionalToSimplified,
        vec![entry("中國ABC", 3)],
    )
    .unwrap();
    assert_eq!(converted[0].word, "中国ABC");
    assert_eq!(converted[0].rank, 3);
}

#[test]
fn conversion_maps_every_char_with_builtin_table() {
    let source: String = s2t().rows().iter().take(5).map(|(c, _)| *c).collect();
    let expected: String = s2t().rows().iter().take(5).map(|(_, t)| *t).collect();
    assert_eq!(convert_text(s2t(), &source), expected);
}

// ---------------------------------------------------------------------------
// 词频：默认补零 / 固定覆盖
// ---------------------------------------------------------------------------

#[tokio::test]
async fn default_generator_only_fills_zero_ranks() {
    let entries = vec![entry("中国", 0), entry("测试", 42), entry("abc", -1)];
    let ranked = generate_ranks_with(&RankGenerator::Default, &StubClient::unused(), entries)
        .await
        .unwrap();
    assert_eq!(ranked[0], entry("中国", 0).with_rank(DEFAULT_RANK));
    assert_eq!(ranked[1], entry("测试", 42));
    assert_eq!(ranked[2], entry("abc", -1));
}

#[tokio::test]
async fn fixed_generator_overrides_all_ranks() {
    let entries = vec![entry("中国", 0), entry("测试", 42), entry("abc", 999)];
    let ranked = generate_ranks_with(&RankGenerator::Fixed(100), &StubClient::unused(), entries)
        .await
        .unwrap();
    assert_eq!(
        ranked,
        vec![entry("中国", 100), entry("测试", 100), entry("abc", 100)]
    );
}

#[tokio::test]
async fn fill_zero_generator_uses_custom_rank_and_keeps_non_zero_ranks() {
    let entries = vec![entry("中国", 0), entry("测试", 42), entry("负值", -1)];
    let ranked = generate_ranks_with(
        &RankGenerator::FillZero(100),
        &StubClient::unused(),
        entries,
    )
    .await
    .unwrap();
    assert_eq!(
        ranked,
        vec![entry("中国", 100), entry("测试", 42), entry("负值", -1)]
    );
}

// ---------------------------------------------------------------------------
// 词频：LLM stub
// ---------------------------------------------------------------------------

fn config() -> LlmConfig {
    LlmConfig {
        endpoint: "https://api.example.com/v1/chat/completions".into(),
        api_key: Some("sk-secret".into()),
        model: "gpt-4o-mini".into(),
    }
}

fn llm_response(content: &str) -> String {
    serde_json::json!({ "choices": [{ "message": { "content": content } }] }).to_string()
}

fn rank_content(words: &[String]) -> String {
    let map: serde_json::Map<String, serde_json::Value> = words
        .iter()
        .enumerate()
        .map(|(i, word)| (word.clone(), serde_json::json!((i + 1) as i32 * 10)))
        .collect();
    serde_json::to_string(&serde_json::Value::Object(map)).unwrap()
}

type StubResponder = Box<dyn Fn(&LlmBatch) -> Result<String> + Send + Sync>;

struct StubClient {
    calls: Mutex<Vec<LlmBatch>>,
    responses: Mutex<VecDeque<Result<String>>>,
    dynamic: Option<StubResponder>,
}

impl StubClient {
    fn unused() -> Self {
        Self::responding(vec![])
    }

    fn responding(responses: Vec<Result<String>>) -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            responses: Mutex::new(responses.into()),
            dynamic: None,
        }
    }

    fn dynamic(f: impl Fn(&LlmBatch) -> Result<String> + Send + Sync + 'static) -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            responses: Mutex::new(VecDeque::new()),
            dynamic: Some(Box::new(f)),
        }
    }

    fn calls(&self) -> Vec<LlmBatch> {
        self.calls.lock().unwrap().clone()
    }
}

impl LlmClient for StubClient {
    fn complete(&self, batch: &LlmBatch) -> impl Future<Output = Result<String>> + Send {
        let response = if let Some(dynamic) = &self.dynamic {
            dynamic(batch)
        } else {
            self.responses
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Ok(llm_response(&rank_content(&batch.words))))
        };
        self.calls.lock().unwrap().push(batch.clone());
        async move { response }
    }
}

#[tokio::test]
async fn llm_success_only_requests_zero_rank_words() {
    let client = StubClient::responding(vec![Ok(llm_response("{\"中国\":100,\"测试\":50}"))]);
    let entries = vec![entry("中国", 0), entry("测试", 0), entry("已有", 77)];
    let ranked = generate_ranks_with(&RankGenerator::Llm(config()), &client, entries)
        .await
        .unwrap();
    assert_eq!(ranked[0], entry("中国", 0).with_rank(100));
    assert_eq!(ranked[1], entry("测试", 0).with_rank(50));
    assert_eq!(ranked[2], entry("已有", 77));

    let calls = client.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].words, vec!["中国", "测试"]);
    assert_eq!(calls[0].endpoint, config().endpoint);
    assert_eq!(calls[0].model, "gpt-4o-mini");
    assert!(calls[0].user_prompt.contains("中国\n测试"));
    assert!(calls[0].user_prompt.starts_with("请为以下词语生成词频评分"));
    let body: serde_json::Value = serde_json::from_str(&calls[0].body).unwrap();
    assert_eq!(body["model"], "gpt-4o-mini");
    assert_eq!(body["messages"][0]["content"], SYSTEM_PROMPT);
    assert_eq!(body["messages"][1]["content"], calls[0].user_prompt);
    assert_eq!(body["response_format"]["type"], "json_object");
    assert_eq!(body["temperature"], 0.3);
    // API Key 绝不出现在请求描述、提示词或请求体中。
    assert!(!calls[0].body.contains("sk-secret"));
    assert!(!calls[0].user_prompt.contains("sk-secret"));
}

#[tokio::test]
async fn llm_batches_zero_rank_entries_by_50() {
    let client = StubClient::dynamic(|batch| Ok(llm_response(&rank_content(&batch.words))));
    let mut entries: Vec<WordEntry> = (0..120).map(|i| WordEntry::new(format!("词{i}"))).collect();
    entries.push(entry("已有词频", 9));
    let ranked = generate_ranks_with(&RankGenerator::Llm(config()), &client, entries)
        .await
        .unwrap();

    let calls = client.calls();
    assert_eq!(calls.len(), 3);
    assert_eq!(
        calls.iter().map(|b| b.words.len()).collect::<Vec<_>>(),
        vec![LLM_BATCH_SIZE, LLM_BATCH_SIZE, 20]
    );
    assert!(
        calls
            .iter()
            .all(|b| !b.words.contains(&"已有词频".to_string()))
    );
    assert_eq!(ranked[0].rank, 10);
    assert_eq!(ranked[49].rank, 500);
    assert_eq!(ranked[50].rank, 10);
    assert_eq!(ranked[119].rank, 200);
    assert_eq!(ranked[120], entry("已有词频", 9));
}

#[tokio::test]
async fn llm_api_failure_propagates_internal_error() {
    let client = StubClient::responding(vec![Err(CoreError::WordRank("HTTP 503".into()))]);
    let err = generate_ranks_with(
        &RankGenerator::Llm(config()),
        &client,
        vec![entry("中国", 0)],
    )
    .await
    .unwrap_err();
    assert!(matches!(err, CoreError::WordRank(_)));
    let cli = err.to_cli_error();
    assert_eq!(cli.code, ErrorCode::InternalError);
    assert_eq!(cli.exit_code(), 4);
    assert!(err.to_string().contains("gpt-4o-mini"));
    assert!(!err.to_string().contains("sk-secret"));
}

#[tokio::test]
async fn llm_unparsable_response_fails_without_silent_fallback() {
    let client = StubClient::responding(vec![Ok("not a json response".into())]);
    let err = generate_ranks_with(
        &RankGenerator::Llm(config()),
        &client,
        vec![entry("中国", 0)],
    )
    .await
    .unwrap_err();
    assert_eq!(err.to_cli_error().code, ErrorCode::InternalError);
    assert!(err.to_string().contains("未能解析 LLM 返回的词频数据"));
}

#[tokio::test]
async fn missing_key_with_zero_rank_entries_fails_without_calling_llm() {
    let mut llm = config();
    llm.api_key = None;
    let client = StubClient::unused();
    let err = generate_ranks_with(&RankGenerator::Llm(llm), &client, vec![entry("中国", 0)])
        .await
        .unwrap_err();
    assert!(matches!(err, CoreError::Cli(_)));
    let cli = err.to_cli_error();
    assert_eq!(cli.code, ErrorCode::InvalidRank);
    assert_eq!(cli.target.as_deref(), Some("--rank-generator"));
    assert!(client.calls().is_empty());
}

#[tokio::test]
async fn missing_key_without_zero_rank_entries_needs_no_request() {
    let mut llm = config();
    llm.api_key = None;
    let client = StubClient::unused();
    let entries = vec![entry("中国", 5)];
    let ranked = generate_ranks_with(&RankGenerator::Llm(llm), &client, entries.clone())
        .await
        .unwrap();
    assert_eq!(ranked, entries);
    assert!(client.calls().is_empty());
}

// ---------------------------------------------------------------------------
// 请求构造与响应解析
// ---------------------------------------------------------------------------

#[test]
fn build_batch_uses_builtin_prompt_template() {
    let words = vec!["中国".to_string(), "测试".to_string()];
    let batch = build_batch(&config(), &words).unwrap();
    assert_eq!(
        batch.user_prompt,
        USER_PROMPT_TEMPLATE.replace("{words}", "中国\n测试")
    );
    assert_eq!(batch.words, words);
    assert!(!batch.body.contains("sk-secret"));
}

#[test]
fn parse_ranks_supports_json_values_and_regex_fallback() {
    let json_content = "{\"中国\":100,\"测试\":\"50\",\"超范围\":99999999999999}";
    let ranks = parse_ranks(&llm_response(json_content));
    assert_eq!(ranks.get("中国"), Some(&100));
    assert_eq!(ranks.get("测试"), Some(&50));
    assert_eq!(ranks.get("超范围"), None); // 溢出 i32 的评分忽略

    let text_content = "评分如下：\"中国\":100, \"测试\": 50";
    let ranks = parse_ranks(&llm_response(text_content));
    assert_eq!(ranks.get("中国"), Some(&100));
    assert_eq!(ranks.get("测试"), Some(&50));

    assert!(parse_ranks("{}").is_empty());
}

// ---------------------------------------------------------------------------
// ReqwestLlmClient：端点 scheme 校验与响应限长
// ---------------------------------------------------------------------------

/// 起一个一次性本地 HTTP 服务，返回固定 body，返回 (url_prefix, 线程句柄)。
fn spawn_http_server(body: Vec<u8>) -> (String, std::thread::JoinHandle<()>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 4096];
            let mut read_total = 0;
            loop {
                match stream.read(&mut buf) {
                    Ok(n) if n > 0 => {
                        read_total += n;
                        let so_far = std::str::from_utf8(&buf[..n]).unwrap_or("");
                        if so_far.contains("\r\n\r\n") || read_total > 8192 {
                            break;
                        }
                    }
                    _ => break,
                }
            }
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&body);
            let _ = stream.flush();
        }
    });
    (format!("http://127.0.0.1:{port}"), handle)
}

#[tokio::test]
async fn non_loopback_plain_http_endpoint_is_rejected() {
    let client = ReqwestLlmClient::new(&config());
    let mut batch = build_batch(&config(), &["中国".to_string()]).unwrap();
    batch.endpoint = "http://example.com/v1/chat/completions".into();
    let err = client.complete(&batch).await.unwrap_err();
    assert!(
        err.to_string().contains("https"),
        "错误应提示使用 https: {err}"
    );
}

#[tokio::test]
async fn unsupported_scheme_endpoint_is_rejected() {
    let client = ReqwestLlmClient::new(&config());
    let mut batch = build_batch(&config(), &["中国".to_string()]).unwrap();
    batch.endpoint = "ftp://127.0.0.1/v1/chat/completions".into();
    let err = client.complete(&batch).await.unwrap_err();
    assert!(
        err.to_string().contains("http"),
        "错误应说明允许的 scheme: {err}"
    );
}

#[tokio::test]
async fn loopback_plain_http_endpoint_is_allowed() {
    let body = llm_response("{\"中国\":100}").into_bytes();
    let (base, handle) = spawn_http_server(body);
    let client = ReqwestLlmClient::new(&config());
    let mut batch = build_batch(&config(), &["中国".to_string()]).unwrap();
    batch.endpoint = format!("{base}/v1/chat/completions");
    let text = client.complete(&batch).await.unwrap();
    assert_eq!(parse_ranks(&text).get("中国"), Some(&100));
    handle.join().unwrap();

    // localhost 也属于 loopback
    let body = llm_response("{\"中国\":100}").into_bytes();
    let (base, handle) = spawn_http_server(body);
    batch.endpoint = format!("{base}/v1/chat/completions").replacen("127.0.0.1", "localhost", 1);
    let text = client.complete(&batch).await.unwrap();
    assert_eq!(parse_ranks(&text).get("中国"), Some(&100));
    handle.join().unwrap();
}

#[tokio::test]
async fn oversized_response_body_is_rejected() {
    let oversized = vec![b'x'; 10 * 1024 * 1024 + 4096];
    let (base, handle) = spawn_http_server(oversized);
    let client = ReqwestLlmClient::new(&config());
    let mut batch = build_batch(&config(), &["中国".to_string()]).unwrap();
    batch.endpoint = format!("{base}/v1/chat/completions");
    let err = client.complete(&batch).await.unwrap_err();
    assert!(
        err.to_string().contains("过大") || err.to_string().contains("上限"),
        "应提示响应超限: {err}"
    );
    drop(handle);
}
