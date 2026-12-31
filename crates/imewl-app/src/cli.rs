// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! CLI 参数定义、解析与校验（任务 5.2）。
//!
//! 用 `clap` 定义完整参数集合，`try_get_matches_from` 关闭 clap 的自动退出；
//! 解析结果统一收敛为 [`CliOutcome`]，由二进制入口负责输出与退出码。
//! 输出写入器（人读/JSON/格式清单）与参数映射属于其他任务，本模块只做解析与契约校验。

use std::ffi::{OsStr, OsString};

use clap::{ArgAction, ColorChoice, Command, CommandFactory, FromArgMatches, Parser};
use imewl_core::error::{CliError, ErrorCode, ExitCodes};

/// 旧冒号参数前缀（`-i:scel` 等），完整对照表见 `docs/MIGRATION.md`。
const LEGACY_PREFIXES: &[&str] = &[
    "-i:", "-o:", "-c:", "-f:", "-ft:", "-r:", "-ct:", "-os:", "-mc:", "-ld2:",
];

/// 旧格式迁移提示，逐字节取自任务 1.3 的契约金样（stdout，退出码 1）。
pub const LEGACY_MIGRATION_PROMPT: &str =
    include_str!("../../../tests/golden/cli/legacy-migration.txt");

/// `--help` 输出金样（参考 CLI 文本 + 本项目追加的许可证/版权页脚）。
const HELP_TEXT: &str = include_str!("../../../tests/golden/cli/help.txt");

const ABOUT: &str =
    "IME WL Converter - 深蓝词库转换\n跨平台的输入法词库转换工具，支持 50+ 种输入法格式";

/// CLI 与 GUI 共用的许可证告示组成行（GPLNC-1.0 法律告示）。
pub const LICENSE_NAME: &str = "GPLNC-1.0 (PerryLink edition, revised 2026-12-21)";
/// 项目版权行，见 LICENSE/NOTICE/README 与源文件头。
pub const COPYRIGHT_LINE: &str = "Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)";
/// 免责声明与 LICENSE/NOTICE/第三方声明位置。
pub const NO_WARRANTY_LINE: &str =
    "NO WARRANTY. See LICENSE, NOTICE and THIRD_PARTY_NOTICES.md in the distribution/repository.";

/// 完整参数集合；所有值保持原始字符串，参数映射由 `ConversionRequestFactory` 负责。
#[derive(Debug, Clone, PartialEq, Eq, Parser)]
#[command(
    name = "imewlconverter",
    about = ABOUT,
    disable_help_flag = true,
    disable_version_flag = true
)]
pub struct CliArgs {
    /// 输入词库格式代码。
    #[arg(
        short = 'i',
        long,
        value_name = "input-format",
        help = "输入词库格式代码 (例如: scel, ggpy, qqpy, rime, bdpy)"
    )]
    pub input_format: Option<String>,
    /// 输出词库格式代码。
    #[arg(
        short = 'o',
        long,
        value_name = "output-format",
        help = "输出词库格式代码 (例如: ggpy, rime, self, qqpy)"
    )]
    pub output_format: Option<String>,
    /// 输出文件或目录路径。
    #[arg(
        short = 'O',
        long,
        value_name = "output",
        help = "输出文件路径或目录路径（目录路径以 / 结尾）"
    )]
    pub output: Option<String>,
    /// 过滤条件 DSL。
    #[arg(
        short = 'f',
        long,
        value_name = "filter",
        help = "过滤条件 (例如: \"len:1-100|rm:eng|rm:num\")"
    )]
    pub filter: Option<String>,
    /// Deduplication key. Require '=' so a bare flag never consumes an input path.
    #[arg(
        long,
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "auto",
        value_name = "mode",
        help = "导出前按词语 word 或词语和编码 word-code 去重，保留最高词频"
    )]
    pub dedup: Option<String>,
    /// Sort key and direction.
    #[arg(
        long,
        value_name = "key[:asc|desc]",
        help = "按词语 word、编码 code 或词频 rank 排序，默认升序"
    )]
    pub sort: Option<String>,
    /// `self` 自定义格式配置。
    #[arg(
        short = 'F',
        long,
        value_name = "custom-format",
        help = "自定义格式配置 (用于 self 格式)"
    )]
    pub custom_format: Option<String>,
    /// 编码类型。
    #[arg(
        short = 't',
        long,
        value_name = "code-type",
        help = "编码类型 (pinyin=拼音, wubi=五笔, zhengma=郑码, cangjie=仓颉, zhuyin=注音, userdefine=自定义)"
    )]
    pub code_type: Option<String>,
    /// 自定义编码映射表路径。
    #[arg(
        short = 'c',
        long,
        value_name = "code-file",
        help = "自定义编码映射表文件路径（Tab分隔，格式：汉字\\t编码）"
    )]
    pub code_file: Option<String>,
    /// 多字词编码规则。
    #[arg(
        short = 'm',
        long,
        value_name = "multi-code",
        help = "多字词编码规则（逗号分隔）"
    )]
    pub multi_code: Option<String>,
    /// 词频生成器。
    #[arg(
        short = 'r',
        long,
        value_name = "rank-generator",
        help = "词频生成器：固定词频数字（强制覆盖所有词条）或 llm（LLM 生成词频）"
    )]
    pub rank_generator: Option<String>,
    /// LLM API 端点。
    #[arg(
        long,
        value_name = "llm-endpoint",
        help = "LLM API 端点（配合 -r llm 使用；默认补全 /v1/chat/completions 后缀）"
    )]
    pub llm_endpoint: Option<String>,
    /// LLM API Key。
    #[arg(
        long,
        value_name = "llm-key",
        help = "LLM API Key（也可通过环境变量 IMEWL_LLM_KEY 提供）"
    )]
    pub llm_key: Option<String>,
    /// LLM 模型名称。
    #[arg(
        long,
        value_name = "llm-model",
        help = "LLM 模型名称（配合 -r llm 使用，默认 gpt-3.5-turbo）"
    )]
    pub llm_model: Option<String>,
    /// 双拼方案。
    #[arg(
        long,
        value_name = "shuangpin",
        help = "双拼方案（在编码生成之后把全拼替换为双拼码）"
    )]
    pub shuangpin: Option<String>,
    /// 导出词库编号。
    #[arg(
        long,
        value_name = "dict-id",
        help = "导出词库编号（scel 内嵌文件ID，最多6字符，默认随机生成）"
    )]
    pub dict_id: Option<String>,
    /// 导出词库名称。
    #[arg(
        long,
        value_name = "dict-name",
        help = "导出词库名称（scel 内嵌元数据，默认: 深蓝词库转换）"
    )]
    pub dict_name: Option<String>,
    /// 导出词库类别。
    #[arg(
        long,
        value_name = "dict-category",
        help = "导出词库类别（scel 内嵌元数据，默认: 自定义）"
    )]
    pub dict_category: Option<String>,
    /// 导出词库描述。
    #[arg(
        long,
        value_name = "dict-description",
        help = "导出词库描述（scel 内嵌元数据）"
    )]
    pub dict_description: Option<String>,
    /// 微信输入法写入模式。
    #[arg(
        long,
        value_name = "wetype-mode",
        help = "微信输入法写入模式：merge（默认）/ replace"
    )]
    pub wetype_mode: Option<String>,
    /// 允许结束输入法进程。
    #[arg(long, action = ArgAction::SetTrue, help = "写入微信输入法词库前允许自动结束正在运行的输入法进程")]
    pub kill_ime: bool,
    /// 显示格式清单（人类/JSON 双模式由输出写入器实现）。
    #[arg(long, action = ArgAction::SetTrue, help = "显示所有支持的输入法格式列表")]
    pub list_formats: bool,
    /// 机器可读 JSON 输出。
    #[arg(long, action = ArgAction::SetTrue, help = "以 JSON 格式输出结果（机器可读）")]
    pub json: bool,
    /// 详细日志。
    #[arg(long, action = ArgAction::SetTrue, help = "输出详细日志（--json 模式下同时显示进度）")]
    pub verbose: bool,
    /// 显示版本。
    #[arg(long, short = 'v', action = ArgAction::SetTrue, help = "Show version information")]
    pub version: bool,
    /// 显示帮助。
    #[arg(long, short = 'h', visible_short_alias = '?', action = ArgAction::SetTrue, help = "Show help and usage information")]
    pub help: bool,
    /// 输入词库文件（ZeroOrMore，允许与选项交错）。
    #[arg(value_name = "input-files", num_args = 0.., help = "输入词库文件路径（支持多个文件和通配符）")]
    pub input_files: Vec<String>,
}

/// 解析结果：二进制入口按变体输出并取退出码，无需 clap 自动退出。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliOutcome {
    /// `--help`/`-h`/`-?`：打印到 stdout，退出码 0。
    Help(String),
    /// `--version`/`-v`：打印到 stdout，退出码 0。
    Version(String),
    /// 检测到旧冒号参数：打印迁移提示到 stdout，退出码 1。
    LegacyMigration(String),
    /// 用法/参数错误：交给输出写入器，退出码由 `CliError` 决定（解析失败固定 1）。
    Error(CliError),
    /// 解析成功：交给参数映射与转换管道；`list_formats`/`json`/`verbose` 均在 `CliArgs` 中。
    Run(Box<CliArgs>),
}

impl CliOutcome {
    /// 解析阶段的退出码；`Run` 的退出码由后续转换层决定，此处返回 0。
    pub fn exit_code(&self) -> i32 {
        match self {
            CliOutcome::Help(_) | CliOutcome::Version(_) | CliOutcome::Run(_) => ExitCodes::SUCCESS,
            CliOutcome::LegacyMigration(_) => ExitCodes::USAGE_ERROR,
            CliOutcome::Error(err) => err.exit_code(),
        }
    }
}

/// 解析 `std::env::args_os()`；不退出进程、不打印。
pub fn parse() -> CliOutcome {
    parse_from(std::env::args_os())
}

/// 解析任意参数迭代器（首项为程序名），供二进制入口与契约测试共用。
pub fn parse_from<I, T>(args: I) -> CliOutcome
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let argv: Vec<OsString> = args.into_iter().map(Into::into).collect();
    parse_argv(&argv)
}

/// 解析前扫描旧冒号参数（跳过程序名）。
pub fn detect_legacy_args<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    args.into_iter().skip(1).any(|arg| {
        let text = arg.as_ref().to_string_lossy();
        LEGACY_PREFIXES
            .iter()
            .any(|prefix| text.starts_with(prefix))
    })
}

/// `--version` 输出：首行版本号（值由 build.rs 注入，非金样值），后接 GPLNC-1.0 法律告示。
pub fn version_text() -> String {
    format!(
        "{}\n{}\n{}\n{}",
        imewl_core::VERSION,
        LICENSE_NAME,
        COPYRIGHT_LINE,
        NO_WARRANTY_LINE
    )
}

/// `--help` 输出：与参考 CLI 的契约金样逐字节一致。
pub fn help_text() -> String {
    HELP_TEXT.to_string()
}

fn command() -> Command {
    CliArgs::command()
        .color(ColorChoice::Never)
        .version(imewl_core::VERSION)
}

fn parse_argv(argv: &[OsString]) -> CliOutcome {
    if detect_legacy_args(argv) {
        return CliOutcome::LegacyMigration(LEGACY_MIGRATION_PROMPT.to_string());
    }

    let command = command();
    let matches = match command.try_get_matches_from(argv.iter().cloned()) {
        Ok(matches) => matches,
        Err(err) => {
            return match err.kind() {
                clap::error::ErrorKind::DisplayHelp => CliOutcome::Help(help_text()),
                clap::error::ErrorKind::DisplayVersion => CliOutcome::Version(version_text()),
                _ => CliOutcome::Error(clap_error(err)),
            };
        }
    };
    let args = match CliArgs::from_arg_matches(&matches) {
        Ok(args) => args,
        Err(err) => return CliOutcome::Error(clap_error(err)),
    };

    if args.version {
        return CliOutcome::Version(version_text());
    }
    if args.help {
        return CliOutcome::Help(help_text());
    }
    // `--list-formats` 与 `--json` 组合可解析，清单输出由 5.3/5.4 的写入器消费。
    if !args.list_formats && args.input_format.is_none() {
        return CliOutcome::Error(CliError::with_target(
            ErrorCode::MissingOption,
            "--input-format",
            "缺少必填选项 --input-format",
        ));
    }
    CliOutcome::Run(Box::new(args))
}

/// clap 解析失败 → 可读错误、退出码 1（不沿用 clap 的默认退出码 2）。
fn clap_error(err: clap::Error) -> CliError {
    let rendered = err.to_string();
    let detail = rendered
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("参数解析失败")
        .trim_start_matches("error: ")
        .trim();
    CliError::new(ErrorCode::MissingOption, format!("无效的参数: {detail}"))
}
