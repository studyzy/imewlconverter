// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 任务 6.2：转换工作线程与进度/取消/结果预览/保存对话框。
//!
//! 调度：独立 OS 线程上创建小型 current-thread tokio runtime 执行注入的转换 future；
//! 进度与结果经 `std::sync::mpsc` 通道回报，接线层用 [`spawn_event_dispatch`] +
//! `slint::invoke_from_event_loop` 回到 Slint 事件循环（design 决策 4）。
//! 转换逻辑由接线层以 [`ConversionBackend`] 注入（`imewl-app` 共享请求工厂 +
//! `ConversionPipeline`），本模块只做交互状态与调度；取消按钮经 `cancel_hook`
//! 触发同一 `CancellationToken`，[`CancelSignal`] 供注入实现与测试检查取消。
//! 预览截断、二进制摘要与建议文件名全部委托 `imewl_app::preview`。

use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;

use imewl_app::preview::{PreviewService, suggested_file_name};
use imewl_app::runner::{STAGE_CODE, STAGE_FILTER, STAGE_RANK, export_message};
use imewl_core::error::ConversionError;
use imewl_core::pipeline::{PipelineStage, ProgressEvent, ProgressSink};
use imewl_core::request::{ConversionRequest, ConversionResult};
use slint::invoke_from_event_loop;

pub const IDLE_STATUS: &str = "就绪";
pub const CONVERTING_STATUS: &str = "正在转换...";
pub const CANCELLED_STATUS: &str = "转换已取消";
pub const PARTIAL_ERRORS_SUFFIX: &str = "(部分文件有错误)";

/// 有固定默认文件名的导出格式（参考行为的元数据投影，仅用于保存建议名）。
const FIXED_DEFAULT_NAMES: [(&str, &str); 2] =
    [("gboardbin", "user_dict_3_3"), ("libimebin", "sc")];

pub fn fixed_default_name(format_id: &str) -> Option<&'static str> {
    FIXED_DEFAULT_NAMES
        .iter()
        .find(|(id, _)| *id == format_id)
        .map(|(_, name)| *name)
}

/// 成功状态摘要（规格「进度、取消与错误呈现」）。
pub fn success_status(imported: usize, exported: usize) -> String {
    format!("转换完成，导入 {imported} 条，导出 {exported} 条")
}

/// 阶段状态消息；文案与 CLI 进度输出一致。
pub fn progress_message(stage: PipelineStage, count: usize) -> String {
    match stage {
        PipelineStage::Import => format!("正在导入 {count} 条词条..."),
        PipelineStage::Filter => STAGE_FILTER.to_string(),
        PipelineStage::WordRank => STAGE_RANK.to_string(),
        PipelineStage::CodeGen => STAGE_CODE.to_string(),
        PipelineStage::Export => export_message(count),
        other => format!("正在{}（{count} 条）...", other.as_str()),
    }
}

/// 进度条阶段权重：阶段推进单调增长，完成时置 100。
pub fn stage_percent(stage: PipelineStage) -> u32 {
    match stage {
        PipelineStage::Import => 10,
        PipelineStage::Filter => 25,
        PipelineStage::ChineseConvert => 35,
        PipelineStage::WordRank => 45,
        PipelineStage::CodeGen => 60,
        PipelineStage::Shuangpin => 70,
        PipelineStage::RemoveEmpty => 75,
        PipelineStage::Export => 90,
    }
}

// ---------------------------------------------------------------- 作业与预览上下文

/// 一次 GUI 转换的输入描述。`request` 由 `imewl-app` 共享请求工厂产出；
/// 预览/保存所需的格式元数据由接线层从 `app_state::Formats` 填入。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerJob {
    pub request: ConversionRequest,
    /// 启用直接导出时跳过结果预览与保存对话框。
    pub direct_export: bool,
    /// 「显示更少」开关。
    pub show_less: bool,
    /// 导出方向默认扩展名（含 `.`），来自 `--list-formats --json`。
    pub extension: Option<String>,
    /// 格式固定默认文件名（优先于「转换结果<扩展名>」）。
    pub fixed_default_name: Option<String>,
    /// 导出方向是否二进制。
    pub is_binary: bool,
    /// 词频生成器（由 `GuiSettings.rank` 映射，经管道注入）。
    pub rank_generator: imewl_core::word_rank::RankGenerator,
    /// 自定义 self 格式规范串（来自格式对话框 params.custom_format），用于实例化带 spec 的 self 格式。
    pub custom_format_raw: Option<String>,
}

impl WorkerJob {
    pub fn new(request: ConversionRequest) -> Self {
        let fixed_default_name = fixed_default_name(&request.output_format_id).map(str::to_string);
        Self {
            request,
            direct_export: false,
            show_less: false,
            extension: None,
            fixed_default_name,
            is_binary: false,
            rank_generator: imewl_core::word_rank::RankGenerator::Default,
            custom_format_raw: None,
        }
    }
}

/// 结果呈现上下文（随事件过通道的精简投影，避免回传整个作业）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PreviewContext {
    pub show_less: bool,
    pub direct_export: bool,
    pub extension: Option<String>,
    pub fixed_default_name: Option<String>,
    pub is_binary: bool,
}

impl PreviewContext {
    pub fn from_job(job: &WorkerJob) -> Self {
        Self {
            show_less: job.show_less,
            direct_export: job.direct_export,
            extension: job.extension.clone(),
            fixed_default_name: job.fixed_default_name.clone(),
            is_binary: job.is_binary,
        }
    }
}

/// 文本预览（含精简显示）、二进制摘要与建议文件名，全部复用共享预览服务。
pub fn build_preview(result: &ConversionResult, context: &PreviewContext) -> String {
    if context.direct_export {
        return String::new();
    }
    let service = PreviewService::new();
    match result.export_content.as_deref() {
        Some(text) if !context.is_binary => {
            service.preview_text(text, context.show_less).display_text()
        }
        _ => {
            let bytes = result.export_data.as_deref().unwrap_or_default();
            if bytes.is_empty() && result.export_content.is_none() {
                String::new()
            } else {
                service
                    .preview_binary(result.exported_count as u64, bytes.len() as u64)
                    .display_text()
            }
        }
    }
}

/// 保存对话框请求：建议名 + 原始导出字节（保存时逐字节写出，不重新编码）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveDialogRequest {
    pub suggested_name: String,
    pub bytes: Vec<u8>,
}

impl SaveDialogRequest {
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        std::fs::write(path, &self.bytes)
            .map_err(|err| format!("保存文件 {} 失败：{err}", path.display()))
    }
}

/// 文本结果转换成功且未启用直接导出时给出保存对话框请求。
pub fn save_request(
    result: &ConversionResult,
    context: &PreviewContext,
) -> Option<SaveDialogRequest> {
    if context.direct_export || result.exported_count == 0 {
        return None;
    }
    Some(SaveDialogRequest {
        suggested_name: suggested_file_name(
            context.extension.as_deref(),
            context.fixed_default_name.as_deref(),
        ),
        bytes: result.export_data.clone()?,
    })
}

// ---------------------------------------------------------------- 事件与状态模型

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerOutcome {
    pub result: ConversionResult,
    pub context: PreviewContext,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkerEvent {
    Started,
    Progress { stage: PipelineStage, count: usize },
    Finished(Box<WorkerOutcome>),
    Failed(String),
    Cancelled,
}

/// GUI 转换交互状态（纯逻辑、可无头测试）；主线程把字段同步到 `AppState` 后 `push_state`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerState {
    pub converting: bool,
    pub progress_percent: u32,
    pub status: String,
    pub preview: String,
    pub save_dialog: Option<SaveDialogRequest>,
    pub last_error: Option<String>,
}

impl Default for WorkerState {
    fn default() -> Self {
        Self {
            converting: false,
            progress_percent: 0,
            status: IDLE_STATUS.to_string(),
            preview: String::new(),
            save_dialog: None,
            last_error: None,
        }
    }
}

impl WorkerState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn apply(&mut self, event: WorkerEvent) {
        match event {
            WorkerEvent::Started => {
                self.converting = true;
                self.progress_percent = 0;
                self.status = CONVERTING_STATUS.to_string();
                self.preview.clear();
                self.save_dialog = None;
                self.last_error = None;
            }
            WorkerEvent::Progress { stage, count } => {
                self.status = progress_message(stage, count);
                self.progress_percent = stage_percent(stage);
            }
            WorkerEvent::Finished(outcome) => self.finish(*outcome),
            WorkerEvent::Failed(message) => self.fail(message),
            WorkerEvent::Cancelled => {
                self.converting = false;
                self.progress_percent = 0;
                self.status = CANCELLED_STATUS.to_string();
                self.preview.clear();
                self.save_dialog = None;
                self.last_error = None;
            }
        }
    }

    fn finish(&mut self, outcome: WorkerOutcome) {
        let WorkerOutcome { result, context } = outcome;
        if !result.errors.is_empty() && !result.is_partial_success() {
            self.fail(first_error_message(&result.errors));
            return;
        }
        self.converting = false;
        self.progress_percent = 100;
        self.last_error = None;
        let mut status = success_status(result.imported_count, result.exported_count);
        if result.is_partial_success() {
            status.push_str(PARTIAL_ERRORS_SUFFIX);
        }
        self.status = status;
        self.preview = build_preview(&result, &context);
        self.save_dialog = save_request(&result, &context);
    }

    fn fail(&mut self, message: String) {
        self.converting = false;
        self.progress_percent = 0;
        self.status = format!("转换失败：{message}");
        self.preview.clear();
        self.save_dialog = None;
        self.last_error = Some(message);
    }
}

fn first_error_message(errors: &[ConversionError]) -> String {
    match errors.first() {
        Some(err) if err.file.is_empty() => err.message.clone(),
        Some(err) => format!("{}：{}", err.file, err.message),
        None => "未知错误".to_string(),
    }
}

// ---------------------------------------------------------------- 取消信号与转换后端

/// 轻量取消信号，供注入的转换实现/测试检查；真实管道用同一取消按钮触发的
/// `CancellationToken`（由 `cancel_hook` 注入）。
#[derive(Clone, Debug, Default)]
pub struct CancelSignal(Arc<AtomicBool>);

impl CancelSignal {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn request(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

pub type ConvertFuture = Pin<Box<dyn Future<Output = Result<ConversionResult, String>>>>;

/// 注入的转换执行器：接线层用共享服务装配 `ConversionPipeline` 后返回其 future。
pub trait ConversionBackend: Send {
    fn convert(
        &self,
        job: WorkerJob,
        cancel: CancelSignal,
        progress: Arc<dyn ProgressSink>,
    ) -> ConvertFuture;
}

impl<F, Fut> ConversionBackend for F
where
    F: Fn(WorkerJob, CancelSignal, Arc<dyn ProgressSink>) -> Fut + Send,
    Fut: Future<Output = Result<ConversionResult, String>> + 'static,
{
    fn convert(
        &self,
        job: WorkerJob,
        cancel: CancelSignal,
        progress: Arc<dyn ProgressSink>,
    ) -> ConvertFuture {
        Box::pin(self(job, cancel, progress))
    }
}

// ---------------------------------------------------------------- 工作线程与事件分发

/// 管道进度 → 通道事件；`ProgressSink` 要求 Send + Sync，Sender<T: Send> 满足。
struct ChannelProgress(Sender<WorkerEvent>);

impl ProgressSink for ChannelProgress {
    fn report(&self, event: ProgressEvent) {
        let _ = self.0.send(WorkerEvent::Progress {
            stage: event.stage,
            count: event.count,
        });
    }
}

/// 转换工作线程句柄；事件由 [`Worker::events`] 消费，接线层交给 [`spawn_event_dispatch`]。
pub struct Worker {
    events: Receiver<WorkerEvent>,
    handle: Option<JoinHandle<()>>,
    cancel: CancelSignal,
    cancel_hook: Arc<dyn Fn() + Send + Sync>,
}

impl Worker {
    pub fn spawn<B>(job: WorkerJob, backend: B) -> std::io::Result<Self>
    where
        B: ConversionBackend + 'static,
    {
        Self::spawn_with_cancel_hook(job, backend, || {})
    }

    /// `cancel_hook` 由接线层绑定同一个 `CancellationToken::cancel()`（design 决策 4）。
    pub fn spawn_with_cancel_hook<B, C>(
        job: WorkerJob,
        backend: B,
        cancel_hook: C,
    ) -> std::io::Result<Self>
    where
        B: ConversionBackend + 'static,
        C: Fn() + Send + Sync + 'static,
    {
        let context = PreviewContext::from_job(&job);
        let (sender, events) = mpsc::channel();
        let cancel = CancelSignal::new();
        let thread_cancel = cancel.clone();
        let handle = std::thread::Builder::new()
            .name("imewl-conversion-worker".to_string())
            .spawn(move || {
                let _ = sender.send(WorkerEvent::Started);
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(err) => {
                        let _ = sender
                            .send(WorkerEvent::Failed(format!("无法初始化异步运行时: {err}")));
                        return;
                    }
                };
                let progress: Arc<dyn ProgressSink> = Arc::new(ChannelProgress(sender.clone()));
                let outcome =
                    runtime.block_on(backend.convert(job, thread_cancel.clone(), progress));
                if thread_cancel.is_cancelled() {
                    let _ = sender.send(WorkerEvent::Cancelled);
                    return;
                }
                let event = match outcome {
                    Ok(result) => {
                        WorkerEvent::Finished(Box::new(WorkerOutcome { result, context }))
                    }
                    Err(message) => WorkerEvent::Failed(message),
                };
                let _ = sender.send(event);
            })?;
        Ok(Self {
            events,
            handle: Some(handle),
            cancel,
            cancel_hook: Arc::new(cancel_hook),
        })
    }

    /// 取消按钮：置位轻量信号并触发同一 `CancellationToken`。
    pub fn cancel(&self) {
        self.cancel.request();
        (self.cancel_hook)();
    }

    pub fn cancel_signal(&self) -> CancelSignal {
        self.cancel.clone()
    }

    pub fn events(&self) -> &Receiver<WorkerEvent> {
        &self.events
    }

    /// 交出事件接收端，供接线层交给 spawn_event_dispatch。
    pub fn take_events(&mut self) -> Option<Receiver<WorkerEvent>> {
        Some(std::mem::replace(&mut self.events, mpsc::channel().1))
    }

    /// 等待工作线程结束（接线层退出时调用）。
    pub fn join(&mut self) {
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// 通道事件转发到 Slint 事件循环；`on_event` 在 UI 线程执行，接线层在此
/// 更新 `WorkerState`/`AppState`、`push_state` 并弹出 `rfd` 保存对话框。
/// 无显示环境不调用（仅编译级验证），事件循环关闭时退出转发线程。
pub fn spawn_event_dispatch<F>(
    events: Receiver<WorkerEvent>,
    on_event: F,
) -> std::io::Result<JoinHandle<()>>
where
    F: Fn(WorkerEvent) + Send + Sync + 'static,
{
    let on_event = Arc::new(on_event);
    std::thread::Builder::new()
        .name("imewl-event-dispatch".to_string())
        .spawn(move || {
            for event in events {
                let on_event = Arc::clone(&on_event);
                if invoke_from_event_loop(move || on_event(event)).is_err() {
                    break;
                }
            }
        })
}
