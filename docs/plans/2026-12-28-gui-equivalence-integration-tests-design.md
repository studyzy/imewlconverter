# GUI 等价性集成测试设计（2026-12-28，评审修订版）

> 本版依据 SubAgent 评审（技术可行性 / 用例数据语义 / CI 与项目约定）修订。
> 评审推翻了初版 L2 的三项核心假设，并纠正了 L1 的多处事实错误，详见 §8。

## 1. 目标与边界

让 CLI 集成测试的同一批测试数据经 GUI 路径后，产出与现有金样逐字节一致的结果。分两层：

### L1 委托通道等价性（CI 常驻）

`imewlconverter-gui` 带参数时走 `about::launch_mode`（`about.rs:138-148`）→
`imewl_app::runner::run` → `imewl_app::assembly::convert`
（`bin/imewlconverter-gui.rs:246-257`），与独立 CLI 共享同一实现。把 `IMEWL_CLI` 指向
GUI 二进制，用现有 `run-tests.sh --all` 跑全部 213 个静态用例与金样，锁住逐字节等价、
退出码、`--json` 契约。

**仅挂在 `build-linux` / `build-macos` 两个 job**：非 Windows 的
`attach_parent_console()` 恒 true（`about.rs:160-163`）；Windows 的
`AttachConsole(ATTACH_PARENT_PROCESS)` 失败会返回 0 并回退 `LaunchMode::Gui`
（`about.rs:152-158`），L1 挂到 Windows job 会打开窗口而非跑 CLI。

已核实 argv[0] 不造成输出差异：clap `Command` 名硬编码为 `imewlconverter`
（`cli.rs:30`），`--help` 走常量 `HELP_TEXT`（`cli.rs:255`），`--version` 走
`imewl_core::VERSION`（`runner.rs`），前提是两二进制由同一次构建注入同一
`IMEWL_VERSION`。

### L2 共享层映射等价性（CI 常驻，无头）

Rust harness 走「`AppState` → `RequestParams` → `ConversionRequestFactory` →
`ConversionPipeline`」这条**共享应用层**无头链路，产物落临时目录后与同一金样逐字节
比对。覆盖 GUI 与 CLI 共用的请求组装/转换实现，复用 `1-imports` ~ `7-options` 的
187 条转换类用例（排除 `8-cli-contract` 的 26 条 CLI 契约类用例，由 L1 覆盖）。

**不实例化 `MainWindow`、不启用 Slint testing backend、不驱动 `Worker`**。理由见 §8：
`run_gui` / `GuiBackend` / `build_bindings` 均为二进制私有，且
`AppState::request_params()`（`app_state.rs:282-297`）只映射 7 个 `RequestParams` 字段，
无法表达 `extra_args` 里的 `-F` / `-f` / `-t` 等语义。故 L2 直接以 `RequestParams`
为入口，用共享工厂 + 真实管道执行。

### 明确不做

`rfd` 原生文件/保存对话框、拖放、视觉呈现、平台 UIAutomation、Slint testing backend。
`scripts/gui-smoke.sh` 与 `docs/gui-checklist.md` 的人工层保持原职责不变。
不修改任何产品代码（`src/bin/imewlconverter-gui.rs` 等）。

## 2. L1 落地形态（精简后）

不新增 Makefile 目标。在 `.github/workflows/ci.yml` 的 `build-linux` / `build-macos`
job 内，紧随 `make integration-test` 加一步：

```
cd tests/integration && \
IMEWL_CLI=<abs>/target/release/imewlconverter-gui \
  bash run-tests.sh --all --xml \
       --xml-output reports/gui-delegation-results.xml
```

`run-tests.sh` 增加 `--xml-output <path>` 选项（默认仍是
`reports/test-results.xml`），改动 4 处：全局变量声明、`show_help`、
`parse_arguments` 的 `case` 分支、`run-tests.sh:568` 的 `xml_file` 赋值，约 10 行。
**`lib/report-generator.sh` 零改动**：`generate_junit_xml_report()` 的 `$1` 已是输出
路径（`:215-216`），并自行 `mkdir -p "$(dirname)"`（`:223-224`）。

同一 job 内补一步 `IMEWL_CLI=<gui-bin> bash tests/integration/cli-baseline.sh`，
与 `tests/integration/README.md:64` 既有做法及 `docs/MIGRATION.md` 契约一致，精确覆盖
退出码 / `--json` / 帮助 / 版本（比只跑 `--all` 更贴合「禁止 CLI 输出契约随意变更」）。

报告另存 `gui-delegation-results.xml`，避免覆盖 CLI 基线报告；两个 job 的上传步骤
各自补该文件名。用例、金样、掩码零改动 —— 直接应用现有 `IMEWL_CLI` 约定。

**GUI 产物来源**：`make build-cli-release`（`Makefile:146-147`）只构建
`-p imewl-app`，不含 GUI；GUI 二进制由 ci.yml:221/291 的 `build-target` 类步骤产出。
L1 步骤必须排在该步骤之后。同 job 内 `target/` 已由 `actions/cache` 缓存
（ci.yml:208-218 / 278-288），重复 cargo 调用指纹命中几乎零耗时；新增耗时主要是
L1 再跑一遍 213 用例与 L2 的 187 用例，需评估 `timeout-minutes`（linux 40 /
macos 60，ci.yml:181/253）是否上调。

## 3. L2 manifest 与漂移门禁

新增 `tests/integration/scripts/export-gui-manifest.sh`，遍历 `1-imports` ~
`7-options`。**数据源必须是 `extract_test_cases_simple` 的 14 字段 US(0x1F) 分隔记录**
（`yaml-parser.sh:194-195,237,429,455`），按 `run-tests.sh:176` 方式
`IFS=$'\x1f' read -r` 直接消费，**不得经 `parse_test_case_string`** —— 后者只 echo
前 9 个字段（`yaml-parser.sh:466-480`），会丢掉 `expect_exit` / `cli_mode` /
`stdout_expected` / `compare_mask` / `extra_args`。套件级 `format_options` 由
`get_yaml_value` 单独读取（`run-tests.sh:439`），落到 CLI 的 `-F`（不是
`--format-options`，`test-helpers.sh:155-157`）。

JSON 记录字段（每条一例，键序固定、用例按 suite+name 排序）：

```json
{
  "suite": "5-imports-all",
  "name": "I-sgpy-导入到统一CSV",
  "description": "...",
  "tags": ["import-all", "sgpy"],
  "timeout": 30,
  "workdir": "tests/integration",
  "input_file": "test-cases/5-imports-all/source/gen/sgpy.sample",
  "input_format": "sgpy",
  "output_format": "self",
  "expected": "test-cases/5-imports-all/expected/i-sgpy.expected",
  "compare_mask": null,
  "format_options": "213 ,nyyy",
  "extra_args": [],
  "expect_exit": 0,
  "stdout_expected": null,
  "cli_mode": false,
  "mspy_guid_normalize": false
}
```

**路径规则分两类**（这是初版最隐蔽的错误）：

- `input_file` / `expected` / `compare_mask` / `stdout_expected`：由
  `yaml-parser.sh:432-446` 已规范化为绝对路径，**提交版改回相对仓库根的路径**，
  保证 `git diff --exit-code` 漂移门禁可用（绝对路径含 checkout 根，本地与 CI 必然
  不同，门禁会恒失败）。
- `extra_args` **逐字保留**，不做路径转换：`yaml-parser.sh:448-453` 明确不解析
  `-c:` / `-mc:` 中的相对路径，`run-tests.sh:495` 把 cwd 切到 `tests/integration`
  后原样透传。manifest 记录 `workdir = "tests/integration"` 供 harness 设置
  `current_dir()`。

**不导出 `expect_failure`**：awk 解析器无对应规则（`yaml-parser.sh:213-431`）、
`run-tests.sh` 无引用，是遗留死字段（1~4 套件共 29 处），导出恒 false 属编造。

**参数构造语义**（harness 的 `RequestParams` 映射必须遵守）：
`run-tests.sh:291` → `test-helpers.sh:152` 的 `-i/-o/-O`，随后 `-F <format_options>`
（`:155-157`），再追加 `extra_args`（`:160-163`），**输入文件放 argv 末尾**
（`:166`）；输出路径固定为 `test-output/<input_basename去扩展>-to-<output_format>.txt`
（`run-tests.sh:236-238`，与格式真实扩展名无关，一律 `.txt`）；`run-tests.sh:254-256`
规定 extra_args 含 `-f:` 时清空 `format_opts`；`invoke_cli` 用 `2>&1` 合并 stderr
（`test-helpers.sh:58-64`）。

**比较语义**：`compare_mask` 按十进制偏移两侧清零（`test-helpers.sh:286-310`）；
`output_format == "mspy"` 必须走 GUID 正则归一化而非逐字节（`run-tests.sh:375-380`
/ `:234-282`），故显式记录 `mspy_guid_normalize`。这两项需在 Rust 侧实现为明确的
**适配层**，不宣称「一一对应复用」。

### 实测用例分布（1~7 套件）

| 套件 | 用例 | cli_mode | compare_mask | extra_args | format_options |
|---|---|---|---|---|---|
| 1-imports | 9 | 0 | 0 | 0 | `213 ,nyyy` |
| 2-exports | 13 | 0 | 0 | 1 | `213',nyyy` |
| 3-advanced | 3 | 0 | 0 | 3 | `213 ,nyyy` |
| 4-regression | 4 | 0 | 0 | 0 | （无） |
| 5-imports-all | 56 | 0 | 0 | 0 | `213 ,nyyy` |
| 6-exports-all | 49 | 0 | 5 | 1 | `213 ,nyyy` |
| 7-options | 53 | 0 | 1 | 53 | `""` |
| **合计** | **187** | **0** | **6** | **58** | |

`extra_args` 的 113 个 flag 涉及 11 种：`-F`×53、`--shuangpin`×16、`-t`×15、
`-f`×14、`-c`×4、`-m`×4、`--dict-id`×2、`-r`×2、
`--dict-name` / `--dict-category` / `--dict-description` 各 1。harness 需为每种
提供显式映射（`-t` 是 code-type、`-f` 是 filter，语义不同），并列入适配层测试。

漂移门禁：`make gui-equivalence-test` 内部先重生成 manifest 再
`git diff --exit-code -- tests/integration/gui-manifest.json`，不单独暴露目标。
生成到固定 cwd、稳定键序与排序，保证可复现。

## 4. L2 harness 组件与数据流

Harness 为 `imewl-gui` 的独立集成测试目标
（`crates/imewl-gui/tests/gui_equivalence.rs`），用 `serde_json`（workspace 已有）
反序列化 manifest，**不新增 `i-slint-backend-testing` dev-dependency**
（`crates/imewl-gui/Cargo.toml` 零改动）。

**实现收敛**：不手写 `RequestParams` 映射，而是用与 shell 相同的 argv 走完整 CLI 流程
（`cli::parse_from` → `runner::run_with` → `assembly::convert` → `ConversionPipeline`）。
这天然覆盖 11 种 `extra_args` flag 与 `FactoryOutput.custom_format` 经
`assembly.rs:41` 的 `format_indexes` 应用，避免复刻映射语义导致漂移。

单条用例流程：

1. 读 manifest 一条记录 → 建隔离临时目录（仿 `tests/worker.rs` 的 `TestDir`，
   Drop 清理）；设置 cwd = `<repo>/tests/integration`（为 `extra_args` 里 `-c:`
   的相对路径）。`input_file` 等由解析器规范化的字段，workdir 内的转相对路径、
   其余（如 `data/fixtures/` 真实样本）用绝对路径。
2. 按 §3 语义把用例构造为 argv：`-i/-o/-O` → `-F <format_options>` →
   `extra_args` → 输入文件（末尾）。
3. `cli::parse_from` → `runner::run_with`（`OutputWriter` 收集 stdout/stderr、
   `Progress::boxed()` 作 `DynProgress`）→ `assembly::convert`，产物写到
   `<tmp>/<base>-to-<format>.txt`。不 stub 转换逻辑，这是等价性的关键。
4. 与 `expected` 比对；适配层复刻 shell 语义（优先级同 `run-tests.sh:384-399`）：
   `compare_mask` 偏移清零 → `mspy_guid_normalize` GUID 归一化 →
   **`diff -w --strip-trailing-cr` 归一化**（`test-helpers.sh:59-62,211-217`，
   实现阶段发现的必需项，否则 E01/E06/I-bing 假失败）→ 逐字节。
   `expect_exit != 0` 的用例断言退出码（`1~7` 套件实测全为 0）。

超时用 manifest 的 `timeout`（现有默认 30s），逐条输出 PASS/FAIL 并汇总；一条失败
不阻断其余用例。`rfd` 完全不进入这条链路。

## 5. 错误处理与挂接

- **用例失败**（产物不符 / `RequestParams` 映射差异 / 超时）：记为 FAIL，打印用例名、
  套件、预期与实际差异摘要。
- **环境失败**（manifest 缺失、金样路径不存在、cwd 设置失败）：直接 panic，
  让测试进程非 0。
- **适配层自身**：argv 顺序、`-f:` 清空 `-F`、`compare_mask` 清零、
  `mspy` GUID 归一化、`diff` 归一化各配一条最小单元测试，防止适配层静默偏离
  shell 语义。`-F` → `format_indexes` 与 11 种 flag 由复用 `cli::parse_from`
  天然覆盖，无需手写映射测试。

整体退出码由 `cargo test` 天然提供；L2 不自行拼装 JUnit XML（L1 才产 XML）。

挂接：

- `Makefile` **只新增 1 个目标** `gui-equivalence-test`：内部含 manifest 漂移检查 +
  `cargo test -p imewl-gui --test gui_equivalence`；`.PHONY` 与 help 各加 1 行。
- CI 的 `build-linux` / `build-macos` job 各加 L1 一步（含 `--xml-output` 与
  `cli-baseline.sh`）+ L2 一步，报告上传补 `gui-delegation-results.xml`。
- 文档同步：`tests/integration/README.md`、`TEST-MATRIX.md` 补 L1/L2 说明；
  **`docs/gui-smoke.md` 需重述而非「补一句」**：三层表（§1:11-15）后增
  「CI 常驻等价门禁」小节，§7「构建链隔离」核对句改为「`gui-smoke.sh` 仍隔离，
  但 CI 新增独立等价性门禁」，避免既有决策被静默推翻。
- `AGENTS.md` 同步：快速定位表补 harness 入口、测试章修「4 套件 29 用例」为
  「8 套件 213 用例」、CI/CD 章补 L1/L2 步骤与报告名、:246「GUI 验证」补等价门禁。
- 不动 `scripts/gui-smoke.sh`、`docs/gui-checklist.md`、任何产品代码。

## 6. 交付物清单

| # | 文件 | 改动 |
|---|------|------|
| 1 | `tests/integration/run-tests.sh` | `--xml-output <path>`（约 10 行） |
| 2 | `.github/workflows/ci.yml` | 两个 job 各加 L1/L2 步骤与报告上传 |
| 3 | `tests/integration/scripts/export-gui-manifest.sh` | 新增，消费 14 字段 US 记录 |
| 4 | `tests/integration/gui-manifest.json` | 生成并提交（仓库相对路径、稳定排序） |
| 5 | `crates/imewl-gui/tests/gui_equivalence.rs` | 新增 harness + 适配层单测 |
| 6 | `Makefile` | 仅 `gui-equivalence-test` 目标 + `.PHONY`/help 各 1 行 |
| 7 | `tests/integration/README.md`、`TEST-MATRIX.md`、`docs/gui-smoke.md`、`AGENTS.md` | 文档同步 |

**零改动**：`lib/report-generator.sh`、`crates/imewl-gui/Cargo.toml`、
`scripts/gui-smoke.sh`、`docs/gui-checklist.md`、所有产品代码。

## 7. 验证方式

```
make gui-equivalence-test       # manifest 漂移检查 + L2（187 用例）
make integration-test           # 原有 CLI 基线不受影响
# CI: run-tests.sh --all --xml --xml-output reports/gui-delegation-results.xml（L1）
#     IMEWL_CLI=<gui> cli-baseline.sh（CLI 契约基线）
make lint && make test           # 现有门禁不受影响
```

## 8. 评审修订记录（为何改）

初版经三个独立评审（技术可行性 / 用例数据语义 / CI 与项目约定），以下假设被代码
否定，逐条记录以免后续重新踩坑：

| 初版假设 | 核实结果 |
|---|---|
| testing backend 实例化 `MainWindow` 驱动转换 | 不成立。`run_gui`（`bin:359`）、`GuiBackend`（`bin:1701`）、`format_instances`（`bin:1741`）、`build_bindings`（`bin:1773`）全为二进制私有；`lib.rs` 只导出模块。harness 只能得到空壳窗口 |
| 复用真实 `ConversionBackend` 注入点 | 不成立。trait 在 `worker.rs:318`，但实现注入发生在 bin 内；`spawn_event_dispatch`（`worker.rs:454-472`）依赖 `slint::invoke_from_event_loop`，无事件循环时立即 break |
| `push_state`/`pull_state` 可表达全部选项 | 不成立。`pull_state`（`ui.rs:68-77`）只读 7 个字段，`input_files` 明确不回写（`ui.rs:38-48`）；`request_params()`（`app_state.rs:282-297`）只填 7 个 `RequestParams` 字段，过滤/简繁/词频走 `GuiSettings` 磁盘持久化 |
| 「不修改任何产品代码」即可覆盖窗口链路 | 不成立。`rfd` 调用在 `bin:574,579,465-470` 的回调内，harness 无法触发；要复用须把 `GuiBackend` 上提到 lib，属产品代码改动 |
| `build-cli-release` 同时构建 GUI | 错误。`Makefile:146-147` 只有 `-p imewl-app`；GUI 由 `build-target` / ci.yml:221,291 产出 |
| `report-generator.sh` 需参数化 | 错误。`generate_junit_xml_report` 的 `$1` 已是路径（`:215-216`） |
| `parse_test_case_string` 可导出 manifest 字段 | 错误。只输出 9/14 字段，丢弃 `extra_args` / `compare_mask` / `cli_mode` / `expect_exit` / `stdout_expected` |
| manifest 用绝对路径 + `git diff` 门禁 | 自相矛盾。绝对路径含 checkout 根，本地与 CI 必然不同，门禁恒失败；且与 `extra_args` 中 `-c:` 相对路径语义冲突 |
| `expect_failure` 可导出 | 错误。框架不解析，是遗留死字段 |
| `docs/gui-smoke.md` 补一句即可 | 不足。§7 已确立「GUI 自动验证不进 CI」边界，L1/L2 属决策变更，需重述三层结构 |

### 保留的设计取舍

- **L1 与 L2 都进 CI 但独立报告**：L1 用 213 用例锁住委托通道逐字节等价；
  L2 排除 `8-cli-contract`，专注共享层请求组装对各类格式/选项的映射正确。
- **不做平台 UIAutomation**：`rfd` 三平台难自动化、CI 稳定性差，与
  `docs/gui-smoke.md` 的 SKIP 策略重叠。
- **生成时导出 manifest 而非 Rust 侧解析 YAML**：`yaml-parser.sh` 是现成单一解析器，
  但必须消费 14 字段原始记录并显式声明适配层，不能宣称「语义一一对应」。
- **L1 不新增 Makefile 目标**：`IMEWL_CLI` 覆盖已完整支持
  （`test-helpers.sh:19-30`、README:57-69），CI 一行命令符合 AGENTS.md:30
  「Makefile 薄包装」定位，减少改动面。
