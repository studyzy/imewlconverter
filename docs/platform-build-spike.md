# 平台构建 spike 调研与方案（任务 2.6）

> 状态：**调研 / 方案记录**，非编译验证。
> Cargo workspace 骨架（任务 2.1）与 workspace 依赖（任务 2.2）尚未建立，本机无法实际编译 Slint 应用。
> 本任务的验收条件是「记录各目标构建命令与 runner/交叉工具链方案，确认无阻断」，因此本文只做本机只读环境核实 + 方案推断，并给出 2.1 完成后可执行的 spike 步骤清单。
> 约定：标注 **[实测]** 的结论来自本机命令输出；标注 **[推断]** 的结论来自 Rust/Cargo/Slint 生态知识与现有 workflow 对照，需在 spike 中验证。

## 1. 本机环境实测

命令与输出摘要（2026-12-24，工作目录 `/code/studyzy/imewlconverter`）：

```
$ rustc --version
rustc 1.97.1 (8bab26f4f 2026-07-14)
$ cargo --version
cargo 1.97.1 (c980f4866 2026-06-30)
$ rustup --version
rustup 1.29.0 (28d1352db 2026-03-05)
$ rustc -vV
host: x86_64-unknown-linux-gnu
release: 1.97.1
LLVM version: 22.1.6
$ rustup target list --installed
x86_64-unknown-linux-gnu
$ rustup target list | wc -l
110
```

**[实测]** 当前平台三元组为 `x86_64-unknown-linux-gnu`（TencentOS 12.3.1.7-1，kernel 6.6.110-42.4.tl4.x86_64）；工具链 1.97.1 / rustup 1.29.0；仅安装 host 目标，其余 7 个目标未安装但均在 `rustup target list` 的 110 个可添加目标中（无 `(installed)` 标记即表示可由 `rustup target add` 添加）。

**[实测]** design 要求的全部 7 个目标三元组可添加：

```
aarch64-apple-darwin
aarch64-pc-windows-msvc
aarch64-unknown-linux-gnu
i686-pc-windows-msvc
x86_64-apple-darwin
x86_64-pc-windows-msvc
x86_64-unknown-linux-gnu (installed)
```

**[实测]** 交叉编译工具存在性（`command -v`）：

| 工具 | 结果 |
|---|---|
| `cross` | 缺失 |
| `cargo-zigbuild` | 缺失 |
| `zig` | 缺失 |
| `x86_64-w64-mingw32-gcc` / `i686-w64-mingw32-gcc`（mingw） | 缺失 |
| `o64-clang`（osxcross） | 缺失 |
| `aarch64-linux-gnu-gcc`（aarch64 交叉 linker） | 缺失 |
| `lld` / `rust-lld` | 缺失 |
| `clang` | `/usr/bin/clang` |
| `gcc` | 12.3.1.7（Tencent Compiler 12.3.1，仅 host x86_64） |
| `docker` | `/usr/bin/docker`，daemon 28.4.0 / linux/x86_64 **可用** |
| `podman` | 缺失 |

**[实测]** `CARGO_BUILD_TARGET` 与 `CC` 均未设置；仓库内无 `.cargo/config.toml`（`~/.cargo/config.toml` 存在，属全局用户配置，本次未改动）。

**[实测]** 现有 workflow 的平台矩阵可作对照（只读检查，未修改）：
- `.github/workflows/ci.yml` / `release.yml`：Windows 用 `windows-latest`（x64、x86）+ `windows-11-arm`（arm64）；Linux 用 `ubuntu-latest` 含 `arch: [x64, arm64]`；macOS 用 `macos-latest` 含 `arch: [x64, arm64]`。
- 即：现有发布流程已具备 arm64 Windows runner 与 macOS 双 target 构建的运行环境，Rust 版沿用该 runner 布局无需引入新的 runner 类型。

**边界遵守**：本次只做只读检查，未执行 `rustup target add`、未安装系统包、未安装 `cross`/`cargo-zigbuild`/`zig`、未改动 rustup 全局状态与 git 暂存区。

## 2. 目标矩阵：三元组 × 构建命令 × runner/工具链 × 风险

通用约定（**[推断]**，待 2.1/2.2 落地后确认 crate/二进制名）：
- `cargo build --release --target <triple> -p imewl-app -p imewl-gui` 一次构建 CLI（`imewlconverter`）与 GUI（`imewlconverter-gui`）；必要时拆成两步定位问题（design Risks 提到的兜底手段）。
- 各 runner 上先 `rustup target add <triple>`（design 决策 7 的 Rust toolchain + cargo 缓存），macOS 双 target 在同一 `macos-latest` job 内分别构建。
- Windows PE 版本资源由 `winresource` 在 `build.rs` 调用 `rc.exe`，故 Windows 目标优先在 Windows runner 原生/交叉构建，避免从 Linux 提供 MSVC 工具链。

| 目标三元组 | 平台 / 产物 | 构建命令 | runner / 交叉工具链 | 风险与规避 |
|---|---|---|---|---|
| `x86_64-unknown-linux-gnu` | Linux x64，CLI + GUI（tar.gz） | `cargo build --release --target x86_64-unknown-linux-gnu -p imewl-app -p imewl-gui` | `ubuntu-latest`；原生 GNU 工具链，**本机同三元组、目标已安装 [实测]** | **低**。host 原生，无需 linker 配置。Slint Linux 后端的 wayland/x11 依赖需确认是 dlopen 而非链接系统 `.so`（见 §3）。 |
| `aarch64-unknown-linux-gnu` | Linux arm64，CLI + GUI（tar.gz） | `cargo build --release --target aarch64-unknown-linux-gnu -p imewl-app -p imewl-gui`；兜底 `cross build --release --target aarch64-unknown-linux-gnu -p imewl-app -p imewl-gui` | **首选** `ubuntu-24.04-arm` / `ubuntu-22.04-arm`（GitHub arm64 runner，aarch64 gcc 原生）；**备选** `cross`（本机 docker daemon 可用 [实测]，`cross` 二进制缺失 [实测]，需在 runner 上 `cargo install cross`） | **中**。design 决策 7 已允许「arm64 runner 或 cross」。本机缺 `aarch64-linux-gnu-gcc` [实测]，若在本机交叉需 `CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER` + 目标 linker 或 `cross` 镜像；`zstd-sys`/`cc` 编译出的 C 代码需要目标 C 编译器（arm64 runner 与 cross 镜像均提供）。GUI 产物需在 arm64 环境做启动冒烟，不能只在 x64 上构建。 |
| `i686-pc-windows-msvc` | Windows x86，CLI + GUI（zip） | `cargo build --release --target i686-pc-windows-msvc -p imewl-app -p imewl-gui` | `windows-latest`（x64 宿主 + MSVC 32 位交叉工具集 / Windows SDK）；**Slint 软件渲染**（design 决策 7）；`winresource` 用 runner 自带 `rc.exe` | **中**。32 位 MSVC 链接依赖 32 位 import libs/SDK；Slint 默认渲染后端在 32 位 + 无 GPU 环境易出问题，规避：启用软件渲染后端（`slint` 的 `renderer-winit-software` feature 或 `SLINT_BACKEND=winit-software`），不启用 femtovg/skia GL 后端 **[推断]**，具体 feature/变量名在 spike 中确认。无法在 Linux 本机验证。 |
| `x86_64-pc-windows-msvc` | Windows x64，CLI + GUI（zip） | `cargo build --release --target x86_64-pc-windows-msvc -p imewl-app -p imewl-gui` | `windows-latest`；MSVC 原生（默认 target） | **低-中**。`windows-sys`/`rfd` Windows 后端链接系统 DLL import libs（SDK 提供）；`winresource` 可用 `rc.exe`。主要风险是 `zstd-sys`/`aws-lc-rs` 等需要 MSVC `cl.exe`（runner 具备），规避见 §3。 |
| `aarch64-pc-windows-msvc` | Windows arm64，CLI + GUI（zip） | `cargo build --release --target aarch64-pc-windows-msvc -p imewl-app -p imewl-gui` | **首选** `windows-11-arm`（现有 workflow 已用，[实测]，arm64 原生 MSVC）；备选 `windows-latest` + arm64 交叉工具集 | **中-高**。交叉链接需 arm64 MSVC libs 与 Windows SDK arm64 组件；`winresource` 生成 PE 资源需与目标架构匹配的 `rc.exe`；无法在当前 Linux 本机做运行验证，只能构建校验 + arm64 runner 冒烟。沿用 `windows-11-arm` 原生 runner 可把交叉风险降到最低。 |
| `x86_64-apple-darwin` | macOS x64，CLI（zip）+ GUI `.app`（zip） | `cargo build --release --target x86_64-apple-darwin -p imewl-app -p imewl-gui` | `macos-latest`（当前为 Apple Silicon / arm64 宿主，用 Apple clang + universal macOS SDK 交叉出 x86_64 slice）；design 决策 7 明确「macOS 在 `macos-latest` 上分别构建两个 target」 | **中**。SDK 提供双架构，clang 可指定 `-arch x86_64`；`rfd`/`objc2` 系依赖会链接 AppKit 等 framework（SDK 提供，无需额外 C 库）；Rosetta 可用于 x86_64 产物冒烟。`slint-build` 在宿主（arm64）编译 `.slint`，与交叉 target 无关。 |
| `aarch64-apple-darwin` | macOS arm64，CLI（zip）+ GUI `.app`（zip） | `cargo build --release --target aarch64-apple-darwin -p imewl-app -p imewl-gui` | `macos-latest`（arm64 原生） | **低**。runner 原生；`Info.plist` 版本字段由打包脚本按共享版本脚本写入（design 决策 7），与构建 target 无关。 |

**[推断]** 从 Linux 交叉到 `*-pc-windows-msvc` 或 `*-apple-darwin` 不具备可行性/性价比：MSVC 需要 `link.exe` 与 Windows SDK import libs，Apple 需要 macOS SDK 与 `osxcross`；本机 `o64-clang`（osxcross）缺失 [实测]。因此上表统一采用「目标平台 runner 原生构建 + 同平台内跨架构交叉」的策略，与现有 workflow 的 runner 布局一致，也符合 design 决策 7。

## 3. 依赖的交叉编译风险与规避

原则（design 决策 3 / 2.2 验收项）：优先 rustls 与纯 Rust 依赖，避免 C/C++ 系统库链接；引入前检查 C/C++ 系统库链接需求，并用 `cargo tree` 审查。

| 依赖 | 风险 | 规避方式 |
|---|---|---|
| `reqwest` + `rustls` | `reqwest` 默认启用 `default-tls`（native-tls → OpenSSL，属 C 系统库）；rustls 0.23 默认 crypto provider 为 `aws-lc-rs`（C + cmake 构建），交叉时需要目标 C 工具链 | `reqwest = { default-features = false, features = ["rustls-tls", ...] }`，显式选用 `ring` 作为 rustls provider（`ring` 有预编译/纯 Rust 汇编路径，无需 C 编译器链）；`rustls-tls-native-roots` 或 `rustls-tls-webpki-roots` 二选一。这样 Windows/macOS/Linux 三平台均无需 OpenSSL **[推断]**。 |
| `zstd` | `zstd-sys` 默认用 `cc` 从 vendored libzstd C 源码编译静态库，需要目标 C 编译器；若开 `bindgen` feature 还需 libclang | 依赖各目标 runner 自带的 C 编译器（MSVC `cl.exe`、arm64 runner / cross 镜像的 gcc、Apple clang）；关闭 `bindgen`、用预生成 bindings；`zstd-sys` 的 `legacy`/`zdict_builder` 等按需精简。design 已定 `zstd` 流 API 以对齐 libimebin 字节兼容，故不改纯 Rust 的 `ruzstd` **[推断]**。 |
| `flate2` / `zip` | `flate2` 可切到 `zlib-ng`（C），`zip` 的部分 backend 也可选 C zlib | 保持 `flate2` 默认 `rust_backend`（`miniz_oxide`，纯 Rust），`zip` 用默认 `deflate`（经 `flate2`），不启用 `zlib-ng` / `deflate-zlib-ng` **[推断]**。 |
| `rfd` | **最大 C 库链接风险点**：Linux 上可选 `gtk3`（`gtk-sys` → 系统 GTK/GLib C 库）；Windows/macOS 后端为 `windows-sys`/`objc2` 原生 API，无 C 库链接 | Linux 保持 `rfd` 默认 `xdg-portal` feature（`ashpd` + `zbus`，纯 Rust，通过 D-Bus portal 调用对话框），**禁用 `gtk3`**；GUI 冒烟环境需有桌面会话/portal。arm64 Linux 与 Windows arm64 尤其要避免引入 x64 专用预编译 C 库 **[推断]**。 |
| `slint` + `slint-build` | `slint-build` 编译 `.slint` 在 host 执行（与交叉 target 无关）；运行期 `i-slint-backend-winit` → `winit` 带平台后端：Windows `windows-sys`、macOS `objc2`/AppKit、Linux wayland/x11 | Windows x86 走软件渲染（见 §2）；Linux 确认 wayland 走纯 Rust `wayland-client`/`dlopen` 路径、x11 走 `x11-dl` 动态加载，避免链接 `libX11.so`/`libwayland-client.so` 等系统 `.so`（否则 cross/arm64 镜像需装开发包）；用 feature 精简不需要的渲染后端 **[推断]**。 |
| `winresource`（版本资源） | 需 `rc.exe`（MSVC）或 `windres`（mingw），仅 Windows 目标构建时触发 | 只在 Windows runner 构建 Windows 目标时使用；`build.rs` 依 `CARGO_CFG_TARGET_OS == "windows"` 且 host 为 Windows 才调用，避免 Linux 交叉 Windows 场景失败 **[推断]**。 |
| `sysinfo` / `snap` / `crc32c` / `encoding_rs` / `chardetng` / `quick-xml` / `regex` / `unicode-segmentation` / `serde` / `serde_json` / `clap` / `tokio` / `tracing` / `thiserror` / `directories` | 纯 Rust 或仅 `libc` 系统调用，无 C/C++ 系统库链接；`crc32c` 用硬件 intrinsics/纯 Rust 表 | 无需特殊规避；交叉时由 Rust 目标标准库处理 libc **[推断]**。 |
| `windows-sys` | 仅 Windows 目标生效，链接系统 DLL import libs（Windows SDK 提供） | 在 Windows runner 上构建即可 **[推断]**。 |

**审查动作**：2.2 完成后执行 `cargo tree --workspace -e features` 与 `cargo tree --target <triple>` 逐目标核对，确认没有 `*-sys` crate 引入需目标 C 工具链/系统库链接的项（尤其 `openssl-sys`、`libz-sys`、`gtk-sys`、`libclang`）。

## 4. 最小 Slint 应用 spike 步骤清单（供 2.1 完成后执行）

以下均为 **[推断]** 的待执行步骤，本机当前不具备执行条件（无 workspace 骨架、无 Slint 依赖）：

1. 前置：确认 2.1（5 crate 骨架 + `cargo check --workspace` 通过）与 2.2（`Cargo.lock` 提交、`cargo build --workspace` 成功）已完成；确认 `slint`、`rfd`、`zstd`、`reqwest` 按 §3 的 feature 配置落地。
2. 在仓库外临时目录（如 `/tmp/slint-spike`，不写入仓库）用 `cargo new --bin slint-spike` 建最小工程：`Cargo.toml` 依赖 `slint`（软件渲染 feature）与 `rfd`、`zstd`、`reqwest(rustls)`；`build.rs` 用 `slint_build::compile("ui/app.slint")`；`app.slint` 仅一个 `export component AppWindow inherits Window { Text { text: "spike"; } }`；`main.rs` 只做 `AppWindow::new()` + `run()`（可选：为无头 CI 加 `--no-run-gui` 分支，仅构建不启动）。
3. 本机 host 基线：`cargo build --release --target x86_64-unknown-linux-gnu`（本目标已安装 [实测]），记录 `cargo tree -e features` 输出，确认无强制 C 系统库依赖。
4. 逐目标在对应 runner 上执行 §2 表格中的构建命令（每个 job 先 `rustup target add <triple>`），记录退出码、耗时、报错；Linux arm64 同时试 arm64 runner 与 `cross` 两条路径，比较结果后择一写入 CI。
5. Windows x86 单独验证软件渲染后端：确认 `SLINT_BACKEND=winit-software` / `renderer-winit-software` 的具体生效方式，并在 `windows-latest` 上核对 32 位产物可启动（冒烟）。
6. 逐目标 `cargo tree --target <triple>` 复查依赖树差异（尤其 Linux `rfd` 未启用 `gtk3`、`reqwest` 未启用 `default-tls`、`flate2` 未启用 `zlib-ng`）。
7. 产物冒烟：CLI 目标执行 `imewlconverter --version`；GUI 目标在有桌面会话的 runner 上启动并截图/记录窗口出现（对应任务 6.2 的三平台启动冒烟）。
8. 把实测结果（成功/失败命令、报错、规避项）回填本文 §2/§3，将本任务由「方案推断」升级为「编译验证」；若发现阻断项，按 design Risks「必要时拆分 CLI/GUI 构建步骤定位问题」「选择平台 runner 满足矩阵」处理。

## 5. 结论与阻断项

- **[实测]** 7 个目标三元组全部可从 rustup 添加（仅 host 已安装）；本机具备 Rust 1.97.1、clang、gcc、docker daemon，但**缺全部交叉工具链**（cross、cargo-zigbuild、zig、mingw、osxcross、aarch64 linker、lld），且无 Cargo workspace 骨架，因此本机无法编译 Slint 应用，本任务按调研性质验收。
- **[推断]** 采用「目标平台 runner 原生构建 + 同平台跨架构交叉」后，全部目标均有可行命令与工具链来源；最大风险集中在 `zstd-sys`（目标 C 编译器）、`rfd` Linux 后端（GTK C 库）、`reqwest` TLS provider（`aws-lc-rs`/OpenSSL）、`slint` 渲染后端（Windows x86），均有明确规避手段。
- **无阻断项**：不存在「目标不可添加」「runner/工具链无来源」「依赖必然链接不可获得的 C 库」这类阻断。待 2.1/2.2 完成后按 §4 清单实测回填，若届时出现具体编译错误，按 design Risks 的拆分 CLI/GUI 构建与 runner 选择策略处理。
