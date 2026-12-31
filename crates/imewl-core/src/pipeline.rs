// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 异步转换管道与词条阶段服务。
//!
//! 阶段顺序固定：Import → Filter → ChineseConvert → WordRank → CodeGen →
//! Shuangpin → RemoveEmpty → Export；合并模式与逐文件模式复用同一套
//! [`EntryStageService`]。格式实现与目录型回调由 app 层装配注入
//! （[`FormatBindings`]），本模块不依赖 `imewl-formats`，符合 design 决策 2 的依赖方向。
//!
//! 导出统一以完整字节为边界：非目录型格式先拿到 [`ExportOutcome::bytes`] 再原子写文件，
//! 流式导出直接把同一份字节放进结果，故文件输出与流输出字节一致且失败不留半截输出。

use std::cmp::Reverse;
use std::collections::{HashMap, hash_map::Entry};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio_util::sync::CancellationToken;
use tracing::debug;

use crate::chinese_convert::convert_entries;
use crate::code_generation::{CodeGenerationService, remove_empty_code_entries};
use crate::error::{CliError, ConversionError, CoreError, ErrorCode, Result};
use crate::filters::FilterPipeline;
use crate::formats::{ExportOutcome, FormatExporter, FormatImporter, ImportOutcome};
use crate::model::{CodeType, SortType, WordEntry};
use crate::options::{ConversionOptions, DedupMode, ExportOptions, FilterConfig, ImportOptions};
use crate::request::{ConversionRequest, ConversionResult, OutputInfo};
use crate::shuangpin::ShuangpinConverter;
use crate::word_rank::{RankGenerator, generate_ranks};

/// 管道阶段名；进度事件顺序与阶段执行顺序一致。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PipelineStage {
    Import,
    Filter,
    ChineseConvert,
    WordRank,
    CodeGen,
    Shuangpin,
    RemoveEmpty,
    Export,
}

impl PipelineStage {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Import => "导入",
            Self::Filter => "过滤",
            Self::ChineseConvert => "简繁转换",
            Self::WordRank => "词频生成",
            Self::CodeGen => "编码生成",
            Self::Shuangpin => "双拼转换",
            Self::RemoveEmpty => "移除空编码",
            Self::Export => "导出",
        }
    }
}

/// 一次阶段进度：阶段名与当前阶段处理的词条/累计计数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgressEvent {
    pub stage: PipelineStage,
    pub count: usize,
}

/// 进度消费者；闭包、回调与 `tokio::sync::mpsc::Sender` 均可作为 sink。
pub trait ProgressSink: Send + Sync {
    fn report(&self, event: ProgressEvent);
}

impl<F> ProgressSink for F
where
    F: Fn(ProgressEvent) + Send + Sync,
{
    fn report(&self, event: ProgressEvent) {
        self(event);
    }
}

impl ProgressSink for tokio::sync::mpsc::Sender<ProgressEvent> {
    fn report(&self, event: ProgressEvent) {
        let _ = self.try_send(event);
    }
}

/// 目录型导入回调（`is_directory=true` 的输入格式，如 wetype）：直接读目录，不走字节流。
pub type DirectoryImportFn = dyn Fn(&Path, &ImportOptions) -> Result<ImportOutcome> + Send + Sync;

/// 目录型导出回调：直接写目录；返回的 [`ExportOutcome::bytes`] 应为空。
pub type DirectoryExportFn =
    dyn Fn(&Path, &[WordEntry], &ExportOptions) -> Result<ExportOutcome> + Send + Sync;

/// 由 `imewl-formats::registry` 的 `is_directory` 提供的格式路由判定。
pub type IsDirectoryFn = dyn Fn(&str) -> bool + Send + Sync;

/// 流式导出的文本解码回调：按输出格式声明的编码把字节解成预览文本。
/// core 不依赖 `imewl-formats`，由 app 层注入；返回 `None` 表示二进制结果。
pub type TextDecodeFn = dyn Fn(&[u8]) -> Option<String> + Send + Sync;

/// app 层装配注入的格式实现与目录型回调。
#[derive(Clone)]
pub struct FormatBindings {
    pub importer: Arc<dyn FormatImporter>,
    pub exporter: Arc<dyn FormatExporter>,
    pub is_directory: Arc<IsDirectoryFn>,
    /// 输出格式的默认扩展名（含 `.`），用于逐文件输出命名。
    pub export_extension: String,
    pub directory_importer: Option<Arc<DirectoryImportFn>>,
    pub directory_exporter: Option<Arc<DirectoryExportFn>>,
    /// 流式导出字节 → 预览文本（非 UTF-8 编码的文本格式需要注入）。
    pub text_decoder: Option<Arc<TextDecodeFn>>,
}

impl FormatBindings {
    pub fn new(importer: Arc<dyn FormatImporter>, exporter: Arc<dyn FormatExporter>) -> Self {
        Self {
            importer,
            exporter,
            is_directory: Arc::new(|_| false),
            export_extension: ".txt".to_string(),
            directory_importer: None,
            directory_exporter: None,
            text_decoder: None,
        }
    }

    pub fn with_directory_check(mut self, check: Arc<IsDirectoryFn>) -> Self {
        self.is_directory = check;
        self
    }

    pub fn with_export_extension(mut self, extension: impl Into<String>) -> Self {
        self.export_extension = extension.into();
        self
    }

    pub fn with_directory_importer(mut self, callback: Arc<DirectoryImportFn>) -> Self {
        self.directory_importer = Some(callback);
        self
    }

    pub fn with_directory_exporter(mut self, callback: Arc<DirectoryExportFn>) -> Self {
        self.directory_exporter = Some(callback);
        self
    }

    pub fn with_text_decoder(mut self, callback: Arc<TextDecodeFn>) -> Self {
        self.text_decoder = Some(callback);
        self
    }
}

/// 词条阶段服务输出。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StageOutcome {
    pub entries: Vec<WordEntry>,
    /// Filter 阶段移除的词条数；最终摘要的「过滤 Y 条」由管道按 `imported - exported` 重算。
    pub filtered_count: usize,
}

/// 词条阶段服务：Filter → ChineseConvert → WordRank → CodeGen → Shuangpin → RemoveEmpty。
///
/// 合并模式调用一次，逐文件模式每文件调用一次；阶段边界检查取消并报告进度。
pub struct EntryStageService<'a> {
    pub options: &'a ConversionOptions,
    pub filter_config: Option<&'a FilterConfig>,
    pub rank_generator: &'a RankGenerator,
    pub progress: Option<&'a dyn ProgressSink>,
    pub cancel: &'a CancellationToken,
}

impl<'a> EntryStageService<'a> {
    pub fn new(
        options: &'a ConversionOptions,
        filter_config: Option<&'a FilterConfig>,
        rank_generator: &'a RankGenerator,
        progress: Option<&'a dyn ProgressSink>,
        cancel: &'a CancellationToken,
    ) -> Self {
        Self {
            options,
            filter_config,
            rank_generator,
            progress,
            cancel,
        }
    }

    pub async fn run(&self, entries: Vec<WordEntry>) -> Result<StageOutcome> {
        let ctx = RunContext {
            progress: self.progress,
            cancel: self.cancel,
        };
        ctx.check_cancel()?;

        let before = entries.len();
        let entries = match self.filter_config {
            Some(config) => FilterPipeline::new(config).apply(entries),
            None => entries,
        };
        let filtered_count = before.saturating_sub(entries.len());
        ctx.report(PipelineStage::Filter, entries.len());
        ctx.check_cancel()?;

        let entries = convert_entries(self.options.chinese_conversion, entries)?;
        ctx.report(PipelineStage::ChineseConvert, entries.len());
        ctx.check_cancel()?;

        let entries = generate_ranks(self.rank_generator, entries).await?;
        ctx.report(PipelineStage::WordRank, entries.len());
        ctx.check_cancel()?;

        let generator = CodeGenerationService::new(&self.options.code_generation)?;
        let entries = generator.generate_entries(entries);
        ctx.report(PipelineStage::CodeGen, entries.len());
        ctx.check_cancel()?;

        let converter = ShuangpinConverter::new(
            self.options.shuangpin_scheme.as_deref(),
            self.options.export.target_code_type,
        )?;
        let entries = converter.convert(entries);
        ctx.report(PipelineStage::Shuangpin, entries.len());
        ctx.check_cancel()?;

        let mut entries = if self.options.export.target_code_type == CodeType::NoCode {
            entries
        } else {
            remove_empty_code_entries(entries)
        };
        ctx.report(PipelineStage::RemoveEmpty, entries.len());
        ctx.check_cancel()?;

        if let Some(mode) = self.options.dedup {
            deduplicate(&mut entries, mode);
            ctx.check_cancel()?;
        }

        Ok(StageOutcome {
            entries,
            filtered_count,
        })
    }
}

/// Keep the first position of each key and the highest-ranked entry, preferring the first on ties.
fn deduplicate(entries: &mut Vec<WordEntry>, mode: DedupMode) {
    let mut positions = HashMap::new();
    let mut kept = 0;
    for i in 0..entries.len() {
        let entry = &entries[i];
        let code = match mode {
            DedupMode::Word => None,
            DedupMode::WordCode => entry.primary_code(),
        };
        match positions.entry((entry.word.clone(), code)) {
            Entry::Vacant(slot) => {
                slot.insert(kept);
                entries.swap(i, kept);
                kept += 1;
            }
            Entry::Occupied(slot) => {
                let previous = *slot.get();
                if entry.rank > entries[previous].rank {
                    entries.swap(i, previous);
                }
            }
        }
    }
    entries.truncate(kept);
}

/// 按 `ExportOptions` 的输出排序策略原地稳定排序（在词条阶段之后、导出之前）。
pub fn sort_entries(entries: &mut [WordEntry], sort_type: SortType, descending: bool) {
    // Joining the code segments allocates a string, so compute it only once per entry.
    let code = |entry: &WordEntry| entry.primary_code().unwrap_or_default();
    match (sort_type, descending) {
        (SortType::Default, _) => {}
        (SortType::ByWord, false) => entries.sort_by(|a, b| a.word.cmp(&b.word)),
        (SortType::ByWord, true) => entries.sort_by(|a, b| b.word.cmp(&a.word)),
        (SortType::ByCode, false) => entries.sort_by_cached_key(code),
        (SortType::ByCode, true) => entries.sort_by_cached_key(|e| Reverse(code(e))),
        (SortType::ByRank, false) => entries.sort_by_key(|e| e.rank),
        (SortType::ByRank, true) => entries.sort_by_key(|e| Reverse(e.rank)),
    }
}

/// 异步转换管道：由 app 层装配格式实现后调用 [`Self::execute`]。
pub struct ConversionPipeline {
    formats: FormatBindings,
    rank_generator: RankGenerator,
}

impl ConversionPipeline {
    /// `rank_generator` 默认 `Default`（保留已有词频、补零值）。
    pub fn new(formats: FormatBindings) -> Self {
        Self {
            formats,
            rank_generator: RankGenerator::default(),
        }
    }

    /// 由 `ConversionRequestFactory` 的 `rank_generator`/`llm` 映射结果注入。
    pub fn with_rank_generator(mut self, generator: RankGenerator) -> Self {
        self.rank_generator = generator;
        self
    }

    /// 执行转换。取消返回 `Err(CoreError::Cancelled)`；内部阶段错误以 `Result` 传播；
    /// 逐文件导入/导出失败累积到 `ConversionResult::errors`。
    pub async fn execute(
        &self,
        request: &ConversionRequest,
        progress: Option<Arc<dyn ProgressSink>>,
        cancel: CancellationToken,
    ) -> Result<ConversionResult> {
        let ctx = RunContext {
            progress: progress.as_deref(),
            cancel: &cancel,
        };
        ctx.check_cancel()?;

        let mut result = ConversionResult::default();
        let mut imported: Vec<(PathBuf, Vec<WordEntry>)> = Vec::new();
        for path in &request.input_paths {
            ctx.check_cancel()?;
            let file = path.to_string_lossy().into_owned();
            match self
                .import_one(path, &request.options.import, &request.input_format_id)
                .await
            {
                Ok(entries) => {
                    result.imported_count += entries.len();
                    imported.push((path.clone(), entries));
                }
                Err(err) => result.errors.push(to_error_entry(&err, &file)),
            }
            ctx.report(PipelineStage::Import, result.imported_count);
        }

        // 全部输入失败：不进入后续阶段与导出，返回带错误明细的失败结果。
        if imported.is_empty() {
            return Ok(result);
        }

        let mut temp_seq = 0u64;
        if request.stream_output {
            self.execute_stream(request, imported, &mut result, &ctx)
                .await?;
        } else if request.merge_to_one_file {
            self.execute_merged(request, imported, &mut result, &ctx, &mut temp_seq)
                .await?;
        } else {
            self.execute_per_file(request, imported, &mut result, &ctx, &mut temp_seq)
                .await?;
        }
        // 参考口径：导出完成后按「导入数 - 导出数」重算过滤数，把导出格式跳过的
        // 词条一并计入「过滤 Y 条」，而非仅词条阶段的丢弃数。
        result.filtered_count = result.imported_count.saturating_sub(result.exported_count);
        Ok(result)
    }

    async fn execute_stream(
        &self,
        request: &ConversionRequest,
        imported: Vec<(PathBuf, Vec<WordEntry>)>,
        result: &mut ConversionResult,
        ctx: &RunContext<'_>,
    ) -> Result<()> {
        if (self.formats.is_directory)(&request.output_format_id) {
            return Err(CoreError::Cli(CliError::new(
                ErrorCode::ConversionFailed,
                "目录型格式不支持流式导出",
            )));
        }
        let mut options = request.options.export.clone();
        if options.source_file_name.is_none()
            && let Some((first, _)) = imported.first()
        {
            options.source_file_name = first
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
        }
        let entries: Vec<WordEntry> = imported.into_iter().flat_map(|(_, e)| e).collect();
        let outcome = self.run_stages(entries, request, ctx).await?;
        let mut entries = outcome.entries;
        sort_entries(
            &mut entries,
            request.options.export.sort_type,
            request.options.export.sort_descending,
        );

        ctx.check_cancel()?;
        match self.export_entries(
            &entries,
            &options,
            &request.output_format_id,
            Path::new("<stream>"),
        ) {
            Ok(outcome) => {
                // 完整字节一次交付；失败时不设置任何流内容，不留半截结果。
                // 文本格式按输出编码解码（参考 WinForm 的 StreamReader + OutputEncoding），
                // 只用 from_utf8 会把 UTF-16LE/GB18030 词库误判成二进制而无法显示预览。
                result.export_content = std::str::from_utf8(&outcome.bytes)
                    .ok()
                    .map(str::to_string)
                    .or_else(|| {
                        self.formats
                            .text_decoder
                            .as_ref()
                            .and_then(|decode| decode(&outcome.bytes))
                    });
                result.export_data = Some(outcome.bytes);
                result.exported_count = outcome.entry_count;
                ctx.report(PipelineStage::Export, outcome.entry_count);
            }
            Err(err) => result.errors.push(to_error_entry(&err, "<stream>")),
        }
        Ok(())
    }

    async fn execute_merged(
        &self,
        request: &ConversionRequest,
        imported: Vec<(PathBuf, Vec<WordEntry>)>,
        result: &mut ConversionResult,
        ctx: &RunContext<'_>,
        temp_seq: &mut u64,
    ) -> Result<()> {
        // 合并导出与逐文件模式一致：把首个输入文件名注入导出选项，供需要
        // 输入文件名的格式（qj/bcd 等）生成词库名称。
        let mut options = request.options.export.clone();
        if options.source_file_name.is_none()
            && let Some((first, _)) = imported.first()
        {
            options.source_file_name = first
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
        }
        let entries: Vec<WordEntry> = imported.into_iter().flat_map(|(_, e)| e).collect();
        let outcome = self.run_stages(entries, request, ctx).await?;
        let mut entries = outcome.entries;
        sort_entries(
            &mut entries,
            request.options.export.sort_type,
            request.options.export.sort_descending,
        );

        let target_path = request.output_path.clone().unwrap_or_default();
        self.emit(
            ExportTarget {
                entries: &entries,
                options: &options,
                format_id: &request.output_format_id,
                is_directory: (self.formats.is_directory)(&request.output_format_id),
                path: &target_path,
            },
            result,
            ctx,
            temp_seq,
        )
        .await
    }

    async fn execute_per_file(
        &self,
        request: &ConversionRequest,
        imported: Vec<(PathBuf, Vec<WordEntry>)>,
        result: &mut ConversionResult,
        ctx: &RunContext<'_>,
        temp_seq: &mut u64,
    ) -> Result<()> {
        let directory = request.output_directory.clone().unwrap_or_default();
        if let Err(err) = tokio::fs::create_dir_all(&directory).await {
            return Err(CoreError::Cli(CliError::new(
                ErrorCode::InputNotFound,
                format!("无法创建输出目录 {}: {err}", directory.display()),
            )));
        }

        for (path, entries) in imported {
            ctx.check_cancel()?;
            let outcome = self.run_stages(entries, request, ctx).await?;
            let mut entries = outcome.entries;
            sort_entries(
                &mut entries,
                request.options.export.sort_type,
                request.options.export.sort_descending,
            );

            let target_path = self.per_file_output_path(&directory, &path);
            let mut options = request.options.export.clone();
            if options.source_file_name.is_none() {
                options.source_file_name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned());
            }
            self.emit(
                ExportTarget {
                    entries: &entries,
                    options: &options,
                    format_id: &request.output_format_id,
                    is_directory: (self.formats.is_directory)(&request.output_format_id),
                    path: &target_path,
                },
                result,
                ctx,
                temp_seq,
            )
            .await?;
        }
        Ok(())
    }

    async fn run_stages(
        &self,
        entries: Vec<WordEntry>,
        request: &ConversionRequest,
        ctx: &RunContext<'_>,
    ) -> Result<StageOutcome> {
        EntryStageService::new(
            &request.options,
            request.filter_config.as_ref(),
            &self.rank_generator,
            ctx.progress,
            ctx.cancel,
        )
        .run(entries)
        .await
    }

    /// 导出并落地一次结果；目录型回调自行写入，字节流走原子写。
    async fn emit(
        &self,
        target: ExportTarget<'_>,
        result: &mut ConversionResult,
        ctx: &RunContext<'_>,
        temp_seq: &mut u64,
    ) -> Result<()> {
        ctx.check_cancel()?;
        let target_text = target.path.to_string_lossy().into_owned();
        let outcome = match self.export_entries(
            target.entries,
            target.options,
            target.format_id,
            target.path,
        ) {
            Ok(outcome) => outcome,
            Err(CoreError::Cli(err)) => return Err(CoreError::Cli(err)),
            Err(err) => {
                result.errors.push(to_error_entry(&err, &target_text));
                return Ok(());
            }
        };

        // 字节已生成但尚未落地：取消后不再写出新的不完整输出文件。
        ctx.check_cancel()?;
        if !target.is_directory {
            match write_output(target.path, &outcome.bytes, temp_seq).await {
                Ok(()) => {}
                Err(CoreError::Cli(err)) => return Err(CoreError::Cli(err)),
                Err(err) => {
                    result.errors.push(to_error_entry(&err, &target_text));
                    return Ok(());
                }
            }
        }
        result.exported_count += outcome.entry_count;
        result.outputs.push(OutputInfo {
            path: target_text,
            entries: outcome.entry_count,
        });
        ctx.report(PipelineStage::Export, outcome.entry_count);
        Ok(())
    }

    fn per_file_output_path(&self, directory: &Path, input: &Path) -> PathBuf {
        let stem = input
            .file_stem()
            .unwrap_or_else(|| OsStr::new("output"))
            .to_string_lossy();
        directory.join(format!("{stem}{}", self.formats.export_extension))
    }

    async fn import_one(
        &self,
        path: &Path,
        options: &ImportOptions,
        format_id: &str,
    ) -> Result<Vec<WordEntry>> {
        let raw = if (self.formats.is_directory)(format_id) {
            let callback =
                self.formats
                    .directory_importer
                    .as_ref()
                    .ok_or_else(|| CoreError::Import {
                        file: path.to_string_lossy().into_owned(),
                        message: "未注入目录型导入回调".to_string(),
                        exception_type: Some("MissingDirectoryImporter".to_string()),
                    })?;
            callback(path, options)
        } else {
            let bytes = read_input(path).await?;
            self.formats.importer.import(&bytes, options)
        };
        with_import_error(path, raw).map(|outcome| outcome.entries)
    }

    fn export_entries(
        &self,
        entries: &[WordEntry],
        options: &ExportOptions,
        format_id: &str,
        target: &Path,
    ) -> Result<ExportOutcome> {
        let raw = if (self.formats.is_directory)(format_id) {
            let callback =
                self.formats
                    .directory_exporter
                    .as_ref()
                    .ok_or_else(|| CoreError::Export {
                        file: target.to_string_lossy().into_owned(),
                        message: "未注入目录型导出回调".to_string(),
                        exception_type: Some("MissingDirectoryExporter".to_string()),
                    })?;
            callback(target, entries, options)
        } else {
            self.formats.exporter.export(entries, options)
        };
        with_export_error(target, raw)
    }
}

/// 一次导出的目标描述，集中 `emit` 的参数。
struct ExportTarget<'a> {
    entries: &'a [WordEntry],
    options: &'a ExportOptions,
    format_id: &'a str,
    is_directory: bool,
    path: &'a Path,
}

struct RunContext<'a> {
    progress: Option<&'a dyn ProgressSink>,
    cancel: &'a CancellationToken,
}

impl RunContext<'_> {
    fn report(&self, stage: PipelineStage, count: usize) {
        debug!(stage = stage.as_str(), count, "pipeline stage");
        if let Some(sink) = self.progress {
            sink.report(ProgressEvent { stage, count });
        }
    }

    fn check_cancel(&self) -> Result<()> {
        if self.cancel.is_cancelled() {
            Err(CoreError::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// 读取输入字节；错误统一带上当前文件名。
async fn read_input(path: &Path) -> Result<Vec<u8>> {
    tokio::fs::read(path)
        .await
        .map_err(|err| CoreError::Import {
            file: path.to_string_lossy().into_owned(),
            message: err.to_string(),
            exception_type: Some("IoError".to_string()),
        })
}

fn with_import_error(path: &Path, raw: Result<ImportOutcome>) -> Result<ImportOutcome> {
    raw.map_err(|err| match err {
        CoreError::Import {
            message,
            exception_type,
            ..
        } => CoreError::Import {
            file: path.to_string_lossy().into_owned(),
            message,
            exception_type,
        },
        other => CoreError::Import {
            file: path.to_string_lossy().into_owned(),
            message: other.to_string(),
            exception_type: Some(variant_name(&other).to_string()),
        },
    })
}

fn with_export_error(path: &Path, raw: Result<ExportOutcome>) -> Result<ExportOutcome> {
    raw.map_err(|err| match err {
        CoreError::Export {
            message,
            exception_type,
            ..
        } => CoreError::Export {
            file: path.to_string_lossy().into_owned(),
            message,
            exception_type,
        },
        other => CoreError::Export {
            file: path.to_string_lossy().into_owned(),
            message: other.to_string(),
            exception_type: Some(variant_name(&other).to_string()),
        },
    })
}

fn variant_name(err: &CoreError) -> &'static str {
    match err {
        CoreError::Cli(_) => "CliError",
        CoreError::Io(_) => "IoError",
        CoreError::Import { .. } => "ImportError",
        CoreError::Export { .. } => "ExportError",
        CoreError::CodeGeneration(_) => "CodeGenerationError",
        CoreError::ChineseConversion(_) => "ChineseConversionError",
        CoreError::WordRank(_) => "WordRankError",
        CoreError::Shuangpin(_) => "ShuangpinError",
        CoreError::Cancelled => "Cancelled",
        CoreError::Internal(_) => "InternalError",
    }
}

fn to_error_entry(err: &CoreError, file: &str) -> ConversionError {
    match err.to_conversion_error(file) {
        Some(entry) => entry,
        None => ConversionError::new(file, err.to_string()).with_exception_type(variant_name(err)),
    }
}

/// 原子写：先写同目录临时文件，再重命名到目标；任何失败都删除临时文件。
async fn write_output(path: &Path, bytes: &[u8], temp_seq: &mut u64) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty())
        && let Err(err) = tokio::fs::create_dir_all(parent).await
    {
        return Err(CoreError::Cli(CliError::new(
            ErrorCode::InputNotFound,
            format!("无法创建输出目录 {}: {err}", parent.display()),
        )));
    }

    *temp_seq += 1;
    let name = path
        .file_name()
        .unwrap_or_else(|| OsStr::new("output"))
        .to_string_lossy();
    let temp = path.with_file_name(format!(
        ".{name}.imewl-tmp-{}-{temp_seq}",
        std::process::id()
    ));

    if let Err(err) = tokio::fs::write(&temp, bytes).await {
        let _ = tokio::fs::remove_file(&temp).await;
        return Err(CoreError::Export {
            file: path.to_string_lossy().into_owned(),
            message: err.to_string(),
            exception_type: Some("IoError".to_string()),
        });
    }
    if let Err(err) = tokio::fs::rename(&temp, path).await {
        let _ = tokio::fs::remove_file(&temp).await;
        return Err(CoreError::Export {
            file: path.to_string_lossy().into_owned(),
            message: err.to_string(),
            exception_type: Some("IoError".to_string()),
        });
    }
    Ok(())
}
