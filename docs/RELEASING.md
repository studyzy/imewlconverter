# 发布指南

本文档说明如何发布新版本的深蓝词库转换工具。构建、版本号与发布链路完全基于 Rust 工具链（Cargo），不需要 .NET SDK。

## 版本号管理

本项目使用**自动化版本号生成机制**：共享 `build/version.rs` 从 Git tag 计算版本，各 crate 的 `build.rs` 通过 `cargo:rustc-env=IMEWL_VERSION` 注入；`imewl-core` 的 `VERSION` 常量、`imewlconverter --version`、GUI 关于对话框与 macOS `.app` 的 `Info.plist` 均读取或写入同一版本源，无需手动修改代码中的版本号；Windows PE 版本资源（`winresource`）尚未接入，属待接项（见「版本号验证」）。

### 版本号格式

- **Git tag 格式**：`vX.Y.Z`（如 `v4.0.0`），预发布可用 `vX.Y.Z-beta.1`
- **程序版本号**：`X.Y.Z.0`（如 `4.0.0.0`；预发布如 `4.0.0.0-beta.1`）
- **开发版本**：`0.0.0-dev.{commits}.{sha}`（`commits` 为最近可达 tag 至 HEAD 的提交数，无 tag 时用总提交数；`sha` 取 7 位）
- **无 Git / 浅克隆且无 tag 信息**：`0.0.0` 并输出告警

版本号遵循[语义化版本规范 (Semantic Versioning)](https://semver.org/lang/zh-CN/)：
- **主版本号(X)**：不兼容的 API 变更
- **次版本号(Y)**：向后兼容的功能性新增
- **修订号(Z)**：向后兼容的问题修正

其他规则：多 tag 指向同一 commit 时取语义化最高者；非法 tag 忽略并告警；Release 触发的 tag 也可由 `IMEWL_RELEASE_TAG`（或 GitHub Actions 的 tag ref）提供，非法 tag 使构建失败；构建脚本输出 `Building version: ...` 日志。

## 发布新版本

### 准备工作

1. **确保所有变更已合并到主分支**
   ```bash
   git checkout master
   git pull origin master
   ```

2. **确认构建和测试通过**
   ```bash
   make build               # cargo build --workspace
   make test                # cargo test --workspace
   make lint                # cargo fmt --all -- --check + clippy -D warnings
   make integration-test    # 构建 CLI 后运行集成测试

   # 与 CI 一致的 Release 构建
   make build-release       # cargo build --workspace --release
   make test-release        # cargo test --workspace --release
   ```

3. **更新 CHANGELOG 或发布说明**（可选）
   - 记录本次发布的主要变更
   - 列出修复的 Bug
   - 列出新增功能

### 创建 Release

1. **创建版本 tag**
   ```bash
   # 格式：vX.Y.Z
   git tag v4.0.0
   
   # 或者添加注释（推荐）
   git tag -a v4.0.0 -m "Release version 4.0.0"
   ```

2. **推送 tag 到远程仓库**
   ```bash
   git push origin v4.0.0
   ```

3. **自动构建和发布**
   - GitHub Actions 会自动检测到新 tag
   - 触发 `.github/workflows/release.yml` 工作流（Rust 工具链 + cargo 缓存）。**仅接受 tag 触发**：若手动 `workflow_dispatch` 选择了分支而非 tag，`preflight` 会直接报错拒绝，防止把分支当正式版发布。
   - **`preflight` 前置测试门禁**（所有打包 job 都 `needs: preflight`）：校验 tag 格式为 `vX.Y.Z` 或 `vX.Y.Z-<prerelease>`（与 `build/version.rs` 一致），并从 tag 计算期望二进制版本（`v4.0.0` → `4.0.0.0`，`v4.0.0-beta.1` → `4.0.0.0-beta.1`）；随后执行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --release`、`make integration-test`、`make gui-equivalence-test`，任一失败即中止发版。
   - 按平台矩阵构建 CLI（`imewl-app`）与 Slint GUI（`imewl-gui`），覆盖 7 个目标三元组：Windows `i686-pc-windows-msvc` / `x86_64-pc-windows-msvc` / `aarch64-pc-windows-msvc`，Linux `x86_64-unknown-linux-gnu` / `aarch64-unknown-linux-gnu`，macOS `x86_64-apple-darwin` / `aarch64-apple-darwin`（`MACOSX_DEPLOYMENT_TARGET` 分别设为 `10.15` / `11.0`）
   - 打包统一入口：`bash scripts/package.sh <target-triple> <build-dir> <dist-dir>`，显式传入 `IMEWL_VERSION` 期望版本
   - **打包后产物验证与冒烟**（在各平台原生 runner 上执行）：解压各归档，核对文件名含期望版本、`imewlconverter --version` 首行等于期望版本，并用解压出的 CLI/GUI 二进制运行 `scripts/gui-smoke.sh`（Linux 在 `xvfb-run` + 软件渲染下连窗口启动一起验证）；macOS 额外核对 `.app` 的 `Info.plist`（`CFBundleVersion`、`CFBundleShortVersionString`、`LSMinimumSystemVersion`）与 `.dmg` 产物存在（`.dmg` 内容在 `package.sh` 内挂载核对）
   - 生成 changelog，自动创建 GitHub Release 并上传全部 `.zip`、`.tar.gz`、`.dmg`（外加独立副本 `LICENSE`、`NOTICE`、`THIRD_PARTY_NOTICES.md`）；tag 名含 `-`（如 `-beta.1`、`-rc.1`、`-preview` 等任意预发布后缀）时标记为 `prerelease`

### 发布产物清单

每个压缩包均包含 `LICENSE`、`NOTICE`、`THIRD_PARTY_NOTICES.md`（`.app` 位于 `Contents/Resources/` 内）。GUI 均为 Rust + Slint 原生应用（原 C# WinForms 已被单一 Slint GUI 替代），不依赖 .NET 运行时；macOS 同时提供 `.app` zip 和 `.dmg` 安装镜像（内含 `深蓝词库转换.app`、`Applications` 快捷方式与 `首次打开说明.txt` 去隔离指南）以及独立的 CLI `tar.gz`：

| 平台与架构 | 产物 |
|---|---|
| Windows x86 / x64 / arm64 | `imewlconverter-<版本>-<target>.zip`（含 `imewlconverter.exe`（CLI）+ `深蓝词库转换.exe`（GUI，带应用图标、窗口子系统双击不弹控制台）） |
| Linux x64 / arm64 | `imewlconverter-<版本>-<target>.tar.gz`（含 `imewlconverter` + `imewlconverter-gui`） |
| macOS x64 / arm64 | `imewlconverter-<版本>-<target>-cli.tar.gz`（CLI）<br>`imewlconverter-gui-<版本>-<target>.zip`（`.app` 压缩包）<br>`imewlconverter-gui-<版本>-<target>.dmg`（DMG 安装镜像） |

> 注：macOS 产物目前未做 Apple 开发者证书签名与公证（`.app` 与 CLI 均无 `codesign`/`notarytool` 步骤）；Windows GUI（打包内名 `深蓝词库转换.exe`）已通过 `winresource` 嵌入应用图标与 PE 版本资源，且链接为窗口子系统；`workflow_dispatch` 仅用于手动重跑已存在的 tag。

4. **验证发布**
   - 访问 [GitHub Releases 页面](https://github.com/studyzy/imewlconverter/releases)
   - 检查最新 Release 是否已创建
   - 下载并测试各平台的二进制文件
   - 确认版本号显示正确

### 版本号验证

发布后，验证各平台产物的版本号：

- **命令行工具**：
  ```bash
  ./target/release/imewlconverter --version
  # 显示 IMEWL_VERSION：正式版如 4.0.0.0，开发版如 0.0.0-dev.1.abc1234
  ```

- **Windows GUI**：资源管理器中 `深蓝词库转换.exe` 属性已显示嵌入的 PE 图标与版本信息（由 `winresource` 在 `build.rs` 嵌入），同时可查看「关于」对话框与运行 `--version` 核对版本
- **macOS GUI**：查看「关于」对话框或 `.app` 内 `Info.plist` 的版本字段

## 预发布版本（可选）

如果需要创建 beta、rc 等预发布版本：

```bash
# Beta 版本
git tag v4.0.0-beta.1
git push origin v4.0.0-beta.1

# Release Candidate 版本
git tag v4.0.0-rc.1
git push origin v4.0.0-rc.1
```

预发布版本的程序版本号格式：`4.0.0.0-beta.1`；对应 GitHub Release 会标记为 prerelease。

## 热修复发布

如果需要在已发布的版本上进行热修复：

1. **基于 tag 创建修复分支**
   ```bash
   git checkout v4.0.0
   git checkout -b hotfix/4.0.1
   ```

2. **进行修复并提交**
   ```bash
   git add .
   git commit -m "Fix: 修复XXX问题"
   ```

3. **创建新 tag**
   ```bash
   git tag v4.0.1
   git push origin hotfix/4.0.1
   git push origin v4.0.1
   ```

4. **合并回主分支**
   ```bash
   git checkout master
   git merge hotfix/4.0.1
   git push origin master
   ```

## 本地开发构建

在本地开发时，无需创建 tag，`build.rs` 会自动生成开发版本号：

```bash
# 在命中 tag 的 commit 上构建：Building version: 4.0.0.0
cargo build

# 在 tag 之后的 commit 上构建：Building version: 0.0.0-dev.N.<sha>
cargo build

# Release 构建
cargo build --release
```

### 查看当前版本号

```bash
# 方法 1：Makefile 目标（运行 CLI --version）
make version

# 方法 2：直接运行 CLI
./target/release/imewlconverter --version

# 方法 3：查看构建日志（build.rs 输出）
cargo build -vv 2>&1 | grep 'Building version:'

# 方法 4：查看 Git 状态
git describe --tags --long
```

## 故障排除

### 问题：版本号不正确

**症状**：构建的程序版本号不是预期值

**解决方法**：
1. 确认 Git history 与 tag 完整：
   ```bash
   git fetch --tags --force
   git describe --tags
   ```

2. 清理并重新构建（触发 `build.rs` 重新计算）：
   ```bash
   cargo clean
   cargo build
   ```

3. 检查构建日志：
   ```bash
   cargo build -vv 2>&1 | grep 'Building version:'
   ```

### 问题：非 Git 环境构建版本号为 0.0.0

**症状**：从源码 tarball（不含 `.git` 目录）构建时，版本号显示为 `0.0.0`

**原因**：`build/version.rs` 需要 Git 仓库或 Release tag 信息才能生成版本号。在发行版打包系统（如 Gentoo Portage）中，源码通常从 tarball 解压，不包含 `.git` 目录；无 git 且无 tag 信息时输出 `0.0.0` 并告警，属预期行为。

**解决方法**：
1. **推荐方式**：使用环境变量 `IMEWL_RELEASE_TAG` 指定 tag（由 `build/version.rs` 探测并校验）
   ```bash
   export IMEWL_RELEASE_TAG=v4.0.0
   cargo build --release
   ```
   
   构建脚本示例（适用于打包系统）：
   ```bash
   # 从文件名或其他来源获取版本号
   VERSION=4.0.0
   export IMEWL_RELEASE_TAG="v${VERSION}"
   cargo build --release --locked
   ```

2. **验证版本号**：
   ```bash
   ./target/release/imewlconverter --version
   ```

3. **Gentoo ebuild 示例**：
   ```bash
   src_compile() {
       export IMEWL_RELEASE_TAG="v${PV}"  # PV 是 Gentoo 的包版本变量
       cargo build --release --locked || die
   }
   ```

### 问题：CI 构建失败

**症状**：GitHub Actions 构建失败，提示找不到版本号或版本非法

**解决方法**：
1. 检查 `.github/workflows/release.yml` 和 `ci.yml`
2. 确认 `actions/checkout@v7` 使用了 `fetch-depth: 0` 与 `fetch-tags: true`（版本脚本依赖完整 tag 历史）
3. 查看 CI 日志中的 `Building version:` 输出与 Rust 工具链/cargo 缓存步骤

### 问题：tag 创建错误

**症状**：误创建了错误的 tag

**解决方法**：
```bash
# 删除本地 tag
git tag -d v4.0.0

# 删除远程 tag
git push origin :refs/tags/v4.0.0

# 重新创建正确的 tag
git tag v4.0.1
git push origin v4.0.1
```

## 参考资料

- [语义化版本规范](https://semver.org/lang/zh-CN/)
- [GitHub Actions 文档](https://docs.github.com/en/actions)
- [Git 标签管理](https://git-scm.com/book/zh/v2/Git-%E5%9F%BA%E7%A1%80-%E6%89%93%E6%A0%87%E7%AD%BE)
- `build/version.rs` — 版本算法、tag 校验与 `Building version:` 日志
- `docs/platform-build-spike.md` — 7 个目标三元组、runner 与交叉工具链方案
