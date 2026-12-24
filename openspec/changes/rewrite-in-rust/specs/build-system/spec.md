# Spec Delta

## MODIFIED Requirements

### 需求：自动化版本号生成
系统必须在构建时自动从 Git 仓库的 tag 提取版本号，并将其注入到所有生成的二进制文件中，而不是依赖硬编码的版本号。

#### 场景：从 Git tag 构建正式 Release
- **当** 开发者创建符合 `vX.Y.Z` 格式的 Git tag（如 `v4.0.0`）
- **并且** 推送该 tag 到远程仓库
- **那么** GitHub Actions 自动触发 Release 构建
- **并且** 所有生成的二进制文件（Windows、Linux、macOS 的 CLI 与 GUI）的版本号为 `4.0.0.0`
- **并且** 程序运行时显示的版本号（`--version` 与关于对话框）为 `4.0.0.0`

#### 场景：本地开发构建（有 Git tag）
- **当** 开发者在本地克隆的 Git 仓库中执行 Rust 构建命令（如 `cargo build` 或 `make build`）
- **并且** 当前 commit 有对应的 tag（如 `v4.0.0`）
- **那么** 构建生成的二进制文件版本号为 `4.0.0.0`

#### 场景：本地开发构建（无 Git tag）
- **当** 开发者在本地克隆的 Git 仓库中执行构建命令
- **并且** 当前 commit 没有对应的 tag
- **那么** 构建生成的二进制文件版本号为 `0.0.0-dev.{commits}.{sha}`
- **并且** 构建不会失败，可以正常运行和调试

#### 场景：CI 构建非 tag commit
- **当** 开发者推送 commit 到远程仓库（非 tag）
- **那么** GitHub Actions 触发 CI 构建
- **并且** 所有生成的二进制文件版本号为开发版本格式（如 `0.0.0-dev.42.abc1234`）
- **并且** 构建不会失败

#### 场景：版本号在程序中可访问
- **当** 程序代码需要获取当前版本号
- **那么** 可以通过构建脚本注入的版本常量访问版本号
- **并且** 该版本号与二进制版本元数据及 `--version` 输出一致
- **并且** 版本号格式为 `X.Y.Z.0` 或 `X.Y.Z.0-prerelease`（正式/预发布），或 `0.0.0-dev.{commits}.{sha}`（开发构建）

### 需求：统一的版本号配置
系统必须使用单一的版本号配置机制，避免在多个文件中重复定义版本号。

#### 场景：全局版本号配置
- **当** 项目需要配置版本号生成规则
- **那么** 版本生成算法必须集中在共享构建脚本中，工作区根 `Cargo.toml` 只声明各 crate 继承的静态版本
- **并且** 各 crate 的 `build.rs` 调用同一共享脚本取得版本并注入 `IMEWL_VERSION`，不重复实现版本算法
- **并且** 不需要在每个 crate 中重复配置版本号

#### 场景：移除硬编码版本号
- **当** 开发者查看源代码
- **那么** 不应在以下位置找到硬编码的版本号字符串：
  - Rust 源文件中的版本号常量（应从构建脚本注入的 `IMEWL_VERSION` 读取）
  - 各 crate 的 `Cargo.toml` 中重复书写的版本号字面量（应通过 `version.workspace = true` 继承工作区 `[workspace.package]` 声明的静态版本）
- **并且** 运行时与 `--version` 使用的版本号由构建脚本计算，不由 Cargo 清单在构建期改写
- **但是** 允许在文档和注释中包含示例版本号

### 需求：版本号格式规范
系统必须遵循统一的版本号格式规范，确保版本号的可读性和一致性。

#### 场景：Git tag 格式验证
- **当** 开发者创建 Git tag 用于发布
- **那么** tag 名称必须符合格式 `vX.Y.Z`，其中 X、Y、Z 为非负整数
- **并且** 可选支持预发布标识符，如 `vX.Y.Z-beta.1`、`vX.Y.Z-rc.2`
- **并且** 如果触发 Release 的 tag 名称格式不正确，Release 构建必须失败并提示错误（版本脚本对历史中同时存在的其他无效 tag 仍按「无效 tag 警告」忽略）

#### 场景：程序集版本号格式
- **当** 构建生成二进制文件
- **那么** 版本号格式为 `X.Y.Z.0`（正式版本）或 `X.Y.Z.0-prerelease`（预发布版本），开发构建为 `0.0.0-dev.{commits}.{sha}`
- **并且** 存在版本元数据的产物（Windows PE 版本资源、macOS `.app` 的 `Info.plist`）与二进制内嵌版本号一致；ELF/Mach-O 等无独立版本元数据的产物以 `--version` 输出为准
- **并且** 版本信息可包含额外的元数据（如 commit SHA）

#### 场景：开发版本号格式
- **当** 构建不是从 Git tag 触发
- **那么** 版本号格式为 `0.0.0-dev.{commits}.{sha}`
- **并且** `{commits}` 为从最近 tag 到当前 commit 的提交数
- **并且** `{sha}` 为当前 commit 的短 SHA（7 位）

### 需求：多平台版本号一致性
系统必须确保所有平台的二进制文件使用相同的版本号生成机制和格式。

#### 场景：跨平台版本号验证
- **当** 从同一个 Git tag 构建所有平台的二进制文件
- **那么** 以下平台的版本号必须完全一致：
  - Windows x86、x64、arm64 CLI
  - Windows x86、x64、arm64 GUI
  - Linux x64、arm64 CLI
  - Linux x64、arm64 GUI
  - macOS x64、arm64 CLI
  - macOS x64、arm64 GUI
- **并且** 所有二进制文件运行 `--version` 或在“关于”对话框中显示的版本号相同

#### 场景：macOS 应用包版本号
- **当** 构建 macOS 应用包（.app）
- **那么** `Info.plist` 中的 `CFBundleVersion` 和 `CFBundleShortVersionString` 必须由打包脚本按构建版本号生成并与二进制版本号一致
- **并且** 在 macOS Finder 中查看应用信息时，显示的版本号正确

### 需求：构建环境容错性
系统必须在各种构建环境中都能可靠工作，包括 CI/CD 环境和本地开发环境。

#### 场景：完整 Git history 可用
- **当** 在 GitHub Actions 中执行构建
- **那么** 必须使用 checkout action 并设置 `fetch-depth: 0`
- **并且** 必须获取所有 Git tags
- **并且** 版本号脚本能够访问完整的 Git 历史和 tag 信息

#### 场景：Git 不可用时的后备机制
- **当** 在非 Git 环境中执行构建（如从源码包构建）
- **那么** 构建不应失败
- **并且** 使用默认版本号 `0.0.0`
- **并且** 在构建日志中记录警告信息

#### 场景：浅克隆场景处理
- **当** Git 仓库是浅克隆（shallow clone）
- **并且** 没有包含版本 tag
- **那么** 构建不应失败
- **并且** 使用开发版本号格式
- **并且** 在构建日志中记录警告信息

### 需求：版本号验证和日志
系统必须在构建过程中验证版本号的正确性，并提供清晰的日志输出。

#### 场景：构建时显示版本号
- **当** 执行构建命令
- **那么** 在构建日志中输出当前使用的版本号
- **并且** 输出格式为：`Building version: X.Y.Z.W` 或 `Building version: X.Y.Z.W-prerelease`
- **并且** 如果版本号来自 Git tag，输出 tag 名称

#### 场景：版本号冲突检测
- **当** Git 仓库中存在多个 tag 指向同一个 commit
- **那么** 版本号脚本选择语义化版本最高的 tag
- **并且** 在构建日志中记录所有候选 tag

#### 场景：无效 tag 警告
- **当** Git 历史中存在不符合 `vX.Y.Z` 格式、且未触发当前 Release 的 tag
- **那么** 版本号脚本忽略这些无效 tag
- **并且** 在构建日志中记录警告信息
- **但是** 构建不应失败

## ADDED Requirements

### Requirement: Rust 工具链构建与测试
系统 MUST 仅使用 Rust 工具链（Cargo）构建与测试全部工作区 crate，不要求安装 .NET SDK 或 .NET 运行时；Makefile 目标必须封装 `cargo build`、`cargo test`、`cargo fmt --check`、`cargo clippy` 与集成测试脚本，CI 流程使用 Rust 工具链执行 lint、构建、单元测试与集成测试。

#### Scenario: 无 .NET 环境完成构建与测试
- **WHEN** 在未安装 dotnet 的机器上检出仓库并执行 `make build` 与 `make test`
- **THEN** 构建成功生成 CLI 与 GUI 二进制，单元测试全部通过（跳过标记的慢速测试除外）

#### Scenario: CI 使用 Rust 工具链
- **WHEN** 开发者推送提交到远程仓库
- **THEN** CI 使用 Rust 工具链执行格式/静态检查、Release 构建、单元测试，并在 Linux 与 macOS 上执行集成测试，不调用 dotnet 命令

#### Scenario: 代码格式与静态检查
- **WHEN** 执行 `make lint`
- **THEN** 系统运行 `cargo fmt --check` 与 `cargo clippy` 并在存在格式或静态检查问题时返回非零退出码

### Requirement: 跨平台发布产物
系统 MUST 在推送 `v*.*.*` tag 时通过 Release 工作流构建并发布现有平台覆盖的产物：Windows x86/x64/arm64 压缩包含 CLI 与 GUI、Linux x64/arm64 压缩包含 CLI 与 GUI、macOS x64/arm64 的 CLI 压缩包与 GUI `.app` 压缩包；同时生成变更日志并创建 GitHub Release。

#### Scenario: tag 触发 Release 构建
- **WHEN** 维护者推送符合格式的 `vX.Y.Z` tag
- **THEN** Release 工作流为全部目标平台构建 CLI 与 GUI 产物、生成变更日志、上传所有产物并创建 GitHub Release

#### Scenario: 预发布 tag 标记为预发布
- **WHEN** 推送的 tag 名称包含 alpha、beta 或 rc
- **THEN** 创建的 GitHub Release 标记为 prerelease

### Requirement: 移除 .NET 构建依赖
仓库与构建流程 MUST NOT 保留或调用任何 C#/.NET 工程、解决方案、MSBuild 配置、.NET 测试工程或 dotnet 命令；构建文档与脚本中不得再要求安装 .NET SDK。

#### Scenario: 仓库不再包含 .NET 工程
- **WHEN** 检查仓库文件与 Makefile、CI/Release 工作流
- **THEN** 不存在 `.csproj`、`.sln`、`Directory.Build.props`、`test.runsettings` 等 .NET 工程文件，也不存在 dotnet 构建、测试或发布步骤

### Requirement: 净室工作区与参考实现隔离
系统 MUST 在净室工作区中完成实现：实施开始时清除仓库内全部 C# 源码、.NET 工程与 .NET 单元测试，仅保留集成测试与数据资产；外部参考目录仅用于行为研究，不得进入构建、测试或运行时链路；Rust 实现与测试必须独立编写。

#### Scenario: 实施前清空源码并保留集成测试
- **WHEN** 开始实施重写
- **THEN** 当前仓库中全部 C# 源码、`.sln`/`.csproj`/`Directory.Build.props`/`test.runsettings`、.NET 单元测试与 dotnet 构建脚本被删除
- **AND** `tests/integration` 集成测试与期望输出原样保留，码表/简繁映射与测试夹具作为数据资产迁移到 Rust 工程

#### Scenario: 参考实现不参与构建与测试
- **WHEN** 执行 `make build`、`make test` 或 `make integration-test`
- **THEN** 构建、测试与交付二进制不读取、不编译、不调用外部 C# 参考仓库；Rust 实现代码不由 C# 源码复制而来
- **AND** 可选的新旧差分校验仅作为独立开发验证脚本在外部手动运行
