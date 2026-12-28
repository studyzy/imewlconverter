# GUI 跨平台冒烟验证

> 替代旧 WinForms UIAutomation 冒烟脚本的执行职责。
> 相关文档：`docs/gui-checklist.md`（人工检查清单）、`docs/platform-build-spike.md`（平台构建方案）。
> 相关文件：`scripts/gui-smoke.sh`（唯一执行入口）。

## 1. 定位

GUI 验证采用「三层 + CI 常驻等价门禁」结构：

| 层 | 承担者 | 内容 |
|---|---|---|
| 1 | `cargo test`（`imewl-app`/`imewl-core`/`imewl-gui`） | 共享应用层无头测试：格式识别、请求组装、预览截断、拆分/合并、配置持久化、CLI 运行器与版本常量 |
| 2 | `scripts/gui-smoke.sh`（本任务） | 跨平台冒烟：启动/关闭、无参数分流、命令行委托、版本一致性、Slint 状态模型/UI 桥接无头检查 |
| 3 | `docs/gui-checklist.md` 人工清单 | 三平台逐项核对 36 锚点，覆盖自动化无法验证的交互（拖放、原生对话框、输入法进程询问、备份提示、Key 掩码、关于/官网/捐赠入口） |

**CI 常驻等价门禁**（`docs/plans/2026-12-28-gui-equivalence-integration-tests-design.md`）不属于上述三层，
是独立的一层自动校验，内嵌于 `build-linux` (x64) 与 `build-macos` (arm64) job：

| 门禁 | 承担者 | 内容 |
|---|---|---|
| L1 委托通道 | `IMEWL_CLI` 指向 `imewlconverter-gui` 跑 `tests/integration/run-tests.sh --all --xml --xml-output reports/gui-delegation-results.xml` + `cli-baseline.sh` | GUI 二进制带参数时委托共享 `imewl_app::runner`，用同一套 213 用例与金样锁住逐字节等价、退出码与 `--json` 契约 |
| L2 共享层映射 | `make gui-equivalence-test` → `crates/imewl-gui/tests/gui_equivalence.rs` | 消费 `tests/integration/gui-manifest.json`（187 条转换类用例），走 `cli::parse_from` → `runner::run_with` → `assembly::convert` → `ConversionPipeline`，产物与同一金样比对；含 manifest 漂移门禁与适配层单测 |

L1/L2 只在非 Windows job 执行：Windows 的 `AttachConsole(ATTACH_PARENT_PROCESS)` 失败会回退 GUI
模式（`about.rs:152-158`）。两者都不实例化 Slint 窗口、不驱动 `rfd`，覆盖的是 GUI 与 CLI 共享的
应用层，而非窗口交互；交互仍由第 2、3 层承担。

冒烟脚本是**手动开发工具**，与 `tools/diff-reference.sh` 定位一致：不被 Makefile、CI workflow、
`tests/integration` 自动调用，不进入 `make build/test/integration-test` 依赖（见 §7）。

## 2. 用法

```bash
bash scripts/gui-smoke.sh --help          # 完整选项/环境变量/退出码说明
bash scripts/gui-smoke.sh                 # 默认：cargo build -p imewl-gui（debug）+ 全部检查
bash scripts/gui-smoke.sh --release       # 用 target/release 产物
bash scripts/gui-smoke.sh --skip-build --no-tests   # 复用已有产物，只跑无显示环境可做的检查
bash scripts/gui-smoke.sh --display --gui-bin target/debug/imewlconverter-gui
```

主要选项：`--release`、`--skip-build`、`--no-tests`、`--gui-bin <path>`、`--cli-bin <path>`、
`--timeout <sec>`（[显示] 检查单次进程超时，默认 8）、`--headless`（强制 SKIP [显示] 组）、
`--display`（强制执行 [显示] 组，例如 Xvfb 或可注入后端会话）、`-h/--help`。

环境变量（与集成测试约定一致的 `IMEWL_CLI`）：`IMEWL_GUI_BIN`、`IMEWL_CLI`、`IMEWL_VERSION`
（缺省从 `<profile>/build/*/output` 的 `cargo:rustc-env=IMEWL_VERSION=` 读取，与 `scripts/package.sh` 同源）、
`IMEWL_GUI_SMOKE_BACKEND`（启动检查时设置 `SLINT_BACKEND`，如 `winit-software`/`testing`）、`NO_COLOR=1`。

**退出码**：`0` = 无 FAIL（允许 SKIP，**不代表 GUI 冒烟已通过**）；`1` = 存在 FAIL；`2` = 参数/环境错误。
输出逐条使用 `PASS` / `SKIP` / `FAIL` / `NOTE`，末尾给出统计与明确结论；SKIP 绝不记为 PASS。

前置条件：bash、cargo、基础 coreutils；[显示] 检查另需桌面会话。脚本自带 `run_with_timeout`
（后台进程 + `kill -0`/`wait` 轮询），不依赖 macOS 缺省缺失的 GNU `timeout`。

## 3. 检查项与规格锚点

| ID | 类别 | 检查 | 锚点 |
|---|---|---|---|
| C1 | 构建 | `cargo build -p imewl-gui`（默认 debug，`--release` 切换 release） | 任务 6.8 前置 |
| C2 | 无头 | GUI 产物存在且可执行 | DG-R1/R9 |
| C3a/C3b | 无头 | 构建注入版本 == `GUI --version` 版本 == `CLI --version` 版本 | DG-R10.e、8.4 版本一致性 |
| C4 | 无头/可注入 | `cargo test -p imewl-gui`：状态模型（`app_state`）与 UI 桥接（`ui_bridge`）编译级/单元检查，**不实例化窗口、不启动事件循环** | DG-R1.b、DG-S1 |
| C5 | 显示 | 无参数启动：进入 Slint 事件循环并存活至超时后以 TERM 关闭；窗口标题/控件由人工清单核对 | DG-R9.c、DG-R1.a |
| C6 | 显示 | 带参数分流：带参数在超时前退出、退出码与 `CLI --version` 一致（不进入事件循环） | DG-R9.a/c |
| C7 | 显示 | 命令行委托：`--version`/`--help`/`--list-formats` 的 stdout、stderr、退出码与独立 `imewlconverter` 逐字节一致 | DG-R9.b、DG-S19（对照 `tests/integration/cli-baseline.sh` 契约） |

脚本对 Slint **主窗口交互只做无头/可注入的检查**：C4 的状态模型与 UI 桥接编译级验证；
其余交互以 `NOTE [人工]` 显式标注，由 `docs/gui-checklist.md` 的「人工 + 冒烟脚本」条目覆盖。
关于对话框版本（DG-R10.e / DG-S20）不由脚本冒充验证：C3 只比较「构建注入版本 ↔ 进程 `--version` 版本」，
对话框显示值列入人工清单。

## 4. 无显示环境 SKIP 策略

Linux 上 `DISPLAY` 与 `WAYLAND_DISPLAY` 均未设置时，视为无显示环境：C5/C6/C7 与「启动/关闭、
主窗口视觉核对」整组 SKIP，逐条打印原因（`未设置 DISPLAY 且未设置 WAYLAND_DISPLAY（XDG_SESSION_TYPE=...）`），
并输出结论「SKIP 不等于通过，GUI 启动/委托/分流冒烟未实际执行」。此时退出码 0 仅表示无 FAIL。
不启动窗口、不用软件渲染伪装桌面通过、不把未验证项记为 PASS；`--headless` 可在有显示变量但无真实会话的
CI 上强制同样的 SKIP 行为。

**本机实测（2026-12-24，`/code/studyzy/imewlconverter`）**：`XDG_SESSION_TYPE=tty`，无 `DISPLAY`/`WAYLAND_DISPLAY`。

```
$ bash scripts/gui-smoke.sh --help          # 输出完整帮助，退出码 0
$ bash -n scripts/gui-smoke.sh             # 通过
$ bash scripts/gui-smoke.sh --skip-build --no-tests
GUI 冒烟（任务 6.8）: profile=debug, platform=linux, timeout=8s
显示环境: false（未设置 DISPLAY 且未设置 WAYLAND_DISPLAY（XDG_SESSION_TYPE=tty））
...
PASS [无头] C2 GUI 产物可执行
PASS [无头] C3a 注入版本 == GUI --version           3.8.0.0
PASS [无头] C3b 注入版本 == CLI --version           3.8.0.0
SKIP [显示] C5 无参数启动主窗口                 SKIP：未设置 DISPLAY 且未设置 WAYLAND_DISPLAY（XDG_SESSION_TYPE=tty）
SKIP [显示] C6 带参数分流与退出码              SKIP：未设置 DISPLAY 且未设置 WAYLAND_DISPLAY（XDG_SESSION_TYPE=tty）
SKIP [显示] C7 命令行委托输出一致              SKIP：未设置 DISPLAY 且未设置 WAYLAND_DISPLAY（XDG_SESSION_TYPE=tty）
SKIP [显示] 启动/关闭与主窗口视觉核对       SKIP：未设置 DISPLAY 且未设置 WAYLAND_DISPLAY（XDG_SESSION_TYPE=tty）；由 docs/gui-checklist.md 人工清单在有桌面的 W/M/L 覆盖
统计: PASS=3 SKIP=6 FAIL=0 NOTE=2
结论: [显示] 检查整组 SKIP（...）；SKIP 不等于通过，GUI 启动/委托/分流冒烟未实际执行
SMOKE_EXIT=0
```

同一时段执行不带选项的默认运行（`bash scripts/gui-smoke.sh`）时，C1 构建与 C4 测试因**其他任务并发修改
`imewl-formats` 导致的 E0603 编译错误**而 FAIL（脚本如实报 `FAIL=2`、`SMOKE_EXIT=1`，[显示] 组仍整组 SKIP）；
这与脚本逻辑无关，待工作区编译恢复后重跑默认运行即可。此处保留该记录以免把并发构建失败误记为通过。

## 5. 三平台差异

| 平台 | 显示判定 | 产物/会话 | 冒烟注意事项 |
|---|---|---|---|
| Windows（Git Bash / MSYS） | 无需 DISPLAY/Wayland，按原生桌面会话处理 | `target/<profile>/imewlconverter-gui.exe`；`.exe` 后缀自动判定；`imewlconverter-gui.exe` 随 `scripts/package.sh` 的 zip 发布 | 带参数委托走 `AttachConsole(ATTACH_PARENT_PROCESS)`（DG-R9.d，仅 W，人工核对）；i686 目标用软件渲染后端（`docs/platform-build-spike.md` §2/§3），可设 `IMEWL_GUI_SMOKE_BACKEND=winit-software`；`rfd` 为原生后端，无需 D-Bus |
| macOS | 无需 DISPLAY/Wayland，按 Aqua 会话处理 | `imewlconverter-gui` 二进制 / `.app` bundle（`scripts/create-app-bundle.sh`）；`Info.plist` 版本与 C3 的注入版本同源（8.4） | 无 GNU `timeout`，已用 `run_with_timeout` 规避；x86_64 产物可用 Rosetta 冒烟（`platform-build-spike.md` §2）；`rfd` 走 AppKit 原生对话框 |
| Linux | **必须** `DISPLAY` 或 `WAYLAND_DISPLAY`；否则整组 SKIP | `target/<profile>/imewlconverter-gui`；随 CLI 打入 tar.gz | `rfd` 默认 xdg-portal（D-Bus）需桌面会话/portal；Slint 走 wayland/x11 后端，无头 CI 可配合 Xvfb 或 `SLINT_BACKEND=testing`/`winit-software` 后加 `--display` 强制（脚本不因后端设置自动跳过 SKIP 判定）；arm64 产物须在 arm64 环境启动冒烟 |

三平台均先跑 `cargo test` 无头层，再跑本脚本，最后按人工清单逐项核对；`--gui-bin`/`--cli-bin`
可直接指向发布产物（如 `.app/Contents/MacOS/imewlconverter-gui`、Windows zip 解出的 exe）做产物冒烟。

## 6. 与 `docs/gui-checklist.md` 人工清单配合

1. 清单的「验证方式」列中标注 `冒烟脚本` 的条目，由本脚本 C1–C7 承担；标注 `人工` 或
   `人工 + 冒烟脚本` 的交互部分（文件/保存对话框、拖放、WeType 进程询问与锁冲突、备份提示、
   Key 掩码视觉呈现、帮助/关于/官网/捐赠入口、进度/取消）仍按清单在 W/M/L 逐一操作。
2. 清单的 36 锚点索引表用于核对无遗漏；脚本输出的 `NOTE [人工]` 行对应 DG-R10.e/DG-S20 与
   「Slint 主窗口交互」两组人工项。
3. DG-R9.b 的输出/退出码一致性可对照 `tests/integration/cli-baseline.sh` 与 `docs/MIGRATION.md`
   的 CLI 契约；DG-S19 的一次完整委托转换与 `cli-baseline.sh` 的转换断言配合人工清单执行。
4. 清单「替代方案」第 1 层（共享应用层无头测试）由 `make test` 承担；本脚本不重复这些单元测试，
   只在 C4 补 `imewl-gui` 自身的状态模型/UI 桥接检查。


## 7. 构建链隔离

旧 WinForms 自动化脚本已删除；GUI 验证由共享服务无头测试、`scripts/gui-smoke.sh`、
`docs/gui-checklist.md` 人工清单，以及 §1 的 CI 常驻等价门禁（L1/L2）共同承担。

隔离核对：`Makefile`、`.github/workflows/*`、`tests/integration/` 中均无 `gui-smoke` 引用；
脚本位于 `scripts/` 且需人工显式执行，不进入构建/测试/CI 依赖。**`gui-smoke.sh` 仍保持隔离**，
但 CI 新增了独立的 `gui-delegation` / `gui-equivalence` 等价性门禁，二者不是同一入口、也不互相调用。
