// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 任务 6.5：拆分/合并词库工具与微信输入法写入流程的状态模型与流程编排。
//!
//! - 拆分/合并工具独立于转换流程：本模块只做交互状态与文件选择，文件处理全部委托
//!   `imewl_app::split_merge`（`split_file` / `merge_files` / `SplitMode`），不构造
//!   `ConversionRequest`，也不调用转换管道。
//! - 微信输入法写入流程用纯状态模型表达目录缺失、读取前的进程互斥询问、锁冲突提示、
//!   备份提示、完成对话框与可读导出错误。目录解析与实际写入由接线层通过
//!   [`WeTypeBackend`] 注入（对应 `imewl_formats::wetype` 的 `default_root` /
//!   `resolve_export_directory` / `export_to_dir`），测试以临时目录模拟，不写真实数据目录。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use imewl_app::split_merge::{
    MergeError, MergeResult, SplitError, SplitMode, SplitResult, merge_files, split_file,
};
use imewl_core::model::ExistingDataMode;
use imewl_core::options::{ExportOptions, WriteLockResolver};

/// 目录缺失时状态栏文案的前缀（与 `wetype` 目录解析的可读错误一致）。
pub const MISSING_DIR_PREFIX: &str = "未找到微信输入法数据目录：";
/// 写入成功时状态栏附加提示（DG-S15）。
pub const WETYPE_WRITTEN_NOTICE: &str = "已写入微信输入法（原词库已备份到同级目录）";
/// 读取目录型词库前询问是否允许结束输入法进程。
pub const STOP_CONFIRM_PROMPT: &str =
    "微信输入法正在运行，读取词库前需要结束输入法进程，是否允许？";
/// 写入遇到文件锁时的提示（DG-R7.c）。
pub const LOCK_CONFLICT_HINT: &str =
    "词库被占用，请关闭微信输入法进程后重试（或允许自动结束其进程）";

pub fn missing_data_dir_status(root: &Path) -> String {
    format!("{MISSING_DIR_PREFIX}{}", root.display())
}

pub fn lock_conflict_message(directory: &Path) -> String {
    format!("{LOCK_CONFLICT_HINT}：{}", directory.display())
}

pub fn backup_notice(backup: &Path) -> String {
    format!("原词库已备份到同级目录：{}", backup.display())
}

/// 转换完成计数 + 微信输入法写入提示（DG-S15 状态栏文案）。
pub fn wetype_success_status(imported: usize, exported: usize) -> String {
    format!("转换完成，导入 {imported} 条，导出 {exported} 条。{WETYPE_WRITTEN_NOTICE}")
}

/// 完成对话框文本；含备份目录路径时追加一行备份提示。
pub fn completion_dialog_text(imported: usize, exported: usize, backup: Option<&Path>) -> String {
    let mut text =
        format!("转换完成，导入 {imported} 条，导出 {exported} 条。\n{WETYPE_WRITTEN_NOTICE}");
    if let Some(backup) = backup {
        text.push('\n');
        text.push_str(&backup_notice(backup));
    }
    text
}

// ---------------------------------------------------------------- 拆分工具

/// 拆分模式（对应规格 ByLine / BySize / ByLength）。
#[allow(clippy::enum_variant_names)] // 名称对应规格中的 ByLine/BySize/ByLength
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SplitKind {
    #[default]
    ByLine,
    /// 每片大小（KB）。
    BySize,
    /// 每片字符数。
    ByLength,
}

pub const SPLIT_KIND_LABELS: [&str; 3] = ["按行数", "按大小（KB）", "按长度（字符数）"];

/// 拆分工具交互状态；`source` 由文件对话框选择，实际处理交给共享服务。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SplitToolState {
    pub source: Option<PathBuf>,
    pub kind: SplitKind,
    pub value: usize,
    pub status: String,
    pub shards: Vec<PathBuf>,
}

impl Default for SplitToolState {
    fn default() -> Self {
        Self {
            source: None,
            kind: SplitKind::default(),
            value: 1,
            status: "请选择要拆分的词库文件".to_string(),
            shards: Vec::new(),
        }
    }
}

impl SplitToolState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn select_source(&mut self, path: PathBuf) {
        self.source = Some(path);
        self.shards.clear();
    }

    /// GUI 参数 → 共享服务的 `SplitMode`。
    pub fn mode(&self) -> SplitMode {
        match self.kind {
            SplitKind::ByLine => SplitMode::ByLine(self.value),
            SplitKind::BySize => SplitMode::BySize(self.value),
            SplitKind::ByLength => SplitMode::ByLength(self.value),
        }
    }

    /// 执行拆分；成功/失败都把可读结果写入状态栏。
    pub fn run(&mut self) -> Result<SplitResult, SplitError> {
        let Some(source) = self.source.clone() else {
            self.status = "请先选择要拆分的词库文件".to_string();
            return Err(SplitError::InvalidParameter("文件名"));
        };
        let result = split_file(&source, self.mode());
        match &result {
            Ok(outcome) => {
                self.shards = outcome.shards.clone();
                self.status = format!("拆分完成，生成 {} 个分片", outcome.shards.len());
            }
            Err(error) => {
                self.shards.clear();
                self.status = error.to_string();
            }
        }
        result
    }
}

// ---------------------------------------------------------------- 合并工具

/// 合并工具交互状态；输出路径由保存对话框选择，实际处理交给共享服务。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeToolState {
    pub main: Option<PathBuf>,
    pub additional: Vec<PathBuf>,
    pub output: Option<PathBuf>,
    pub sort_by_code: bool,
    pub status: String,
    pub entry_count: usize,
}

impl Default for MergeToolState {
    fn default() -> Self {
        Self {
            main: None,
            additional: Vec::new(),
            output: None,
            sort_by_code: false,
            status: "请选择主词库与附加词库".to_string(),
            entry_count: 0,
        }
    }
}

impl MergeToolState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn select_main(&mut self, path: PathBuf) {
        self.main = Some(path);
    }

    pub fn add_additional(&mut self, paths: Vec<PathBuf>) {
        self.additional.extend(paths);
    }

    pub fn select_output(&mut self, path: PathBuf) {
        self.output = Some(path);
    }

    /// 执行合并；参数（主词库 / 附加词库 / 输出 / 排序开关）直接映射到共享服务。
    pub fn run(&mut self) -> Result<MergeResult, MergeError> {
        let (Some(main), Some(output)) = (self.main.clone(), self.output.clone()) else {
            self.status = "请选择主词库与合并输出文件".to_string();
            return Err(MergeError::Io(std::io::Error::other(
                "请选择主词库与合并输出文件",
            )));
        };
        let result = merge_files(&main, &self.additional, &output, self.sort_by_code);
        match &result {
            Ok(outcome) => {
                self.entry_count = outcome.entry_count;
                self.status = format!("合并完成，共 {} 条词条", outcome.entry_count);
            }
            Err(error) => {
                self.entry_count = 0;
                self.status = error.to_string();
            }
        }
        result
    }
}

// ---------------------------------------------------------------- 微信输入法写入流程

/// 写入回调的结果（轻量投影，避免 GUI 直接依赖 `imewl-formats` 的目录型导出结构）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WeTypeWriteOutcome {
    pub exported: usize,
    pub backup_directory: Option<PathBuf>,
}

/// 接线层注入的微信输入法环境：对应 `wetype::default_root` /
/// `resolve_export_directory` / `export_to_dir`。测试用临时目录实现。
pub trait WeTypeBackend {
    /// 当前平台默认数据根目录；Linux 等无默认目录的平台给出一个用于展示的期望路径。
    fn default_root(&self) -> PathBuf;
    /// 解析导出目录，失败时返回可读错误（目录不存在时以 [`MISSING_DIR_PREFIX`] 开头）。
    fn resolve_export_directory(&self, root: &Path) -> Result<PathBuf, String>;
    /// 写入目录型词库；`options` 携带 `allow_process_termination` 与
    /// `write_lock_resolver`（GUI 锁冲突回调）。
    fn export(
        &self,
        directory: &Path,
        options: &ExportOptions,
    ) -> Result<WeTypeWriteOutcome, String>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WeTypePhase {
    #[default]
    Idle,
    /// 等待用户回答是否允许结束输入法进程（读取前询问）。
    AwaitStopConfirm,
    /// 已确认，可开始转换与写入。
    Ready,
    Writing,
    Done,
    Failed,
}

/// 微信输入法写入流程的交互状态（纯状态模型，无 Slint / 文件 IO 依赖）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WeTypeFlow {
    pub phase: WeTypePhase,
    pub data_root: Option<PathBuf>,
    pub export_directory: Option<PathBuf>,
    pub status: String,
    /// 当前需要展示的询问/提示文本。
    pub prompt: Option<String>,
    /// 需要弹出的完成对话框文本。
    pub completion_dialog: Option<String>,
    /// 目录缺失/导出失败的具体可读原因。
    pub error_detail: Option<String>,
    pub allow_process_termination: bool,
    pub backup_directory: Option<PathBuf>,
    /// 目录缺失时保持 false：不开始转换（DG-S16）。
    pub conversion_started: bool,
    /// 「覆盖个人词条」开关（对应 `AppState::overwrite_wetype`）。
    pub overwrite_wetype: bool,
}

impl WeTypeFlow {
    pub fn new() -> Self {
        Self::default()
    }

    /// 解析默认数据目录。目录缺失时状态栏显示「未找到微信输入法数据目录：<路径>」且
    /// 不开始转换；解析成功则先询问是否允许结束输入法进程。
    pub fn prepare(backend: &impl WeTypeBackend) -> Self {
        let mut flow = Self::new();
        let root = backend.default_root();
        flow.data_root = Some(root.clone());
        match backend.resolve_export_directory(&root) {
            Ok(directory) => {
                flow.export_directory = Some(directory);
                flow.phase = WeTypePhase::AwaitStopConfirm;
                flow.prompt = Some(STOP_CONFIRM_PROMPT.to_string());
                flow.status = STOP_CONFIRM_PROMPT.to_string();
            }
            Err(detail) => {
                flow.phase = WeTypePhase::Failed;
                flow.status = missing_data_dir_status(&root);
                flow.error_detail = Some(detail);
            }
        }
        flow
    }

    /// 用户回答进程互斥询问；`allow` 映射到 `ExportOptions::allow_process_termination`。
    pub fn confirm_stop(&mut self, allow: bool) {
        self.allow_process_termination = allow;
        self.prompt = None;
        self.phase = WeTypePhase::Ready;
        self.status = "准备写入微信输入法词库".to_string();
    }

    /// 目录缺失/失败/未确认时不应开始转换。
    pub fn can_start_conversion(&self) -> bool {
        matches!(self.phase, WeTypePhase::Ready | WeTypePhase::Writing)
            && self.export_directory.is_some()
    }

    /// GUI 开关与进程询问结果 → 共享层 `ExportOptions`（含 `WriteLockResolver`）。
    pub fn export_options(&self, resolver: WriteLockResolver) -> ExportOptions {
        ExportOptions {
            existing_data_mode: if self.overwrite_wetype {
                ExistingDataMode::Replace
            } else {
                ExistingDataMode::Merge
            },
            allow_process_termination: self.allow_process_termination,
            write_lock_resolver: Some(resolver),
            ..ExportOptions::default()
        }
    }

    /// 记录一次锁冲突提示（`WriteLockResolver` 回调内调用）。
    pub fn note_lock_conflict(&mut self, directory: &Path) {
        let message = lock_conflict_message(directory);
        self.prompt = Some(message.clone());
        self.status = message;
    }

    /// 执行写入（流程编排）：确认可开始 → 装配共享选项 → 注入的后端写入 → 更新状态。
    pub fn execute(
        &mut self,
        backend: &impl WeTypeBackend,
        resolver: WriteLockResolver,
        imported: usize,
    ) -> Result<(), String> {
        if !self.can_start_conversion() {
            return Err(self.status.clone());
        }
        self.conversion_started = true;
        self.phase = WeTypePhase::Writing;
        self.prompt = None;
        let directory = self
            .export_directory
            .clone()
            .expect("can_start_conversion 保证导出目录存在");
        let result = backend.export(&directory, &self.export_options(resolver));
        self.finish(result, imported)
    }

    /// 把写入结果映射到状态栏、备份提示与完成对话框/可读错误。
    pub fn finish(
        &mut self,
        result: Result<WeTypeWriteOutcome, String>,
        imported: usize,
    ) -> Result<(), String> {
        self.prompt = None;
        match result {
            Ok(outcome) => {
                self.phase = WeTypePhase::Done;
                self.backup_directory = outcome.backup_directory.clone();
                self.error_detail = None;
                self.status = wetype_success_status(imported, outcome.exported);
                self.completion_dialog = Some(completion_dialog_text(
                    imported,
                    outcome.exported,
                    outcome.backup_directory.as_deref(),
                ));
                Ok(())
            }
            Err(detail) => {
                self.phase = WeTypePhase::Failed;
                self.error_detail = Some(detail.clone());
                self.status = detail.clone();
                self.completion_dialog = None;
                Err(detail)
            }
        }
    }

    /// 写入完成后的备份提示（DG-R7.d）。
    pub fn backup_notice(&self) -> Option<String> {
        self.backup_directory
            .as_deref()
            .filter(|_| self.phase == WeTypePhase::Done)
            .map(backup_notice)
    }
}

/// 构造 GUI 的 `WriteLockResolver`：锁冲突时把可读提示交给 `on_prompt`（状态栏/对话框），
/// 再把用户确认结果返回给 `wetype::export_to_dir`（true 重试写入，false 放弃）。
pub fn gui_write_lock_resolver<P, C>(on_prompt: P, confirm: C) -> WriteLockResolver
where
    P: Fn(&str) + Send + Sync + 'static,
    C: Fn() -> bool + Send + Sync + 'static,
{
    WriteLockResolver(Arc::new(move |directory| {
        on_prompt(&lock_conflict_message(directory));
        confirm()
    }))
}
