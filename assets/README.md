# 应用图标资产说明

本目录及 GUI 使用的应用程序图标（Logo）唯一来源为主图 `assets/logo.png`：

- **原图**：项目维护者提供的 `蓝绿词典转换图标.png`（1254×1254，8-bit RGBA，透明背景，716 084 字节）。
- **SHA-256**：`1462ddce91acbe82280127d9f1f45bc6c6e4f0eaad7ead12e975c8f705dcc6d2`。
- **确认日期与授权**：2026-12-31 由项目维护者（owner）确认为深蓝词库转换的官方应用图标，并授权随本仓库按 GPLNC-1.0 分发。
- **生成来源记录**：原 PNG 内嵌 C2PA 内容凭证（v2.2.0），记录 `softwareAgent` 为 `ChatGPT`（版本 `gpt-image`），
  `claim_generator_info` 为 `OpenAI Media Service API`，创建时间 `2026-12-26T15:18:33Z`，签名者 `OpenAI OpCo, LLC`。
  仓库中的 `assets/logo.png` 保留源 PNG 原始字节，以确保上述来源元数据完整可追溯。
- **历史关系**：与 2026-12-26 提交 `4e9bbe5` 引入的新版 Logo 为同一图案。该图案在 2026-12-28 的 GPLNC 合规整改
  `af46581` 中因缺少来源说明被替换为程序化绘制的几何占位图，随后 `c9bbc5e` 又用该几何占位图生成了 Windows
  `app-icon.ico`；2026-12-31 起已全部恢复并统一为主图 `蓝绿词典转换图标.png`。

## 派生图标与生成方式

所有派生文件由 `scripts/update-app-icons.sh` 从 `assets/logo.png` 统一生成，禁止手工各自替换导致漂移：

- `assets/logo.png`：1254×1254 主图，原样复制源 PNG（保留 C2PA 元数据），也是 macOS `scripts/create-icon.sh` 生成 `.icns` 的输入。
- `crates/imewl-gui/ui/app-icon.png`：256×256 RGBA（42 343 字节），由 Slint 主窗口 `icon`、主界面/对话框/关于页徽标及 macOS 直接运行时的 Dock 图标引用。
- `crates/imewl-gui/ui/app-icon.ico`：包含 16/24/32/48/64/128/256 七档尺寸、32-bit RGBA 的 PNG 帧（67 556 字节），由 `crates/imewl-gui/build.rs` 通过 `winresource` 嵌入 Windows GUI 可执行文件。
- `assets/AppIcon.icns`：由 `scripts/create-icon.sh` 从 `assets/logo.png` 生成（已被 `.gitignore` 忽略的本地缓存）；`create-app-bundle.sh` 在未指定 `IMEWL_APP_ICON` 时每次打包都会重新生成，避免旧缓存残留。

更新图标时执行（需要 macOS `sips`、`iconutil` 和 `python3`）：

```bash
bash scripts/update-app-icons.sh /path/to/蓝绿词典转换图标.png
```

注意：以上说明针对应用图标本身；`crates/imewl-gui/ui/icons/` 下的输入法品牌图标与两张收款码图片的权属说明见 `THIRD_PARTY_NOTICES.md`。
