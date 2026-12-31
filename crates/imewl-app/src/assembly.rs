// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! CLI 装配层：`CliArgs` → `ConversionRequest` → 格式索引 → `ConversionPipeline`。
//!
//! 格式实现按 ID 建索引去重，优先级 `special_formats > binary_formats > text_formats`；
//! `-F` 规范只作用于 `self` 文本格式。目录型 wetype 走 `wetype` 的目录 API，
//! 不注册进字节流 importer/exporter。管道是异步的，回调内自建 current-thread runtime。

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use imewl_core::error::{CliError, CoreError, ErrorCode, Result as CoreResult};
use imewl_core::formats::{ExportOutcome, FormatExporter, FormatImporter, ImportOutcome};
use imewl_core::model::WordEntry;
use imewl_core::options::{ExportOptions, ImportOptions};
use imewl_core::pipeline::{
    ConversionPipeline, DirectoryExportFn, DirectoryImportFn, FormatBindings, IsDirectoryFn,
    PipelineStage, ProgressEvent, ProgressSink,
};
use imewl_core::request::{ConversionRequest, ConversionResult};
use imewl_core::word_rank::{LlmConfig as CoreLlmConfig, RankGenerator as CoreRankGenerator};
use imewl_formats::registry::{self, Direction};
use imewl_formats::{
    binary_formats, extra_binary_formats, extra_windows_formats, special_formats, text_formats,
    wetype,
};
use tokio_util::sync::CancellationToken;

use crate::cli::CliArgs;
use crate::request_factory::{
    ConversionRequestFactory, CustomFormatSpec, LlmConfig, RankGenerator, RequestParams,
};
use crate::runner::{self, DynProgress};

pub type ImporterIndex = HashMap<String, Arc<dyn FormatImporter>>;
pub type ExporterIndex = HashMap<String, Arc<dyn FormatExporter>>;

/// `runner::run` 的转换回调：组装格式实现、执行管道并把进度事件回报给进度句柄。
pub fn convert(args: &CliArgs, progress: &mut DynProgress) -> Result<ConversionResult, CliError> {
    let output = ConversionRequestFactory::create(&request_params(args))?;
    validate_directory_output(&output.request)?;
    let (importers, exporters) = format_indexes(output.custom_format.as_ref())?;
    let request = &output.request;
    let importer = lookup_importer(&importers, &request.input_format_id)?;
    let exporter = lookup_exporter(&exporters, &request.output_format_id)?;

    let directory_check: Arc<IsDirectoryFn> =
        Arc::new(|id| registry::find(id).is_some_and(|meta| meta.is_directory));
    let directory_importer: Arc<DirectoryImportFn> =
        Arc::new(|path: &Path, options: &ImportOptions| {
            let outcome = wetype::import_from_dir(path, options)?;
            Ok(ImportOutcome {
                entries: outcome.entries,
            })
        });
    let directory_exporter: Arc<DirectoryExportFn> = Arc::new(
        |path: &Path, entries: &[WordEntry], options: &ExportOptions| {
            let outcome = wetype::export_to_dir(entries, path, options)?;
            Ok(ExportOutcome {
                entry_count: outcome.entry_count,
                bytes: Vec::new(),
            })
        },
    );
    let extension = registry::find(&request.output_format_id)
        .and_then(|meta| meta.info(Direction::Export))
        .map(|info| info.extension.to_string())
        .unwrap_or_else(|| ".txt".to_string());

    let bindings = FormatBindings::new(importer, exporter)
        .with_directory_check(directory_check)
        .with_export_extension(extension)
        .with_directory_importer(directory_importer)
        .with_directory_exporter(directory_exporter);
    let pipeline = ConversionPipeline::new(bindings)
        .with_rank_generator(core_rank_generator(output.rank_generator, &output.llm));

    // 进度句柄不可 Send/Sync，管道在 block_on 内同步 poll；用无界 mpsc 收集事件后统一回报。
    let (sender, receiver) = std::sync::mpsc::channel::<String>();
    let mapper = Mutex::new(ProgressMapper::new(request));
    let sink: Arc<dyn ProgressSink> = Arc::new(move |event: ProgressEvent| {
        for message in mapper.lock().unwrap().messages(&event) {
            let _ = sender.send(message);
        }
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| {
            CliError::new(
                ErrorCode::InternalError,
                format!("无法初始化异步运行时: {err}"),
            )
        })?;
    let executed =
        runtime.block_on(pipeline.execute(request, Some(sink), CancellationToken::new()));
    for message in receiver.try_iter() {
        let _ = progress.report(&message);
    }
    executed.map_err(|err| err.to_cli_error())
}

/// 目录型输出格式（registry `is_directory`）要求 `-O` 指向已存在的目录：转换前直接失败，
/// 不进入导入与导出，避免产生成功摘要或逐文件错误明细（退出码 2）。
fn validate_directory_output(request: &ConversionRequest) -> Result<(), CliError> {
    let Some(path) = request.output_path.as_deref() else {
        return Ok(());
    };
    if !registry::find(&request.output_format_id).is_some_and(|meta| meta.is_directory) {
        return Ok(());
    }
    if path.is_dir() {
        return Ok(());
    }
    Err(CliError::new(
        ErrorCode::InputNotFound,
        format!("输出目录不存在: {}", path.display()),
    ))
}

fn request_params(args: &CliArgs) -> RequestParams {
    RequestParams {
        input_format: args.input_format.clone(),
        output_format: args.output_format.clone(),
        output: args.output.clone(),
        input_files: args.input_files.clone(),
        filter: args.filter.clone(),
        dedup: args.dedup.clone(),
        sort: args.sort.clone(),
        custom_format: args.custom_format.clone(),
        code_type: args.code_type.clone(),
        code_file: args.code_file.clone(),
        multi_code: args.multi_code.clone(),
        shuangpin: args.shuangpin.clone(),
        rank_generator: args.rank_generator.clone(),
        llm_endpoint: args.llm_endpoint.clone(),
        llm_key: args.llm_key.clone(),
        llm_model: args.llm_model.clone(),
        dict_id: args.dict_id.clone(),
        dict_name: args.dict_name.clone(),
        dict_category: args.dict_category.clone(),
        dict_description: args.dict_description.clone(),
        wetype_mode: args.wetype_mode.clone(),
        kill_ime: args.kill_ime,
        stream_output: false,
    }
}

/// 按 ID 建索引，先写者优先；special 覆盖 binary/text 中的 7 个重叠 ID。
/// 传入 custom 时 self 格式的导入/导出器使用对应自定义规范实例化。
pub fn format_indexes(
    custom: Option<&CustomFormatSpec>,
) -> Result<(ImporterIndex, ExporterIndex), CliError> {
    let spec = custom
        .map(|custom| {
            text_formats::SelfDefiningSpec::parse(&custom.raw).map_err(|err| err.to_cli_error())
        })
        .transpose()?;
    let text_importers = match &spec {
        Some(spec) => text_formats::importers_with_spec(spec),
        None => text_formats::importers(),
    };
    let text_exporters = match &spec {
        Some(spec) => text_formats::exporters_with_spec(spec),
        None => text_formats::exporters(),
    };

    let mut importers = ImporterIndex::new();
    for boxed in special_formats::importers()
        .into_iter()
        .chain(binary_formats::importers())
        .chain(extra_binary_formats::importers())
        .chain(extra_windows_formats::importers())
        .chain(text_importers)
    {
        let id = boxed.id().to_string();
        importers.entry(id).or_insert_with(|| Arc::from(boxed));
    }
    let mut exporters = ExporterIndex::new();
    for boxed in special_formats::exporters()
        .into_iter()
        .chain(binary_formats::exporters())
        .chain(extra_binary_formats::exporters())
        .chain(extra_windows_formats::exporters())
        .chain(text_exporters)
    {
        let id = boxed.id().to_string();
        exporters.entry(id).or_insert_with(|| Arc::from(boxed));
    }
    Ok((importers, exporters))
}

fn is_directory(id: &str) -> bool {
    registry::find(id).is_some_and(|meta| meta.is_directory)
}

fn lookup_importer(index: &ImporterIndex, id: &str) -> Result<Arc<dyn FormatImporter>, CliError> {
    if let Some(importer) = index.get(id) {
        return Ok(Arc::clone(importer));
    }
    if is_directory(id) {
        return Ok(Arc::new(DirectoryOnly));
    }
    Err(unknown_format("--input-format", id))
}

fn lookup_exporter(index: &ExporterIndex, id: &str) -> Result<Arc<dyn FormatExporter>, CliError> {
    if let Some(exporter) = index.get(id) {
        return Ok(Arc::clone(exporter));
    }
    if is_directory(id) {
        return Ok(Arc::new(DirectoryOnly));
    }
    Err(unknown_format("--output-format", id))
}

fn unknown_format(target: &str, id: &str) -> CliError {
    CliError::with_target(
        ErrorCode::UnknownFormat,
        target,
        format!("未知的格式: {id}"),
    )
}

/// 目录型格式的占位实现；`is_directory` 为真时管道只调用目录回调，不会走到字节流方法。
struct DirectoryOnly;

impl FormatImporter for DirectoryOnly {
    fn id(&self) -> &'static str {
        wetype::FORMAT_ID
    }

    fn import(&self, _input: &[u8], _options: &ImportOptions) -> CoreResult<ImportOutcome> {
        Err(CoreError::Import {
            file: wetype::FORMAT_ID.to_string(),
            message: "目录型格式必须通过目录回调导入".to_string(),
            exception_type: None,
        })
    }
}

impl FormatExporter for DirectoryOnly {
    fn id(&self) -> &'static str {
        wetype::FORMAT_ID
    }

    fn export(
        &self,
        _entries: &[WordEntry],
        _options: &ExportOptions,
    ) -> CoreResult<ExportOutcome> {
        Err(CoreError::Export {
            file: wetype::FORMAT_ID.to_string(),
            message: "目录型格式必须通过目录回调导出".to_string(),
            exception_type: None,
        })
    }
}

fn core_rank_generator(choice: RankGenerator, llm: &LlmConfig) -> CoreRankGenerator {
    match choice {
        RankGenerator::Default => CoreRankGenerator::Default,
        RankGenerator::Fixed(rank) => CoreRankGenerator::Fixed(rank),
        RankGenerator::Llm => CoreRankGenerator::Llm(CoreLlmConfig {
            endpoint: llm.endpoint.clone(),
            api_key: llm.api_key.clone(),
            model: llm.model.clone(),
        }),
    }
}

/// 管道进度事件 → CLI 进度文案，按参考实现口径（8.1 差分 c15）：
/// 导入按文件报告、词频一次、编码按 1% 间隔节流多次、导出一次；
/// 过滤/简繁/双拼/去空编码阶段不报告。
struct ProgressMapper {
    file_names: Vec<String>,
    next_file: usize,
}

impl ProgressMapper {
    fn new(request: &ConversionRequest) -> Self {
        Self {
            file_names: request
                .input_paths
                .iter()
                .map(|path| {
                    path.file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default()
                })
                .collect(),
            next_file: 0,
        }
    }

    fn messages(&mut self, event: &ProgressEvent) -> Vec<String> {
        match event.stage {
            PipelineStage::Import => {
                self.next_file += 1;
                let name = self
                    .file_names
                    .get(self.next_file - 1)
                    .map(String::as_str)
                    .unwrap_or_default();
                vec![runner::import_message(
                    self.next_file,
                    self.file_names.len(),
                    name,
                )]
            }
            PipelineStage::WordRank => vec![runner::STAGE_RANK.to_string()],
            PipelineStage::CodeGen => {
                // 参考：阶段开始一次，GenerateCodes 内按 max(1, n/100) 间隔逐条上报。
                let n = event.count;
                let interval = (n / 100).max(1);
                let reports = (0..n).filter(|&i| i % interval == 0 || i + 1 == n).count();
                vec![runner::STAGE_CODE.to_string(); 1 + reports]
            }
            PipelineStage::Export => vec![runner::export_message(event.count)],
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::parse_from;
    use crate::output::OutputWriter;
    use crate::progress::Progress;
    use imewl_core::error::ExitCodes;

    fn request(output_format: &str, output_path: &str) -> ConversionRequest {
        let mut request = ConversionRequest::new("self", output_format, ["input.txt"]);
        request.output_path = Some(std::path::PathBuf::from(output_path));
        request
    }

    #[test]
    fn directory_output_must_exist_before_conversion() {
        let err =
            validate_directory_output(&request("wetype", "imewl-no-such-wetype-dir")).unwrap_err();
        assert_eq!(err.code, ErrorCode::InputNotFound);
        assert_eq!(err.exit_code(), ExitCodes::INPUT_ERROR);
        assert_eq!(err.message, "输出目录不存在: imewl-no-such-wetype-dir");

        // 非目录型格式不受约束；已存在目录正常放行。
        assert!(validate_directory_output(&request("sgpy", "imewl-no-such-wetype-dir")).is_ok());
        assert!(validate_directory_output(&request("wetype", env!("CARGO_MANIFEST_DIR"))).is_ok());
    }

    /// 8.1 差分 c15：管道事件经映射后与 `--json --verbose` 的参考 stderr 逐行一致。
    #[test]
    fn progress_messages_match_verbose_golden() {
        const GOLD_VERBOSE: &str =
            include_str!("../../../tests/golden/cli/verbose-progress.stderr.txt");
        let request = ConversionRequest::new("self", "self", ["source-data-csv.txt"]);
        let mut mapper = ProgressMapper::new(&request);
        let stages = [
            (PipelineStage::Import, 7),
            (PipelineStage::Filter, 7),
            (PipelineStage::ChineseConvert, 7),
            (PipelineStage::WordRank, 7),
            (PipelineStage::CodeGen, 7),
            (PipelineStage::Shuangpin, 7),
            (PipelineStage::RemoveEmpty, 7),
            (PipelineStage::Export, 7),
        ];
        let messages: Vec<String> = stages
            .iter()
            .flat_map(|&(stage, count)| mapper.messages(&ProgressEvent { stage, count }))
            .collect();
        assert_eq!(messages.len(), 11);
        assert_eq!(format!("{}\n", messages.join("\n")), GOLD_VERBOSE);
    }

    /// 8.1 差分 e-wetype：目录型输出目标不存在时 stdout 无成功摘要、stderr 为可读错误、
    /// 退出码 2 且不写产物。
    #[test]
    fn directory_output_error_has_no_success_summary() {
        let input = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
        let outcome = parse_from([
            "imewlconverter",
            "-i",
            "self",
            "-o",
            "wetype",
            "-F",
            "213',nyyy",
            "-O",
            "out.bin",
            input,
        ]);
        let writer = OutputWriter::with_writers(false, Vec::<u8>::new(), Vec::<u8>::new());
        let mut progress = Progress::for_stderr(false, false).boxed();
        let (code, writer) = runner::run_with(outcome, writer, &mut progress, false, convert);
        let (stdout, stderr) = writer.into_inner();
        assert_eq!(code, ExitCodes::INPUT_ERROR);
        assert_eq!(stdout, Vec::<u8>::new());
        assert_eq!(
            String::from_utf8(stderr).unwrap(),
            "错误: 输出目录不存在: out.bin\n使用 --help 查看帮助信息\n"
        );
        assert!(!Path::new("out.bin").exists(), "不应写出任何产物");
    }
}
