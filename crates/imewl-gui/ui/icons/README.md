# GUI 格式图标来源与许可说明

本目录中的图标用于 GUI「导入格式 / 导出格式」下拉列表左侧的格式标识，随 crate 以 `include_bytes!` 内嵌，
按原始字节（PNG 魔数或 SVG 文本）加载：

- `sogou.svg`、`google.svg`、`microsoft.svg`、`apple.svg`、`macos.svg`、`bing.svg`、`iflytek.svg`、
  `rime.svg`、`linux.svg`、`generic.svg`、`emoji.svg` 等矢量牌标来自公开图标库/品牌公开图形素材
  （其中 `generic.svg` 为键盘通用图标），按显示尺寸归一化为 `width/height="48"`。
- `baidu.png`、`qq.png`、`wetype.png`、`gboard.png`、`shouxin.png`、`wubi.png`、`jidian.png`、
  `xywb.png`、`xiaoxiao.png`、`lingoes.png`、`cangjie.png`、`ziguang.png`、`yahoo.png`、`pyjj.png`、
  `msime.png` 为对应输入法/工具的官方或品牌图标图片，来自本仓库历史提交 `ade1f8a` 与 `18ac4a4`。
- `qingjian.svg` 为青简输入法的品牌标识矢量图。

权利说明：上述品牌名称、商标与图形标识的权利归各自厂商/权利人所有，相关权利不因本项目的
GPLNC-1.0 许可证而转移或重新授权。本目录仅在软件界面中用于指代和区分所支持的输入法词库格式
（指示性使用），不代表任何厂商对本项目的认可或授权。SVG/PNG 中第三方图形的分发许可以及
仓库内逐项再分发授权状态详见根目录 `THIRD_PARTY_NOTICES.md` 与 `NOTICE`。

历史说明：这些品牌图标由 `ade1f8a` 引入，在 `af46581`（2026-12-28 GPLNC-1.0 合规整改）中曾被
自创中性几何 SVG 替换；现按 owner 决定恢复为品牌图标（含 `cjpt` 的 `cangjie.png`、`sspy` 的
`msime.png`、`fit` 的 `macos.svg`，`cysl` 仍回退到通用键盘图标 `generic.svg`）。
