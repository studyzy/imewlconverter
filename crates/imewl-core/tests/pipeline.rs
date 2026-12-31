// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! `ConversionPipeline` 场景测试：阶段顺序、合并/逐文件/流、排序、错误累积、进度与取消。
//! 使用注入的 stub 导入器/导出器，不依赖 `imewl-formats` 的真实格式实现。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use imewl_core::code_generation::CodeGenerationService;
use imewl_core::error::{CoreError, Result};
use imewl_core::formats::{ExportOutcome, FormatExporter, FormatImporter, ImportOutcome};
use imewl_core::model::{ChineseConversionMode, CodeType, SortType, WordCode, WordEntry};
use imewl_core::options::{ExportOptions, FilterConfig, ImportOptions};
use imewl_core::pipeline::{
    ConversionPipeline, EntryStageService, FormatBindings, PipelineStage, ProgressEvent,
    ProgressSink, TextDecodeFn, sort_entries,
};
use imewl_core::request::ConversionRequest;
use imewl_core::shuangpin::ShuangpinConverter;
use imewl_core::word_rank::RankGenerator;
use tokio_util::sync::CancellationToken;

// ---------------------------------------------------------------------------
// 测试夹具
// ---------------------------------------------------------------------------

struct TestDir(PathBuf);

impl TestDir {
    fn new(tag: &str) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "imewl-pipeline-{tag}-{}-{nanos}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Default)]
struct StubImporter {
    /// 输入字节（即测试写入的 key）→ 词条。
    data: Arc<Mutex<HashMap<String, Vec<WordEntry>>>>,
    fail: Arc<Mutex<HashSet<String>>>,
    calls: Arc<Mutex<Vec<String>>>,
}

impl FormatImporter for StubImporter {
    fn id(&self) -> &'static str {
        "stub"
    }

    fn import(&self, input: &[u8], _options: &ImportOptions) -> Result<ImportOutcome> {
        let key = String::from_utf8_lossy(input).into_owned();
        self.calls.lock().unwrap().push(key.clone());
        if self.fail.lock().unwrap().contains(&key) {
            return Err(CoreError::Import {
                file: key,
                message: "无法解析".to_string(),
                exception_type: Some("ParseError".to_string()),
            });
        }
        let entries = self
            .data
            .lock()
            .unwrap()
            .get(&key)
            .cloned()
            .unwrap_or_default();
        Ok(ImportOutcome { entries })
    }
}

#[derive(Clone, Default)]
struct StubExporter {
    calls: Arc<Mutex<Vec<Vec<WordEntry>>>>,
    fail: Arc<Mutex<bool>>,
}

impl FormatExporter for StubExporter {
    fn id(&self) -> &'static str {
        "stub"
    }

    fn export(&self, entries: &[WordEntry], options: &ExportOptions) -> Result<ExportOutcome> {
        if *self.fail.lock().unwrap() {
            return Err(CoreError::Export {
                file: String::new(),
                message: "导出器故障".to_string(),
                exception_type: Some("ExportError".to_string()),
            });
        }
        self.calls.lock().unwrap().push(entries.to_vec());
        let mut bytes = String::new();
        if let Some(name) = &options.source_file_name {
            bytes.push_str(&format!("#{name}\n"));
        }
        for entry in entries {
            bytes.push_str(&format!(
                "{}|{}|{}\n",
                entry.word,
                entry.primary_code().unwrap_or_default(),
                entry.rank
            ));
        }
        Ok(ExportOutcome {
            entry_count: entries.len(),
            bytes: bytes.into_bytes(),
        })
    }
}

fn entry(word: &str, codes: &[&str], rank: i32) -> WordEntry {
    WordEntry::new(word)
        .with_rank(rank)
        .with_code(WordCode::from_single(codes.iter().copied()))
}

fn write_input(dir: &TestDir, key: &str) -> PathBuf {
    let path = dir.file(&format!("{key}.src"));
    std::fs::write(&path, key.as_bytes()).unwrap();
    path
}

fn bindings(importer: &StubImporter, exporter: &StubExporter) -> FormatBindings {
    FormatBindings::new(Arc::new(importer.clone()), Arc::new(exporter.clone()))
}

/// 输出 UTF-16LE + BOM 的词库字节，模拟非 UTF-8 编码的文本格式。
struct Utf16Exporter;

impl FormatExporter for Utf16Exporter {
    fn id(&self) -> &'static str {
        "stub"
    }

    fn export(&self, entries: &[WordEntry], _options: &ExportOptions) -> Result<ExportOutcome> {
        // "中文" 的 UTF-16LE 码元，带 BOM
        Ok(ExportOutcome {
            entry_count: entries.len(),
            bytes: vec![0xFF, 0xFE, 0x2D, 0x4E, 0x87, 0x65],
        })
    }
}

fn base_request(inputs: Vec<PathBuf>) -> ConversionRequest {
    ConversionRequest::new("stub", "stub", inputs)
}

fn collect() -> (Arc<Mutex<Vec<ProgressEvent>>>, Arc<dyn ProgressSink>) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    let sink: Arc<dyn ProgressSink> =
        Arc::new(move |event: ProgressEvent| sink.lock().unwrap().push(event));
    (events, sink)
}

fn stages(events: &Arc<Mutex<Vec<ProgressEvent>>>) -> Vec<PipelineStage> {
    events
        .lock()
        .unwrap()
        .iter()
        .map(|event| event.stage)
        .collect()
}

const ALL_STAGES: [PipelineStage; 8] = [
    PipelineStage::Import,
    PipelineStage::Filter,
    PipelineStage::ChineseConvert,
    PipelineStage::WordRank,
    PipelineStage::CodeGen,
    PipelineStage::Shuangpin,
    PipelineStage::RemoveEmpty,
    PipelineStage::Export,
];

// ---------------------------------------------------------------------------
// 阶段顺序与进度
// ---------------------------------------------------------------------------

#[tokio::test]
async fn stage_order_and_progress_reported() {
    let dir = TestDir::new("stages");
    let a = write_input(&dir, "a");
    let importer = StubImporter::default();
    *importer.data.lock().unwrap() = HashMap::from([(
        "a".to_string(),
        vec![
            entry("中国", &["zhong", "guo"], 0),
            entry("abc", &["a"], 5),
            WordEntry::new("无码").with_rank(3),
        ],
    )]);
    let exporter = StubExporter::default();
    let (events, sink) = collect();

    let mut request = base_request(vec![a]);
    request.output_path = Some(dir.file("out.txt"));
    request.filter_config = Some(FilterConfig {
        ignore_english: true,
        ..FilterConfig::default()
    });
    request.options.chinese_conversion = ChineseConversionMode::SimplifiedToTraditional;
    request.options.shuangpin_scheme = Some("xiaohe".to_string());

    let result = ConversionPipeline::new(bindings(&importer, &exporter))
        .with_rank_generator(RankGenerator::Fixed(100))
        .execute(&request, Some(sink), CancellationToken::new())
        .await
        .unwrap();

    assert_eq!(stages(&events), ALL_STAGES);
    let counts: Vec<usize> = events
        .lock()
        .unwrap()
        .iter()
        .map(|event| event.count)
        .collect();
    assert_eq!(counts, vec![3, 2, 2, 2, 2, 2, 1, 1]);

    assert_eq!(result.imported_count, 3);
    // 参考口径：过滤数 = 导入 3 - 导出 1，含过滤与去空编码阶段丢弃的词条。
    assert_eq!(result.filtered_count, 2);
    assert_eq!(result.exported_count, 1);
    assert!(result.errors.is_empty());
    assert_eq!(result.outputs.len(), 1);

    let expected = ShuangpinConverter::new(Some("xiaohe"), CodeType::Pinyin)
        .unwrap()
        .convert(vec![entry("中国", &["zhong", "guo"], 100)]);
    let calls = exporter.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].len(), 1);
    // 过滤移除英文词条，简繁只改文本，词频固定覆盖，去空编码丢弃无码词条。
    assert_eq!(calls[0][0].word, "中國");
    assert_eq!(calls[0][0].rank, 100);
    assert_eq!(calls[0][0].code, expected[0].code);
}

#[tokio::test]
async fn shuangpin_runs_after_code_generation() {
    let dir = TestDir::new("shuangpin");
    let a = write_input(&dir, "a");
    let original = WordEntry::new("中国").with_rank(9);
    let importer = StubImporter::default();
    *importer.data.lock().unwrap() = HashMap::from([("a".to_string(), vec![original.clone()])]);
    let exporter = StubExporter::default();

    let mut request = base_request(vec![a]);
    request.output_path = Some(dir.file("out.txt"));
    request.options.code_generation.target_code_type = CodeType::Pinyin;
    request.options.shuangpin_scheme = Some("xiaohe".to_string());

    let result = ConversionPipeline::new(bindings(&importer, &exporter))
        .execute(&request, None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(result.exported_count, 1);

    let generated = CodeGenerationService::new(&request.options.code_generation)
        .unwrap()
        .generate_entries(vec![original.clone()]);
    let expected = ShuangpinConverter::new(Some("xiaohe"), CodeType::Pinyin)
        .unwrap()
        .convert(generated);
    let calls = exporter.calls.lock().unwrap();
    assert_eq!(calls[0][0].code, expected[0].code);
    assert_eq!(calls[0][0].word, original.word);
    assert_eq!(calls[0][0].rank, original.rank);
}

#[tokio::test]
async fn entry_stage_service_is_reusable() {
    let options = imewl_core::options::ConversionOptions::default();
    let generator = RankGenerator::Fixed(7);
    let token = CancellationToken::new();
    let service = EntryStageService::new(&options, None, &generator, None, &token);
    let outcome = service.run(vec![entry("甲", &["jia"], 1)]).await.unwrap();
    assert_eq!(outcome.filtered_count, 0);
    assert_eq!(outcome.entries.len(), 1);
    assert_eq!(outcome.entries[0].rank, 7);
}

#[tokio::test]
async fn entry_stage_service_fill_zero_uses_custom_rank() {
    let options = imewl_core::options::ConversionOptions::default();
    let generator = RankGenerator::FillZero(100);
    let token = CancellationToken::new();
    let service = EntryStageService::new(&options, None, &generator, None, &token);
    let outcome = service
        .run(vec![entry("甲", &["jia"], 0), entry("乙", &["yi"], 7)])
        .await
        .unwrap();
    assert_eq!(outcome.entries.len(), 2);
    assert_eq!(outcome.entries[0].rank, 100);
    assert_eq!(outcome.entries[1].rank, 7);
}

#[tokio::test]
async fn progress_sink_accepts_mpsc_sender() {
    let dir = TestDir::new("mpsc");
    let a = write_input(&dir, "a");
    let importer = StubImporter::default();
    *importer.data.lock().unwrap() =
        HashMap::from([("a".to_string(), vec![entry("甲", &["jia"], 1)])]);
    let exporter = StubExporter::default();
    let mut request = base_request(vec![a]);
    request.output_path = Some(dir.file("out.txt"));

    let (tx, mut rx) = tokio::sync::mpsc::channel(32);
    let _ = ConversionPipeline::new(bindings(&importer, &exporter))
        .execute(&request, Some(Arc::new(tx)), CancellationToken::new())
        .await
        .unwrap();
    let mut received = Vec::new();
    while let Ok(event) = rx.try_recv() {
        received.push(event.stage);
    }
    assert_eq!(received, ALL_STAGES);
}

// ---------------------------------------------------------------------------
// 计数统计口径（参考实现）
// ---------------------------------------------------------------------------

/// 模拟只写出部分词条的格式：entry_count 为实际写出的词条数，小于收到的词条数。
struct GroupingExporter;

impl FormatExporter for GroupingExporter {
    fn id(&self) -> &'static str {
        "grouping"
    }

    fn export(&self, _entries: &[WordEntry], _options: &ExportOptions) -> Result<ExportOutcome> {
        Ok(ExportOutcome {
            entry_count: 1,
            bytes: b"grouped\n".to_vec(),
        })
    }
}

#[tokio::test]
async fn counts_follow_exporter_entry_count() {
    let dir = TestDir::new("counts");
    let a = write_input(&dir, "a");
    let importer = StubImporter::default();
    *importer.data.lock().unwrap() = HashMap::from([(
        "a".to_string(),
        vec![
            entry("甲", &["jia"], 1),
            entry("乙", &["yi"], 2),
            WordEntry::new("无码").with_rank(3),
        ],
    )]);

    let mut request = base_request(vec![a]);
    let output = dir.file("out.txt");
    request.output_path = Some(output.clone());
    let result = ConversionPipeline::new(FormatBindings::new(
        Arc::new(importer),
        Arc::new(GroupingExporter),
    ))
    .execute(&request, None, CancellationToken::new())
    .await
    .unwrap();

    assert_eq!(result.imported_count, 3);
    // 参考口径：导出数取导出器返回的 entry_count，不按交给导出器的 2 条词条计。
    assert_eq!(result.exported_count, 1);
    assert_eq!(result.outputs[0].entries, 1);
    // 过滤数在导出后按 导入 3 - 导出 1 重算，含去空编码丢弃与导出格式跳过的词条。
    assert_eq!(result.filtered_count, 2);
    assert_eq!(std::fs::read(&output).unwrap(), b"grouped\n");
}

// ---------------------------------------------------------------------------
// 合并 / 逐文件 / 流
// ---------------------------------------------------------------------------

#[tokio::test]
async fn merged_export_combines_inputs() {
    let dir = TestDir::new("merged");
    let a = write_input(&dir, "a");
    let b = write_input(&dir, "b");
    let importer = StubImporter::default();
    *importer.data.lock().unwrap() = HashMap::from([
        ("a".to_string(), vec![entry("甲", &["jia"], 1)]),
        ("b".to_string(), vec![entry("乙", &["yi"], 2)]),
    ]);
    let exporter = StubExporter::default();
    let mut request = base_request(vec![a, b]);
    let output = dir.file("out.txt");
    request.output_path = Some(output.clone());

    let result = ConversionPipeline::new(bindings(&importer, &exporter))
        .execute(&request, None, CancellationToken::new())
        .await
        .unwrap();

    assert_eq!(result.imported_count, 2);
    assert_eq!(result.filtered_count, 0);
    assert_eq!(result.exported_count, 2);
    assert_eq!(result.outputs.len(), 1);
    assert_eq!(result.outputs[0].path, output.to_string_lossy());
    assert_eq!(result.outputs[0].entries, 2);
    let calls = exporter.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0].iter().map(|e| e.word.as_str()).collect::<Vec<_>>(),
        vec!["甲", "乙"]
    );
    // 合并导出注入首个输入文件名（a.src），与逐文件模式口径一致。
    assert_eq!(
        std::fs::read(&output).unwrap(),
        "#a.src\n甲|jia|1\n乙|yi|2\n".as_bytes()
    );
}

#[tokio::test]
async fn merged_export_keeps_explicit_source_file_name() {
    let dir = TestDir::new("srcname");
    let a = write_input(&dir, "a");
    let importer = StubImporter::default();
    *importer.data.lock().unwrap() =
        HashMap::from([("a".to_string(), vec![entry("甲", &["jia"], 1)])]);
    let exporter = StubExporter::default();
    let mut request = base_request(vec![a]);
    let output = dir.file("out.txt");
    request.output_path = Some(output.clone());
    request.options.export.source_file_name = Some("custom.src".to_string());

    ConversionPipeline::new(bindings(&importer, &exporter))
        .execute(&request, None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(
        std::fs::read(&output).unwrap(),
        "#custom.src\n甲|jia|1\n".as_bytes()
    );
}

#[tokio::test]
async fn per_file_export_creates_directory_and_keeps_stem() {
    let dir = TestDir::new("perfile");
    let alpha = write_input(&dir, "alpha");
    let beta = write_input(&dir, "beta");
    let importer = StubImporter::default();
    *importer.data.lock().unwrap() = HashMap::from([
        ("alpha".to_string(), vec![entry("甲", &["jia"], 1)]),
        ("beta".to_string(), vec![entry("乙", &["yi"], 2)]),
    ]);
    importer.fail.lock().unwrap().insert("beta".to_string());
    let exporter = StubExporter::default();

    let mut request = base_request(vec![alpha, beta]);
    let out_dir = dir.file("nested/out");
    request.output_directory = Some(out_dir.clone());
    request.merge_to_one_file = false;

    let result =
        ConversionPipeline::new(bindings(&importer, &exporter).with_export_extension(".out"))
            .execute(&request, None, CancellationToken::new())
            .await
            .unwrap();

    assert!(out_dir.is_dir(), "输出目录应自动创建");
    assert!(out_dir.join("alpha.out").is_file());
    assert!(!out_dir.join("beta.out").exists());
    assert_eq!(result.exported_count, 1);
    assert_eq!(result.outputs.len(), 1);
    assert_eq!(result.errors.len(), 1);
    assert!(result.errors[0].file.contains("beta"));
    assert_eq!(result.errors[0].message, "无法解析");
    assert_eq!(
        result.errors[0].exception_type.as_deref(),
        Some("ParseError")
    );
    assert_eq!(result.exit_code(), 3);
    assert_eq!(
        std::fs::read(out_dir.join("alpha.out")).unwrap(),
        "#alpha.src\n甲|jia|1\n".as_bytes()
    );
    assert_eq!(exporter.calls.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn stream_and_file_outputs_are_equivalent() {
    let dir = TestDir::new("stream");
    let a = write_input(&dir, "a");
    let b = write_input(&dir, "b");
    let importer = StubImporter::default();
    *importer.data.lock().unwrap() = HashMap::from([
        ("a".to_string(), vec![entry("甲", &["jia"], 30)]),
        ("b".to_string(), vec![entry("乙", &["yi"], 10)]),
    ]);
    let exporter = StubExporter::default();

    let mut file_request = base_request(vec![a, b]);
    let output = dir.file("out.txt");
    file_request.output_path = Some(output.clone());
    file_request.options.export.sort_type = SortType::ByRank;
    let file_result = ConversionPipeline::new(bindings(&importer, &exporter))
        .execute(&file_request, None, CancellationToken::new())
        .await
        .unwrap();

    let mut stream_request = file_request.clone();
    stream_request.stream_output = true;
    let stream_result = ConversionPipeline::new(bindings(&importer, &exporter))
        .execute(&stream_request, None, CancellationToken::new())
        .await
        .unwrap();

    let bytes = std::fs::read(&output).unwrap();
    assert_eq!(bytes, "#a.src\n乙|yi|10\n甲|jia|30\n".as_bytes());
    assert_eq!(stream_result.export_data.as_deref(), Some(bytes.as_slice()));
    assert_eq!(
        stream_result.export_content.as_deref(),
        Some("#a.src\n乙|yi|10\n甲|jia|30\n")
    );
    assert!(stream_result.outputs.is_empty());
    assert_eq!(file_result.imported_count, stream_result.imported_count);
    assert_eq!(file_result.filtered_count, stream_result.filtered_count);
    assert_eq!(file_result.exported_count, stream_result.exported_count);
    assert!(stream_result.errors.is_empty());
}

/// 回归：GUI 预览曾因 execute_stream 只用 from_utf8 而把 UTF-16LE/GB18030
/// 词库误判为二进制，只显示摘要。app 层注入的解码回调应给出预览文本。
#[tokio::test]
async fn stream_output_decodes_non_utf8_bytes_with_injected_decoder() {
    let dir = TestDir::new("stream-decode");
    let a = write_input(&dir, "a");
    let importer = StubImporter::default();
    *importer.data.lock().unwrap() =
        HashMap::from([("a".to_string(), vec![entry("甲", &["jia"], 1)])]);
    let mut request = base_request(vec![a]);
    request.stream_output = true;
    let utf16_bytes = [0xFF, 0xFE, 0x2D, 0x4E, 0x87, 0x65];

    let plain = ConversionPipeline::new(FormatBindings::new(
        Arc::new(importer.clone()),
        Arc::new(Utf16Exporter),
    ))
    .execute(&request, None, CancellationToken::new())
    .await
    .unwrap();
    assert!(plain.export_content.is_none());
    assert_eq!(plain.export_data.as_deref(), Some(utf16_bytes.as_slice()));

    let decoder: Arc<TextDecodeFn> = Arc::new(|bytes: &[u8]| {
        if !bytes.starts_with(&[0xFF, 0xFE]) {
            return None;
        }
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|chunk| u16::from_le_bytes(*chunk))
            .collect();
        String::from_utf16(&units).ok()
    });
    let decoded = ConversionPipeline::new(
        FormatBindings::new(Arc::new(importer.clone()), Arc::new(Utf16Exporter))
            .with_text_decoder(decoder),
    )
    .execute(&request, None, CancellationToken::new())
    .await
    .unwrap();
    assert_eq!(decoded.export_content.as_deref(), Some("中文"));
    assert_eq!(decoded.export_data.as_deref(), Some(utf16_bytes.as_slice()));
}

#[tokio::test]
async fn export_failure_leaves_no_partial_output() {
    let dir = TestDir::new("fail");
    let a = write_input(&dir, "a");
    let importer = StubImporter::default();
    *importer.data.lock().unwrap() =
        HashMap::from([("a".to_string(), vec![entry("甲", &["jia"], 1)])]);
    let exporter = StubExporter::default();
    *exporter.fail.lock().unwrap() = true;

    let mut request = base_request(vec![a]);
    let output = dir.file("out.txt");
    request.output_path = Some(output.clone());
    let result = ConversionPipeline::new(bindings(&importer, &exporter))
        .execute(&request, None, CancellationToken::new())
        .await
        .unwrap();
    assert!(!output.exists());
    assert!(result.export_data.is_none());
    assert!(result.export_content.is_none());
    assert_eq!(result.errors.len(), 1);
    assert_eq!(result.errors[0].message, "导出器故障");
    assert_eq!(result.exit_code(), 2);

    let mut stream_request = request.clone();
    stream_request.stream_output = true;
    let stream_result = ConversionPipeline::new(bindings(&importer, &exporter))
        .execute(&stream_request, None, CancellationToken::new())
        .await
        .unwrap();
    assert!(stream_result.export_data.is_none());
    assert!(stream_result.export_content.is_none());
    assert_eq!(stream_result.errors.len(), 1);
}

// ---------------------------------------------------------------------------
// 输出排序
// ---------------------------------------------------------------------------

#[test]
fn sort_entries_supports_all_strategies() {
    let base = || {
        vec![
            entry("丙", &["bing"], 30),
            entry("甲", &["jia"], 10),
            entry("乙", &["yi"], 20),
        ]
    };
    for (sort_type, descending, expected) in [
        (SortType::Default, false, vec!["丙", "甲", "乙"]),
        (SortType::ByCode, false, vec!["丙", "甲", "乙"]),
        (SortType::ByCode, true, vec!["乙", "甲", "丙"]),
        (SortType::ByWord, false, vec!["丙", "乙", "甲"]),
        (SortType::ByRank, false, vec!["甲", "乙", "丙"]),
        (SortType::ByRank, true, vec!["丙", "乙", "甲"]),
    ] {
        let mut entries = base();
        sort_entries(&mut entries, sort_type, descending);
        assert_eq!(
            entries.iter().map(|e| e.word.as_str()).collect::<Vec<_>>(),
            expected,
            "{sort_type:?} descending={descending}"
        );
    }
}

#[tokio::test]
async fn export_applies_sort_options() {
    let dir = TestDir::new("sorting");
    let a = write_input(&dir, "a");
    let importer = StubImporter::default();
    *importer.data.lock().unwrap() = HashMap::from([(
        "a".to_string(),
        vec![
            entry("丙", &["bing"], 30),
            entry("甲", &["jia"], 10),
            entry("乙", &["yi"], 20),
        ],
    )]);
    let exporter = StubExporter::default();

    let mut request = base_request(vec![a]);
    let output = dir.file("out.txt");
    request.output_path = Some(output.clone());
    request.options.export.sort_type = SortType::ByCode;
    request.options.export.sort_descending = true;
    let _ = ConversionPipeline::new(bindings(&importer, &exporter))
        .execute(&request, None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(
        std::fs::read(&output).unwrap(),
        "#a.src\n乙|yi|20\n甲|jia|10\n丙|bing|30\n".as_bytes()
    );
}

// ---------------------------------------------------------------------------
// 错误累积与部分成功
// ---------------------------------------------------------------------------

#[tokio::test]
async fn all_inputs_fail_returns_failure_result() {
    let dir = TestDir::new("allfail");
    let a = write_input(&dir, "a");
    let b = write_input(&dir, "b");
    let importer = StubImporter::default();
    *importer.fail.lock().unwrap() = HashSet::from(["a".to_string(), "b".to_string()]);
    let exporter = StubExporter::default();
    let mut request = base_request(vec![a, b]);
    request.output_path = Some(dir.file("out.txt"));

    let result = ConversionPipeline::new(bindings(&importer, &exporter))
        .execute(&request, None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(result.imported_count, 0);
    assert_eq!(result.exported_count, 0);
    assert!(result.outputs.is_empty());
    assert_eq!(result.errors.len(), 2);
    assert!(!result.is_success());
    assert_eq!(result.exit_code(), 2);
    assert!(exporter.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn internal_stage_error_propagates() {
    let dir = TestDir::new("stagesfail");
    let a = write_input(&dir, "a");
    let importer = StubImporter::default();
    *importer.data.lock().unwrap() =
        HashMap::from([("a".to_string(), vec![entry("甲", &["jia"], 1)])]);
    let exporter = StubExporter::default();
    let mut request = base_request(vec![a]);
    request.output_path = Some(dir.file("out.txt"));
    request.options.code_generation.target_code_type = CodeType::UserDefine;
    request.options.code_generation.code_file_path =
        Some(dir.file("missing-table.txt").to_string_lossy().into_owned());

    let err = ConversionPipeline::new(bindings(&importer, &exporter))
        .execute(&request, None, CancellationToken::new())
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        CoreError::Io(_) | CoreError::CodeGeneration(_) | CoreError::Internal(_)
    ));
    assert_eq!(err.to_cli_error().code.as_str(), "internal-error");
}

// ---------------------------------------------------------------------------
// 取消
// ---------------------------------------------------------------------------

#[tokio::test]
async fn cancellation_stops_before_export() {
    let dir = TestDir::new("cancel");
    let a = write_input(&dir, "a");
    let importer = StubImporter::default();
    *importer.data.lock().unwrap() =
        HashMap::from([("a".to_string(), vec![entry("甲", &["jia"], 1)])]);
    let exporter = StubExporter::default();
    let mut request = base_request(vec![a]);
    let output = dir.file("out.txt");
    request.output_path = Some(output.clone());

    let token = CancellationToken::new();
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    let cancel_on_filter = token.clone();
    let sink: Arc<dyn ProgressSink> = Arc::new(move |event: ProgressEvent| {
        let stage = event.stage;
        sink.lock().unwrap().push(event);
        if stage == PipelineStage::Filter {
            cancel_on_filter.cancel();
        }
    });

    let err = ConversionPipeline::new(bindings(&importer, &exporter))
        .execute(&request, Some(sink), token)
        .await
        .unwrap_err();
    assert!(matches!(err, CoreError::Cancelled));
    assert_eq!(
        stages(&events),
        vec![PipelineStage::Import, PipelineStage::Filter]
    );
    assert!(!output.exists(), "取消后不得写出新的不完整输出");
    assert!(exporter.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn cancellation_before_start_produces_no_stages() {
    let dir = TestDir::new("cancel0");
    let a = write_input(&dir, "a");
    let importer = StubImporter::default();
    let exporter = StubExporter::default();
    let mut request = base_request(vec![a]);
    request.output_path = Some(dir.file("out.txt"));
    let token = CancellationToken::new();
    token.cancel();
    let (events, sink) = collect();

    let err = ConversionPipeline::new(bindings(&importer, &exporter))
        .execute(&request, Some(sink), token)
        .await
        .unwrap_err();
    assert!(matches!(err, CoreError::Cancelled));
    assert!(stages(&events).is_empty());
    assert!(importer.calls.lock().unwrap().is_empty());
}

// ---------------------------------------------------------------------------
// 目录型格式路由
// ---------------------------------------------------------------------------

#[tokio::test]
async fn directory_format_uses_injected_callbacks() {
    let dir = TestDir::new("directory");
    let input = dir.file("wetype");
    let output = dir.file("wetype-out");
    let importer = StubImporter::default();
    let exporter = StubExporter::default();
    let imported_paths = Arc::new(Mutex::new(Vec::<String>::new()));
    let exported_paths = Arc::new(Mutex::new(Vec::<String>::new()));
    let di = Arc::clone(&imported_paths);
    let de = Arc::clone(&exported_paths);

    let bindings = bindings(&importer, &exporter)
        .with_directory_check(Arc::new(|id: &str| id == "wetype"))
        .with_directory_importer(Arc::new(move |path: &Path, _options: &ImportOptions| {
            di.lock().unwrap().push(path.to_string_lossy().into_owned());
            Ok(ImportOutcome {
                entries: vec![entry("目录词条", &["mu", "lu"], 4)],
            })
        }))
        .with_directory_exporter(Arc::new(
            move |path: &Path, entries: &[WordEntry], _options: &ExportOptions| {
                de.lock().unwrap().push(path.to_string_lossy().into_owned());
                Ok(ExportOutcome {
                    entry_count: entries.len(),
                    bytes: Vec::new(),
                })
            },
        ));

    let mut request = ConversionRequest::new("wetype", "wetype", vec![input.clone()]);
    request.output_path = Some(output.clone());
    let result = ConversionPipeline::new(bindings)
        .execute(&request, None, CancellationToken::new())
        .await
        .unwrap();

    assert_eq!(result.imported_count, 1);
    assert_eq!(result.exported_count, 1);
    assert_eq!(result.outputs.len(), 1);
    assert_eq!(result.outputs[0].path, output.to_string_lossy());
    assert_eq!(
        *imported_paths.lock().unwrap(),
        vec![input.to_string_lossy()]
    );
    assert_eq!(
        *exported_paths.lock().unwrap(),
        vec![output.to_string_lossy()]
    );
    // 目录型格式不走字节流 trait。
    assert!(importer.calls.lock().unwrap().is_empty());
    assert!(exporter.calls.lock().unwrap().is_empty());
    assert!(!output.exists(), "目录型导出由回调负责，不写字节文件");
}

#[tokio::test]
async fn directory_format_rejects_stream_output() {
    let dir = TestDir::new("dirstream");
    let importer = StubImporter::default();
    let exporter = StubExporter::default();
    let bindings = bindings(&importer, &exporter)
        .with_directory_check(Arc::new(|id: &str| id == "wetype"))
        .with_directory_importer(Arc::new(|_path: &Path, _options: &ImportOptions| {
            Ok(ImportOutcome {
                entries: vec![entry("甲", &["jia"], 1)],
            })
        }));
    let mut request = ConversionRequest::new("wetype", "wetype", vec![dir.file("wetype")]);
    request.stream_output = true;

    let err = ConversionPipeline::new(bindings)
        .execute(&request, None, CancellationToken::new())
        .await
        .unwrap_err();
    assert!(matches!(err, CoreError::Cli(_)));
}
