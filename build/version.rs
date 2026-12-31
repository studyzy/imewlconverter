// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 共享版本计算（任务 2.3）。
//!
//! 各 crate 的 `build.rs` 通过 `#[path = "../../build/version.rs"] mod version;` 引入本文件并
//! 调用 [`run`]，版本算法不重复实现。纯算法入口为 [`compute_version`]，接收可注入的
//! [`GitProbe`]（git 命令输出的结构化结果），便于覆盖 tag / 预发布 / 开发 / 无 git /
//! 浅克隆 / 多 tag / 非法 tag 全部分支。
//! 后续 Windows PE 版本资源（winresource）与 macOS `Info.plist` 打包环节可复用
//! [`VersionInfo::assembly_version`] 与 [`VersionInfo::short_version`]，与 `IMEWL_VERSION` 同源。

use std::cmp::Ordering;
use std::path::PathBuf;
use std::process::Command;

/// git 探测结果：字段均来自 `git` 命令原始输出，可直接在测试中注入。
#[derive(Debug, Clone, Default)]
pub struct GitProbe {
    /// 当前目录是否位于可用的 git 工作树内。
    pub git_available: bool,
    /// 是否为浅克隆。
    pub shallow: bool,
    /// `git tag --points-at HEAD` 的输出行。
    pub head_tags: Vec<String>,
    /// `git describe --tags --long --abbrev=7 --match 'v*'` 的输出。
    pub describe_long: Option<String>,
    /// `git rev-list --count HEAD` 的输出。
    pub total_commits: Option<String>,
    /// `git rev-parse --short=7 HEAD` 的输出。
    pub short_sha: Option<String>,
    /// `git tag` 的输出行，用于无效 tag 警告。
    pub all_tags: Vec<String>,
}

/// 版本计算结果与构建日志。
#[derive(Debug, Clone, Default)]
pub struct VersionInfo {
    /// 注入 `IMEWL_VERSION` 的完整版本串。
    pub version: String,
    /// 命中的 tag（仅 tag 构建）。
    pub tag: Option<String>,
    /// 附加日志行。
    pub logs: Vec<String>,
    /// 警告行。
    pub warnings: Vec<String>,
    /// HEAD 上的全部合法候选 tag。
    pub candidates: Vec<String>,
    /// Release tag 校验失败信息；非空时构建必须失败。
    pub error: Option<String>,
}

impl VersionInfo {
    /// 四段数值版本号，供 Windows PE 版本资源与 macOS `Info.plist` 的 CFBundleVersion 复用。
    #[allow(dead_code)]
    pub fn assembly_version(&self) -> String {
        numeric_version(&self.version, 4)
    }

    /// 三段短版本号，供 macOS `Info.plist` 的 CFBundleShortVersionString 复用。
    #[allow(dead_code)]
    pub fn short_version(&self) -> String {
        numeric_version(&self.version, 3)
    }
}

fn numeric_version(version: &str, segments: usize) -> String {
    let core = version.split('-').next().unwrap_or("0.0.0");
    let mut parts: Vec<&str> = core.split('.').take(segments).collect();
    while parts.len() < segments {
        parts.push("0");
    }
    parts.join(".")
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedTag {
    numbers: [u64; 3],
    prerelease: Option<String>,
}

impl ParsedTag {
    fn assembly(&self) -> String {
        let [major, minor, patch] = self.numbers;
        match &self.prerelease {
            Some(pre) => format!("{major}.{minor}.{patch}.0-{pre}"),
            None => format!("{major}.{minor}.{patch}.0"),
        }
    }
}

/// 解析 `vX.Y.Z` 或 `vX.Y.Z-<prerelease>`；不符合格式返回 `None`。
fn parse_tag(tag: &str) -> Option<ParsedTag> {
    let rest = tag.strip_prefix('v')?;
    let (core, prerelease) = match rest.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (rest, None),
    };
    let mut numbers = [0u64; 3];
    let mut parts = core.split('.');
    for number in &mut numbers {
        let part = parts.next()?;
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *number = part.parse().ok()?;
    }
    if parts.next().is_some() {
        return None;
    }
    if let Some(pre) = prerelease
        && !is_valid_prerelease(pre)
    {
        return None;
    }
    Some(ParsedTag {
        numbers,
        prerelease: prerelease.map(str::to_string),
    })
}

fn is_valid_prerelease(pre: &str) -> bool {
    !pre.is_empty()
        && pre.split('.').all(|segment| {
            !segment.is_empty()
                && segment
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

/// 语义化版本比较：数值段优先，正式版高于预发布版，预发布标识符逐段比较。
fn compare_tag(a: &ParsedTag, b: &ParsedTag) -> Ordering {
    a.numbers
        .cmp(&b.numbers)
        .then_with(|| match (&a.prerelease, &b.prerelease) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(x), Some(y)) => compare_prerelease(x, y),
        })
}

fn compare_prerelease(a: &str, b: &str) -> Ordering {
    let mut a_parts = a.split('.');
    let mut b_parts = b.split('.');
    loop {
        match (a_parts.next(), b_parts.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let order = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(nx), Ok(ny)) => nx.cmp(&ny),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => x.cmp(y),
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
        }
    }
}

fn collect_invalid_tag_warnings(probe: &GitProbe, info: &mut VersionInfo) {
    let mut invalid: Vec<String> = Vec::new();
    for tag in probe.all_tags.iter().chain(probe.head_tags.iter()) {
        if parse_tag(tag).is_none() && !invalid.contains(tag) {
            invalid.push(tag.clone());
        }
    }
    if !invalid.is_empty() {
        info.warnings.push(format!(
            "Ignoring invalid tag(s) (expected vX.Y.Z[-prerelease]): {}",
            invalid.join(", ")
        ));
    }
}

/// 纯算法：由注入的 git 输出计算版本、日志与警告。
pub fn compute_version(probe: &GitProbe, release_tag: Option<&str>) -> VersionInfo {
    let mut info = VersionInfo {
        version: "0.0.0".to_string(),
        ..Default::default()
    };
    collect_invalid_tag_warnings(probe, &mut info);

    let mut head_tags = probe.head_tags.clone();
    if let Some(tag) = release_tag {
        if parse_tag(tag).is_some() {
            if !head_tags.iter().any(|t| t == tag) {
                head_tags.push(tag.to_string());
            }
        } else {
            info.warnings.push(format!(
                "Ignoring invalid release tag '{tag}' (expected vX.Y.Z or vX.Y.Z-<prerelease>)"
            ));
            info.error = Some(format!(
                "Release tag '{tag}' is invalid: expected vX.Y.Z or vX.Y.Z-<prerelease>"
            ));
        }
    }

    let mut valid: Vec<(String, ParsedTag)> = head_tags
        .iter()
        .filter_map(|tag| parse_tag(tag).map(|parsed| (tag.clone(), parsed)))
        .collect();
    valid.sort_by(|a, b| compare_tag(&a.1, &b.1));
    info.candidates = valid.iter().map(|(tag, _)| tag.clone()).collect();

    if let Some((tag, parsed)) = valid.last() {
        info.version = parsed.assembly();
        info.tag = Some(tag.clone());
    } else {
        compute_dev_version(probe, &mut info);
    }
    info
}

fn compute_dev_version(probe: &GitProbe, info: &mut VersionInfo) {
    let (commits, sha) = dev_parts(probe);
    match (commits, sha) {
        (Some(commits), Some(sha)) => {
            info.version = format!("0.0.0-dev.{commits}.{sha}");
            if probe.shallow {
                info.warnings.push(
                    "Shallow clone without version tag: commit count may be incomplete".to_string(),
                );
            }
        }
        _ => {
            let reason = if !probe.git_available {
                "git is unavailable (building outside a Git repository)"
            } else {
                "shallow clone without version tag and without usable commit metadata"
            };
            info.warnings
                .push(format!("Using fallback version 0.0.0: {reason}"));
        }
    }
}

/// 优先用最近可达 tag 到 HEAD 的提交数与短 SHA，无 tag 时用总提交数与 HEAD 短 SHA。
fn dev_parts(probe: &GitProbe) -> (Option<u64>, Option<String>) {
    if let Some((commits, sha)) = probe.describe_long.as_deref().and_then(parse_describe_long) {
        return (Some(commits), Some(sha));
    }
    let commits = probe
        .total_commits
        .as_deref()
        .and_then(|value| value.trim().parse::<u64>().ok());
    let sha = probe
        .short_sha
        .as_deref()
        .map(str::trim)
        .filter(|value| value.len() >= 7 && value.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(|value| value[..7].to_string());
    (commits, sha)
}

/// 解析 `git describe --long` 的 `<tag>-<commits>-g<sha>` 输出。
fn parse_describe_long(describe: &str) -> Option<(u64, String)> {
    let describe = describe.trim();
    let mut parts = describe.rsplitn(3, '-');
    let sha = parts.next()?.strip_prefix('g')?;
    let commits = parts.next()?.parse::<u64>().ok()?;
    let tag = parts.next()?;
    if parse_tag(tag).is_none() || sha.len() < 7 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((commits, sha[..7].to_string()))
}

/// 构建日志行（含 `Building version: ...`、tag 名称与多 tag 候选记录）。
pub fn log_lines(info: &VersionInfo) -> Vec<String> {
    let mut lines = vec![format!("Building version: {}", info.version)];
    if let Some(tag) = &info.tag {
        lines.push(format!("Version from tag: {tag}"));
    }
    if info.candidates.len() > 1 {
        lines.push(format!(
            "Multiple tags on HEAD: {} (selected: {})",
            info.candidates.join(", "),
            info.tag.as_deref().unwrap_or("none")
        ));
    }
    lines.extend(info.logs.iter().cloned());
    lines
}

/// 输出 Cargo 指令：日志/警告 + `cargo:rustc-env=IMEWL_VERSION`；Release tag 非法时使构建失败。
pub fn emit(info: &VersionInfo) {
    for line in log_lines(info) {
        println!("cargo:warning={line}");
    }
    for warning in &info.warnings {
        println!("cargo:warning=WARNING: {warning}");
    }
    println!("cargo:rustc-env=IMEWL_VERSION={}", info.version);
    if let Some(error) = &info.error {
        panic!("{error}");
    }
}

fn git_output(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

fn git_lines(args: &[&str]) -> Vec<String> {
    git_output(args)
        .map(|text| {
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// 采集 git 输出（唯一与进程交互的部分，算法仍集中在 [`compute_version`]）。
pub fn probe_git() -> GitProbe {
    let git_available =
        git_output(&["rev-parse", "--is-inside-work-tree"]).as_deref() == Some("true");
    if !git_available {
        return GitProbe::default();
    }
    GitProbe {
        git_available,
        shallow: git_output(&["rev-parse", "--is-shallow-repository"]).as_deref() == Some("true"),
        head_tags: git_lines(&["tag", "--points-at", "HEAD"]),
        describe_long: git_output(&[
            "describe",
            "--tags",
            "--long",
            "--abbrev=7",
            "--match",
            "v*",
        ]),
        total_commits: git_output(&["rev-list", "--count", "HEAD"]),
        short_sha: git_output(&["rev-parse", "--short=7", "HEAD"]),
        all_tags: git_lines(&["tag"]),
    }
}

/// Release 触发的 tag（`IMEWL_RELEASE_TAG` 或 GitHub Actions 的 tag ref）。
pub fn release_tag_from_env() -> Option<String> {
    if let Ok(tag) = std::env::var("IMEWL_RELEASE_TAG")
        && !tag.is_empty()
    {
        return Some(tag);
    }
    if matches!(std::env::var("GITHUB_REF_TYPE").as_deref(), Ok("tag"))
        && let Ok(tag) = std::env::var("GITHUB_REF_NAME")
        && !tag.is_empty()
    {
        return Some(tag);
    }
    None
}

/// 生成 `cargo:rerun-if-*` 指令（纯函数，便于单测断言）。
///
/// Cargo 在 build script 未输出任何 `rerun-if-*` 时默认只监听本 crate 目录；跨 commit / 跨 tag
/// 且未改动本 crate 源码时不会重跑，且 `build.rs` 内读取 `std::env::var` 的环境变量也不被 Cargo 追踪。
/// 显式监听 HEAD 引用、reflog、packed-refs、tags 目录与 Release tag 环境变量，避免缓存出旧版本号。
fn rerun_directives(git_dir: Option<&str>, git_common_dir: Option<&str>) -> Vec<String> {
    let mut lines = vec![
        "cargo:rerun-if-env-changed=IMEWL_RELEASE_TAG".to_string(),
        "cargo:rerun-if-env-changed=GITHUB_REF_TYPE".to_string(),
        "cargo:rerun-if-env-changed=GITHUB_REF_NAME".to_string(),
    ];
    if let Some(dir) = git_dir {
        let dir = PathBuf::from(dir);
        for rel in ["HEAD", "logs/HEAD"] {
            lines.push(format!(
                "cargo:rerun-if-changed={}",
                dir.join(rel).display()
            ));
        }
    }
    if let Some(dir) = git_common_dir {
        let dir = PathBuf::from(dir);
        for rel in ["packed-refs", "refs/tags"] {
            lines.push(format!(
                "cargo:rerun-if-changed={}",
                dir.join(rel).display()
            ));
        }
    }
    lines
}

/// 各 crate `build.rs` 的唯一入口。
pub fn run() -> VersionInfo {
    let info = compute_version(&probe_git(), release_tag_from_env().as_deref());
    let git_dir = git_output(&["rev-parse", "--absolute-git-dir"]);
    let git_common_dir = git_output(&["rev-parse", "--path-format=absolute", "--git-common-dir"]);
    for line in rerun_directives(git_dir.as_deref(), git_common_dir.as_deref()) {
        println!("{line}");
    }
    emit(&info);
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe() -> GitProbe {
        GitProbe {
            git_available: true,
            ..Default::default()
        }
    }

    fn tags(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn release_tag_maps_to_four_part_version() {
        let input = GitProbe {
            head_tags: tags(&["v4.0.0"]),
            all_tags: tags(&["v4.0.0"]),
            ..probe()
        };
        let info = compute_version(&input, None);
        assert_eq!(info.version, "4.0.0.0");
        assert_eq!(info.tag.as_deref(), Some("v4.0.0"));
        assert_eq!(info.assembly_version(), "4.0.0.0");
        assert_eq!(info.short_version(), "4.0.0");
        assert!(info.warnings.is_empty());
        assert!(
            log_lines(&info)
                .iter()
                .any(|line| line == "Building version: 4.0.0.0")
        );
        assert!(
            log_lines(&info)
                .iter()
                .any(|line| line == "Version from tag: v4.0.0")
        );
    }

    #[test]
    fn prerelease_tag_keeps_identifier() {
        for (tag, expected, assembly, short) in [
            ("v2.3.4-beta.1", "2.3.4.0-beta.1", "2.3.4.0", "2.3.4"),
            ("v2.3.4-rc.2", "2.3.4.0-rc.2", "2.3.4.0", "2.3.4"),
            ("v0.1.0-alpha", "0.1.0.0-alpha", "0.1.0.0", "0.1.0"),
        ] {
            let input = GitProbe {
                head_tags: tags(&[tag]),
                ..probe()
            };
            let info = compute_version(&input, None);
            assert_eq!(info.version, expected, "tag: {tag}");
            assert_eq!(info.assembly_version(), assembly);
            assert_eq!(info.short_version(), short);
        }
    }

    #[test]
    fn dev_version_uses_commits_since_reachable_tag() {
        let input = GitProbe {
            describe_long: Some("v1.0.0-42-gabc1234".to_string()),
            total_commits: Some("999".to_string()),
            short_sha: Some("fffffff".to_string()),
            ..probe()
        };
        let info = compute_version(&input, None);
        assert_eq!(info.version, "0.0.0-dev.42.abc1234");
        assert_eq!(info.assembly_version(), "0.0.0.0");
        assert_eq!(info.short_version(), "0.0.0");
    }

    #[test]
    fn dev_version_without_tag_uses_total_commits() {
        let input = GitProbe {
            total_commits: Some("7".to_string()),
            short_sha: Some("def5678".to_string()),
            ..probe()
        };
        let info = compute_version(&input, None);
        assert_eq!(info.version, "0.0.0-dev.7.def5678");
        assert!(info.warnings.is_empty());
    }

    #[test]
    fn no_git_uses_fallback_and_warns() {
        let info = compute_version(&GitProbe::default(), None);
        assert_eq!(info.version, "0.0.0");
        assert!(
            info.warnings
                .iter()
                .any(|w| w.contains("git is unavailable"))
        );
        assert!(
            log_lines(&info)
                .iter()
                .any(|line| line == "Building version: 0.0.0")
        );
    }

    #[test]
    fn shallow_clone_without_tag_warns_but_uses_dev_version() {
        let input = GitProbe {
            shallow: true,
            total_commits: Some("1".to_string()),
            short_sha: Some("aaa1111".to_string()),
            ..probe()
        };
        let info = compute_version(&input, None);
        assert_eq!(info.version, "0.0.0-dev.1.aaa1111");
        assert!(info.warnings.iter().any(|w| w.contains("Shallow clone")));
    }

    #[test]
    fn shallow_clone_without_usable_metadata_falls_back() {
        let input = GitProbe {
            shallow: true,
            ..probe()
        };
        let info = compute_version(&input, None);
        assert_eq!(info.version, "0.0.0");
        assert!(
            info.warnings
                .iter()
                .any(|w| w.contains("fallback version 0.0.0") && w.contains("shallow clone"))
        );
    }

    #[test]
    fn multiple_tags_pick_highest_and_log_all_candidates() {
        let input = GitProbe {
            head_tags: tags(&["v1.2.3", "v1.10.0", "v1.9.0"]),
            ..probe()
        };
        let info = compute_version(&input, None);
        assert_eq!(info.version, "1.10.0.0");
        assert_eq!(info.tag.as_deref(), Some("v1.10.0"));
        let logs = log_lines(&info);
        assert!(
            logs.iter()
                .any(|line| line.contains("Multiple tags on HEAD")
                    && line.contains("v1.2.3")
                    && line.contains("v1.10.0")
                    && line.contains("v1.9.0"))
        );
    }

    #[test]
    fn prerelease_ordering_follows_semver() {
        let cases: &[(&[&str], &str)] = &[
            (&["v2.0.0-rc.1", "v2.0.0"], "2.0.0.0"),
            (&["v2.0.0-beta.2", "v2.0.0-beta.11"], "2.0.0.0-beta.11"),
            (&["v2.0.0-alpha", "v2.0.0-beta"], "2.0.0.0-beta"),
            (&["v1.9.9", "v2.0.0-rc.1"], "2.0.0.0-rc.1"),
        ];
        for (head_tags, expected) in cases {
            let input = GitProbe {
                head_tags: tags(head_tags),
                ..probe()
            };
            let info = compute_version(&input, None);
            assert_eq!(info.version, *expected, "tags: {head_tags:?}");
        }
    }

    #[test]
    fn invalid_tags_are_ignored_and_warned() {
        let input = GitProbe {
            head_tags: tags(&["v1.0.0", "release-2024"]),
            all_tags: tags(&["v1.0.0", "release-2024", "vX.Y.Z", "1.2.3"]),
            ..probe()
        };
        let info = compute_version(&input, None);
        assert_eq!(info.version, "1.0.0.0");
        assert!(info.error.is_none(), "构建不应失败");
        assert_eq!(info.candidates, tags(&["v1.0.0"]));
        let warnings = info.warnings.join(" ");
        assert!(warnings.contains("release-2024"));
        assert!(warnings.contains("vX.Y.Z"));
        assert!(warnings.contains("1.2.3"));
    }

    #[test]
    fn invalid_release_tag_fails_but_other_invalid_tags_stay_warnings() {
        let input = GitProbe {
            all_tags: tags(&["junk-tag", "v1.0.0"]),
            ..probe()
        };
        let info = compute_version(&input, Some("banana"));
        assert!(info.error.as_deref().unwrap().contains("banana"));
        assert!(info.warnings.iter().any(|w| w.contains("junk-tag")));
        assert!(
            info.warnings
                .iter()
                .any(|w| w.contains("invalid release tag"))
        );
    }

    #[test]
    fn valid_release_tag_is_authoritative_candidate() {
        let info = compute_version(&probe(), Some("v3.1.4-rc.2"));
        assert_eq!(info.version, "3.1.4.0-rc.2");
        assert_eq!(info.tag.as_deref(), Some("v3.1.4-rc.2"));
        assert!(info.error.is_none());
    }

    #[test]
    fn invalid_describe_base_tag_falls_back_to_total_commits() {
        let input = GitProbe {
            describe_long: Some("not-a-tag-3-gabc1234".to_string()),
            total_commits: Some("8".to_string()),
            short_sha: Some("abc1234".to_string()),
            ..probe()
        };
        assert_eq!(compute_version(&input, None).version, "0.0.0-dev.8.abc1234");
    }

    #[test]
    fn tag_validation_rejects_malformed_names() {
        for tag in [
            "1.0.0",
            "v1.0",
            "v1.0.0.1",
            "v1.0.0-",
            "v1.0.0-beta..1",
            "v1.0.0-beta_1",
            "vX.Y.Z",
            "v",
            "v1..0",
        ] {
            assert!(parse_tag(tag).is_none(), "应判为非法: {tag}");
        }
    }

    #[test]
    fn rerun_directives_cover_release_env_and_git_refs() {
        let lines = rerun_directives(Some("/repo/.git"), Some("/repo/.git"));
        assert!(lines.contains(&"cargo:rerun-if-env-changed=IMEWL_RELEASE_TAG".to_string()));
        assert!(lines.contains(&"cargo:rerun-if-env-changed=GITHUB_REF_TYPE".to_string()));
        assert!(lines.contains(&"cargo:rerun-if-env-changed=GITHUB_REF_NAME".to_string()));
        for rel in ["HEAD", "logs/HEAD", "packed-refs", "refs/tags"] {
            let expected = format!(
                "cargo:rerun-if-changed={}",
                PathBuf::from("/repo/.git").join(rel).display()
            );
            assert!(
                lines.contains(&expected),
                "缺少重跑路径 {expected}: {lines:?}"
            );
        }

        let no_git = rerun_directives(None, None);
        assert!(
            no_git
                .iter()
                .all(|l| l.starts_with("cargo:rerun-if-env-changed="))
        );
    }
}
