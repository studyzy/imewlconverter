# GUI 功能检查清单与旧 WinForms 自动化脚本处置方案

> OpenSpec 变更 `rewrite-in-rust` 任务 1.5 产出；仅文档，不实现 GUI、不写测试代码。
> 覆盖来源：`openspec/changes/rewrite-in-rust/specs/desktop-gui/spec.md` 与 `specs/llm-configuration-ui/spec.md` 的**全部 Requirement 与 Scenario**。
> 依据：`design.md`「8. Slint 桌面 GUI」「9. 测试、契约与差分验证」、`tasks.md` 1.5 与 6.1–6.8、`proposal.md`。
> 目标实现：Windows / macOS / Linux 单一 Slint GUI（`imewlconverter-gui`）+ 共享应用层（`imewl-app`）。

## 使用说明与图例

- **锚点**：`DG-*` = desktop-gui，`LLM-*` = llm-configuration-ui；`R` = Requirement，`S` = Scenario，编号按 spec 中出现顺序。`DG-R5.a` 形式的子项是把 Requirement 正文的枚举项拆成可勾选条目，仍归属该 Requirement；标注「补充」的条目来自 `design.md` §8，非 spec 锚点。
- **验证方式**（每条均标注，可组合）：
  - `人工`：真实桌面会话按步骤操作并观察（文件/保存对话框、拖放、输入法进程询问、备份提示、视觉提示等）；
  - `冒烟脚本`：任务 6.8 的跨平台 Slint 冒烟脚本（启动/关闭、控件存在性、一次转换到保存、CLI 委托；无头 CI 用软件渲染/测试后端）；
  - `共享服务单元测试`：`imewl-app`/`imewl-core` 的 `cargo test` 无头测试（格式识别、请求组装、预览截断、拆分/合并、配置持久化、WeType 路径/锁/备份、CLI 运行器、版本常量）。
- **平台**：`W`=Windows、`M`=macOS、`L`=Linux；`W/M/L` 表示三平台均需核对，括号为限定条件。
- **覆盖统计**：13 个 Requirement（10 `DG` + 3 `LLM`，其中 `LLM-R2` 为 REMOVED，按「不再出现/已迁移」反向核对）+ 23 个 Scenario（20 `DG` + 3 `LLM`）= 36 个锚点，拆为 95 条可勾选检查项；末尾附锚点索引表便于逐条核对无遗漏。

---

## 1. 主窗口与格式选择

- [ ] **`DG-R1.a`**（人工 + 冒烟脚本；W/M/L）：单一 GUI 应用在三平台均启动标题为「深蓝词库转换」的主窗口，无第二套 GUI（WinForms/Avalonia 已移除）。
- [ ] **`DG-R1.b`**（冒烟脚本 + 共享服务单元测试；W/M/L）：导入格式、导出格式下拉框按 `sort_order` 排序展示。
- [ ] **`DG-R1.c`**（人工；W/M/L）：可选择源文件路径。
- [ ] **`DG-R1.d`**（人工 + 共享服务单元测试；W/M/L）：可选择是否合并输出。
- [ ] **`DG-R1.e`**（人工 + 冒烟脚本；W/M/L）：可启用流式导出。
- [ ] **`DG-R1.f`**（人工；W/M/L）：可启用直接导出。
- [ ] **`DG-R1.g`**（人工；W/M/L）：目标格式为目录型词库时显示微信输入法写入选项（与 `DG-S2` 同项交叉核对）。
- [ ] **补充**（冒烟脚本；W/M/L）：主窗口含双拼方案、精简显示开关、进度条、结果预览区、状态栏、取消控件（`design.md` §8）。

- [ ] **`DG-R1` 统一跨平台主窗口与格式选择（Requirement 汇总）**（人工 + 冒烟脚本 + 共享服务单元测试；W/M/L）：上述 a–g 全部满足，且未选择格式时不触发转换（`DG-S1`）。
- [ ] **`DG-S1` 主窗口格式列表与排序**（人工 + 冒烟脚本 + 共享服务单元测试；W/M/L）：打开主窗口，导入/导出下拉分别列出所有可导入/可导出格式，顺序与 `--list-formats` 排序一致；默认未选择时不触发转换。
- [ ] **`DG-S2` 目标为微信输入法时显示写入选项**（人工；W/M/L，写入流程仅 W/M）：选 `wetype` 时显示「覆盖个人词条（默认合并、只增不删）」选项及微信写入提示；切换为其他输出格式后隐藏。

## 2. 文件选择、拖放与格式识别

- [ ] **`DG-R2.a`**（人工；W/M/L）：文件对话框可选择单个或多个输入文件（`rfd` 原生对话框）。
- [ ] **`DG-R2.b`**（人工；W/M/L）：支持拖放文件到主窗口（Slint drop 事件读取本地路径）。
- [ ] **`DG-R2.c`**（冒烟脚本 + 共享服务单元测试；W/M/L）：选择单文件时按共享的扩展名与内容嗅探逻辑自动识别并选中输入格式；识别失败时保留用户手动选择，不覆盖。
- [ ] **`DG-R2.d`**（人工 + 冒烟脚本；W/M/L）：多个文件路径以 ` | ` 分隔显示。
- [ ] **`DG-R2` 文件选择、拖放与格式识别（Requirement 汇总）**（人工 + 冒烟脚本 + 共享服务单元测试；W/M/L）：a–d 全部满足且识别逻辑复用 `imewl-app` 共享服务。

- [ ] **`DG-S3` 选择单个文件自动识别格式**（人工 + 冒烟脚本；W/M/L）：选择一个 `.scel` 文件，输入格式自动选中搜狗 scel 对应导入格式。
- [ ] **`DG-S4` 拖放多个文件**（人工；W/M/L）：拖入多个文件后路径列表显示全部文件，转换时按所选导出模式（合并/逐文件）处理这些文件。

## 3. 预览与导出

- [ ] **`DG-R3.a`**（共享服务单元测试 + 冒烟脚本；W/M/L）：GUI 转换通过共享 `ConversionPipeline` 执行，不经 GUI 内重复实现。
- [ ] **`DG-R3.b`**（人工 + 共享服务单元测试；W/M/L）：文本结果在预览区显示；超过 200000 字符且「显示更少」启用时按首尾各 100000 字符精简显示。
- [ ] **`DG-R3.c`**（人工 + 共享服务单元测试；W/M/L）：二进制结果以摘要形式显示，不出现乱码文本。
- [ ] **`DG-R3.d`**（人工 + 共享服务单元测试；W/M/L）：转换成功后弹出保存对话框，按导出格式默认扩展名或该格式固定默认文件名给出建议文件名。
- [ ] **`DG-R3.e`**（人工 + 冒烟脚本；W/M/L）：启用直接导出时跳过结果预览。
- [ ] **`DG-R3.f`**（人工 + 共享服务单元测试；W/M/L）：启用合并选项时多个输入合并为一个文件。
- [ ] **`DG-R3` 转换结果预览与导出控制（Requirement 汇总）**（人工 + 冒烟脚本 + 共享服务单元测试；W/M/L）：a–f 全部满足，预览截断/拆分/请求组装复用 `imewl-app` 共享服务。

- [ ] **`DG-S5` 文本预览与精简显示**（人工 + 共享服务单元测试；W/M/L）：>200000 字符文本结果且「显示更少」启用时，预览区显示提示文字、结果首 100000 字符、省略分隔、末 100000 字符。
- [ ] **`DG-S6` 二进制结果摘要**（人工 + 共享服务单元测试；W/M/L）：预览区显示导出条数与字节数摘要而非乱码。
- [ ] **`DG-S7` 保存对话框建议文件名**（人工；W/M/L）：文本结果转换成功且未启用直接导出时打开保存对话框，默认建议名「转换结果<扩展名>」；有固定默认文件名的格式使用该文件名。

## 4. 过滤、简繁与词频配置

- [ ] **`DG-R4.a`**（人工 + 共享服务单元测试；W/M/L）：过滤配置对话框覆盖 `FilterConfig` 全部开关、长度区间、词频区间与百分比。
- [ ] **`DG-R4.b`**（人工 + 共享服务单元测试；W/M/L）：简繁转换模式可选「不转换 / 简体转繁体 / 繁体转简体」。
- [ ] **`DG-R4.c`**（人工 + 冒烟脚本；W/M/L）：词频生成设置对话框提供默认词频值、是否强制覆盖、LLM 模式入口。
- [ ] **`DG-R4.d`**（共享服务单元测试 + 人工；W/M/L）：对话框选择应用于后续转换请求（映射到 `ConversionRequest`）。
- [ ] **`DG-R4.e`**（人工；W/M/L）：LLM 的 Endpoint、API Key、模型名称控件、持久化与 Key 掩码由 `llm-configuration-ui` 规定（见第 5 组，不在此重复实现）。
- [ ] **`DG-R4` 过滤、简繁与词频配置对话框（Requirement 汇总）**（人工 + 冒烟脚本 + 共享服务单元测试；W/M/L）：a–e 全部满足且三端共享 `FilterConfig` 语义。

- [ ] **`DG-S8` 过滤配置应用于转换**（人工 + 共享服务单元测试；W/M/L）：启用移除英文并设长度 2-10 后执行转换，请求携带对应 `FilterConfig`，输出仅含满足条件且不含英文的词条。
- [ ] **`DG-S9` 词频生成模式设置**（人工 + 共享服务单元测试；W/M/L）：选择默认词频并设数值与强制覆盖、或选择 LLM 模式后，后续转换按所选模式应用词频阶段；LLM 模式使用第 5 组规定的持久化配置。

## 5. LLM 配置持久化与 Key 掩码

- [ ] **`LLM-R1` 【MODIFIED】需求：API Key 屏蔽显示**（人工 + 共享服务单元测试；W/M/L）：系统显示 API Key 时以掩码（如星号）隐藏真实内容，防止泄露；任何调试/日志/错误信息也不出现明文 Key。
- [ ] **`LLM-S1` 场景：查看配置**（人工 + 冒烟脚本；W/M/L）：打开配置窗口查看已保存设置时，API Key 文本框以密码字符显示内容。
- [ ] **`LLM-R2` 【REMOVED】需求：LLM 参数配置界面 (GUI)（反向核对）**（人工 + 冒烟脚本；W/M/L）：不存在 WinForms / Avalonia 专属的 LLM 参数配置界面；原能力已由 `LLM-R3` 的统一 GUI LLM 配置界面取代，配置迁移到统一用户配置存储（`design.md` §8 的平台配置目录 JSON）。
- [ ] **`LLM-R3.a`**（人工 + 冒烟脚本；W/M/L）：统一 Slint GUI 的词频生成设置中提供 Endpoint、API Key、Model Name 三个控件（三平台同一套界面）。
- [ ] **`LLM-R3.b`**（共享服务单元测试 + 人工；W/M/L）：配置持久化到用户配置目录（`directories`），JSON 存储。
- [ ] **`LLM-R3.c`**（人工 + 冒烟脚本；W/M/L）：下次启动加载已保存配置。
- [ ] **`LLM-R3` 【ADDED】Requirement: 统一 GUI 的 LLM 配置界面（汇总）**（人工 + 冒烟脚本 + 共享服务单元测试；W/M/L）：a–c 全部满足，Windows/macOS/Linux 行为一致。
- [ ] **`LLM-S2` Scenario: 在统一 GUI 中保存 LLM 配置**（人工 + 共享服务单元测试；W/M/L）：输入有效 Endpoint、Key、Model 并确认后，设置被持久化，下次打开配置界面或重启应用后恢复；**AND** 后续词频生成使用保存的 LLM 配置。
- [ ] **`LLM-S3` Scenario: 任一平台应用 LLM 配置**（人工 + 冒烟脚本；W/M/L，需分别在 W、M、L 各执行一次）：任一平台 GUI 输入有效 LLM 配置并确认后，系统应用这些设置并按其生成词频。

## 6. 格式与编码配置

- [ ] **`DG-R5.a`**（人工 + 共享服务单元测试；W/M/L）：Rime 输出编码类型选择可用并映射到导出选项。
- [ ] **`DG-R5.b`**（人工 + 共享服务单元测试；W/M/L）：自定义格式配置含文件选择、格式规范与导入文本编码。
- [ ] **`DG-R5.c`**（人工 + 共享服务单元测试；W/M/L）：自定义码表配置含文件选择、格式规范与导入文本编码。
- [ ] **`DG-R5.d`**（人工 + 共享服务单元测试；W/M/L）：二笔类型选择含青松 / 超强 / 现代 / 隐形四项。
- [ ] **`DG-R5.e`**（人工 + 共享服务单元测试；W/M/L）：小小输入法编码类型选择可用。
- [ ] **`DG-R5.f`**（人工 + 共享服务单元测试；W/M/L）：短语格式支持预设或自定义。
- [ ] **`DG-R5.g`**（人工 + 共享服务单元测试；W/M/L）：Lingoes ld2 导入编码选择可用。
- [ ] **`DG-R5.h`**（人工 + 共享服务单元测试；W/M/L）：结果词库排序支持 Default / ByWord / ByCode / ByRank 与正序 / 反序。
- [ ] **`DG-R5` 格式与编码配置对话框（Requirement 汇总）**（人工 + 冒烟脚本 + 共享服务单元测试；W/M/L）：a–h 各对话框均可打开、可确认、且配置映射到请求选项（任务 6.4）。

- [ ] **`DG-S10` 二笔类型选择**（人工 + 共享服务单元测试；W/M/L）：选择超强二笔后导出二笔格式，编码生成使用超强二笔码表规则。
- [ ] **`DG-S11` 结果排序配置**（人工 + 共享服务单元测试；W/M/L）：选择按编码并设反序后，导出词条按编码降序排列。

## 7. 词库拆分与合并

- [ ] **`DG-R6.a`**（人工 + 冒烟脚本；W/M/L）：拆分/合并工具独立于转换流程（工具窗口，不触发转换管道）。
- [ ] **`DG-R6.b`**（人工 + 共享服务单元测试；W/M/L）：拆分支持按行数、按大小（KB）、按长度（字符数）三种模式。
- [ ] **`DG-R6.c`**（共享服务单元测试 + 人工；W/M/L）：分片与源文件同目录、命名「原名NN.扩展名」、沿用源文件编码。
- [ ] **`DG-R6.d`**（共享服务单元测试 + 人工；W/M/L）：合并把主词库与若干附加词库按编码键合并词条并去重。
- [ ] **`DG-R6.e`**（共享服务单元测试 + 人工；W/M/L）：合并可选按编码排序。
- [ ] **`DG-R6.f`**（共享服务单元测试 + 人工；W/M/L）：合并输出使用 Unicode 编码与 CRLF 行尾。
- [ ] **`DG-R6` 词库拆分与合并工具（Requirement 汇总）**（人工 + 冒烟脚本 + 共享服务单元测试；W/M/L）：a–f 全部满足，逻辑复用共享服务（任务 5.5）。

- [ ] **`DG-S12` 按行数拆分词库**（人工 + 共享服务单元测试；W/M/L）：10 行文本词库按每片 3 行拆分，生成「原名01.扩展名」～「原名04.扩展名」四片，前三片各 3 行、末片 1 行，编码与源文件一致。
- [ ] **`DG-S13` 拆分空文件或单行文件报错**（人工 + 冒烟脚本；W/M/L）：对空文件或只有 1 行的文件执行拆分，返回可读错误（如「文件内容为空，无需分割」「文件只有 1 行，无需分割」），不生成分片。
- [ ] **`DG-S14` 合并词库去重**（人工 + 共享服务单元测试；W/M/L）：主词库与附加词库存在相同编码与相同词条时，合并结果按编码去重、同编码下重复词条只保留一次，可选择按编码排序输出。

## 8. 微信输入法写入

> 平台限定：`design.md` §6 的默认数据目录为 Windows `AppData/LocalLow/TENCENT/WeType`、macOS `Library/Application Support/WeType`；Linux 无该目录，故写入成功路径仅 W/M，目录缺失错误路径三平台均可核对。

- [ ] **`DG-R7.a`**（共享服务单元测试 + 人工；W/M；L 仅核对缺失路径）：导出到 wetype 时解析默认数据目录。
- [ ] **`DG-R7.b`**（人工 + 冒烟脚本；W/M）：目录型输入的输入法进程互斥，读取前询问用户是否允许结束输入法进程。
- [ ] **`DG-R7.c`**（人工 + 共享服务单元测试；W/M）：写入遇到文件锁时提示用户关闭输入法进程。
- [ ] **`DG-R7.d`**（人工 + 共享服务单元测试；W/M）：写入完成后提示原始词库已备份到同级目录，并核对备份文件确实生成。
- [ ] **`DG-R7.e`**（人工 + 冒烟脚本；W/M/L）：导出失败时向用户展示可读错误，不崩溃。
- [ ] **`DG-R7` 微信输入法 GUI 写入流程（Requirement 汇总）**（人工 + 冒烟脚本 + 共享服务单元测试；W/M 全流程、L 仅缺失分支）：a–e 全部满足，路径/进程流程复用 `imewl-app` 共享服务（任务 4.4/6.5）。

- [ ] **`DG-S15` 导出到微信输入法成功提示**（人工 + 冒烟脚本；W/M）：写入成功时状态栏显示转换完成计数与「已写入微信输入法（原词库已备份到同级目录）」提示，并弹出完成对话框。
- [ ] **`DG-S16` 数据目录不存在**（人工 + 冒烟脚本；W/M/L，L 天然命中、W/M 用临时或改名目录模拟）：状态栏显示「未找到微信输入法数据目录：<路径>」，不开始转换。

## 9. 进度、取消与错误呈现

- [ ] **`DG-R8.a`**（人工 + 冒烟脚本；W/M/L）：转换期间显示进度条与阶段状态消息（由共享管道进度回调驱动）。
- [ ] **`DG-R8.b`**（人工 + 共享服务单元测试；W/M/L）：提供取消操作并调用转换管道的取消机制（`CancellationToken`）。
- [ ] **`DG-R8.c`**（人工 + 冒烟脚本；W/M/L）：转换成功时状态消息包含「转换完成，导入 X 条，导出 Y 条」。
- [ ] **`DG-R8.d`**（人工 + 冒烟脚本；W/M/L）：存在部分文件失败时追加「(部分文件有错误)」。
- [ ] **`DG-R8.e`**（人工 + 冒烟脚本；W/M/L）：失败时显示可读错误信息而不崩溃（错误分类与退出码契约一致）。
- [ ] **`DG-R8` 进度、取消与错误呈现（Requirement 汇总）**（人工 + 冒烟脚本 + 共享服务单元测试；W/M/L）：a–e 全部满足。

- [ ] **`DG-S17` 转换期间取消**（人工；W/M/L）：转换进行中点击取消，系统请求取消当前转换、恢复空闲状态且不再保存输出文件。
- [ ] **`DG-S18` 部分文件失败提示**（人工 + 共享服务单元测试；W/M/L）：转换成功但结果含部分文件错误时，状态消息在成功摘要后追加「(部分文件有错误)」，预览仍显示成功导出的内容。

## 10. GUI 命令行模式

- [ ] **`DG-R9.a`**（冒烟脚本 + 共享服务单元测试；W/M/L）：GUI 二进制收到命令行参数时把参数交由共享 CLI 逻辑（`imewl-app` CLI 运行器）处理。
- [ ] **`DG-R9.b`**（冒烟脚本；W/M/L）：输出、错误消息与退出码与独立 `imewlconverter` 二进制一致（可对照 `cli-baseline.sh` 与 `docs/MIGRATION.md` 契约）。
- [ ] **`DG-R9.c`**（冒烟脚本；W/M/L）：无命令行参数时启动 GUI 主窗口。
- [ ] **`DG-R9.d`**（人工 + 冒烟脚本；W 专有）：Windows 上命令行模式可 `AttachConsole(ATTACH_PARENT_PROCESS)` 附着父进程控制台输出；附着失败时进入 Slint 事件循环（`design.md` §8）。
- [ ] **`DG-R9` GUI 二进制命令行模式（Requirement 汇总）**（人工 + 冒烟脚本 + 共享服务单元测试；W/M/L，d 仅 W）：a–d 全部满足（任务 6.6）。

- [ ] **`DG-S19` GUI 二进制执行命令行转换**（冒烟脚本 + 共享服务单元测试；W/M/L）：以 `imewlconverter-gui.exe -i scel -o self -O out.txt in.scel` 方式运行，按 CLI 契约执行转换并返回对应退出码，不打开主窗口。

## 11. 帮助、关于与版本

- [ ] **`DG-R10.a`**（人工 + 冒烟脚本；W/M/L）：提供帮助入口。
- [ ] **`DG-R10.b`**（人工 + 冒烟脚本；W/M/L）：提供关于入口。
- [ ] **`DG-R10.c`**（人工 + 冒烟脚本；W/M/L）：提供访问官网入口。
- [ ] **`DG-R10.d`**（人工 + 冒烟脚本；W/M/L）：提供捐赠入口。
- [ ] **`DG-R10.e`**（冒烟脚本 + 共享服务单元测试；W/M/L）：关于对话框显示的程序版本与 CLI `--version` 输出及构建注入版本号（`IMEWL_VERSION`）一致。
- [ ] **`DG-R10` 帮助、关于与版本信息（Requirement 汇总）**（人工 + 冒烟脚本 + 共享服务单元测试；W/M/L）：a–e 全部满足，另按任务 8.4 核对 macOS `Info.plist` / Windows 版本资源使用同一版本源。

- [ ] **`DG-S20` 关于对话框版本一致**（人工 + 冒烟脚本；W/M/L）：打开关于对话框，显示版本号与同一构建的 CLI `--version` 输出版本一致。

---

## 锚点索引（核对无遗漏用）

| 锚点 | 名称 | 分组 | 类型 |
|---|---|---|---|
| DG-R1 | 统一跨平台主窗口与格式选择 | 1 | ADDED Requirement |
| DG-S1 | 主窗口格式列表与排序 | 1 | Scenario |
| DG-S2 | 目标为微信输入法时显示写入选项 | 1 | Scenario |
| DG-R2 | 文件选择、拖放与格式识别 | 2 | ADDED Requirement |
| DG-S3 | 选择单个文件自动识别格式 | 2 | Scenario |
| DG-S4 | 拖放多个文件 | 2 | Scenario |
| DG-R3 | 转换结果预览与导出控制 | 3 | ADDED Requirement |
| DG-S5 | 文本预览与精简显示 | 3 | Scenario |
| DG-S6 | 二进制结果摘要 | 3 | Scenario |
| DG-S7 | 保存对话框建议文件名 | 3 | Scenario |
| DG-R4 | 过滤、简繁与词频配置对话框 | 4 | ADDED Requirement |
| DG-S8 | 过滤配置应用于转换 | 4 | Scenario |
| DG-S9 | 词频生成模式设置 | 4 | Scenario |
| LLM-R1 | 需求：API Key 屏蔽显示 | 5 | MODIFIED Requirement |
| LLM-S1 | 场景：查看配置 | 5 | Scenario |
| LLM-R2 | 需求：LLM 参数配置界面 (GUI) | 5 | REMOVED Requirement（反向核对） |
| LLM-R3 | Requirement: 统一 GUI 的 LLM 配置界面 | 5 | ADDED Requirement |
| LLM-S2 | Scenario: 在统一 GUI 中保存 LLM 配置 | 5 | Scenario |
| LLM-S3 | Scenario: 任一平台应用 LLM 配置 | 5 | Scenario |
| DG-R5 | 格式与编码配置对话框 | 6 | ADDED Requirement |
| DG-S10 | 二笔类型选择 | 6 | Scenario |
| DG-S11 | 结果排序配置 | 6 | Scenario |
| DG-R6 | 词库拆分与合并工具 | 7 | ADDED Requirement |
| DG-S12 | 按行数拆分词库 | 7 | Scenario |
| DG-S13 | 拆分空文件或单行文件报错 | 7 | Scenario |
| DG-S14 | 合并词库去重 | 7 | Scenario |
| DG-R7 | 微信输入法 GUI 写入流程 | 8 | ADDED Requirement |
| DG-S15 | 导出到微信输入法成功提示 | 8 | Scenario |
| DG-S16 | 数据目录不存在 | 8 | Scenario |
| DG-R8 | 进度、取消与错误呈现 | 9 | ADDED Requirement |
| DG-S17 | 转换期间取消 | 9 | Scenario |
| DG-S18 | 部分文件失败提示 | 9 | Scenario |
| DG-R9 | GUI 二进制命令行模式 | 10 | ADDED Requirement |
| DG-S19 | GUI 二进制执行命令行转换 | 10 | Scenario |
| DG-R10 | 帮助、关于与版本信息 | 11 | ADDED Requirement |
| DG-S20 | 关于对话框版本一致 | 11 | Scenario |

合计：36 个锚点（13 Requirement + 23 Scenario），全部在上述 11 个分组中有对应检查项。

---

## 旧 WinForms 自动化脚本处置方案

### 结论

四个脚本**原样保留、不删除、不修改**，但自 Slint GUI 落地起**不再执行、不作为复用前提、不进入任何构建/测试/CI 依赖**（`design.md` §9 明确「旧 WinForms UIAutomation 脚本不作为复用前提」，任务 6.8 负责替代）。它们仅是历史资产：净室重置（任务 1.2）保留 `tests/integration`，故文件继续留在原路径；本清单在文档层面将其标注为「已失效」，由 7.4 的文档切换统一更新 `README.md` / `tests/integration/README.md` / `TEST-MATRIX.md` 中过时的 GUI 章节（本任务不改动这些文件，也不改动 git 暂存区）。

### 逐脚本失效分析

| 文件 | 机制 / 关键位置 | 因 WinForms 被 Slint 替换而失效的内容 |
|---|---|---|
| `tests/integration/lib/gui-automation.ps1` | Windows PowerShell 5.1 + 交互桌面；`Add-Type -AssemblyName UIAutomationClient/UIAutomationTypes/System.Windows.Forms`（:12-15）；`ImeE2E.Native`/`ImeE2E.Helper` 的 `user32.dll` P/Invoke（:21+）；`Select-ComboItemNative`（:221）依赖原生 Combo 句柄与窗口类 `ComboLBox`（:234）、`CB_SHOWDROPDOWN`/`CB_FINDSTRING` 消息；`Wait-ConfigDialogHandled`（:307）、`Wait-SaveDialogHandled`（:372）按 PID + 类名找 Win32 子窗口与「确定」按钮（`FindConfirmButton` :139）；`Find-MainWindow`（:588）按 UIA `ControlType.Window`、`Find-ById`（:600）按 UIA `AutomationIdProperty` | Slint 自绘单一控件树，控件无独立 HWND/UIA `AutomationId`/原生 Combo 句柄，WinForms 模态框与 `ComboLBox` 不存在 → **整库失效**；两个 dot-source 它的脚本随之无法运行 |
| `tests/integration/windows-gui-matrix.ps1` | `dotnet build` 构建 `src/IME WL Converter Win/IME WL Converter Win.csproj`（:45、:716）；样本目录 `data/fixtures/`（:43，旧 C# 测试样本目录已由任务 1.2 删除，夹具迁入此目录）；`$Cases` 用例表按 `[FormatPlugin]` 显示名选下拉（:95）；`Invoke-MenuItemById`（:297）走 WinForms `MenuStrip`；`Set-ValueById`（:359）/`Set-NumericUpDown`（:367）按 `AutomationId`；`Invoke-ConversionCase`（:578）用 `txbWLPath`/`cbxFrom`/`cbxTo`/`btnConvert`（:594-627）；`Find-ToolWindow`（:231）找帮助菜单下的模态工具窗；真实鼠标键盘、交互桌面会话 | .NET 工程与 C# 源码由任务 1.2 删除（数据夹具已迁入 `data/fixtures/`）；显示名/控件 ID/菜单 ID/工具窗口树全部不再存在；`dotnet build` 与 WinForms exe 路径失效 → **矩阵整体失效**（`-GuiExe`/`-SkipBuild`/`-Only`/`-List` 参数也失去意义） |
| `tests/integration/windows-ime-e2e.ps1` | 同样 `dotnet build` 与 UIA 控件 ID（:55、:75、:103-130）；替换真实 `%APPDATA%\Microsoft\InputMethod\Chs\ChsPinyinUDP.dat`（:51、:171-174）、重启 `ctfmon`/`ChsIME`（:12）、断言输入法候选窗；退出码 0/1/3 | GUI 驱动部分同上失效；且脚本会临时替换系统词库、需交互桌面，明确「不要在 GitHub 托管 CI 中运行」→ **实机端到端流程不再自动化**。其覆盖的「无拼音纯汉字 → Win10微软拼音 UDP」格式能力改由 CLI 契约/格式 golden 测试与共享服务测试保证 |
| `tests/integration/lib/take-screenshot.ps1` | `System.Windows.Forms.Screen` + `System.Drawing` `CopyFromScreen`（:2-3）；硬编码输出路径 `C:\Users\Administrator\AppData\Local\Temp\2\ime-gui-shot.png`（:4） | 技术上是 Windows 桌面通用截屏，不依赖 WinForms 控件（故仍可作 Windows 调试工具），但绑定特定管理员用户路径且仅 Windows → **不再作为 GUI 测试体系的组成部分**，由冒烟脚本的平台截图能力替代 |

### 保留的可复用资产（思路层面，不复用代码）

1. **用例矩阵思路**（`windows-gui-matrix.ps1` 的 A/B/C/D/E 组与 `tests/integration/TEST-MATRIX.md` GUI 章节）：A 组真实词库错位转换、B 组脚本内合成小样本（GBK/UTF-16LE/UTF-8 无 BOM 多编码）、C 组二进制样本占位与 SKIP 待准备清单、D 组工具窗口（合并 + 按行/按大小/按长度拆分三模式）、E 组自定义格式默认值回归（issue #421）；「错位导出」轮转同时覆盖多种导出格式。
2. **执行与校验策略**：GUI 单实例循环 + 崩溃自动重启；文本产物按关键词/最少行数校验并自动识别 UTF-8/UTF-16/GBK，二进制产物按最小大小校验；`-List` 列出用例、`-Only` 跑单条、退出码 0/1 与汇总表；失败截图辅助定位。
3. **格式行为基线记录**：`TEST-MATRIX.md` 中 bdict 头部 0x44 词条区长度推算、搜狗备份 `.bin` 样本、自定义格式默认配置导出 0 条 Bug 等调试记录，可作为金样/夹具设计的参考（样本文件本身的迁移由任务 1.1/1.2 的数据资产清单处置，不属本清单范围）。
4. **CLI 侧不受影响**：`run-tests.sh`、`cli-baseline.sh`、4 个套件共 29 个用例与期望文件按 `design.md` §9 保留，仅由任务 5.6 改接新二进制并保留全部断言。

### 替代方案（三层，对应任务 6.8 与 `design.md` §9）

1. **共享应用层无头测试（第一优先）**：`imewl-app`/`imewl-core` 的 `cargo test` 覆盖格式识别（扩展名/内容嗅探）、请求组装与选项映射、预览截断（200000 / 首 100000 / 尾 100000）、拆分合并（ByLine/BySize/ByLength、原名 NN、编码沿用、去重/CRLF/Unicode）、LLM 配置 JSON 读写与掩码、WeType 默认目录解析/锁/备份/进程流程（临时目录模拟）、CLI 运行器与版本常量。旧矩阵中「CLI 无法触及的 GUI 接线」尽量下沉为共享服务测试，避免依赖界面自动化。
2. **Slint 跨平台冒烟脚本**：覆盖三平台启动/关闭、主窗口与全部对话框可打开、格式下拉与状态模型、一次完整转换到保存对话框、GUI 二进制带参数委托 CLI 的退出码/输出一致性；不依赖 UIA/Win32 消息/真实鼠标键盘，无头 CI 用软件渲染或测试后端；不进入 `make build/test/integration-test` 依赖（沿用任务 1.4 差分脚本「独立开发工具」的定位）。
3. **本人工清单**：三平台逐项核对 36 个锚点，重点覆盖自动化难以验证的交互（拖放、原生文件/保存对话框、输入法进程询问与锁冲突提示、备份提示、关于/官网/捐赠入口、Key 掩码视觉呈现）；WeType 写入成功路径在 Windows/macOS 手工端到端检查（`design.md` §6 与风险条目）。

补充：任务 1.4 的外部差分校验脚本针对 CLI 契约字节等价，不是 GUI 自动化的替代品，但与第 1 层共同保证「GUI 复用共享逻辑」后的行为等价；`design.md` §9 的「规格场景 ↔ 测试」核对表由本清单的锚点索引表承接，供任务 8.5 最终规格核对使用。
