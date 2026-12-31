// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! CLI 输出写入器：人类可读文案与 `--json` 机器可读契约（任务 5.3）。
//!
//! 契约基线是 `tests/golden/` 的任务 1.3 金样：
//! - `--json` 输出 stdout 单个 pretty JSON（2 空格、非 ASCII 不转义、字段顺序固定、
//!   `Option` 为空时省略），末尾一个换行；默认不产生任何进度文本。
//! - 人类可读模式：成功摘要 stdout，错误文案 stderr，legacy 迁移提示 stdout。
//!
//! 进度/详细日志由任务 5.4 负责，本模块不写进度。

use std::io::{self, Stderr, Stdout, Write};

use imewl_core::error::{CliError, ConversionError};
use imewl_core::request::{ConversionResult, OutputInfo};
use imewl_formats::registry::{Direction, FormatMetadata, export_formats, import_formats};
use serde::Serialize;

/// 所有 JSON 输出的 schema 版本。
pub const SCHEMA_VERSION: u32 = 1;
pub const HELP_HINT: &str = "使用 --help 查看帮助信息";
const IMPORT_HEADER: &str = "支持的输入格式：";
const EXPORT_HEADER: &str = "支持的输出格式：";

/// 旧冒号参数迁移提示，逐字节对齐 `tests/golden/cli/legacy-migration.txt`。
pub const LEGACY_MIGRATION_TEXT: &str = r#"错误: 检测到旧的参数格式

旧格式:
  imewlconverter -i:scel input.scel -o:ggpy output.txt

新格式:
  imewlconverter --input-format scel --output-format ggpy --output output.txt input.scel
  或使用短选项:
  imewlconverter -i scel -o ggpy -O output.txt input.scel

常用参数对照:
  -i:<format>  →  --input-format <format>  或  -i <format>
  -o:<format>  →  --output-format <format> 或  -o <format>
  -c:<path>    →  --code-file <path>       或  -c <path>
  -f:<spec>    →  --custom-format <spec>   或  -F <spec>
  -ft:<filter> →  --filter <filter>        或  -f <filter>
  -r:<type>    →  --rank-generator <number|llm>  或  -r <number|llm>
  -ct:<type>   →  --code-type <type>       或  -t <type>
  -os:<os>     →  --target-os <os>
  -mc:<rules>  →  --multi-code <rules>     或  -m <rules>

查看完整帮助:
  imewlconverter --help

详细迁移指南请参阅: MIGRATION.md
"#;

/// 成功对象：`schema` → `ok` → `result`；`result` 字段顺序由 3.1 的 serde 类型固定。
#[derive(Serialize)]
struct SuccessEnvelope<'a> {
    schema: u32,
    ok: bool,
    result: &'a ConversionResult,
}

/// 失败对象：`schema` → `ok` → `error`；`target` 缺失由 `CliError` 自行省略。
#[derive(Serialize)]
struct FailureEnvelope<'a> {
    schema: u32,
    ok: bool,
    error: &'a CliError,
}

/// 格式清单单项，字段顺序 `id`/`name`/`isBinary`/`extension`/`isDirectory`。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FormatEntry {
    id: &'static str,
    name: &'static str,
    is_binary: bool,
    extension: &'static str,
    is_directory: bool,
}

/// 格式清单对象：`schema` → `ok` → `importFormats` → `exportFormats`。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FormatsEnvelope {
    schema: u32,
    ok: bool,
    import_formats: Vec<FormatEntry>,
    export_formats: Vec<FormatEntry>,
}

fn pretty<T: Serialize + ?Sized>(value: &T) -> String {
    let mut text = serde_json::to_string_pretty(value).expect("固定形状的契约对象序列化不会失败");
    text.push('\n');
    text
}

fn format_entry(meta: &FormatMetadata, direction: Direction) -> FormatEntry {
    let info = meta
        .info(direction)
        .expect("方向迭代器保证该方向元数据存在");
    FormatEntry {
        id: meta.id,
        name: meta.name,
        is_binary: info.is_binary,
        extension: info.extension,
        is_directory: meta.is_directory,
    }
}

fn format_lines(
    text: &mut String,
    header: &str,
    formats: impl Iterator<Item = &'static FormatMetadata>,
) {
    text.push_str(header);
    text.push('\n');
    for meta in formats {
        text.push_str(&format!("  {:<15} {}\n", meta.id, meta.name));
    }
}

/// `--json` 成功输出的 `result.outputs` 契约：以 `-O` 原始路径为唯一条目，
/// 目录输出也汇总为一条（总导出数）；`-O` 缺省时为空数组。
pub fn json_outputs(output_path: Option<&str>, exported: usize) -> Vec<OutputInfo> {
    match output_path {
        Some(path) => vec![OutputInfo {
            path: path.to_string(),
            entries: exported,
        }],
        None => Vec::new(),
    }
}

/// `--json` 成功输出（stdout 文本，含末尾换行）。
pub fn json_success(result: &ConversionResult) -> String {
    pretty(&SuccessEnvelope {
        schema: SCHEMA_VERSION,
        ok: true,
        result,
    })
}

/// `--json` 失败输出（stdout 文本，含末尾换行）。
pub fn json_failure(error: &CliError) -> String {
    pretty(&FailureEnvelope {
        schema: SCHEMA_VERSION,
        ok: false,
        error,
    })
}

/// `--list-formats --json` 输出（stdout 文本，含末尾换行）。
pub fn json_formats() -> String {
    pretty(&FormatsEnvelope {
        schema: SCHEMA_VERSION,
        ok: true,
        import_formats: import_formats()
            .map(|meta| format_entry(meta, Direction::Import))
            .collect(),
        export_formats: export_formats()
            .map(|meta| format_entry(meta, Direction::Export))
            .collect(),
    })
}

/// `--list-formats` 人类可读清单，两段标题 + 两空格开头、id 左对齐 15 列的格式行。
pub fn list_formats_text() -> String {
    let mut text = String::new();
    format_lines(&mut text, IMPORT_HEADER, import_formats());
    text.push('\n');
    format_lines(&mut text, EXPORT_HEADER, export_formats());
    text
}

/// 成功摘要「转换完成: 导入 X 条, 过滤 Y 条, 导出 Z 条」。
pub fn success_summary(result: &ConversionResult) -> String {
    format!(
        "转换完成: 导入 {} 条, 过滤 {} 条, 导出 {} 条\n",
        result.imported_count, result.filtered_count, result.exported_count
    )
}

/// 人读错误固定两行：「错误: <消息>」+「使用 --help 查看帮助信息」。
pub fn human_error(error: &CliError) -> String {
    format!("错误: {}\n{HELP_HINT}\n", error.message)
}

/// 人读模式下的逐文件错误文案（部分失败时写 stderr）。
pub fn human_conversion_errors(errors: &[ConversionError]) -> String {
    let mut text = String::new();
    if errors.is_empty() {
        return text;
    }
    for error in errors {
        text.push_str(&format!(
            "错误: 处理 {} 失败: {}\n",
            error.file, error.message
        ));
    }
    text.push_str(HELP_HINT);
    text.push('\n');
    text
}

/// 输出写入器：按 `json` 选择 stdout 上的机器可读 JSON 或人读文案，
/// 错误文案始终走 stderr（`--json` 模式除外，其失败 JSON 走 stdout）。
pub struct OutputWriter<O: Write = Stdout, E: Write = Stderr> {
    stdout: O,
    stderr: E,
    json: bool,
}

impl OutputWriter<Stdout, Stderr> {
    pub fn new(json: bool) -> Self {
        Self::with_writers(json, io::stdout(), io::stderr())
    }
}

impl<O: Write, E: Write> OutputWriter<O, E> {
    pub fn with_writers(json: bool, stdout: O, stderr: E) -> Self {
        Self {
            stdout,
            stderr,
            json,
        }
    }

    pub fn is_json(&self) -> bool {
        self.json
    }

    /// 成功（含部分失败）：JSON 模式 stdout 仅一个 JSON 对象；人读模式 stdout 摘要 +
    /// stderr 逐文件错误。`--json` 默认不输出进度。
    pub fn write_success(&mut self, result: &ConversionResult) -> io::Result<()> {
        if self.json {
            self.stdout.write_all(json_success(result).as_bytes())
        } else {
            self.stdout.write_all(success_summary(result).as_bytes())?;
            self.stderr
                .write_all(human_conversion_errors(&result.errors).as_bytes())
        }
    }

    /// 失败：JSON 模式 stdout 失败对象；人读模式 stderr 两行错误文案。
    pub fn write_error(&mut self, error: &CliError) -> io::Result<()> {
        if self.json {
            self.stdout.write_all(json_failure(error).as_bytes())
        } else {
            self.stderr.write_all(human_error(error).as_bytes())
        }
    }

    /// 格式清单：按 sortOrder 升序；JSON 与人类可读模式顺序一致。
    pub fn write_list_formats(&mut self) -> io::Result<()> {
        if self.json {
            self.stdout.write_all(json_formats().as_bytes())
        } else {
            self.stdout.write_all(list_formats_text().as_bytes())
        }
    }

    /// 旧冒号参数迁移提示（金样为 stdout，stderr 为空）。
    pub fn write_legacy_migration(&mut self) -> io::Result<()> {
        self.stdout.write_all(LEGACY_MIGRATION_TEXT.as_bytes())
    }

    pub fn into_inner(self) -> (O, E) {
        (self.stdout, self.stderr)
    }
}
