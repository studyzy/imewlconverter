// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 任务 6.2 转换工作线程与进度/取消/结果预览/保存对话框单元测试。
//! `lib.rs` 接线完成前用 `#[path]` 直接包含源码；本机无显示环境，不实例化窗口，
//! 转换逻辑以注入的 stub 函数替代，文件 IO 全部落在隔离临时目录。

#![allow(dead_code)]

#[path = "../src/worker.rs"]
mod worker;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use imewl_app::preview::{
    PREVIEW_EDGE_CHARS, PREVIEW_ELLIPSIS, PREVIEW_HINT, PREVIEW_TRUNCATE_THRESHOLD, PreviewService,
    suggested_file_name, truncate_text,
};
use imewl_core::error::ConversionError;
use imewl_core::model::{WordCode, WordEntry};
use imewl_core::options::ExportOptions;
use imewl_core::pipeline::{PipelineStage, ProgressEvent, ProgressSink};
use imewl_core::request::{ConversionRequest, ConversionResult, OutputInfo};
use worker::{
    CANCELLED_STATUS, CONVERTING_STATUS, IDLE_STATUS, PARTIAL_ERRORS_SUFFIX, PreviewContext,
    Worker, WorkerEvent, WorkerJob, WorkerOutcome, WorkerState, build_preview, fixed_default_name,
    progress_message, save_request, spawn_event_dispatch, stage_percent, success_status,
};

// ---------------------------------------------------------------- 测试辅助

struct TestDir(PathBuf);

impl TestDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let name = format!(
            "imewl-gui-worker-{tag}-{}-{stamp}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).expect("创建测试临时目录");
        Self(path)
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text_result(imported: usize, exported: usize, text: &str) -> ConversionResult {
    ConversionResult {
        imported_count: imported,
        exported_count: exported,
        export_content: Some(text.to_string()),
        export_data: Some(text.as_bytes().to_vec()),
        ..ConversionResult::default()
    }
}

fn context() -> PreviewContext {
    PreviewContext {
        extension: Some(".txt".to_string()),
        ..PreviewContext::default()
    }
}

fn finished(result: ConversionResult, context: PreviewContext) -> WorkerEvent {
    WorkerEvent::Finished(Box::new(WorkerOutcome { result, context }))
}

fn collect(worker: &Worker, count: usize) -> Vec<WorkerEvent> {
    (0..count)
        .map(|_| {
            worker
                .events()
                .recv_timeout(Duration::from_secs(5))
                .expect("工作线程事件超时")
        })
        .collect()
}

fn job() -> WorkerJob {
    WorkerJob::new(ConversionRequest::new("sgpy", "sgpy", ["in.txt"]))
}

// ---------------------------------------------------------------- 进度与成功状态

#[test]
fn progress_and_success_status_with_save_dialog() {
    let mut state = WorkerState::new();
    assert_eq!(state.status, IDLE_STATUS);
    state.apply(WorkerEvent::Started);
    assert!(state.converting);
    assert_eq!(state.status, CONVERTING_STATUS);

    state.apply(WorkerEvent::Progress {
        stage: PipelineStage::Import,
        count: 3,
    });
    assert_eq!(state.status, "正在导入 3 条词条...");
    assert_eq!(state.progress_percent, stage_percent(PipelineStage::Import));
    state.apply(WorkerEvent::Progress {
        stage: PipelineStage::Export,
        count: 2,
    });
    assert_eq!(state.status, imewl_app::runner::export_message(2));

    // 导出字节含 UTF-8 BOM，验证保存按原始字节写出而非重新编码。
    let text = "你好\tnihao\n";
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(text.as_bytes());
    let mut result = text_result(3, 2, text);
    result.export_data = Some(bytes.clone());
    state.apply(finished(result, context()));

    assert!(!state.converting);
    assert_eq!(state.progress_percent, 100);
    assert_eq!(state.status, success_status(3, 2));
    assert_eq!(state.preview, text);

    let dialog = state.save_dialog.as_ref().expect("应弹出保存对话框");
    assert_eq!(
        dialog.suggested_name,
        suggested_file_name(Some(".txt"), None)
    );
    assert_eq!(dialog.suggested_name, "转换结果.txt");
    let dir = TestDir::new("save");
    let path = dir.join(&dialog.suggested_name);
    dialog.save_to(&path).unwrap();
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

#[test]
fn partial_failure_appends_suffix_and_keeps_preview() {
    let mut result = text_result(5, 3, "保留内容\n");
    result
        .errors
        .push(ConversionError::new("bad.txt", "文件内容为空"));
    result.outputs.push(OutputInfo {
        path: "out.txt".to_string(),
        entries: 3,
    });
    let mut state = WorkerState::new();
    state.apply(finished(result, context()));

    assert!(state.status.contains(success_status(5, 3).as_str()));
    assert!(state.status.ends_with(PARTIAL_ERRORS_SUFFIX));
    assert_eq!(state.preview, "保留内容\n");
    assert!(state.save_dialog.is_some());
    assert!(state.last_error.is_none());
}

#[test]
fn all_files_failed_shows_readable_error() {
    let mut result = ConversionResult {
        imported_count: 1,
        ..ConversionResult::default()
    };
    result
        .errors
        .push(ConversionError::new("bad.txt", "文件内容为空"));
    let mut state = WorkerState::new();
    state.apply(WorkerEvent::Started);
    state.apply(finished(result, context()));

    assert_eq!(state.status, "转换失败：bad.txt：文件内容为空");
    assert!(!state.converting);
    assert_eq!(state.preview, "");
    assert!(state.save_dialog.is_none());
}

#[test]
fn backend_failure_shows_readable_error_without_panic() {
    let mut state = WorkerState::new();
    state.apply(WorkerEvent::Started);
    state.apply(WorkerEvent::Failed("无法创建输出目录".to_string()));

    assert!(!state.converting);
    assert!(state.status.contains("无法创建输出目录"));
    assert_eq!(state.last_error.as_deref(), Some("无法创建输出目录"));
    assert!(state.save_dialog.is_none());
}

#[test]
fn cancel_restores_idle_and_drops_save_dialog() {
    let mut state = WorkerState::new();
    state.apply(WorkerEvent::Started);
    state.apply(WorkerEvent::Progress {
        stage: PipelineStage::CodeGen,
        count: 4,
    });
    state.apply(WorkerEvent::Cancelled);

    assert!(!state.converting);
    assert_eq!(state.progress_percent, 0);
    assert_eq!(state.status, CANCELLED_STATUS);
    assert_eq!(state.preview, "");
    assert!(state.save_dialog.is_none());
}

#[test]
fn progress_messages_and_percents_follow_pipeline_stages() {
    let stages = [
        PipelineStage::Import,
        PipelineStage::Filter,
        PipelineStage::ChineseConvert,
        PipelineStage::WordRank,
        PipelineStage::CodeGen,
        PipelineStage::Shuangpin,
        PipelineStage::RemoveEmpty,
        PipelineStage::Export,
    ];
    let mut last = 0;
    for stage in stages {
        assert!(!progress_message(stage, 3).is_empty());
        let percent = stage_percent(stage);
        assert!(percent > last && percent < 100);
        last = percent;
    }
}

// ---------------------------------------------------------------- 预览与保存建议名

#[test]
fn show_less_truncates_long_text_via_shared_preview_service() {
    let text = "词".repeat(PREVIEW_TRUNCATE_THRESHOLD + 1);
    let result = text_result(1, 1, &text);
    let show_less = PreviewContext {
        show_less: true,
        ..context()
    };

    let preview = build_preview(&result, &show_less);
    assert_eq!(
        preview,
        PreviewService::new()
            .preview_text(&text, true)
            .display_text()
    );
    let truncated = truncate_text(&text, true);
    assert!(truncated.truncated);
    assert_eq!(truncated.total_chars, text.chars().count());
    assert!(preview.starts_with(PREVIEW_HINT));
    assert!(preview.contains(PREVIEW_ELLIPSIS));
    assert_eq!(preview.matches('词').count(), 2 * PREVIEW_EDGE_CHARS);

    // 关闭「显示更少」时全文显示；状态模型使用同一共享服务。
    assert_eq!(build_preview(&result, &context()), text);
    let mut state = WorkerState::new();
    state.apply(finished(result, show_less));
    assert_eq!(state.preview, preview);
}

#[test]
fn binary_result_shows_summary_not_garbage() {
    let bytes = vec![0xFF, 0xFE, 0x00, 0x01, 0x80];
    let result = ConversionResult {
        imported_count: 4,
        exported_count: 4,
        export_data: Some(bytes.clone()),
        ..ConversionResult::default()
    };
    let binary = PreviewContext {
        is_binary: true,
        extension: Some(".dict".to_string()),
        fixed_default_name: Some("user_dict_3_3".to_string()),
        ..PreviewContext::default()
    };

    let summary = build_preview(&result, &binary);
    assert_eq!(
        summary,
        PreviewService::new()
            .preview_binary(4, bytes.len() as u64)
            .display_text()
    );
    assert!(summary.contains("二进制结果：导出 4 条，共 5 字节"));
    assert!(!summary.contains('\u{FFFD}'));
    assert!(!summary.contains('\u{FFFE}'));

    let mut state = WorkerState::new();
    state.apply(finished(result.clone(), binary.clone()));
    assert_eq!(state.preview, summary);
    assert_eq!(state.save_dialog.unwrap().suggested_name, "user_dict_3_3");
    assert_eq!(
        save_request(&result, &binary).unwrap().suggested_name,
        suggested_file_name(Some(".dict"), Some("user_dict_3_3"))
    );
}

#[test]
fn fixed_default_name_wins_over_generic_suggestion() {
    assert_eq!(fixed_default_name("gboardbin"), Some("user_dict_3_3"));
    assert_eq!(fixed_default_name("libimebin"), Some("sc"));
    assert_eq!(fixed_default_name("sgpy"), None);

    let request = ConversionRequest::new("sgpy", "gboardbin", ["in.txt"]);
    let job = WorkerJob::new(request);
    assert_eq!(job.fixed_default_name.as_deref(), Some("user_dict_3_3"));
    assert_eq!(
        PreviewContext::from_job(&job).fixed_default_name.as_deref(),
        Some("user_dict_3_3")
    );

    let custom = PreviewContext {
        fixed_default_name: Some("custom.dat".to_string()),
        ..context()
    };
    let result = text_result(1, 1, "a\n");
    assert_eq!(
        save_request(&result, &custom).unwrap().suggested_name,
        suggested_file_name(Some(".txt"), Some("custom.dat"))
    );
}

/// 回归：搜狗拼音 txt 默认 GBK 导出，core 的 `from_utf8` 会把字节误判为二进制，
/// GUI 预览曾因此只显示一句摘要。app 层按导出编码解码后应显示词条文本。
#[test]
fn gbk_export_bytes_decode_into_text_preview() {
    let exporter = imewl_formats::text_formats::exporters()
        .into_iter()
        .find(|item| item.id() == "sgpy")
        .expect("缺少 sgpy 导出器");
    let entry = WordEntry::new("深蓝")
        .with_rank(1)
        .with_code(WordCode::from_single(["shen", "lan"]));
    let bytes = exporter
        .export(&[entry], &ExportOptions::default())
        .unwrap()
        .bytes;
    assert!(!bytes.is_empty());
    assert!(
        std::str::from_utf8(&bytes).is_err(),
        "GBK 字节不应能通过 from_utf8"
    );

    // GUI build_bindings 注入的解码回调口径（按导出编码/BOM 自动检测）
    let text = imewl_formats::text_encoding::decode(&bytes, None).unwrap();
    assert!(text.contains("深蓝"));

    let result = ConversionResult {
        exported_count: 1,
        export_content: Some(text.clone()),
        export_data: Some(bytes),
        ..ConversionResult::default()
    };
    let preview = build_preview(&result, &context());
    assert!(preview.contains("深蓝"));
    assert!(!preview.contains("二进制结果"));
}

#[test]
fn direct_export_skips_preview_and_save_dialog() {
    let direct = PreviewContext {
        direct_export: true,
        ..context()
    };
    let result = text_result(3, 2, "内容\n");
    assert_eq!(build_preview(&result, &direct), "");
    assert!(save_request(&result, &direct).is_none());

    let mut state = WorkerState::new();
    state.apply(finished(result, direct));
    assert_eq!(state.status, success_status(3, 2));
    assert_eq!(state.preview, "");
    assert!(state.save_dialog.is_none());
}

#[test]
fn empty_result_has_no_preview_or_save_dialog() {
    let result = ConversionResult::default();
    assert_eq!(build_preview(&result, &context()), "");
    assert!(save_request(&result, &context()).is_none());
    let zero = ConversionResult {
        exported_count: 0,
        export_data: Some(b"header".to_vec()),
        ..ConversionResult::default()
    };
    assert!(save_request(&zero, &context()).is_none());
}

// ---------------------------------------------------------------- 工作线程调度

#[test]
fn worker_thread_reports_progress_and_result_via_channel() {
    let result = text_result(2, 1, "a\n");
    let expected = result.clone();
    let mut thread = Worker::spawn(
        job(),
        move |_job: WorkerJob, _cancel: worker::CancelSignal, progress: Arc<dyn ProgressSink>| {
            let result = expected.clone();
            async move {
                progress.report(ProgressEvent {
                    stage: PipelineStage::Import,
                    count: 2,
                });
                tokio::task::yield_now().await;
                progress.report(ProgressEvent {
                    stage: PipelineStage::Export,
                    count: 1,
                });
                Ok(result)
            }
        },
    )
    .unwrap();

    let events = collect(&thread, 4);
    assert_eq!(events[0], WorkerEvent::Started);
    assert_eq!(
        events[1],
        WorkerEvent::Progress {
            stage: PipelineStage::Import,
            count: 2,
        }
    );
    assert_eq!(
        events[2],
        WorkerEvent::Progress {
            stage: PipelineStage::Export,
            count: 1,
        }
    );
    let WorkerEvent::Finished(outcome) = &events[3] else {
        panic!("应收到完成事件");
    };
    assert_eq!(outcome.result, result);
    assert_eq!(outcome.context, PreviewContext::from_job(&job()));

    let mut state = WorkerState::new();
    for event in events {
        state.apply(event);
    }
    assert!(!state.converting);
    assert_eq!(state.status, success_status(2, 1));
    thread.join();
}

#[test]
fn cancel_hook_triggers_same_token_and_suppresses_output_file() {
    let triggered = Arc::new(AtomicBool::new(false));
    let hook_flag = Arc::clone(&triggered);
    let dir = TestDir::new("cancel");
    let save_path = dir.join("转换结果.txt");

    let mut thread = Worker::spawn_with_cancel_hook(
        job(),
        |_job: WorkerJob,
         cancel: worker::CancelSignal,
         _progress: Arc<dyn ProgressSink>| async move {
            let mut spins = 0;
            while !cancel.is_cancelled() && spins < 10_000_000 {
                spins += 1;
                std::thread::yield_now();
            }
            Ok(ConversionResult::default())
        },
        move || hook_flag.store(true, Ordering::SeqCst),
    )
    .unwrap();

    let started = thread
        .events()
        .recv_timeout(Duration::from_secs(5))
        .unwrap();
    assert_eq!(started, WorkerEvent::Started);
    thread.cancel();
    assert!(triggered.load(Ordering::SeqCst), "取消钩子应触发同一令牌");
    let cancelled = thread
        .events()
        .recv_timeout(Duration::from_secs(5))
        .unwrap();
    assert_eq!(cancelled, WorkerEvent::Cancelled);

    let mut state = WorkerState::new();
    state.apply(started);
    state.apply(cancelled);
    assert!(!state.converting);
    assert!(state.save_dialog.is_none());
    assert!(!save_path.exists(), "取消后不再保存输出文件");
    thread.join();
}

/// 编译级接线形状：通道消费 + `invoke_from_event_loop` 回调约束。
fn dispatch_signature(events: mpsc::Receiver<WorkerEvent>) -> std::io::Result<JoinHandle<()>> {
    spawn_event_dispatch(events, |_event: WorkerEvent| {})
}

#[test]
fn dispatch_api_is_compilable() {
    // 无显示环境不启动事件循环，仅验证上述签名可编译。
    let _ = dispatch_signature;
}

#[test]
fn save_failure_is_readable() {
    let dialog = worker::SaveDialogRequest {
        suggested_name: "转换结果.txt".to_string(),
        bytes: b"data".to_vec(),
    };
    let dir = TestDir::new("save-fail");
    let missing = dir.join("missing").join("out.txt");
    let error = dialog.save_to(&missing).unwrap_err();
    assert!(error.contains("保存文件"));
}
