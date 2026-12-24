# 项目上下文

## 目的

深蓝词库转换（IME WL Converter）是一款跨平台的输入法词库转换工具，旨在帮助用户在不同输入法之间轻松转换词库格式。该项目注册了 60 种词库格式（58 种可导入、51 种可导出），包括搜狗拼音、QQ拼音、Rime、微软拼音、谷歌拼音等，覆盖拼音、五笔、郑码、仓颉、注音等多种编码方式。

核心功能：
- 批量转换多个词库文件
- 命令行模式支持自动化处理
- 跨平台支持（Windows、Linux、macOS）
- 支持 PC 端和移动端输入法格式
- 提供 Slint GUI 界面和命令行工具

## 技术栈

### 核心技术
- **Rust 2024 edition** - 主要开发语言（Cargo workspace，`resolver = "3"`）
- **Cargo** - 构建系统与依赖管理（`Cargo.toml` + 已提交的 `Cargo.lock`）
- **Slint** - 单一跨平台桌面 GUI（历史：替代旧 WinForms 与 Avalonia 双 GUI）

### 项目结构（5 crate Cargo workspace）
- **crates/imewl-core** - 领域模型（`WordEntry`、`WordCode`、`CodeType`、`SortType`、`ChineseConversionMode`）、选项 DTO、格式 trait 与元数据、异步 `ConversionPipeline`、过滤器、编码生成、简繁转换、词频生成（含 LLM）、错误类型与版本常量
- **crates/imewl-codedata** - `include_str!` + `OnceLock` 内嵌 10 个只读码表与简繁映射（数据在 `data/codetables/`）
- **crates/imewl-formats** - 60 种格式的 Importer/Exporter、格式识别（扩展名别名 + 内容嗅探）与 `macro_rules!` 静态注册表
- **crates/imewl-app** - 共享应用服务（格式识别、请求组装、参数映射、预览、拆分/合并、设置存储）+ clap CLI（`imewlconverter` 二进制）
- **crates/imewl-gui** - Slint GUI（`imewlconverter-gui` 二进制，带参数时委托 `imewl-app` 的 CLI 运行器）
- **build/version.rs 与各 crate build.rs** - 共享版本计算并注入 `IMEWL_VERSION`
- **data/codetables/** - 码表与简繁映射数据文件（数据资产，来源与校验和见 `docs/data-assets.md`）
- **tests/integration/** - 保留的集成测试脚本、用例与期望输出
- **tools/** - 外部手动差分校验工具，不参与常规构建、测试或 CI
- 外部参考仓库 `/code/studyzy/imewlconverter_csharp` 只读，仅作行为参考，不进入本仓库构建、测试或运行链路

### 主要依赖 crate
- **clap 4 / tokio + tokio-util / reqwest(rustls) / serde + serde_json / thiserror / tracing** - CLI 解析、异步运行时、可选 LLM 请求、序列化、错误分类与诊断日志
- **encoding_rs / chardetng** - 字符编码检测（BOM/UTF 判定 → 既有规则 → chardetng 兜底）
- **zip / flate2 / zstd / quick-xml / regex / unicode-segmentation** - 压缩容器、XML、正则与 Unicode 处理
- **snap / crc32c / sysinfo** - WeType 目录型 LevelDB 词库（Snappy、CRC32C、进程检测）
- **slint / slint-build / rfd / directories / i-slint-common** - 跨平台 GUI 与原生文件对话框、配置目录
- **windows-sys / winresource** - Windows 控制台附着与 PE 版本资源
- **insta / assert_cmd** - 快照与 CLI 进程契约测试（dev 依赖）

### 构建和部署
- **Makefile 包装 Cargo 命令**：`build`/`build-all`/`build-release`/`build-cli`/`build-cli-release`/`build-target`、`test`/`test-release`、`lint`/`format`、`integration-test`、`package`/`package-all`/`app-mac`、`run-cmd`/`run-gui`/`run-mac`、`clean`/`clean-all`、`check-deps`/`version`/`info`/`help`
- **版本机制**：共享 `build/version.rs` + 各 crate `build.rs` 注入 `IMEWL_VERSION`；`vX.Y.Z` tag → `X.Y.Z.0`、开发版 `0.0.0-dev.{commits}.{sha}`、无 git/浅克隆无 tag → `0.0.0` 并告警；`imewl-core::VERSION`、CLI `--version`、GUI 关于、Windows PE 资源与 macOS `Info.plist` 同源
- **GitHub Actions** - `.github/workflows/ci.yml` 与 `release.yml`，使用 Rust 工具链（`dtolnay/rust-toolchain@stable`）与 cargo 缓存
- **跨平台发布** - 7 个目标三元组：Windows x86/x64/arm64（`i686`/`x86_64`/`aarch64-pc-windows-msvc`）、Linux x64/arm64（`x86_64`/`aarch64-unknown-linux-gnu`）、macOS x64/arm64（`x86_64`/`aarch64-apple-darwin`）；方案见 `docs/platform-build-spike.md`
- **打包统一入口** - `bash scripts/package.sh <target-triple> <build-dir> <dist-dir>`（Windows zip、Linux tar.gz、macOS `.app` bundle），产物命名与压缩包内容由脚本负责；`make package` 复用该入口
- CLI 与 GUI 均为原生二进制，无 .NET 运行时等分发依赖

## 项目约定

### 代码风格
- `rustfmt.toml`（edition 2024、`max_width = 100`）统一代码格式；`make format` 格式化，`make lint` 检查（`cargo fmt --all -- --check` + `cargo clippy --workspace --all-targets -- -D warnings`）
- 遵循 Rust 惯用命名与模块组织；错误用 `thiserror` 具名变体 + `Result` 传播，用户输入路径禁止 `unwrap`/`panic`

### 架构模式
- **依赖方向** - `imewl-codedata` / `imewl-core`（基础）→ `imewl-formats` → `imewl-app` → `imewl-gui`；workspace 统一 `[workspace.dependencies]`，无 DI 容器
- **统一管道** - CLI 与 Slint GUI 共用 `imewl-core` 的 `ConversionPipeline` 与 `imewl-app` 共享服务，仅在用户交互层不同（替代旧三端/双 GUI）
- **编译期格式注册** - `crates/imewl-formats/src/registry.rs` 的 `declare_formats!` 宏生成静态元数据表（ID、名称、排序、二进制/目录、扩展名、导入/导出方向）；禁止运行时反射、DI 注册与动态插件
- **模块化设计** - 主要目录：
  - `crates/imewl-core/src/` - 模型、选项、请求/结果、错误、管道与词条阶段服务
  - `crates/imewl-core/` 的 filters / 编码生成器 / 简繁转换 / 词频模块
  - `crates/imewl-formats/src/` - 各格式 Importer/Exporter、注册表与格式识别
  - `data/codetables/` - 内嵌码表与简繁映射文件
  - `crates/imewl-app/` 与 `crates/imewl-gui/` - 共享应用服务、CLI 与 Slint 视图
- **可扩展架构** - 添加格式只需实现 Importer/Exporter trait 并在 `declare_formats!` 集中清单加一条，元数据由注册表快照测试核对

### 测试策略
- 使用 **`cargo test` + `insta`（快照）+ `assert_cmd`（CLI 进程契约）**；测试位于各 crate 的 `src/`（`#[cfg(test)]`）与 `tests/`
- 集成测试：`tests/integration/`（4 个套件共 29 个用例；`cli-baseline.sh` 锁定退出码/消息/JSON/双拼断言）
- 测试可并行执行（`imewl-codedata` 的 `OnceLock` 只读表，无静态可变状态）
- GUI 验证：跨平台冒烟脚本 + 人工清单（`docs/gui-checklist.md`）
- CI 流程中自动运行单元测试与集成测试（Linux x64 与 macOS arm64）；外部差分校验按需手动执行（`tools/README.md`）

### Git 工作流
- 主分支保护，所有更改通过 Pull Request
- **提交约定**：使用中文提交信息，清晰描述变更内容
- **CI 触发**：任意分支 push 触发构建与测试（纯文档变更 `**.md`、`docs/**`、`.gitignore` 通过 paths-ignore 跳过），另支持 PR 与 workflow_dispatch
- **发布流程**：通过 GitHub Actions 在 `vX.Y.Z` tag 时自动构建多平台发布包并创建 Release
- **工件管理**：CLI 工具和 GUI 应用分别上传为构建工件，发布产物由打包脚本统一输出到 `dist/`

### 版本号管理
- **自动化生成**：`build/version.rs` 从 Git tag 计算，各 crate `build.rs` 通过 `cargo:rustc-env=IMEWL_VERSION` 注入
- **版本号格式**：
  - Git tag: `vX.Y.Z`（如 `v4.0.0`）
  - 程序版本: `X.Y.Z.0`（如 `4.0.0.0`；预发布如 `4.0.0.0-beta.1`）
  - 开发版本: `0.0.0-dev.{commits}.{sha}`
  - 无 git / 浅克隆且无 tag 信息: `0.0.0` 并告警
- 多 tag 同 commit 取语义化最高者；非法 tag 忽略并告警；Release tag 也可由 `IMEWL_RELEASE_TAG` 或 GitHub tag ref 提供；构建日志输出 `Building version: ...`
- **发布新版本**：创建并推送 Git tag 即可触发自动发布
- **禁止手动修改**：不要在代码中硬编码版本号
- 详见 `docs/RELEASING.md` 了解完整发布流程

## 领域上下文

### 输入法词库知识
- **词库格式多样性** - 不同输入法使用专有的二进制或文本格式存储词库
- **编码方案** - 项目需要理解多种中文输入编码：
  - 拼音（全拼、双拼）
  - 五笔（86、98、新世纪）
  - 郑码
  - 仓颉
  - 二笔
  - 注音
- **词频处理** - 词库通常包含词频信息，需要在转换时保留或转换
- **字符编码** - 处理 GBK、GB2312、UTF-8、UTF-16、Big5 等多种字符编码

### 常见词库格式
- **文本格式** - 如搜狗文本词库、Rime YAML 格式
- **二进制格式** - 如搜狗 scel、百度 bdict、QQ qpyd 等
- **系统格式** - 如 Windows 注册表格式、macOS plist 格式

## 重要约束

### 技术约束
- 必须保持跨平台兼容性（Windows、Linux、macOS）
- 核心库不应依赖特定平台的 UI 框架
- 需要处理大文件（词库可能包含数十万条目）
- 内存效率：批量处理时避免内存溢出
- 内嵌码表只读（`OnceLock`），禁新增 `static mut` 或静态可变字典/集合

### 兼容性约束
- **CLI 契约不变**：参数名与短选项、格式 ID、退出码 0–4、`--json` schema 1、`--list-formats`、旧冒号参数迁移提示；自 v3.4.0 起 CLI 参数为 GNU 风格（BREAKING CHANGE，旧 `-i:` 冒号格式已移除），迁移见 `docs/MIGRATION.md`
- 60 种格式（58 导入 / 51 导出）与内嵌码表数据不变；数据资产清单与来源见 `docs/data-assets.md`
- 支持旧版输入法格式的读取
- 集成测试 `tests/integration` 的用例、期望与断言保持不变

### 业务约束
- 必须准确转换词条，不能丢失或错误转换数据
- 保持词频信息的完整性
- 尊重各输入法的版权和使用条款

## 外部依赖

### Rust crate（workspace 统一版本）
- **clap / tokio / reqwest(rustls)** - CLI 解析、异步运行时与可选 LLM HTTP 请求
- **encoding_rs / chardetng** - 自动检测文件编码，处理各种字符集
- **zip / flate2 / zstd / quick-xml** - 压缩词库容器与 XML 格式
- **slint / slint-build / rfd** - 跨平台 GUI 与原生对话框
- **winresource** - Windows PE 版本资源（与 `IMEWL_VERSION` 同源）
- **insta / assert_cmd** - 快照与 CLI 契约测试
- 依赖选择优先纯 Rust 且三平台可编译；`cargo tree` 审查无强制 C/C++ 系统库链接需求

### 资源文件
- 内嵌编码映射表（`data/codetables/`，由 `imewl-codedata` 以 `include_str!` + `OnceLock` 加载）：
  - `Cangjie5.txt` - 仓颉五代编码表
  - `Zhengma.txt` - 郑码编码表
  - `Erbi.txt` - 二笔编码表
  - `Shuangpin.txt` - 双拼方案
  - `Zhuyin.txt` - 注音符号映射
  - `WordPinyin.txt` - 汉字拼音对照
  - `ChineseCode.txt` - 汉字编码表
  - `ChaoyinCodeMapping.txt` - 超音码映射
  - `S2T.txt` / `T2S.txt` - 简繁映射
- 测试夹具与期望文件位于 `tests/integration/test-cases/`；清单与校验和见 `docs/data-assets.md`

### 外部系统
- **GitHub** - 代码托管和协作
- **GitHub Actions** - CI/CD 自动化构建
- **GitHub Releases** - 分发发布版本
- 默认完全离线运行；可选 `-r llm` 词频生成会调用外部 LLM API（需 `--llm-key` 或环境变量 `IMEWL_LLM_KEY`）
- 外部参考仓库 `/code/studyzy/imewlconverter_csharp` 只读，仅用于手动差分校验，不进入常规构建/测试依赖

### 平台特定依赖
- **Windows** - `windows-sys`（AttachConsole）、`winresource`（PE 版本资源）、MSVC 工具集
- **macOS** - Slint + `rfd`、`.app` bundle 打包脚本（`scripts/create-app-bundle.sh`，`Info.plist` 版本由打包脚本写入）
- **Linux** - Slint（winit/wayland/x11 后端、`rfd` 默认 xdg-portal），CLI 与 GUI 均可构建
- 7 个目标三元组、runner 与交叉工具链方案见 `docs/platform-build-spike.md`
