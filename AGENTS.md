
## 快速定位

> 这是你进入项目时最先需要知道的信息。根据任务类型，跳转到对应章节。

| 你想做什么 | 入口文件/目录 |
|-----------|-------------|
| 添加新的输入法格式支持 | `crates/imewl-formats/` → 实现 Importer/Exporter，并在 `src/registry.rs` 的 `declare_formats!` 静态清单登记 |
| 修改码表/字典数据（拼音、五笔、注音等） | `data/codetables/`（10 个码表）+ `crates/imewl-codedata/`（`include_str!` + `OnceLock` 只读表） |
| 修改转换管道逻辑 | `crates/imewl-core/`（`ConversionPipeline` 与词条阶段服务） |
| 修改 CLI 参数/行为 | `crates/imewl-app/src/bin/imewlconverter.rs` 与 `crates/imewl-app/`（clap 定义、参数映射、输出写入器） |
| 查询 CLI 机器可读契约（退出码/JSON） | `crates/imewl-app/`（退出码与输出写入器）、`docs/MIGRATION.md`、`tests/integration/cli-baseline.sh` |
| 修改编码生成（拼音/五笔等） | `crates/imewl-core/` 的编码生成器模块（按 `CodeType` 枚举匹配） |
| 修改过滤器 | `crates/imewl-core/` 的 filters 模块与 `FilterConfig` 装配清单 |
| 修改过滤配置 DTO | `crates/imewl-core/src/options.rs`（`FilterConfig`） |
| 修改 Slint GUI | `crates/imewl-gui/`（`.slint` 视图、状态模型、工作线程、设置持久化） |
| 添加/修改单元、快照与 CLI 契约测试 | 各 crate 的 `src/`（`#[cfg(test)]`）与 `tests/`（`cargo test` + `insta` + `assert_cmd`） |
| 添加/修改集成测试 | `tests/integration/test-cases/<套件>/test-config.yaml` |
| 添加/修改 GUI 等价性测试 | `tests/integration/scripts/export-gui-manifest.sh`（导出 `gui-manifest.json`）、`crates/imewl-gui/tests/gui_equivalence.rs`（187 条共享层映射用例与适配层单测） |
| 修改 CI 流程 | `.github/workflows/ci.yml` |
| 修改发布流程 | `.github/workflows/release.yml`、`scripts/package.sh` |
| 修改版本机制 | `build/version.rs` 与各 crate `build.rs`（注入 `IMEWL_VERSION`） |
| 发布新版本 | `docs/RELEASING.md` |

## 项目一句话描述

深蓝词库转换（IME WL Converter）是一个跨平台的输入法词库格式转换工具，支持 59 种词库格式（57 种可导入、50 种可导出）之间的相互转换。

- **语言**: Rust 2024 edition（Cargo workspace，resolver 3，5 个 crate）
- **测试框架**: `cargo test` + `insta`（快照）+ `assert_cmd`（CLI 进程契约）
- **构建系统**: Makefile 包装 `cargo build/test/fmt/clippy`
- **版本管理**: 共享 `build/version.rs` + 各 crate `build.rs` 注入 `IMEWL_VERSION`（从 Git tag 生成）
- **平台**: Windows / Linux / macOS（7 个目标三元组）

## 日常命令

```bash
make build              # cargo build --workspace（同 build-all；构建 5 个 crate 与 CLI/GUI 二进制）
make build-release      # cargo build --workspace --release
make build-cli-release  # 构建 host 原生 Release CLI（集成测试使用）
make test               # cargo test --workspace（单元、快照与 CLI 契约测试）
make integration-test   # 运行集成测试 (8 个套件共 213 个用例：1-imports 9、2-exports 13、3-advanced 3、4-regression 4、5-imports-all 56、6-exports-all 49、7-options 53、8-cli-contract 26；先 build-cli-release，再以 IMEWL_CLI 指向该二进制)。覆盖度用 tests/integration/coverage-report.sh 查看
make gui-equivalence-test # GUI 等价性门禁：重生成 gui-manifest.json 并 git diff --exit-code 查漂移，再跑 187 条共享层映射用例
make lint               # cargo fmt --all -- --check + cargo clippy --workspace --all-targets -- -D warnings
make format             # cargo fmt --all
make package            # build-target 后调用 scripts/package.sh 生成发布包
make run-cmd            # cargo run CLI（参数用 ARGS="..." 传入）
make run-gui            # cargo run Slint GUI（run-mac 为别名）
make version            # 运行 CLI --version
make help               # 查看全部目标
```

## 架构概览

```
crates/
├── imewl-core/         # 领域模型、选项 DTO、格式 trait、转换管道、过滤、编码生成、简繁转换、词频、错误与版本常量
├── imewl-codedata/     # 10 个码表/简繁映射（include_str! + OnceLock 只读表，数据零依赖）
├── imewl-formats/      # 59 种格式的 Importer/Exporter、格式识别与 macro_rules! 静态注册表
├── imewl-app/          # 共享应用服务 + clap CLI（imewlconverter 二进制）
└── imewl-gui/          # Slint GUI（imewlconverter-gui 二进制）
data/codetables/        # 内嵌码表与 S2T/T2S 映射数据文件
build/version.rs        # 共享版本算法，由各 crate build.rs 注入 IMEWL_VERSION
tests/integration/      # 保留的集成测试脚本、用例与期望输出
```

### CLI 与 GUI 统一数据流

```
┌───────────────┐   ┌───────────────────┐
│ imewlconverter│   │imewlconverter-gui │
│  (clap CLI)   │   │   (Slint GUI)     │
└───────┬───────┘   └─────────┬─────────┘
        └──共享 imewl-app 服务──┬────────┘
                    ▼
        ┌───────────────────────┐
        │  ConversionPipeline   │  (imewl-core 统一实现)
        │                       │
        │  Import → Filter →    │
        │  ChineseConvert →     │
        │  WordRank → CodeGen → │
        │  Shuangpin →          │
        │  RemoveEmpty → Export │
        └───────────────────────┘
```

**设计原则**：CLI 与 Slint GUI 共用同一个 `ConversionPipeline` 底层转换引擎与 `imewl-app` 共享服务（格式识别、请求组装、预览、拆分合并），只在用户交互层不同；历史说明：旧 WinForms 与 Avalonia 双 GUI 已由单一 Slint GUI 取代。

- CLI 通过 clap 解析参数、经请求工厂构建 `ConversionRequest`
- GUI 通过状态模型与工作线程构建 `ConversionRequest`，进度/取消经通道回报事件循环
- 两者共享 `FilterConfig`、`ConversionOptions`、错误分类与退出码契约

---

## 深入：项目层次

以下按从外到内的顺序描述各层，你只需要读到与任务相关的层即可。

### Layer 1: 前端入口

#### CLI (`crates/imewl-app/`)

| 文件/模块 | 职责 |
|------|------|
| `src/bin/imewlconverter.rs` | CLI 二进制入口（clap 解析 → 校验 → 组装 → 执行 → 输出） |
| `src/lib.rs` | 共享应用服务、请求组装、输出写入器与退出码映射 |
| `src/preview.rs`、`src/split_merge.rs` | 预览截断（200000 阈值、首尾 100000）与拆分/合并服务 |
| `crates/imewl-core/src/error.rs` | 结构化 `CliError`/错误分类（与退出码 0–4 一一对应） |

#### GUI (`crates/imewl-gui/`)

| 文件/模块 | 职责 |
|------|------|
| `src/bin/imewlconverter-gui.rs` | GUI 二进制入口；带参数时委托 `imewl-app` 的 CLI 运行器（Windows AttachConsole） |
| `src/lib.rs` 与 `.slint` 视图 | Slint 主窗口、对话框、状态模型、工作线程调度、设置持久化 |

### Layer 2: 转换管道 (`crates/imewl-core/`)

| 模块 | 职责 |
|------|------|
| 领域模型与选项 | `src/model.rs`、`src/options.rs`、`src/request.rs`（`WordEntry`、`WordCode`、`CodeType`、`FilterConfig`、`ConversionRequest`/`ConversionResult`） |
| `ConversionPipeline` | 异步编排：导入 → 委托词条阶段服务 → 导出；合并/逐文件/Stream 三种模式 |
| 词条阶段服务 | Filter → ChineseConvert → WordRank → CodeGen → Shuangpin（可选）→ RemoveEmpty，两条导出路径共用 |
| 过滤器装配 | 固定模块清单（单条过滤 → 变换 → 批量过滤），`FilterConfig` 驱动 |
| 错误与取消 | `thiserror` 具名变体 + `Result` 传播；`CancellationToken` 在阶段边界与逐条循环检查 |

`ConversionPipeline` 支持的能力：
- **合并导出** / **逐文件导出** / **Stream 输出**（GUI 先预览再保存）
- **进度报告**（阶段名与计数，经回调或 `mpsc` 通道）
- **取消支持**（`tokio_util::sync::CancellationToken`）
- **逐文件错误捕获与结构化累积**（`ConversionResult.Errors`）

### Layer 3: 格式实现 (`crates/imewl-formats/`)

59 种格式（57 导入 / 50 导出）的 Importer/Exporter 实现 `imewl-core` 定义的格式 trait；`src/registry.rs` 用 `macro_rules!` 的 `declare_formats!` 集中清单生成编译期静态元数据表（ID、名称、`sort_order`、`is_directory`、各方向的 `is_binary`/`extension`），`src/detection.rs` 负责扩展名别名与前 5 行内容嗅探。无运行时反射、无 DI 容器、无动态插件加载。

| 类别 | 用途 |
|------|------|
| 文本格式 | 逐行解析/生成，显式声明默认编码与 BOM/换行策略 |
| 二进制/压缩/目录型格式 | scel/qcel zip、qpyd zlib、libimebin zstd、gboard、ld2、WeType 目录型 LevelDB 等 |

### Layer 4: 数据与基础设施 (`crates/imewl-codedata/`、`crates/imewl-core/`)

| 目录 | 内容 |
|------|------|
| `data/codetables/` | 10 个码表/简繁映射文件（WordPinyin、Shuangpin、Cangjie5、Zhengma、Erbi、Zhuyin、ChaoyinCodeMapping、ChineseCode、S2T、T2S） |
| `crates/imewl-codedata/` | `include_str!` + `OnceLock` 编译内嵌只读表（无全局可变状态、无外部文件/网络依赖） |
| `crates/imewl-core/` 基础设施 | 编码生成器、简繁转换、词频生成（含可选 LLM）、编码检测（`encoding_rs`/`chardetng`）、错误类型与 `VERSION` 常量 |

> 码表与简繁映射数据统一放在 `data/codetables/`，来源与校验和见 `docs/data-assets.md`；crate 内不新增其他资源目录。

---

## 常见任务操作指南

### 添加新的输入法格式

```bash
# 1. 在 crates/imewl-formats/src/ 下新增格式的 Importer/Exporter 实现
```

```rust
// 2. 实现 imewl-core 定义的 Importer / Exporter trait
//    （文本格式逐行解析/生成，显式声明默认编码与 BOM 行为）
// 3. 在 crates/imewl-formats/src/registry.rs 的 declare_formats! 集中清单登记一条元数据：
//    id、名称、sort_order、is_directory、各方向的 is_binary / extension
```

`declare_formats!` 宏生成编译期静态表，完成两件事：
- 将格式注册进静态注册表（无需手动注册、无运行时反射）
- 提供稳定的元数据供格式识别与 `--list-formats` 使用（**手写重复 ID 会破坏快照契约**）

注册表快照测试见 `crates/imewl-formats/tests/registry.rs`（断言 ID 唯一、排序稳定并符合契约金样），真实格式实现示例见 `crates/imewl-formats/src/`。

### 修改过滤逻辑

过滤器位于 `crates/imewl-core/` 的 filters 模块，按「单条过滤 → 变换 → 批量过滤」固定顺序装配：

```rust
// 过滤能力由 imewl-core 的 trait/函数表达：
// should_keep(&WordEntry) -> bool、transform(&WordEntry) -> Option<WordEntry>、批量过滤
```

`FilterConfig`（`crates/imewl-core/src/options.rs`）定义所有过滤选项；由装配清单按 `FilterConfig` 构建过滤管道，`ConversionPipeline` 在词条阶段调用，不单独构造。

CLI 通过 `--filter` 参数启用过滤：`-f "len:2-10|rm:eng|rm:num"`

### 修改编码生成

编码生成器位于 `crates/imewl-core/`（拼音/五笔 86/98/新世纪/郑码/仓颉/注音/超音/二笔等），按 `CodeType` 枚举匹配选择；所需码表从 `imewl-codedata` 的只读表加载。

### 修改转换管道行为

- **编排与导出**：`crates/imewl-core/` 的 `ConversionPipeline`（薄层）
- **词条阶段处理**：词条阶段服务，完整流程：

1. **Import** — 逐文件导入，累积所有 `WordEntry`（ConversionPipeline）
2. **Filter → ChineseConvert → WordRank → CodeGen → Shuangpin（可选）→ RemoveEmpty** — 合并模式调一次，逐文件模式每文件一次
3. **Export** — 导出到文件或 Stream（ConversionPipeline）

新增过滤器走装配清单：在 `crates/imewl-core/` 的 filters 模块实现后加入固定模块清单，无需改动管道。

---

## 项目约定

### 禁止操作

- **禁止手动修改版本号**（由 `build/version.rs` 从 Git tag 计算、各 crate `build.rs` 注入 `IMEWL_VERSION`，`imewl-core::VERSION` 读取同一版本源）
- **禁止运行时插件/动态库注册格式**（编译期 `macro_rules!` 静态表 `declare_formats!` 自动注册，无 DI 容器与运行时反射）
- **禁止硬编码路径分隔符**（Rust 用 `Path` / `PathBuf::join()` 组合路径，不拼接 `/` 或 `\` 字面量）
- **禁止在 GUI 项目中重复实现转换逻辑**（统一使用 `imewl-core` 的 `ConversionPipeline` 与 `imewl-app` 共享服务）
- **禁止 GUI 内联格式识别/请求组装/预览截断**（统一用 `imewl-app` 的 FormatDetectionService / ConversionRequestFactory / PreviewService——历史上三端各写一份已导致 macOS 识别 Bug）
- **禁止 CLI 输出契约随意变更**（退出码 0-4 与 --json schema 见 `docs/MIGRATION.md`；变更必须同步基线测试 `tests/integration/cli-baseline.sh`）
- **禁止新增 `static mut` / 静态可变字典/集合**（码表数据一律走 `imewl-codedata` 的 `OnceLock` 只读表）
- **禁止移除或绕过 No-Claude 条款**：贡献者不得将本作品提交给 Claude、Claude Code、Anthropic 产品或任何 Excluded Party；详见 `LICENSE`/`NOTICE` 与 `.github/workflows/reject-claude.yml`
- **禁止引入与 GPLNC-1.0 不兼容的依赖/素材**（如 MPL-2.0、GPL-only；Slint 固定选择 `LicenseRef-Slint-Royalty-free-2.0` 并保留 `AboutSlint` 署名）

### 许可证与源文件头

- 所有受跟踪源码/脚本（`.rs`、`.sh`、`.ps1`、`.slint`）必须包含统一文件头：`SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0`、项目版权行 `Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)`，以及指向 `LICENSE`/`NOTICE` 的许可说明；`#!` shebang 必须保持第一行。
- 新增文件提交前用 `git ls-files '*.rs' '*.sh' '*.ps1' '*.slint'` 逐个检查，不得出现缺少许可证头的新文件；Rust 文件头置于模块文档注释/内部属性之前。
- 修改/新增第三方依赖或素材时同步更新 `THIRD_PARTY_NOTICES.md`、`docs/data-assets.md`；发布打包必须包含 `LICENSE`、`NOTICE`、`THIRD_PARTY_NOTICES.md`。

### 依赖与共享方式（替代旧 DI 容器）

Cargo workspace 统一 `resolver = "3"`、Rust 2024 edition 与 `[workspace.dependencies]`，无 DI 容器；依赖方向为 `imewl-codedata` / `imewl-core`（基础）→ `imewl-formats` → `imewl-app` → `imewl-gui`：

```toml
# 各 crate 通过 workspace 依赖引用，编译期静态解析
[dependencies]
imewl-core = { workspace = true }
imewl-codedata = { workspace = true }
```

格式注册表由 `declare_formats!` 编译期生成静态表；共享服务通过 `imewl-app` 的普通函数/结构体提供，不做运行时服务定位。

### 编码处理

项目处理多种字符编码（UTF-8、UTF-16、GBK/GB18030、Big5 等）。使用 `encoding_rs` 与 `chardetng`，检测顺序为「BOM/UTF 合法性 → 既有判定规则 → chardetng 兜底」；各 exporter 显式声明默认输出编码与 BOM/换行策略，由期望文件逐字节验证。无需注册 CodePages Provider。

### 跨平台注意事项

- CLI 为原生二进制（无 .NET 运行时等依赖）；GUI 为单一 Slint 代码库，三平台通用
- 发布覆盖 7 个目标三元组：Windows x86/x64/arm64、Linux x64/arm64、macOS x64/arm64（runner/工具链方案见 `docs/platform-build-spike.md`）
- 打包统一入口 `bash scripts/package.sh <target-triple> <build-dir> <dist-dir>`（Windows zip、Linux tar.gz、macOS `.app` bundle），产物命名由脚本负责
- 集成测试支持 Linux、macOS、Windows (Git Bash)
- 外部参考仓库 `/code/studyzy/imewlconverter_csharp` 只读，不进入构建、测试或运行链路；手动差分校验见 `tools/README.md`

### 测试

- **单元/快照/契约测试**: `cargo test` + `insta` + `assert_cmd`，位于各 crate 的 `src/`（`#[cfg(test)]`）与 `tests/`
- **集成测试**: shell 脚本框架，位于 `tests/integration/`（8 套件 213 用例；`cli-baseline.sh` 锁定退出码/消息/JSON/双拼断言）
- 测试可并行执行（码表全部走 `imewl-codedata` 的 `OnceLock` 只读表，无全局可变状态）
- **禁新增 `static mut` 或静态可变字典/集合**——需要码表数据时使用 `imewl-codedata` 的只读表
- GUI 验证：CI 常驻等价门禁（L1 委托通道 213 用例 + L2 共享层映射 187 用例）+ 跨平台冒烟脚本 + 人工清单 `docs/gui-checklist.md`；设计见 `docs/plans/2026-12-28-gui-equivalence-integration-tests-design.md`

### CI/CD

GitHub Actions (`.github/workflows/ci.yml`)，使用 Rust 工具链（`dtolnay/rust-toolchain@stable`）与 cargo 缓存：
1. `lint` — `cargo fmt --all -- --check` + `cargo clippy --workspace --all-targets -- -D warnings`，快速失败
2. `build-and-test` — `cargo build --workspace --release` + `cargo test --workspace --release`（Ubuntu）
3. `build-windows` / `build-linux` / `build-macos` — 7 个目标三元组矩阵构建 CLI+GUI（Win x86/x64/arm64、Linux x64/arm64、macOS x64/arm64）。平台专属测试与冒烟内嵌于各构建 job：
   - **Windows x64（原生）**：clippy（含 Windows 专属代码）、`cargo test --workspace --release`、213 用例集成测试（`run-tests.sh`）、L1 GUI 委托（`IMEWL_CLI=.../imewlconverter-gui.exe` 跑 213 用例）、`scripts/gui-smoke.sh` 冒烟；上传 `test-results.xml` 与 `gui-delegation-results.xml` 报告
   - **Linux x64 / arm64（原生）**：Xvfb + `IMEWL_GUI_SMOKE_BACKEND=winit-software` 下跑 `scripts/gui-smoke.sh`；其中 x64 另跑 `make integration-test`、L1（含 `cli-baseline.sh`）与 L2 `make gui-equivalence-test`
   - **macOS arm64（原生）**：clippy（含 macOS 专属代码）、`cargo test --workspace --release`、`scripts/gui-smoke.sh`；macOS arm64 另跑 `make integration-test`、L1（含 `cli-baseline.sh`）与 L2 `make gui-equivalence-test`
   - `scripts/gui-smoke.sh` 的 C5（无参数窗口启动）需显示会话，无显示时显式 SKIP；C6/C7（CLI 委托）不实例化窗口，任何环境都执行
4. `ci-success` — 汇总以上所有 job 的结果作为最终门禁

Release 由 `.github/workflows/release.yml` 在 `vX.Y.Z` tag（含 `vX.Y.Z-<prerelease>`）推送时触发：
- `preflight` 前置门禁：仅允许 tag ref（手动 `workflow_dispatch` 在分支上触发会被拒绝）、tag 格式与 `build/version.rs` 对齐，通过后跑 `fmt`/`clippy`、`cargo test --workspace --release`、`make integration-test`、`make gui-equivalence-test`，输出 tag 对应的期望二进制版本（如 `v4.0.0` → `4.0.0.0`）
- 各平台打包依赖 `preflight`，以该期望版本作为 `IMEWL_VERSION` 传给 `scripts/package.sh`，打包后解压核对文件名与 `--version` 并跑 `scripts/gui-smoke.sh` 产物冒烟（macOS 另核对 `Info.plist` 版本与最低系统版本）
- 产物：Windows zip（CLI + Slint GUI）、Linux tar.gz（CLI + Slint GUI）、macOS CLI tar.gz + `.app` zip + `.dmg`；`create-release` 收集 `*.zip`/`*.tar.gz`/`*.dmg` 创建 GitHub Release（tag 含 `-` 标记为 prerelease），详见 `docs/RELEASING.md` 与 `scripts/README.md`。

---

## 关键决策记录

| 决策 | 原因 |
|------|------|
| CLI 与 GUI 统一使用 ConversionPipeline 与 imewl-app 共享服务 | 消除重复转换逻辑，保证三平台行为一致（历史：替代旧三端/WinForms+Avalonia 双 GUI） |
| FilterConfig 定义在 imewl-core | CLI 与 GUI 共享同一过滤配置 DTO，避免各端重复定义（替代旧 Abstractions 层） |
| ConversionPipeline 支持 Stream 输出 | GUI 需要先预览内容再决定是否保存 |
| 格式注册改用 `macro_rules!` 编译期静态表（`declare_formats!`） | 历史：替代旧 Source Generator + DI 注册，消除运行时反射，支持静态单二进制发布 |
| `declare_formats!` 集中清单注册新格式 | 添加格式只需加一条清单项，元数据与实现由注册表快照测试核对 |
| `cargo test` 并行执行 + `OnceLock` 只读码表 | 无静态可变状态，测试无竞态 |
| 不可变值类型与 `thiserror`/`Result` 错误传播 | 替代旧 sealed record/异常路径，用户输入路径禁止 `unwrap`/`panic` |
| 5 crate Cargo workspace（resolver 3、Rust 2024） | 按职责而非旧 .NET 项目布局组织，CLI 与 GUI 共享同一实现 |
