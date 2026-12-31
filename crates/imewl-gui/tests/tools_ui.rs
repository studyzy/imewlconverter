// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 任务 6.5 拆分/合并工具与微信输入法写入流程状态模型单元测试。
//! `lib.rs` 接线完成前用 `#[path]` 直接包含源码；本机无显示环境，不实例化窗口。
//! 所有 IO 落在隔离临时目录，绝不写真实输入法数据目录。

#![allow(dead_code)]

#[path = "../src/tools_ui.rs"]
mod tools_ui;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use imewl_app::split_merge::{MergeError, SplitError, SplitMode};
use imewl_core::model::ExistingDataMode;
use imewl_core::options::ExportOptions;
use tools_ui::{
    LOCK_CONFLICT_HINT, MISSING_DIR_PREFIX, MergeToolState, SPLIT_KIND_LABELS, STOP_CONFIRM_PROMPT,
    SplitKind, SplitToolState, WETYPE_WRITTEN_NOTICE, WeTypeBackend, WeTypeFlow, WeTypePhase,
    WeTypeWriteOutcome, backup_notice, completion_dialog_text, gui_write_lock_resolver,
    lock_conflict_message, missing_data_dir_status, wetype_success_status,
};

struct TestDir(PathBuf);

impl TestDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let name = format!(
            "imewl-gui-tools-ui-{tag}-{}-{stamp}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).expect("创建测试临时目录");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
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

// ---------------------------------------------------------------- 拆分/合并参数映射

#[test]
fn split_kind_maps_to_shared_split_mode() {
    let mut state = SplitToolState::new();
    state.value = 3;
    assert_eq!(SPLIT_KIND_LABELS.len(), 3);
    assert_eq!(state.mode(), SplitMode::ByLine(3));
    state.kind = SplitKind::BySize;
    assert_eq!(state.mode(), SplitMode::BySize(3));
    state.kind = SplitKind::ByLength;
    assert_eq!(state.mode(), SplitMode::ByLength(3));
}

#[test]
fn split_by_line_delegates_to_shared_service_with_naming_and_encoding() {
    let dir = TestDir::new("split-line");
    let source = dir.join("词库.txt");
    let content = (1..=10)
        .map(|i| format!("code{i}\t词条{i}\n"))
        .collect::<String>();
    fs::write(&source, format!("\u{FEFF}{content}")).unwrap(); // UTF-8 BOM

    let mut state = SplitToolState::new();
    state.select_source(source.clone());
    state.kind = SplitKind::ByLine;
    state.value = 3;

    let result = state.run().expect("10 行按 3 行拆分应成功");
    assert_eq!(result.shards.len(), 4);
    assert_eq!(result.line_counts, vec![3, 3, 3, 1]);
    assert_eq!(state.shards, result.shards);
    assert!(state.status.contains("拆分完成，生成 4 个分片"));
    for (index, shard) in result.shards.iter().enumerate() {
        assert_eq!(
            shard.file_name().unwrap().to_string_lossy(),
            format!("词库{:02}.txt", index + 1)
        );
        assert_eq!(shard.parent(), Some(dir.path()));
    }
    // 编码与 BOM 沿用源文件。
    assert!(
        fs::read(&result.shards[0])
            .unwrap()
            .starts_with(&[0xEF, 0xBB, 0xBF])
    );
    let joined: String = result
        .shards
        .iter()
        .map(|path| String::from_utf8(fs::read(path).unwrap()[3..].to_vec()).unwrap())
        .collect();
    assert_eq!(joined, content);
}

#[test]
fn split_empty_and_single_line_report_readable_errors() {
    let dir = TestDir::new("split-errors");
    let empty = dir.join("empty.txt");
    fs::write(&empty, "").unwrap();
    let mut state = SplitToolState::new();
    state.select_source(empty);
    assert!(matches!(state.run(), Err(SplitError::EmptyFile)));
    assert_eq!(state.status, "文件内容为空，无需分割");
    assert!(state.shards.is_empty());

    let single = dir.join("single.txt");
    fs::write(&single, "only one line\n").unwrap();
    state.select_source(single);
    assert!(matches!(state.run(), Err(SplitError::SingleLine)));
    assert_eq!(state.status, "文件只有 1 行，无需分割");
}

#[test]
fn split_without_source_reports_status() {
    let mut state = SplitToolState::new();
    assert!(matches!(
        state.run(),
        Err(SplitError::InvalidParameter("文件名"))
    ));
    assert_eq!(state.status, "请先选择要拆分的词库文件");
}

#[test]
fn merge_parameters_map_to_shared_service_with_dedup_and_unicode_crlf() {
    let dir = TestDir::new("merge");
    let main = dir.join("main.txt");
    let extra = dir.join("extra.txt");
    let output = dir.join("merged.txt");
    fs::write(&main, "abc\t中国\nxyz\tabc\nabc\t中华\n# 注释行\n").unwrap();
    fs::write(&extra, "abc\t中国\ndef\t测试\n").unwrap();

    let mut state = MergeToolState::new();
    state.select_main(main.clone());
    state.add_additional(vec![extra.clone()]);
    state.select_output(output.clone());
    state.sort_by_code = true;

    let result = state.run().expect("合并应成功");
    assert_eq!(result.output, output);
    assert_eq!(result.entry_count, 4); // 按 (编码, 词条) 去重
    assert_eq!(state.entry_count, 4);
    assert!(state.status.contains("合并完成，共 4 条词条"));

    let bytes = fs::read(&output).unwrap();
    assert_eq!(
        &bytes[..2],
        &[0xFF, 0xFE],
        "输出为 UTF-16LE + BOM 的 Unicode"
    );
    let text = String::from_utf16(
        &bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|unit| u16::from_le_bytes(*unit))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    assert!(text.contains("\r\n"), "输出使用 CRLF 行尾");
    assert_eq!(
        text, "abc\t中华\r\nabc\t中国\r\ndef\t测试\r\nxyz\tabc\r\n",
        "sort_by_code 时按编码再按词条排序"
    );
}

#[test]
fn merge_without_paths_reports_readable_status() {
    let mut state = MergeToolState::new();
    assert!(matches!(state.run(), Err(MergeError::Io(_))));
    assert_eq!(state.status, "请选择主词库与合并输出文件");
}

// ---------------------------------------------------------------- 微信输入法流程

struct FakeBackend {
    root: PathBuf,
    resolve_error: Option<String>,
    export_error: Option<String>,
    lock_conflict_once: bool,
    did_lock_conflict: AtomicBool,
    exported: usize,
    backup: Option<PathBuf>,
    prompts: Arc<Mutex<Vec<String>>>,
    options_seen: Arc<Mutex<Vec<ExportOptions>>>,
}

impl FakeBackend {
    fn new(root: PathBuf) -> Self {
        Self {
            root,
            resolve_error: None,
            export_error: None,
            lock_conflict_once: false,
            did_lock_conflict: AtomicBool::new(false),
            exported: 12,
            backup: None,
            prompts: Arc::new(Mutex::new(Vec::new())),
            options_seen: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl WeTypeBackend for FakeBackend {
    fn default_root(&self) -> PathBuf {
        self.root.clone()
    }

    fn resolve_export_directory(&self, root: &Path) -> Result<PathBuf, String> {
        if let Some(error) = &self.resolve_error {
            return Err(error.clone());
        }
        if !root.is_dir() {
            return Err(missing_data_dir_status(root));
        }
        Ok(root.to_path_buf())
    }

    fn export(
        &self,
        directory: &Path,
        options: &ExportOptions,
    ) -> Result<WeTypeWriteOutcome, String> {
        self.options_seen.lock().unwrap().push(options.clone());
        // 模拟 wetype::acquire_lock 在取得独占锁失败时调用 write_lock_resolver。
        if self.lock_conflict_once && !self.did_lock_conflict.swap(true, Ordering::SeqCst) {
            let resolver = options
                .write_lock_resolver
                .as_ref()
                .expect("GUI 必须注入锁冲突回调");
            if !(resolver.0)(directory) {
                return Err(format!(
                    "词库被占用，无法写入：{}。请关闭微信输入法进程后重试",
                    directory.display()
                ));
            }
        }
        if let Some(error) = &self.export_error {
            return Err(error.clone());
        }
        Ok(WeTypeWriteOutcome {
            exported: self.exported,
            backup_directory: self.backup.clone(),
        })
    }
}

fn confirm(flow: &mut WeTypeFlow, allow: bool) {
    flow.confirm_stop(allow);
}

fn resolver(
    prompts: Arc<Mutex<Vec<String>>>,
    decision: bool,
) -> imewl_core::options::WriteLockResolver {
    gui_write_lock_resolver(
        move |message| prompts.lock().unwrap().push(message.to_string()),
        move || decision,
    )
}

#[test]
fn missing_data_directory_status_and_no_conversion() {
    let dir = TestDir::new("wetype-missing");
    let missing = dir.join("WeType-not-there");
    let backend = FakeBackend::new(missing.clone());
    let mut flow = WeTypeFlow::prepare(&backend);

    assert_eq!(flow.phase, WeTypePhase::Failed);
    assert_eq!(flow.status, missing_data_dir_status(&missing));
    assert!(flow.status.starts_with(MISSING_DIR_PREFIX));
    assert!(flow.error_detail.as_deref().unwrap().contains("未找到"));
    assert!(!flow.conversion_started);
    assert!(!flow.can_start_conversion());
    assert_eq!(flow.prompt, None);
    assert_eq!(flow.completion_dialog, None);
    assert!(
        flow.execute(
            &backend,
            resolver(Arc::new(Mutex::new(Vec::new())), true),
            7
        )
        .is_err()
    );
    assert!(!flow.conversion_started, "目录缺失时不开始转换");
    assert!(
        backend.options_seen.lock().unwrap().is_empty(),
        "不调用写入回调"
    );
    confirm(&mut flow, true); // 编译级：确认方法存在于流程上
}

#[test]
fn prepare_asks_before_terminating_ime_and_maps_to_export_options() {
    let dir = TestDir::new("wetype-confirm");
    let backend = FakeBackend::new(dir.path().to_path_buf());
    let mut flow = WeTypeFlow::prepare(&backend);

    assert_eq!(flow.phase, WeTypePhase::AwaitStopConfirm);
    assert_eq!(flow.data_root.as_deref(), Some(dir.path()));
    assert_eq!(flow.export_directory.as_deref(), Some(dir.path()));
    assert_eq!(flow.prompt.as_deref(), Some(STOP_CONFIRM_PROMPT));
    assert_eq!(flow.status, STOP_CONFIRM_PROMPT);
    assert!(!flow.can_start_conversion(), "询问未答复前不开始转换");

    flow.confirm_stop(true);
    assert_eq!(flow.phase, WeTypePhase::Ready);
    assert_eq!(flow.prompt, None);
    assert!(flow.can_start_conversion());

    let prompts = Arc::new(Mutex::new(Vec::new()));
    let options = flow.export_options(resolver(prompts.clone(), true));
    assert!(options.allow_process_termination);
    assert!(options.write_lock_resolver.is_some());
    assert_eq!(options.existing_data_mode, ExistingDataMode::Merge);

    flow.overwrite_wetype = true;
    assert_eq!(
        flow.export_options(resolver(prompts, true))
            .existing_data_mode,
        ExistingDataMode::Replace
    );
}

#[test]
fn successful_write_shows_count_backup_notice_and_completion_dialog() {
    let dir = TestDir::new("wetype-success");
    let backup = dir.join("v5_backup_20261224_000000");
    fs::create_dir(&backup).unwrap();
    let mut backend = FakeBackend::new(dir.path().to_path_buf());
    backend.backup = Some(backup.clone());
    backend.exported = 9;
    let prompts = Arc::new(Mutex::new(Vec::new()));

    let mut flow = WeTypeFlow::prepare(&backend);
    flow.confirm_stop(false);
    assert_eq!(flow.execute(&backend, resolver(prompts, true), 10), Ok(()));

    assert_eq!(flow.phase, WeTypePhase::Done);
    assert!(flow.conversion_started);
    assert_eq!(flow.status, wetype_success_status(10, 9));
    assert!(flow.status.contains("转换完成，导入 10 条，导出 9 条"));
    assert!(flow.status.contains(WETYPE_WRITTEN_NOTICE));
    assert_eq!(flow.backup_directory.as_deref(), Some(backup.as_path()));
    assert_eq!(
        flow.backup_notice().as_deref(),
        Some(backup_notice(&backup).as_str())
    );
    assert_eq!(
        flow.completion_dialog.as_deref(),
        Some(completion_dialog_text(10, 9, Some(&backup)).as_str())
    );
    assert!(
        flow.completion_dialog
            .as_deref()
            .unwrap()
            .contains("原词库已备份到同级目录")
    );
    let seen = backend.options_seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert!(!seen[0].allow_process_termination);
    assert!(seen[0].write_lock_resolver.is_some());
}

#[test]
fn lock_conflict_prompts_to_close_ime_and_retries_when_confirmed() {
    let dir = TestDir::new("wetype-lock-retry");
    let mut backend = FakeBackend::new(dir.path().to_path_buf());
    backend.lock_conflict_once = true;
    let prompts = Arc::new(Mutex::new(Vec::new()));
    let collected = prompts.clone();

    let mut flow = WeTypeFlow::prepare(&backend);
    flow.confirm_stop(true);
    // GUI 接线层把 on_prompt 的文案写入状态模型。
    let resolver = gui_write_lock_resolver(
        move |message| {
            collected.lock().unwrap().push(message.to_string());
        },
        || true,
    );
    assert_eq!(flow.execute(&backend, resolver, 5), Ok(()));

    let messages = prompts.lock().unwrap();
    assert_eq!(messages.len(), 1);
    assert!(messages[0].contains(LOCK_CONFLICT_HINT));
    assert!(messages[0].contains("关闭微信输入法进程"));
    assert!(messages[0].contains(&dir.path().display().to_string()));
    drop(messages);
    assert_eq!(flow.phase, WeTypePhase::Done);
    assert!(flow.status.contains(WETYPE_WRITTEN_NOTICE));
    assert!(backend.did_lock_conflict.load(Ordering::SeqCst));
    assert_eq!(backend.options_seen.lock().unwrap().len(), 1);
}

#[test]
fn declined_lock_conflict_surfaces_readable_error() {
    let dir = TestDir::new("wetype-lock-decline");
    let mut backend = FakeBackend::new(dir.path().to_path_buf());
    backend.lock_conflict_once = true;
    let prompts = Arc::new(Mutex::new(Vec::new()));
    let mut flow = WeTypeFlow::prepare(&backend);
    flow.confirm_stop(true);
    let resolver = gui_write_lock_resolver(
        {
            let prompts = prompts.clone();
            move |message| prompts.lock().unwrap().push(message.to_string())
        },
        || false,
    );

    let error = flow.execute(&backend, resolver, 5).unwrap_err();
    assert!(error.contains("词库被占用"));
    assert!(error.contains("关闭微信输入法进程"));
    assert_eq!(flow.phase, WeTypePhase::Failed);
    assert_eq!(flow.status, error);
    assert_eq!(flow.error_detail.as_deref(), Some(error.as_str()));
    assert_eq!(flow.completion_dialog, None);
    assert_eq!(prompts.lock().unwrap().len(), 1);
}

#[test]
fn export_failure_shows_readable_error() {
    let dir = TestDir::new("wetype-export-fail");
    let mut backend = FakeBackend::new(dir.path().to_path_buf());
    backend.export_error = Some("写入日志失败：权限不足".to_string());
    let mut flow = WeTypeFlow::prepare(&backend);
    flow.confirm_stop(true);

    let error = flow
        .execute(
            &backend,
            resolver(Arc::new(Mutex::new(Vec::new())), true),
            3,
        )
        .unwrap_err();
    assert_eq!(error, "写入日志失败：权限不足");
    assert_eq!(flow.phase, WeTypePhase::Failed);
    assert_eq!(flow.status, "写入日志失败：权限不足");
    assert_eq!(flow.completion_dialog, None);
    assert_eq!(flow.backup_notice(), None);
}

#[test]
fn note_lock_conflict_expresses_prompt_in_state_model() {
    let dir = TestDir::new("wetype-lock-state");
    let mut flow = WeTypeFlow::new();
    let directory = dir.path().to_path_buf();
    flow.note_lock_conflict(&directory);
    assert_eq!(
        flow.prompt.as_deref(),
        Some(lock_conflict_message(&directory).as_str())
    );
    assert_eq!(flow.status, lock_conflict_message(&directory));
    assert!(flow.status.contains("关闭微信输入法进程"));
}
