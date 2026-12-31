# 打包脚本

Rust 重写后的跨平台发布产物打包入口。由 `.github/workflows/release.yml`（任务 7.3）统一调用，
Makefile 的打包目标（任务 7.1）也应转发到同一入口。

## 统一入口

```bash
bash scripts/package.sh <target-triple> <cargo-target-dir>/release <dist-dir>
# 例如（先在对应 target 上 cargo build --release -p imewl-app -p imewl-gui）
bash scripts/package.sh x86_64-unknown-linux-gnu target/x86_64-unknown-linux-gnu/release dist
```

参数：

| 参数 | 说明 |
|---|---|
| `<target-triple>` | Rust target 三元组，决定平台与压缩包类型；不支持的三元组直接报错 |
| `<cargo-target-dir>/release` | 该 target 的 release 目录，含 `imewlconverter` 与 `imewlconverter-gui`（Windows 带 `.exe`） |
| `<dist-dir>` | 产物输出目录（不存在时自动创建），workflow 用 `dist/*` 上传 |

脚本按 target 自行判定压缩包类型与命名，全部输出到 `<dist-dir>`；临时 staging 目录在退出时清理。

## 版本来源（与二进制同源）

版本算法集中在 `build/version.rs`（各 crate `build.rs` 调用，注入 `cargo:rustc-env=IMEWL_VERSION`），
打包脚本**不另写一套版本算法**，按以下顺序读取同一个版本值：

1. 环境变量 `IMEWL_VERSION`（显式指定时优先，例如本地从 `Building version:` 构建日志取得）；
2. 否则读取 `<cargo-target-dir>/release/build/*/output`（cargo build script 输出，即构建日志）
   中的 `cargo:rustc-env=IMEWL_VERSION=...`（`build/version.rs` 已声明 git 引用与 tag 环境变量的
   `rerun-if-*`，跨 commit/tag 构建不会缓存旧版本）。Release workflow 在打包步骤显式传入 `preflight`
   从 tag 计算的 `IMEWL_VERSION`（如 `4.0.0.0`），并在打包后核对二进制 `--version` 与该值一致。

两者都无法取得时脚本报错退出，避免产出版本不一致的压缩包。压缩包名中的版本即该值。

### `Info.plist` 版本字段

macOS `.app` 的 `Info.plist` 由 `create-app-bundle.sh` 从 `IMEWL_VERSION` 生成：

- `CFBundleVersion`：`IMEWL_VERSION` 数值核心补零到 4 段（如 `4.0.0.0`）；
- `CFBundleShortVersionString`：同一核心取 3 段（如 `4.0.0`）。

该规则与 `build/version.rs` 的 `VersionInfo::assembly_version()` / `short_version()` 相同，
预发布（`-beta.1`）与开发版本（`0.0.0-dev.42.abc1234`）会去掉非数值后缀，
以满足 Apple 对 plist 版本字段的数值格式要求；二进制内嵌版本仍是完整的 `IMEWL_VERSION`。
Windows PE 图标与版本资源由 GUI crate 的 `build.rs` 通过 `winresource` 嵌入（不在打包脚本内实现）；打包脚本负责将构建产物 `imewlconverter-gui.exe` 以 `深蓝词库转换.exe` 名称收入 zip。

## 产物清单

| target | 压缩包 | 内容 |
|---|---|---|
| `*-pc-windows-*` | `imewlconverter-<version>-<target>.zip` | `imewlconverter.exe`（CLI）、`深蓝词库转换.exe`（GUI，由构建产物 `imewlconverter-gui.exe` 打包时更名，已嵌入应用 Logo 图标与版本资源，链接为窗口子系统双击不弹控制台）、`LICENSE`、`NOTICE`、`THIRD_PARTY_NOTICES.md` |
| `*-unknown-linux-*` | `imewlconverter-<version>-<target>.tar.gz` | `imewlconverter`、`imewlconverter-gui`（CLI 压缩包同时含 GUI 二进制）、`LICENSE`、`NOTICE`、`THIRD_PARTY_NOTICES.md` |
| `*-apple-darwin` | `imewlconverter-<version>-<target>-cli.tar.gz` | `imewlconverter`、`LICENSE`、`NOTICE`、`THIRD_PARTY_NOTICES.md` |
| `*-apple-darwin` | `imewlconverter-gui-<version>-<target>.zip` | `<app-name>.app`（默认 `深蓝词库转换.app`；`Contents/Resources/` 含 `LICENSE`、`NOTICE`、`THIRD_PARTY_NOTICES.md`） |
| `*-apple-darwin` | `imewlconverter-gui-<version>-<target>.dmg` | UDZO 压缩 DMG：根目录含 `<app-name>.app`、`/Applications` 拖放快捷方式与 `首次打开说明.txt`（macOS 去隔离/重签名说明） |

压缩包名含 target，矩阵中 Windows x86/x64/arm64、Linux x64/arm64、macOS x64/arm64 互不冲突，
workflow 的 `dist/*` 上传与 `release-assets/*.{zip,tar.gz,dmg}` 汇总无需硬编码产物名。
Windows zip 统一使用原生 PowerShell `Compress-Archive` 打包与 `Expand-Archive` 解压核对（确保 `深蓝词库转换.exe`
中文条目名带 UTF-8 EFS 标记，在资源管理器中显示正常）；非 Windows 平台优先 `zip`/`unzip`。
macOS `.app` 的 zip 在 `ditto` 可用时优先用 `ditto -c -k --keepParent` 打包（正确写入 UTF-8 文件名标记），
并通过 `ditto -x -k` 解压到临时目录核对 `.app` 可执行文件、`Info.plist` 与法律文件（避免 `unzip -Z1` 在
C locale 下把中文路径转义导致误报缺失）。
构建期 GUI 二进制名为 `imewlconverter-gui.exe`（供 CI 测试、L1 委托与无头工具链定位），打包进 Windows zip 时更名为用户友好的 `深蓝词库转换.exe`；CLI 在各平台保持 `imewlconverter.exe`（其他平台 `imewlconverter`）不变。

## macOS `.app` 脚本

```bash
bash scripts/create-app-bundle.sh <release-dir> <app-name> <output-dir>
# 例如
bash scripts/create-app-bundle.sh target/aarch64-apple-darwin/release "深蓝词库转换" dist/app
```

需要环境变量 `IMEWL_VERSION`（由 `package.sh` 传入）。在 `<output-dir>` 下生成 `<app-name>.app`：

```
<app-name>.app/Contents/
├── Info.plist          # CFBundleVersion / CFBundleShortVersionString 由 IMEWL_VERSION 生成
├── PkgInfo             # APPL????
├── MacOS/imewlconverter-gui   # 可执行文件（+x）
└── Resources/
    ├── AppIcon.icns            # 图标存在时
    ├── LICENSE                 # GPLNC-1.0 全文
    ├── NOTICE                  # GPLNC 附属 NOTICE / MITNC-1.0
    └── THIRD_PARTY_NOTICES.md  # Slint / OpenCC 等第三方声明
```

图标路径由 `IMEWL_APP_ICON` 指定。未指定时缺省使用 `assets/AppIcon.icns`，并在每次打包时先删除旧缓存、
调用 `scripts/create-icon.sh` 以 `assets/logo.png` 重新生成，避免旧图标缓存混入新包；显式指定 `IMEWL_APP_ICON`
且文件已存在时直接使用该文件（文件缺失时同样调用 `create-icon.sh` 尝试生成）。
仅 macOS 有 `sips`/`iconutil` 时可生成 `.icns`，其他平台打印警告并跳过，`.app` 仍完整可用。

维护者更换应用图标主图时使用统一脚本（不要在多处手工替换）：

```bash
bash scripts/update-app-icons.sh /path/to/蓝绿词典转换图标.png   # 更新 assets/logo.png 并同步全部派生图标
bash scripts/update-app-icons.sh                                 # 不更换主图，仅重新生成派生图标
```

该脚本从同一主图生成 `assets/logo.png`（原样保留源 PNG 与 C2PA 元数据）、
`crates/imewl-gui/ui/app-icon.png`（256×256）、`crates/imewl-gui/ui/app-icon.ico`
（16/24/32/48/64/128/256 七档 PNG 帧）与 `assets/AppIcon.icns`，需要 macOS `sips`、`iconutil` 和 `python3`。
`CFBundleIconFile` 仅在图标存在时写入。`LSMinimumSystemVersion` 取环境变量 `MACOSX_DEPLOYMENT_TARGET`
（未设置时默认 arm64 `11.0`、其他 `10.15`），Release workflow 按矩阵显式设置（x64 `10.15`、arm64 `11.0`）
以保证与编译部署目标一致。

## 与 Release workflow 的约定

- 所有打包 job 依赖 `preflight` 通过后才执行，并在打包步骤显式传入 `IMEWL_VERSION`（与 tag 对应的二进制版本，如 `v4.0.0` → `4.0.0.0`）；
- 三平台统一入口：`bash scripts/package.sh "${{ matrix.target }}" "target/${{ matrix.target }}/release" dist`；
- `package.sh` 按 target 判定压缩包类型与命名并输出到 `dist/`（Windows/Linux 单包含 CLI 与 GUI；
  macOS 输出 CLI `tar.gz` + GUI `.app` `zip` + GUI `.dmg`）；
- workflow 在打包后用独立步骤解压各归档，核对预期文件名与 `imewlconverter --version` 首行等于期望版本，
  并调用 `scripts/gui-smoke.sh` 对解压出的 CLI/GUI 二进制做冒烟（macOS 另核对 `Info.plist` 各版本字段与 `LSMinimumSystemVersion`）；
- workflow 用 `path: dist/*` 上传中间产物，`create-release` 汇总 `*.zip`、`*.tar.gz`、`*.dmg` 上传到 GitHub Release，并附带 `LICENSE`、`NOTICE`、`THIRD_PARTY_NOTICES.md` 与对应源码 tag/commit 链接；
- `package.sh` 生成归档后自动校验：zip/tar.gz 核对 `LICENSE`、`NOTICE`、`THIRD_PARTY_NOTICES.md`（`.app` 为 `Contents/Resources/` 下）；
  DMG 则实际用 `hdiutil attach` 挂载核对 `.app` 与法律文件后再 `hdiutil detach` 卸载；
- Windows x86 软件渲染、平台 runner 选择、changelog 与 Release 创建均由 workflow/构建配置负责，
  打包脚本不参与；版本校验发生在 `build.rs`，打包脚本只读已构建的版本值。
