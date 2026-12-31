// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! GUI 等价性集成测试（设计 §3/§4）。
//!
//! 用与 shell 集成测试相同的用例与金样，走共享应用层验证 GUI 与 CLI 共用链路：
//! `gui-manifest.json` → argv → `cli::parse_from` → `runner::run_with` →
//! `assembly::convert` → `ConversionPipeline` → 产物逐字节比对金样。
//!
//! 不实例化 Slint 窗口、不依赖 `rfd`、不新增 dev-dependency：GUI 与 CLI 的转换
//! 逻辑本就同源于 `imewl-app`，这里锁住的是「同一批用例经共享层后结果一致」。
//!
//! 适配层显式复刻 shell 框架语义，见 `argv_for_case` / `compare_bytes` 与其单测。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use imewl_app::assembly::convert;
use imewl_app::cli::{self, CliOutcome};
use imewl_app::output::OutputWriter;
use imewl_app::progress::Progress;
use imewl_app::runner;
use serde::Deserialize;

// ---------------------------------------------------------------- manifest

#[derive(Debug, Deserialize)]
struct Manifest {
    #[allow(dead_code)]
    schema: u32,
    cases: Vec<Case>,
}

#[derive(Debug, Deserialize)]
struct Case {
    suite: String,
    name: String,
    #[allow(dead_code)]
    description: String,
    #[allow(dead_code)]
    tags: Vec<String>,
    /// shell 框架用 `timeout <n>s` 做进程级强杀；这里同进程同步执行无法等价复刻，
    /// 仅保留字段以维持 manifest 契约一致，超时由 `cargo test` / CI job 层面兜底。
    #[allow(dead_code)]
    timeout: u64,
    workdir: String,
    input_file: String,
    input_format: String,
    output_format: String,
    expected: String,
    compare_mask: Option<String>,
    format_options: String,
    extra_args: Vec<String>,
    expect_exit: i32,
    #[allow(dead_code)]
    stdout_expected: Option<String>,
    cli_mode: bool,
    mspy_guid_normalize: bool,
}

fn repo_root() -> PathBuf {
    // tests/ 在 crate 根下，crate 根在 <repo>/crates/imewl-gui。
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("无法解析仓库根目录")
}

fn manifest() -> Manifest {
    let path = repo_root().join("tests/integration/gui-manifest.json");
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("读取 manifest 失败: {} ({err})", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|err| panic!("解析 manifest 失败: {err}"))
}

// ---------------------------------------------------------------- 临时目录

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let name = format!(
            "imewl-gui-equivalence-{}-{stamp}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).expect("创建临时目录失败");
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

// ---------------------------------------------------------------- 适配层：argv

/// 复刻 `run-tests.sh:236-238`：`<input 主干>-to-<output_format>.txt`，
/// 与格式真实扩展名无关，一律 `.txt`。
fn output_basename(case: &Case) -> String {
    let stem = Path::new(&case.input_file)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!("{stem}-to-{}.txt", case.output_format)
}

/// manifest 的 `input_file` / `expected` / `compare_mask` 是相对仓库根；
/// shell 运行器 cd 到 `tests/integration` 后使用解析器给出的绝对路径（无歧义）。
/// 这里同样 cd 到 workdir（为了 `extra_args` 里 `-c:` 的相对路径）：
/// workdir 内的路径转成相对 workdir，其余（如 `data/fixtures/` 真实样本）用绝对路径。
fn path_for_workdir(root: &Path, case: &Case, repo_relative: &str) -> String {
    let absolute = root.join(repo_relative);
    let workdir = root.join(&case.workdir);
    match absolute.strip_prefix(&workdir) {
        Ok(relative) => relative.to_string_lossy().into_owned(),
        Err(_) => absolute.to_string_lossy().into_owned(),
    }
}

/// 复刻 `test-helpers.sh:152-166` 与 `run-tests.sh:248-263` 的参数构造顺序：
/// `-i/-o/-O` → `-F <format_options>` → `extra_args` → 输入文件（末尾）。
/// `extra_args` 含 `-f:` 时清空 `format_opts`（`run-tests.sh:254-256`）。
fn argv_for_case(case: &Case, root: &Path, output_path: &Path) -> Vec<String> {
    assert!(!case.cli_mode, "manifest 不应含 cli_mode 用例");
    let mut argv = vec![
        "imewlconverter".to_string(),
        "-i".to_string(),
        case.input_format.clone(),
        "-o".to_string(),
        case.output_format.clone(),
        "-O".to_string(),
        output_path.to_string_lossy().into_owned(),
    ];

    let format_opts = if case.extra_args.iter().any(|a| a.contains("-f:")) {
        String::new()
    } else {
        case.format_options.clone()
    };
    if !format_opts.is_empty() {
        argv.push("-F".to_string());
        argv.push(format_opts);
    }
    argv.extend(case.extra_args.iter().cloned());
    argv.push(path_for_workdir(root, case, &case.input_file));
    argv
}

// ---------------------------------------------------------------- 适配层：比较

/// 复刻 `test-helpers.sh:286-310`：掩码文件每行一个十进制字节偏移，
/// 越界偏移跳过，两侧对应字节统一清零后再比较。
fn apply_mask(data: &mut [u8], mask: &str) {
    for line in mask.lines().filter(|l| !l.trim().is_empty()) {
        let offset: usize = line
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("无效的掩码偏移: {line:?}"));
        if offset < data.len() {
            data[offset] = 0;
        }
    }
}

/// 复刻 `test-helpers.sh:256-259`：`mspy` 随机 GUID 归一化为 `{FIXED-GUID}`。
/// 用逐行字符串替换而非正则（金样是 UTF-8 XML 文本）。
fn normalize_mspy_guid(data: &[u8]) -> Vec<u8> {
    const OPEN: &str = "<ns1:DictionaryGUID>{";
    const CLOSE: &str = "}</ns1:DictionaryGUID>";
    let text = String::from_utf8_lossy(data);
    let replaced = text
        .lines()
        .map(|line| {
            let Some(start) = line.find(OPEN) else {
                return line.to_string();
            };
            let Some(end_rel) = line[start..].find(CLOSE) else {
                return line.to_string();
            };
            let end = start + end_rel + CLOSE.len();
            format!(
                "{}<ns1:DictionaryGUID>{{FIXED-GUID}}</ns1:DictionaryGUID>{}",
                &line[..start],
                &line[end..]
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    replaced.into_bytes()
}

/// 复刻 `run-tests.sh:384-399` 的优先级：compare_mask > mspy GUID 归一化 > 逐字节。
fn compare_bytes(case: &Case, root: &Path, actual: &[u8]) -> Result<(), String> {
    // shell 运行器在 expected 为空时跳过产物比对（run-tests.sh:230 的存在性检查）。
    if case.expected.is_empty() {
        return Ok(());
    }
    let expected_path = root.join(&case.expected);
    let expected = fs::read(&expected_path)
        .unwrap_or_else(|err| panic!("读取金样失败: {} ({err})", expected_path.display()));

    if let Some(mask_rel) = &case.compare_mask {
        let mask = fs::read_to_string(root.join(mask_rel))
            .unwrap_or_else(|err| panic!("读取掩码失败: {mask_rel} ({err})"));
        let mut e = expected.clone();
        let mut a = actual.to_vec();
        apply_mask(&mut e, &mask);
        apply_mask(&mut a, &mask);
        return eq_or_diff(&e, &a, "字节掩码归一化后");
    }
    if case.mspy_guid_normalize {
        return eq_or_diff(
            &normalize_mspy_guid(&expected),
            &normalize_mspy_guid(actual),
            "GUID 归一化后",
        );
    }
    eq_or_diff(&expected, actual, "逐字节")
}

/// 复刻 shell 框架 `diff -u -w --strip-trailing-cr`
/// （`test-helpers.sh:59-62,211-217`）：行尾忽略 CR、忽略所有 ASCII 空白差异。
fn normalize_for_diff(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        if data[i] == b'\r' && data.get(i + 1) == Some(&b'\n') {
            out.push(b'\n');
            i += 2;
        } else if matches!(data[i], b' ' | b'\t' | b'\r') {
            i += 1;
        } else {
            out.push(data[i]);
            i += 1;
        }
    }
    out
}

fn eq_or_diff(expected: &[u8], actual: &[u8], label: &str) -> Result<(), String> {
    let (e, a) = (normalize_for_diff(expected), normalize_for_diff(actual));
    if e == a {
        return Ok(());
    }
    let first_diff = e
        .iter()
        .zip(a.iter())
        .position(|(x, y)| x != y)
        .unwrap_or(e.len().min(a.len()));
    Err(format!(
        "{label}不一致：预期 {e_len} 字节 / 实际 {a_len} 字节，首个差异偏移 {first_diff}",
        e_len = e.len(),
        a_len = a.len()
    ))
}

// ---------------------------------------------------------------- 单条用例执行

fn run_case(case: &Case, root: &Path) -> Result<(), String> {
    let workdir = root.join(&case.workdir);
    assert!(workdir.is_dir(), "workdir 不存在: {}", workdir.display());
    // 相对路径（input_file / extra_args 里的 -c:）以 tests/integration 为基准，
    // 与 run-tests.sh:495 的 cd 一致。
    std::env::set_current_dir(&workdir)
        .unwrap_or_else(|err| panic!("切换 cwd 失败: {} ({err})", workdir.display()));

    let tmp = TestDir::new();
    let output_path = tmp.join(&output_basename(case));
    let argv = argv_for_case(case, root, &output_path);
    let outcome: CliOutcome = cli::parse_from(argv.iter().map(String::as_str));

    let writer = OutputWriter::with_writers(false, Vec::<u8>::new(), Vec::<u8>::new());
    let mut progress = Progress::for_stderr(false, false).boxed();
    let (code, writer) = runner::run_with(outcome, writer, &mut progress, false, convert);
    let (stdout, stderr) = writer.into_inner();
    let context = format!(
        "argv={argv:?}, exit={code}, stdout={:?}, stderr={:?}",
        String::from_utf8_lossy(&stdout),
        String::from_utf8_lossy(&stderr)
    );

    if code != case.expect_exit {
        return Err(format!(
            "退出码不符：期望 {} / 实际 {code}（{context}）",
            case.expect_exit
        ));
    }
    if case.expect_exit != 0 {
        return Ok(());
    }
    let actual = fs::read(&output_path)
        .map_err(|err| format!("产物不存在: {} ({err})；{context}", output_path.display()))?;
    compare_bytes(case, root, &actual).map_err(|err| format!("{err}；{context}"))
}

// ---------------------------------------------------------------- 主测试

#[test]
fn gui_equivalence_cases_match_cli_goldens() {
    let root = repo_root();
    let manifest = manifest();
    assert_eq!(
        manifest.cases.len(),
        187,
        "manifest 用例数变化时需同步更新预期值"
    );

    let mut failures = Vec::new();
    for case in &manifest.cases {
        match run_case(case, &root) {
            Ok(()) => println!("PASS [{}] {}", case.suite, case.name),
            Err(err) => {
                println!("FAIL [{}] {} — {err}", case.suite, case.name);
                failures.push(format!("[{}] {}: {err}", case.suite, case.name));
            }
        }
    }
    println!(
        "总计 {} 条：通过 {} / 失败 {}",
        manifest.cases.len(),
        manifest.cases.len() - failures.len(),
        failures.len()
    );
    assert!(
        failures.is_empty(),
        "以下用例未通过：\n{}",
        failures.join("\n")
    );
}

// ---------------------------------------------------------------- 适配层单测

#[test]
fn argv_order_matches_shell_runner() {
    let case = Case {
        suite: "7-options".into(),
        name: "probe".into(),
        description: String::new(),
        tags: vec![],
        timeout: 30,
        workdir: "tests/integration".into(),
        input_file: "tests/integration/test-cases/7-options/source/canon.csv".into(),
        input_format: "self".into(),
        output_format: "sgpy".into(),
        expected: "x.expected".into(),
        compare_mask: None,
        format_options: "213 ,nyyy".into(),
        extra_args: vec!["--shuangpin".into(), "xiaohe".into()],
        expect_exit: 0,
        stdout_expected: None,
        cli_mode: false,
        mspy_guid_normalize: false,
    };
    let argv = argv_for_case(&case, &repo_root(), Path::new("/tmp/out.txt"));
    // Windows 下 Path 组件拼接产生 `\`，统一归一化为 `/` 后比较参数顺序与内容
    let normalized: Vec<String> = argv.iter().map(|s| s.replace('\\', "/")).collect();
    assert_eq!(
        normalized,
        [
            "imewlconverter",
            "-i",
            "self",
            "-o",
            "sgpy",
            "-O",
            "/tmp/out.txt",
            "-F",
            "213 ,nyyy",
            "--shuangpin",
            "xiaohe",
            "test-cases/7-options/source/canon.csv"
        ]
    );
    assert_eq!(output_basename(&case), "canon-to-sgpy.txt");
}

#[test]
fn filter_extra_arg_clears_format_options() {
    let mut case = Case {
        suite: "3-advanced".into(),
        name: "probe".into(),
        description: String::new(),
        tags: vec![],
        timeout: 30,
        workdir: "tests/integration".into(),
        input_file: "tests/integration/test-cases/3-advanced/source/mock-data.csv".into(),
        input_format: "self".into(),
        output_format: "self".into(),
        expected: "x.expected".into(),
        compare_mask: None,
        format_options: "213 ,nyyy".into(),
        extra_args: vec!["-f".into(), "len:2-10".into()],
        expect_exit: 0,
        stdout_expected: None,
        cli_mode: false,
        mspy_guid_normalize: false,
    };
    // shell 判断的是 `-f:` 子串（旧冒号参数形式）。
    case.extra_args = vec!["-f:len:2-10".into()];
    let argv = argv_for_case(&case, &repo_root(), Path::new("/tmp/out.txt"));
    assert!(!argv.contains(&"-F".to_string()), "-f: 时不应再传 -F");
    assert_eq!(
        argv.last().unwrap().replace('\\', "/"),
        "test-cases/3-advanced/source/mock-data.csv"
    );
}

#[test]
fn mask_zeroes_offsets_and_skips_out_of_range() {
    let mut data = vec![1u8, 2, 3, 4];
    apply_mask(&mut data, "0\n2\n99\n");
    assert_eq!(data, vec![0, 2, 0, 4]);
}

#[test]
fn masked_compare_ignores_masked_bytes_only() {
    let mask = "0\n";
    let (mut e, mut a) = (vec![9u8, 2, 3], vec![1u8, 2, 3]);
    apply_mask(&mut e, mask);
    apply_mask(&mut a, mask);
    assert_eq!(e, a);
    // 未掩码的字节仍有差异时必须检出。
    apply_mask(&mut a, "");
    assert!(eq_or_diff(&[9, 2, 3], &a, "掩码遗漏").is_err());
}

#[test]
fn diff_normalization_ignores_cr_and_whitespace() {
    assert_eq!(normalize_for_diff(b"a\r\nb\r\n"), b"a\nb\n".to_vec());
    // -w 忽略空白数量差异（I-bing 金样里 hello 后的尾随空格）。
    assert!(eq_or_diff(b"hello    ,1", b"hello,1", "-w").is_ok());
    assert!(eq_or_diff(b"a\r\n", b"a\n", "CRLF").is_ok());
    // 非空白内容差异仍然检出。
    assert!(eq_or_diff(b"abc", b"abd", "内容").is_err());
}

#[test]
fn mspy_guid_normalization_replaces_random_guid() {
    let sample = b"<a>\n<ns1:DictionaryGUID>{ABC-123}</ns1:DictionaryGUID>\n<b>\n";
    let normalized = normalize_mspy_guid(sample);
    assert_eq!(
        String::from_utf8(normalized).unwrap(),
        "<a>\n<ns1:DictionaryGUID>{FIXED-GUID}</ns1:DictionaryGUID>\n<b>"
    );
    // 无关行保持原样。
    assert_eq!(normalize_mspy_guid(b"plain\n"), b"plain".to_vec());
}
