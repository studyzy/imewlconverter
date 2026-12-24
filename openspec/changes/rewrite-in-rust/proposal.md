# Proposal

## Why

项目当前完全依赖 C# 与 .NET 运行时：分发需要 .NET SDK/运行时，构建依赖 MSBuild/Source Generator，Windows 与 macOS 各自维护一套 GUI（WinForms 与 Avalonia），跨平台成本高、体积大。用户要求以**净室重写（clean-room rewrite）**方式用 Rust 彻底替换现有实现：先清空本仓库全部源码（保留集成测试），以外部参考仓库 `/code/studyzy/imewlconverter_csharp` 作为行为参考，最终交付不依赖 C#/.NET 的纯 Rust 跨平台 CLI 与统一桌面 GUI；实现可自由采用现代 Rust 框架与代码层面的重构，不再受旧实现结构约束。

## What Changes

- **BREAKING** 净室工作区重置：实施开始时删除本仓库全部 C# 源码、`.sln`/`.csproj`、Source Generator、.NET 单元测试、MSBuild 配置与旧 .NET 构建/发布脚本，仅保留 `tests/integration` 集成测试与数据资产（内嵌码表/简繁映射、测试夹具、期望输出）；.NET 不再出现在构建、测试、发布或运行链路中。
- 外部参考仓库 `/code/studyzy/imewlconverter_csharp`（最新 C# 实现）仅作为每个实现 Agent 的只读行为参考，不复制其源码到本仓库，也不被构建或测试流程引用；可选差分校验在外部手动运行参考 CLI 与 Rust CLI 对比结果。
- 新增现代 Rust Cargo 工作区，按 Rust 习惯设计干净的架构（核心引擎、码表数据、格式实现、应用/CLI、Slint GUI），不要求逐层镜像旧 .NET 项目结构；CLI 与 GUI 共享同一转换实现，允许使用现代框架/库进行合理重构。
- **净室实现并保持外部行为等价**：完整覆盖现有 60 种格式（58 种可导入、51 种可导出）的格式 ID、元数据、扩展名识别与导入导出行为；实现转换管道、过滤条件与 FilterConfig、简繁转换、词频生成（固定词频与 LLM）、编码生成（拼音/双拼/五笔 86/98/新世纪/郑码/仓颉/注音/二笔/超音/自定义）、多字词规则、自定义码表与双拼方案。
- **严格保持 CLI 契约**：全部参数名与短选项、格式 ID、退出码 0–4、`--json` schema 1、`--list-formats`、旧冒号参数迁移提示、进度/错误输出与集成测试基线行为不变；CLI 二进制命名为 `imewlconverter`。
- 以单一 Slint 跨平台 GUI 替代 WinForms 与 macOS Avalonia GUI，覆盖 Windows、macOS、Linux；提供格式识别、转换与预览/导出、过滤/编码/简繁/词频配置、拆分/合并词库、微信输入法写入选项、进度取消与帮助关于；保留 GUI 二进制的命令行模式。
- 数据资产（现有码表、简繁映射、测试夹具与集成期望文件）作为数据保留并迁移到新 Rust 工程；测试代码不移植旧 .NET 单元测试，而是依据规格、参考行为与保留的集成测试重新编写。
- 以 Cargo 构建脚本从 Git tag 生成版本号并注入所有二进制；CI 与 Release 工作流改用 Rust 工具链并保持现有平台矩阵（Windows x86/x64/arm64、Linux x64/arm64、macOS x64/arm64）。

## Capabilities

### New Capabilities

- `format-support`: 60 种词库格式的注册表、元数据（ID/名称/排序/二进制/目录/扩展名）、导入导出行为、格式自动识别（扩展名与文本内容嗅探）及特殊格式（压缩、二进制、目录型 LevelDB、流式输出）。
- `conversion-pipeline`: 词条转换管道编排：导入 → 过滤 → 简繁转换 → 词频 → 编码生成 → 双拼 → 去空编码 → 导出；合并/逐文件/Stream 导出模式、进度报告、取消与按文件错误累积。
- `word-filtering`: 过滤条件 DSL 解析（`len`、`rank` 与 `rm:` 系列条件）与 FilterConfig 语义，包括移除类与替换类变换及其执行顺序。
- `code-generation`: 内置码表与所有编码类型的生成规则、多字词编码规则、自定义码表加载、双拼方案转换及简繁转换映射。
- `cli-output-contract`: CLI 退出码契约 0–4、`--json` 成功/失败/格式清单 schema、人类可读输出与进度/stderr 规则、旧参数检测与迁移提示。
- `desktop-gui`: 统一 Slint 跨平台桌面 GUI 的可见行为：文件打开/拖放与格式识别、转换与预览/直接导出、配置对话框、拆词库/合并词库、微信输入法模式与进程保护、进度/取消、帮助/关于、以及 GUI 二进制的命令行模式。

### Modified Capabilities

- `build-system`: 构建与版本号机制从 .NET/MSBuild/MinVer 切换为 Rust/Cargo 构建脚本；新增净室工作区与参考实现隔离要求；移除 .NET 专属配置与程序集版本要求；更新跨平台产物矩阵与 macOS app bundle 版本号生成。
- `llm-configuration-ui`: 将 LLM 配置界面要求从 WinForm 与 Avalonia (Mac) 改为统一 Slint 三平台 GUI，并要求持久化 Endpoint/Key/Model 且对 API Key 掩码显示。

## Impact

- 实施首步删除：`src/` 下全部 C# 源码与工程（`ImeWlConverter.*`、`IME WL Converter Win`、`ImeWlConverterCoreTest`）、`*.sln`、`*.csproj`、`Directory.Build.props`、`test.runsettings` 及旧 .NET 构建/测试脚本。
- 保留与迁移：`tests/integration` 集成测试与期望输出原样保留；码表/简繁映射资源与测试夹具作为数据资产迁入 Rust 工程的数据/夹具目录。
- 新增：现代 Rust Cargo 工作区（核心引擎、码表数据、格式实现、应用层+CLI、Slint GUI、重写后的单元/契约测试）以及 `Cargo.toml`/`Cargo.lock`。
- 外部参考：`/code/studyzy/imewlconverter_csharp` 仅作只读行为研究与可选差分校验；不进入本仓库构建、测试或运行依赖。
- 更新：`Makefile`、CI 与 Release 工作流、`README.md`、`docs/MIGRATION.md`、`docs/RELEASING.md`、发布打包脚本（macOS `.app`/Windows 压缩包/Linux 压缩包）、`AGENTS.md` 与 `openspec/project.md`。
- 运行时依赖（现代 Rust 生态）：`clap`、`tokio`+`reqwest`、`serde`/`serde_json`、`thiserror`、`tracing`、`encoding_rs`/`chardetng`、`zip`/`flate2`/`zstd`、XML 解析、`slint`、`rfd` 等；除可选 LLM 词频外全部离线运行，无外部服务依赖。
