# GUI 等价性集成测试设计（2026-12-28）

## 1. 目标与边界

让 CLI 集成测试的同一批测试数据经 GUI 路径后，产出与现有金样逐字节一致的结果。分两层：

### L1 委托通道等价性（CI 常驻）

`imewlconverter-gui` 带参数时走 `about::launch_mode` → `imewl_app::runner::run` →
`imewl_app::assembly::convert`，与独立 CLI 共享同一实现。把 `IMEWL_CLI` 指向 GUI 二进制，
用现有 `run-tests.sh --all --xml` 跑全部 213 个静态用例与金样，锁住逐字节等价、退出码、
`--json` 契约。

### L2 窗口状态链路（CI 常驻，无头）

Rust harness 用 Slint testing backend 实例化 `MainWindow`，经 `ui::push_state`/`pull_state`
与 `ConversionRequestFactory` 组装请求，交给真实 `ConversionBackend`（共享
`ConversionPipeline`）执行，产物落临时目录后与同一金样逐字节比对。覆盖
「AppState → 请求组装 → 管道 → 产物」，复用 `1-imports` ~ `7-options` 的转换类用例
（排除 `8-cli-contract` 的退出码 / `--json` / 帮助 / 版本契约，由 L1 覆盖）。

### 明确不做

`rfd` 原生文件/保存对话框、拖放、视觉呈现、平台 UIAutomation。
`scripts/gui-smoke.sh` 与 `docs/gui-checklist.md` 的人工层保持原职责不变。
不修改任何产品代码（`src/bin/imewlconverter-gui.rs` 等）。

## 2. L1 落地形态

新增 `make gui-delegation-test`，依赖 `build-cli-release`（该目标已同时构建
`-p imewl-app -p imewl-gui`）：

```
cd tests/integration && IMEWL_CLI=<abs>/target/release/imewlconverter-gui \
  bash run-tests.sh --all --xml --xml-output reports/gui-delegation-results.xml
```

`run-tests.sh` 增加 `--xml-output <path>` 选项，默认仍是 `reports/test-results.xml`；
`report-generator.sh` 的报告路径参数化。独立报告避免覆盖 CLI 基线报告。

CI 在 `.github/workflows/ci.yml` 的 `build-linux` / `build-macos` job 内，紧随
`make integration-test` 加一步 `make gui-delegation-test`，并各自上传
`gui-delegation-results.xml`（命名区分 linux/macos）。

`cli-baseline.sh` 与 `coverage-report.sh --check` 不重复跑：它们验证 CLI 自身契约，
L1 已通过 `--all` 覆盖 GUI 委托通道的等价性。

用例、金样、掩码零改动 —— 直接应用现有 `IMEWL_CLI` 约定
（`tests/integration/README.md`「对另一实现跑同一套用例」）。

## 3. L2 manifest 与漂移门禁

新增 `tests/integration/scripts/export-gui-manifest.sh`，复用
`lib/yaml-parser.sh`（`parse_suite_info` / `extract_test_cases_simple` /
`parse_test_case_string`）遍历 `1-imports` ~ `7-options`，对每个 `enabled` 且
非 `cli_mode` 的用例导出一条 JSON 记录：

```json
{
  "suite": "5-imports-all",
  "name": "I-sgpy-导入到统一CSV",
  "timeout": 30,
  "input_file": "<abs>",
  "input_format": "sgpy",
  "output_format": "self",
  "expected": "<abs>",
  "compare_mask": "<abs|null>",
  "format_options": "213 ,nyyy",
  "extra_args": [],
  "expect_failure": false
}
```

路径统一解析为绝对路径（与运行器一致，相对 `test-config.yaml` 所在目录）；
`compare_mask` / `extra_args` / `format_options` 按现有语义透传。输出提交到
`tests/integration/gui-manifest.json`，用 Python3 生成（框架已依赖 Python3 做路径规范化）。

漂移门禁：新增 `make gui-manifest-check`，重生成后执行
`git diff --exit-code -- tests/integration/gui-manifest.json`，防止改了 YAML 却忘了更新
manifest；作为 L2 步骤前置或 lint job 的一部分。

Rust harness 只读这份 JSON，用 `serde_json`（workspace 已有）反序列化，不复刻 YAML
解析语义。生成时导出 + `git diff` 门禁的模式与现有
`scripts/regenerate-all-goldens.sh` 一致。

## 4. L2 harness 组件与数据流

Harness 为 `imewl-gui` 的独立集成测试目标
（`crates/imewl-gui/tests/gui_equivalence.rs`），依赖 `i-slint-backend-testing`
作为 dev-dependency，测试初始化时激活 testing backend（`SLINT_BACKEND=testing`）。

单条用例流程：

1. 读 manifest 一条记录 → 建隔离临时目录（仿现有 `tests/worker.rs` 的 `TestDir` 模式，
   Drop 清理）。
2. 实例化 `MainWindow`；构造 `AppState`，按记录填 `input_paths`、`import_format`、
   `export_format`、过滤/双拼/编码等选项（`extra_args` 经 `RequestParams` 语义映射）；
   `ui::push_state` 推入窗口，再 `pull_state` 读回，验证状态往返无损。
3. 用 `ConversionRequestFactory` 组装 `ConversionRequest`（与 GUI 接线层同一工厂），
   注入真实 `ConversionBackend`（`imewl-app` 共享请求工厂 + `ConversionPipeline`）——
   不 stub 转换逻辑，这是等价性的关键。
4. `Worker` 驱动执行，`WorkerEvent::Finished` 拿到 `ConversionResult`，把
   `export_data` 写入临时目录；启用直接导出语义以跳过 `rfd` 保存对话框。
5. 与 `expected` 逐字节比对；有 `compare_mask` 时先按偏移清单两侧清零（复用现有掩码
   语义）；`expect_failure` 用例断言 `ConversionError` 分类与 CLI 一致。

超时用 manifest 的 `timeout`（现有默认 30s），逐条输出 PASS/FAIL 并汇总；一条失败不
阻断其余用例。`rfd` 完全不进入这条链路：文件选择由 `AppState.input_paths` 直接注入，
保存由 harness 代写。

## 5. 错误处理与挂接

错误分三类：

- **用例失败**（产物不符 / 状态往返差异 / 超时）：记为 FAIL，打印用例名、套件、预期与
  实际差异摘要。
- **环境失败**（testing backend 不可用、manifest 缺失、金样路径不存在）：直接 panic，
  让测试进程非 0。
- **`expect_failure` 用例**：断言结构化错误分类，而非产物比对。

整体退出码由 `cargo test` 天然提供；L2 不自行拼装 JUnit XML（L1 才产 XML）。

挂接：

- `make gui-equivalence-test` → `cargo test -p imewl-gui --test gui_equivalence`，
  依赖 `gui-manifest-check`；CI 的 `build-linux` / `build-macos` job 各加一步。
- `Makefile` help 文本、`tests/integration/README.md`、`TEST-MATRIX.md` 补 L1/L2 说明。
- `docs/gui-smoke.md` 的「三层」表述不动，补一句指向新门禁，避免把冒烟脚本误认为唯一
  GUI 验证。
- 不动 `scripts/gui-smoke.sh`、`docs/gui-checklist.md`、任何产品代码。

## 6. 交付物清单

| # | 文件 | 改动 |
|---|------|------|
| 1 | `Makefile` | 新增 `gui-delegation-test`、`gui-manifest-check`、`gui-equivalence-test` 目标与 help |
| 2 | `tests/integration/run-tests.sh`、`lib/report-generator.sh` | `--xml-output <path>` 与报告路径参数化 |
| 3 | `.github/workflows/ci.yml` | 两个 job 各加 L1/L2 步骤与报告上传 |
| 4 | `tests/integration/scripts/export-gui-manifest.sh` | 新增，复用 `yaml-parser.sh` 导出 JSON |
| 5 | `tests/integration/gui-manifest.json` | 生成并提交 |
| 6 | `crates/imewl-gui/Cargo.toml` | 新增 `i-slint-backend-testing` dev-dependency |
| 7 | `crates/imewl-gui/tests/gui_equivalence.rs` | 新增 harness |
| 8 | `tests/integration/README.md`、`TEST-MATRIX.md`、`docs/gui-smoke.md` | 文档更新 |

## 7. 验证方式

```
make gui-manifest-check          # manifest 与 YAML 无漂移
make gui-delegation-test         # L1：213 用例经 GUI 委托通道
make gui-equivalence-test        # L2：转换类全量经 GUI 状态链路
make integration-test            # 原有 CLI 基线不受影响
make lint && make test           # 现有门禁不受影响
```

## 8. 设计取舍记录

- **L1 与 L2 都进 CI 但独立报告**：L1 用同一套 213 用例锁住委托通道的逐字节等价；
  L2 再全量跑一遍 CLI 契约类用例是重复投入，故 L2 排除 `8-cli-contract`，专注 GUI
  状态模型对各类格式/选项的映射正确。
- **不改产品代码**：GUI 已有 `ConversionBackend` 注入点与 `push_state`/`pull_state`
  桥接，harness 可复用；新增隐藏自动化入口会扩大维护面。
- **不做平台 UIAutomation**：`rfd` 原生对话框三平台难自动化，CI 稳定性差，且与
  `docs/gui-smoke.md` 现有 SKIP 策略重叠。
- **生成时导出 manifest 而非 Rust 侧解析 YAML**：`yaml-parser.sh` 是现成单一解析器，
  避免复刻 `cli_mode` / `compare_mask` 路径解析语义导致漂移。
