# Design

## Context

动机与范围见 `proposal.md`。本设计面向**净室重写**：

- 实施开始时，当前仓库清空全部 C# 源码、`.sln`/`.csproj`、Source Generator、.NET 单元测试与旧 .NET 构建/测试脚本；仅保留 `tests/integration`（集成测试脚本、用例与期望输出）以及作为数据资产保留/迁移的内嵌码表、简繁映射与测试夹具。
- 最新 C# 参考实现位于外部目录 `/code/studyzy/imewlconverter_csharp`，仅作为每个实现 Agent 的只读行为参考；不复制其源码到本仓库，不被构建、测试或运行时引用。
- 外部可观察行为基线由以下共同定义：变更中的 delta specs、保留的集成测试期望文件、以及从参考 CLI 采集的契约金样（退出码、JSON、格式清单、帮助/错误文案、代表性导出字节）。实现可自由采用现代 Rust 生态与架构重构，不要求镜像旧 .NET 分层或内部 API。

外部约束：离线运行（除可选 LLM 词频）；码表内嵌；保持 60 个格式 ID 与 58 导入/51 导出集合；严格 CLI 契约；发布平台覆盖 Windows x86/x64/arm64、Linux x64/arm64、macOS x64/arm64。

## Goals / Non-Goals

**Goals:**

- 建立干净、现代、符合 Rust 习惯的 Cargo 工作区，以单一核心实现同时服务 CLI 与 Slint 桌面 GUI。
- 通过净室实现达到与参考行为基线可验证的等价：60 种格式、转换管道、过滤、编码生成、简繁转换、词频/LLM、CLI 契约与 GUI 功能。
- 构建、测试、CI 与发布链路完全基于 Rust 工具链，交付物不含任何 C#/.NET 依赖。
- 集成测试与数据资产持续作为回归基准；测试代码依据规格与行为基线重新编写，确保净室边界清晰。

**Non-Goals:**

- 不复制、翻译或逐行改写 C# 参考实现源码；不保留旧 .NET 单元测试代码、旧项目结构或内部 API 兼容层。
- 不新增词库格式、编码类型、过滤条件或 CLI 选项；不改变 `--json` schema 与退出码契约。
- 不复刻 WinForms/Avalonia 的像素级界面或旧控件树；Slint GUI 以功能等价为目标。
- 不新增代码签名/公证、安装包（msi/dmg/AppImage）等现有发布流程之外的分发能力。

## Decisions

### 1. 净室边界与协作方式

- 源码隔离：当前仓库只承载 Rust 实现、规格/文档、集成测试与数据资产；C# 参考实现始终留在 `/code/studyzy/imewlconverter_csharp`，Agent 可读取其行为与格式细节以理解规格，但所有 Rust 代码与测试必须独立编写；禁止把 C# 代码、命名空间、注释或生成代码拷贝进仓库。
- 行为固化：实现某能力前，先把参考行为写成规格/契约测试（JSON 形状、退出码、期望输出、格式元数据快照等）；无法仅从规格确定的细节通过运行参考 CLI/样本文件观察并补充到测试夹具中，而不是参考内部实现结构。
- 验证隔离：`make build`、`make test`、`make integration-test` 永不调用参考仓库；可选的新旧差分校验脚本作为独立开发工具，在需要时从外部参考仓库构建并运行参考 CLI，与本地 Rust CLI 对比字节/退出码/JSON。
- 数据资产：码表、简繁映射、测试夹具与集成期望文件按数据文件迁移并记录来源；它们的格式/内容属于兼容性输入，不视为 C# 实现代码。

### 2. 现代 Rust 工作区与架构

按职责而非旧项目布局组织为 5 个 crate（工作区统一 `resolver = "3"`、Rust 2024 edition、共享 `[workspace.dependencies]`）：

| crate | 职责 |
|---|---|
| `imewl-core` | 领域模型（`WordEntry`、`WordCode`、`CodeType`、`SortType`、`ChineseConversionMode`）、选项 DTO（`ConversionOptions`、`FilterConfig`、`CodeGenerationOptions`、`ExportOptions`、`ImportOptions`）、格式 trait 与元数据、`ConversionPipeline`、过滤器、编码生成器、简繁转换、词频生成（含 LLM）、错误类型与版本常量 |
| `imewl-codedata` | 编译内嵌的只读码表与 S2T/T2S 映射（`include_str!` + `OnceLock`，无全局可变状态） |
| `imewl-formats` | 全部 Importer/Exporter 与格式专属编解码；声明式宏生成静态格式注册表 |
| `imewl-app` | 共享应用服务（格式识别、请求组装、过滤/词频/双拼/自定义格式参数解析、预览、拆分/合并、设置存储抽象）、完整 CLI 实现（clap 解析、输出写入器、退出码、`--json`）、`imewlconverter` 二进制入口（`src/bin/imewlconverter.rs`） |
| `imewl-gui` | Slint 视图与对话框、GUI 状态模型、工作线程调度、设置持久化、打包资源；`imewlconverter-gui` 二进制（带参数时委托 `imewl-app` 的 CLI 运行器） |

Rust 惯用重构：用枚举/模式匹配表达 `CodeType`、`SortType`、`ConversionOptions` 等封闭选项；trait 只保留 IO/格式与词频生成等真正可替换点；格式注册采用 `macro_rules!` 集中清单（编译期静态表，无运行时反射/DI 容器）；错误使用 `thiserror` 具名变体并以 `Result` 传播，避免 `unwrap`/`panic` 出现在用户输入路径。

考虑过的备选：沿用旧 7 项目一一对应分层（无收益且将旧结构强加给 Rust）；拆分为 100+ 格式小 crate（编译与维护成本高）；使用运行时插件动态加载（违反静态发布与单一二进制目标）。

### 3. 关键技术选型

| 领域 | 选型 | 理由 |
|---|---|---|
| CLI 解析 | `clap` 4（builder/derive） | 成熟、错误信息可控；通过 `try_parse` 关闭自动退出并映射到既有 `CliError`/退出码 |
| 异步与 HTTP | `tokio` + `reqwest`（rustls） | 现代主流异步运行时/TLS，纯 Rust 无需 OpenSSL；`tokio` 仅用于 CLI 异步主流程、LLM 请求与 GUI 工作线程运行时 |
| 序列化/错误/日志 | `serde`、`serde_json`、`thiserror`、`tracing` | 结构化 JSON 契约与错误分类；`tracing` 支持 `--verbose`/`IMEWL_DEBUG` 诊断且可关闭输出 |
| 编码 | `encoding_rs`、`chardetng` | 覆盖 UTF-8/UTF-16/GBK/GB18030/Big5；BOM/UTF 判定后再做启发式探测 |
| 压缩/容器 | `zip`、`flate2`、`zstd`（流 API） | 纯 Rust/轻量绑定，覆盖 scel/qcel zip、qpyd zlib、ld2 deflate、libimebin zstd |
| XML/正则/Unicode | `quick-xml`、`regex`、`unicode-segmentation` | 覆盖 MsPinyin/MacPlist XML、过滤与嗅探正则、首 grapheme CJK 判定 |
| WeType LevelDB | 纯 Rust 自实现表/键值编解码 + `snap` + `crc32c` + `sysinfo` | 避免 C++ LevelDB 构建依赖；保持与现有 WeType 目录词库字节布局兼容；`sysinfo` 做进程检测与终止 |
| GUI | `slint` + `rfd` + `directories` | 单代码库原生跨平台、编译进二进制无 WebView 依赖；`rfd` 提供原生文件对话框；`directories` 解析配置目录 |
| 版本注入 | 共享 `build/version.rs` + 各 crate `build.rs`（Windows 资源用 `winresource`） | 从 Git tag 计算并注入 `IMEWL_VERSION`，满足 build-system 规范 |
| 测试 | 内置 `cargo test` + `insta`（快照）+ `assert_cmd`（CLI 进程契约） | 现代 Rust 快照/命令断言适合固化 JSON、清单、退出码与人读文案；避免重型 mock 框架 |
| 发布构建 | Cargo workspace profiles（`lto`/`strip`）、`Cargo.lock` 提交；CI 用 rustup/cargo 缓存 | 可复现与体积控制；替代 dotnet single-file publish |

依赖选择优先纯 Rust、活跃维护、许可兼容且在 Windows/Linux/macOS 三个平台可编译；引入前检查是否存在 C/C++ 系统库链接需求。

### 4. 异步转换管道与取消/进度

- `ConversionPipeline::execute(request, progress_sink, cancel_token)` 为 `async fn`：阶段顺序固定为 Import → Filter → ChineseConvert → WordRank → CodeGen → Shuangpin → RemoveEmpty → Export；合并与逐文件模式共享同一词条转换服务。
- 取消使用 `tokio_util::sync::CancellationToken`，在阶段边界与逐条循环中检查 `is_cancelled()`；进度通过 `async`/同步回调或 `tokio::sync::mpsc` 发送阶段名与计数，由 CLI 输出器或 GUI 事件循环消费。
- CLI 使用 `#[tokio::main]` 单线程/当前线程运行器即可；CPU 密集型编码生成与格式解析不阻塞 GUI：GUI 在独立 OS 线程上创建小型 tokio runtime 执行转换，通过通道 + `slint::invoke_from_event_loop` 回报进度与结果，取消按钮触发同一 `CancellationToken`。
- 默认顺序处理保持输出顺序、进度与随机/排序行为确定；不默认引入 rayon 并行，除非性能基线需要且不改变可观察顺序。
- LLM 词频生成按批（50 条、仅词频为 0 的词条）异步请求；失败以未捕获内部错误传播（error.code 为 internal-error，CLI 退出码 4），不静默降级。请求日志/调试信息仅在 verbose/debug 模式输出，绝不打印 API Key。

### 5. CLI 契约与错误模型

- 定义结构化 `CliError { code, message, target }`，`code` 与既有枚举一一对应（missing-option、unknown-format、invalid-filter、invalid-spec、invalid-rank、invalid-shuangpin、input-not-found、conversion-failed、internal-error），退出码映射：成功 0、用法 1、输入 2、部分失败 3、内部错误 4。
- clap 声明与原版一致的长/短选项与位置参数 `input-files...`，允许选项与位置参数交错；解析前先扫描旧冒号格式（`-i:` 等）并输出逐字对齐的迁移提示返回 1；`try_parse` 失败统一转换为可读错误与退出码 1，不沿用 clap 默认退出。
- 帮助输出与参考 CLI 的 `tests/golden/cli/help.txt` 逐字节一致（System.CommandLine 风格的 Description/Usage/Arguments/Options 四段）；`--version`/`-v` 输出版本号（build-system 规范格式）。人读输出保持既有文案（“转换完成: 导入 X 条, 过滤 Y 条, 导出 Z 条”、“错误: <消息>”+“使用 --help 查看帮助信息”、legacy 对照表）；`--json` 用 `serde` 结构体固定字段与顺序、pretty 2 空格、非 ASCII 不转义、`target` 缺失时省略。
- 进度写 stderr：`std::io::IsTerminal` 判断终端；终端时 `\r` 行内刷新，重定向默认静默，`--verbose`（含 `--json --verbose`）逐行输出；`--json` 默认不输出进度。
- 环境变量：`IMEWL_LLM_KEY` 作为 `--llm-key` 缺省；`IMEWL_DEBUG=1` 时输出错误链/backtrace，默认禁止堆栈外泄；panic 通过 `catch_unwind` 兜底映射为 `internal-error`/4。

### 6. 编码、格式与特殊数据布局

- 编码检测复现“BOM/UTF 合法性 → 既有判定规则 → chardetng 兜底”的顺序，并用保留夹具回归；各 exporter 显式声明默认输出编码与 BOM/换行策略，期望文件逐字节验证。
- 文本格式与 self 自定义格式由规格（字段顺序/分隔符/位置/显示开关）直接实现；二进制与压缩格式（scel/qcel、qpyd、bdict、bcd、uwl、qj、libimebin、gboard/gboardbin、ld2、rimedb 等）按格式文档与参考行为独立实现，用样本做导入/导出往返与 golden bytes 校验；libimebin 的 zstd 流参数需与参考输出字节兼容。
- XML（MsPinyin、MacPlist）用 `quick-xml` 按期望节点顺序/命名空间序列化；Rime/Wanxiang 行式 YAML 子集按行规则处理。
- WeType 目录型词库：独立实现 LevelDB 风格读/写、键值与词条值编解码、Snappy 压缩与 CRC32C 校验、目录解析（Windows `AppData/LocalLow/TENCENT/WeType`、macOS `Library/Application Support/WeType`）、写入前备份、独占锁、merge/replace 语义与进程互斥（`--kill-ime`/GUI 询问）；用临时目录模拟锁冲突与备份回归。
- 内嵌码表从迁移后的数据资产加载，所有映射只读；不依赖网络或外部文件。

### 7. 版本、构建、CI 与发布

- 共享版本脚本按 build-system 规范计算版本：命中 `vX.Y.Z[-pre]` tag 输出 `X.Y.Z.0[-pre]`；非 tag 输出 `0.0.0-dev.{commits}.{sha}`（commits 为最近可达 tag 至 HEAD 的提交数，无 tag 用总提交数；sha 取 7 位）；无 git/浅克隆无 tag 输出 `0.0.0` 并告警；多 tag 同 commit 取语义化最高者；非法 tag 忽略并告警。
- 版本通过 `cargo:rustc-env=IMEWL_VERSION` 注入 `imewl-core`，供 `--version` 与 GUI 关于对话框读取；构建脚本输出 `Building version: ...` 日志；Windows PE 版本资源由二进制 build.rs 用同一脚本 + `winresource` 生成；macOS `.app` 打包脚本由构建版本写入 `Info.plist`。
- `Makefile` 目标包装 `cargo build/test/fmt/clippy`、集成测试与打包脚本；CI 删除 dotnet/NuGet 步骤，改为 Rust toolchain + cargo 缓存，在 Linux/macOS 执行单元与集成测试；Release workflow 保持 tag 触发、平台矩阵（Windows x86/x64/arm64、Linux x64/arm64、macOS x64/arm64）构建 CLI+GUI、changelog 与 GitHub Release（含 prerelease 标记）。
- 平台构建策略：Windows x86 使用 `i686-pc-windows-msvc`（Slint 软件渲染）；Linux arm64 使用 arm64 runner 或 `cross` 交叉构建；macOS 在 `macos-latest` 上分别构建 `x86_64-apple-darwin` 与 `aarch64-apple-darwin`。实现初期先做最小 Slint 应用的目标平台构建 spike。

### 8. Slint 桌面 GUI

- 单一 GUI 工程用 `.slint` 文件（`slint-build` 编译）定义主窗口与对话框：文件选择/拖放、格式下拉（按 sort_order）、双拼方案、仅目标为目录型格式时显示的 WeType 选项、合并/流式/直接导出/精简显示开关、进度条、结果预览与状态栏、取消；对话框含过滤配置、简繁转换模式、词频/LLM 设置、Rime 编码类型、自定义格式/码表与导入编码、二笔类型、小小编码类型、短语格式、ld2 编码、结果排序、拆分/合并词库、帮助/关于。
- GUI 仅负责交互状态，格式识别、请求组装、预览截断（200000 阈值、首尾 100000）、拆分合并、WeType 路径/进程流程均复用 `imewl-app` 共享服务；LLM 配置序列化到平台配置目录的 JSON 文件，Key 输入框使用密码输入类型并以掩码回显。
- 原生文件/目录对话框用 `rfd`；拖放由 Slint drop 事件读取本地路径。GUI 启动时若有命令行参数：Windows 调用 `AttachConsole(ATTACH_PARENT_PROCESS)`（`windows-sys`），成功或非 Windows 平台则调用 `imewl-app` CLI 运行器并返回其退出码；无参数或无法附着控制台时进入 Slint 事件循环。
- 打包：Windows 输出 `imewlconverter-gui.exe`；macOS 生成带 `Info.plist`、图标与可执行文件的 `.app` bundle；Linux 输出二进制并随 CLI 打入 tar.gz。

### 9. 测试、契约与差分验证

- **契约/快照测试**：用 `insta` 固化 `--list-formats`/`--json` 成功失败输出、格式元数据（60 ID、58/51 方向、排序、isBinary/extension/isDirectory）、过滤/双拼/词频解析错误与退出码；用 `assert_cmd` 做 CLI 端到端进程断言（参数组合、legacy 提示、env 变量、stdout/stderr 分流）。
- **单元与属性测试**：依据规格与行为基线重新编写各模块测试（编码生成、过滤器、简繁转换、双拼、编码检测、解析器）；对可往返格式与纯变换函数使用属性/往返测试（如导出再导入一致性），不移植旧 xUnit 测试代码。
- **格式与管道测试**：使用迁移后的数据夹具与 `tests/integration/test-cases` 期望文件；二进制格式以 golden bytes/往返测试覆盖；管道测试覆盖阶段顺序、合并/逐文件/流、排序、错误累积、取消与进度。
- **集成测试**：保留 `tests/integration` 用例、期望与脚本，仅把执行命令指向新构建的 `imewlconverter` 二进制并保留断言；`cli-baseline.sh` 保留全部退出码/消息/JSON/双拼断言。
- **外部差分校验**：独立脚本在 `/code/studyzy/imewlconverter_csharp` 构建参考 CLI（该步骤需要 .NET，仅用于开发验证），对全格式矩阵与代表性选项比较新旧输出字节、计数、退出码与 JSON；差分结果不进入常规构建/测试依赖。
- **GUI 验证**：共享应用层以无头测试覆盖；Slint 界面以跨平台冒烟脚本与人工清单验证主窗口、对话框、保存/导出、拆分合并、WeType 流程与 CLI 委托；旧 WinForms UIAutomation 脚本不作为复用前提。

## Risks / Trade-offs

- [净室信息隔离下可能遗漏参考实现中未言明的隐式行为] → 在实现前把可观察行为写进规格/金样；保留全部集成测试期望；外部差分校验覆盖全矩阵；建立“规格场景 ↔ 测试”核对表并在最终验证逐项确认。
- [数据资产（码表/夹具）迁移不完整或来源不清] → 迁移时记录文件清单与校验和并提交数据来源说明；测试断言码表条目数量与关键样例；禁止从未经确认的外部来源替换数据。
- [clap 与旧 System.CommandLine 的帮助/错误文案差异] → 解析失败统一捕获映射、自定义错误与 legacy 提示、帮助模板显式包含 USAGE/OPTIONS/EXAMPLES/格式列表；用快照与 `cli-baseline.sh` 锁定文案。
- [libimebin zstd 输出逐字节兼容] → 以 golden bytes 夹具和往返测试锁定；必要时使用 `zstd` 流 API 对齐压缩等级/帧参数，而非依赖默认便捷压缩。
- [编码自动识别差异] → 复现 BOM/UTF 判定 + 既有规则 + chardetng 兜底；用 GBK/Big5/UTF-16/无 BOM 夹具回归；self/ld2 提供显式编码配置。
- [WeType 目录型 LevelDB 字节布局、锁与进程保护跨平台差异] → 纯 Rust 实现并用样本目录做往返/合并/覆盖测试；锁冲突与 `--kill-ime` 用临时目录与可控进程场景验证；写入前强制备份；Windows/macOS 做手工端到端检查。
- [现代依赖带来的体积/构建矩阵风险（tokio/reqwest/Slint/zstd 交叉编译）] → 初期 spike 各目标三元组最小构建；优先 rustls 与纯 Rust 依赖；必要时拆分 CLI/GUI 构建步骤定位问题；选择平台 runner（如 arm64 runner）满足矩阵。
- [Slint GUI 功能覆盖或自动化测试替代不完整] → 以 desktop-gui 规格与 GUI 检查清单逐项核对；共享逻辑无头测试优先；冒烟脚本 + 人工清单覆盖三平台；不依赖旧 WinForms 自动化。
- [版本注入脚本与 MinVer 规则差异] → 版本算法集中共享并覆盖 tag/预发布/开发/无 git/浅克隆/多 tag/非法 tag 单元测试；CLI、GUI、bundle 与 PE 资源读取同一版本源。
- [一次性重写范围大导致中途不可运行] → 按“骨架/核心 → 格式波次 → CLI → GUI → 发布”的纵向可验证切片推进，每步以契约/夹具测试作为完成门槛；保持单一分支/PR，未通过全量验证前不发布。

## Migration Plan

1. **净室重置与数据资产迁移**：保留 `tests/integration`；将码表/简繁映射与所需测试夹具作为数据资产迁入新数据目录并记录清单；删除 `src/` 全部 C# 源码/工程、旧单元测试、`*.sln`/`*.csproj`/`Directory.Build.props`/`test.runsettings` 与旧 dotnet 构建脚本；提交干净的净室基线。
2. **采集契约金样与差分工具**：在外部参考仓库构建/运行参考 CLI，采集格式清单、JSON、退出码、帮助/错误文案与代表性导出金样到测试固件；编写外部手动差分校验脚本（不在常规构建中运行）。
3. **Rust 工作区与核心**：建立 5 crate 工作区、依赖与版本脚本；实现领域模型、内嵌码表、过滤器、简繁转换、词频/LLM、编码生成、双拼与异步转换管道；依据规格编写契约/单元/属性测试。
4. **格式与管道波次**：先文本与 self，再常见二进制/压缩格式，再 gboard/libime/ld2/rimedb 等特殊格式，最后 WeType 目录型 LevelDB；每波用数据夹具与 golden/往返测试验收。
5. **应用层与 CLI**：实现参数映射、识别、预览、拆分合并、CLI 解析/输出/退出码/JSON 与 GUI 委托入口；保留并改接 `tests/integration` 与 `cli-baseline.sh`，全部通过。
6. **Slint GUI**：实现主窗口、各配置对话框、设置持久化、WeType 流程、命令委托与三平台打包；完成冒烟与人工清单验证。
7. **构建/CI/发布/文档切换**：重写 Makefile、CI/Release workflow、版本元数据生成、bundle 与压缩包脚本；更新 README、MIGRATION、RELEASING、AGENTS.md、openspec/project.md。
8. **差分校验与净室验收**：运行外部全矩阵差分校验并修复差异；确认仓库无 C#/.NET 源码、工程或构建引用且构建/测试不访问参考仓库；在未安装 dotnet 的环境执行 `make build-all/test/lint/integration-test`；核对版本与产物一致性。
9. **回滚策略**：单一主题分支/PR，未验证通过前不发布；旧实现保留于外部参考仓库与 git 历史，可整体 revert。词库格式不变，无用户数据迁移需求；新 GUI 仅新增 LLM 配置持久化文件。

## Open Questions

- Slint 界面的视觉主题、字体与布局细节可后续迭代，不改变规格要求的交互行为与控件集合。
- Linux 额外分发渠道（AppImage/Flatpak/deb）与 macOS 公证等分发增强不在本次范围内，可在后续变更评估。
