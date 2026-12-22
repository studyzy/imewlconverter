# 更新日志 (Changelog)

本项目遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/) 格式，
版本号遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

1.1 ~ 3.2 版的历史更新记录可在程序"帮助"窗口中查看（见
`src/IME WL Converter Win/Forms/HelpForm.cs`）。

## [3.8.0] - 2026-12-22

### 新增

- 新增微信输入法目录格式 `wetype`（导入/导出）：识别 macOS / Windows 的 WeType 个人词库目录，
  完成 LevelDB / WAL 记录与 `u_d_v_p`、`v2u` 等键值的编解码（CRC32C、Snappy），可导入个人词库；
  导出支持 `merge`（只增不删、同键词频取大）与 `replace`（覆盖个人词条、保留统计）两种写入模式，
  CLI 提供 `--wetype-mode` 与 `--kill-ime`，写入前有输入法进程保护与目录锁；CLI 与三端界面均已接入 (#287 #438)
- 新增目录型词库格式契约（`IDirectoryFormatImporter` / `IDirectoryFormatExporter`）与管道路由，
  使输入输出可以是目录而非单个文件
- 新增万象拼音词库格式 `wanxiang`（导入/导出）：Rime 词典结构，行格式「词语<Tab>带声调拼音<Tab>词频」，
  并新增带声调拼音格式化与万象拼音编码生成 (#442)
- 新增 QQ 输入法自定义短语格式 `qqdy`（导入/导出）：UTF-16LE 的 `.ini`，行格式「编码=排序位置,词语」
- 恢复双拼转换（`--shuangpin`），并在 Windows / macOS GUI 中加入双拼方案选择
- CI 新增 Windows ARM64（`windows-11-arm`）构建与测试，发布产物新增 `win-arm64` 包

### 变更

- 许可证升级为 **GPLNC-1.0（No Claude）**：GPLv3 衍生的 copyleft 加上对特定主体的排除条款，
  属于源代码可用（source-available）许可证，不是 OSI 认可的开源许可证；完整条款见 `LICENSE` 与 `NOTICE`
- CI 新增 PR 提交检查，拒绝含 Claude 相关信息的提交

### 修复

- 修复 `bdict`、`Rime`、用户自定义短语的导入缺陷，以及双拼方案解析与 `--json` 输出边界问题
- `libime` 权重改为按对数尺度映射，避免正整数词频抢占词序 (#436)
- `gboardbin` 导入把 `ve` 还原为 `ue`；`sgpybin` 导出把 `lue` / `nue` 写为 `lve` / `nve`
- `scel` 与 Win10 微软拼音自学习导出把 `lve` / `nve` 映射为 `lue` / `nue`
- `-O` 指向目录时改为每个输入文件单独导出
- 用户自定义短语格式 `dy` 的显示名改为「搜狗用户自定义短语」

## [3.7.0] - 2026-11-20

### 新增

- 百度手机 bcd 词库支持导出（此前仅支持导入）：可把文本等词库转为 `bcd`
  后导入百度手机输入法，避免 txt 大量词条导入后被截断 (#432)
- 新增水杉输入法全拼词库格式 `sspy`（导入/导出）：输出 `词语<Tab>全拼[<Tab>权重]`
  的 UTF-8（带 BOM）文本，可在水杉「设置 → 词库 → 全拼 → 批量导入」直接导入，
  如 `-i scel -o sspy` 即可把搜狗细胞词库转为水杉词库；无词频（≤1）的词条写默认
  权重 100；水杉会拒收的词条
  （字数与音节数不符、无完整拼音等）在导出时跳过

### 修复

- 修复 `libimebin` 导出的 `*.dict` 与 libime `writeZSTDCompressed` 不字节级一致的
  问题：改为复刻 libime 的压缩链路（Boost.Iostreams `symmetric_filter` +
  `ZSTDCompressor` 的 128B/4096B 缓冲与关闭时的 flush 循环），使帧布局与
  `libime_pinyindict` / Fcitx5 一致——大词库尾部多出的 13 字节空 zstd 帧此前会缺失
  而导致哈希不一致，小词库不受影响
- 修复 GUI 导出搜狗细胞词库 `scel` 后文件被保存成带 BOM 的 UTF-8 文本、
  搜狗输入法提示“不是支持的 SCEL 词库”的问题：`SougouScelExporter` 补充
  `IsBinary = true`，二进制流不再经文本管道解码 (#433)

## [3.6.0] - 2026-10-08

### 新增

- 新增 Fcitx5 / libime 二进制拼音词库格式 `libimebin`（导入/导出），
  生成的文件可被 Fcitx5 及 `libime_pinyindict` 直接加载

### 修复

- 修复 `libimetxt` 导入器把「汉字 拼音」两列读反、导致词面与拼音错位的问题，
  并支持词频可省略（两列）的 libime 文本行
- `libimetxt` 导出改为不带 BOM 的 UTF-8，与 libime `saveText` 输出一致
  （此前 BOM 会混入首条词条的词面）
- `libimetxt` 按 libime 的 fcitx 转义规则读写词面：词面含空白、引号或反斜杠时
  用引号包裹并转义（此前这类词面会被拆成多列或丢失字符）
- 修复 BMP 之外汉字（CJK 扩展 B 及以后，UTF-16 代理对，如 𫚉、𩽾、𬘭）的拼音
  被清空的问题：编码后处理与拼音生成改为按 Unicode 码点对齐，此前按 UTF-16
  码元配对会把代理对的两半当成标点清空，并让后续字的拼音整体串位
- 修复私用区（PUA，U+E000–U+F8FF）承载的生僻字拼音被清空的问题：
  IME 词库用私用区表示生僻字，现按汉字处理（同时补充 CJK 部首、笔画、
  带圈 CJK 与兼容区等范围）
- 修复姓名中含「·」等无声母符号的词条拼音整体前移的问题：libime 文本只写
  有音节的拼音，编码后处理现按「非标点码点数」对齐，不再让符号占用编码段

## [3.5.0]

### 修复

- 修复百度 bdict 词库旧版头部解析导入 0 条的问题（官网下载的词库及部分
  旧版词库此前全部导入为空）

### 新增

- 新增 Windows GUI 自动化转换矩阵测试（`windows-gui-matrix.ps1`），
  驱动图形界面执行 35 条"导入 → 错位导出"转换路径并校验产物
- 新增 Win10 微软拼音实机端到端测试（替换系统 UDP 词库后断言输入法
  候选窗真实出词）
- 新增真实词库导入单元测试（`RealDictionaryImportTest`），覆盖搜狗备份、
  百度 bcd/bdict、百度备份、紫光 uwl、Gboard 文本词典、Rime UserDb、
  Win10 自学习/五笔 UDP、极点用户词等 9 种真实样本
- 新增截屏辅助调试工具（`lib/take-screenshot.ps1`）

### 变更

- `windows-ime-e2e.ps1` 重构为复用共享 UI 自动化库 `lib/gui-automation.ps1`
- 集成测试文档（TEST-MATRIX.md、README.md）更新至最新测试矩阵

## [3.4.3] - 2026-06-29

### 修复

- 修复〇 (U+3007) 误判为标点导致词条丢失
- 接入 CodeGenerationOptions 修复拼音编码生成选项失效 (#406)
- 修复英文标点过滤器正则
- 修复纯汉字词库导出为空的问题 (#400)
- 补充缺失的 Exporter 并修复 SinaPinyin 分隔符 bug
- 新增 Issue #403、#406、#408 回归测试

## [3.4.2] - 2026-05-28

### 修复

- 修复保存文件时扩展名始终为 .txt 的问题 (#397)
- 修复导出预览编码乱码问题 (#399)
- WinForms 导出 Rime 等格式时传递用户选择的编码类型到转换管道
- 修复 CI 构建错误（NETSDK1102/NETSDK1151）

### 新增

- 恢复选择文件后自动识别源词库格式的功能

## [3.4.1] - 2026-05-12

### 新增

- CLI 自定义编码映射功能（`-c`/`-m` 参数）
- WinForm exe 带参数时作为 CLI 运行

### 变更

- 三端（CLI/WinForms/macOS GUI）统一底层转换引擎 ConversionPipeline
- WinForms 全面现代化重构（async/await + DI + 进度报告 + 取消支持）
- 全部 50+ 词库格式迁移到新架构（ImeWlConverter.Abstractions/Core/Formats
  + Source Generator 自动注册）
- 测试框架从 NUnit 迁移到 xUnit
- 消除运行时反射，CLI 支持裁剪发布
- `--list-formats` 显示中文格式名称而非类名 (#395)

## [3.4.0] - 2026-05-07

### 新增

- 支持导出搜狗细胞词库 scel 格式
- LLM 词频生成功能
- macOS GUI 应用（基于 Avalonia UI）
- 集成测试框架

### 修复

- 修复自定义编码、Rime 拼音码表、新世纪五笔生成器等问题
- 修复汉字〇 (U+3007) 被误判为标点导致拼音丢失
- 修复 scel 格式导出，生成的文件可被搜狗输入法正确导入

### 变更

- 升级 .NET 到 10.0
- 重构命令行参数为 GNU 风格

## [3.3.1] - 2026-01-17

### 修复

- 修复转换拼音出错 (#363)
- 修复 Rime 相关问题与构建错误

### 变更

- 版本号自动化生成机制（MinVer）

## [3.3.0] - 2025-11-13

### 新增

- macOS GUI 应用基础能力

[未发布]: https://github.com/studyzy/imewlconverter/compare/v3.7.0...HEAD
[3.7.0]: https://github.com/studyzy/imewlconverter/compare/v3.6.0...v3.7.0
[3.6.0]: https://github.com/studyzy/imewlconverter/compare/v3.5.0...v3.6.0
[3.5.0]: https://github.com/studyzy/imewlconverter/compare/v3.4.3...v3.5.0
[3.4.3]: https://github.com/studyzy/imewlconverter/compare/v3.4.2...v3.4.3
[3.4.2]: https://github.com/studyzy/imewlconverter/compare/v3.4.1...v3.4.2
[3.4.1]: https://github.com/studyzy/imewlconverter/compare/v3.4.0...v3.4.1
[3.4.0]: https://github.com/studyzy/imewlconverter/compare/v3.3.1...v3.4.0
[3.3.1]: https://github.com/studyzy/imewlconverter/compare/v3.3.0...v3.3.1
[3.3.0]: https://github.com/studyzy/imewlconverter/releases/tag/v3.3.0
