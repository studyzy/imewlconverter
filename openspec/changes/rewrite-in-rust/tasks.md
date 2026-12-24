# Tasks

## 1. 净室工作区重置与基线准备

- [x] 1.1 确认净室边界与数据资产清单：保留 `tests/integration`，列出待迁移码表/简繁映射/测试夹具的路径、校验和与来源说明并写入数据资产文档（验证：清单与校验和已记录，`tests/integration` 内容未改动）
- [x] 1.2 清空当前仓库源码：将数据资产迁入 Rust 数据目录后，删除 `src/` 全部 C# 源码/工程、.NET 单元测试、`*.sln`/`*.csproj`/`Directory.Build.props`/`test.runsettings` 与旧 dotnet 构建/测试脚本，仅保留 `tests/integration` 与规划/数据资产（验证：仓库扫描无 `.cs`/`.csproj`/`.sln`/dotnet 构建脚本残留）
- [x] 1.3 在外部参考仓库 `/code/studyzy/imewlconverter_csharp` 采集契约金样：格式清单 JSON、`--json` 成功/失败输出、退出码表、帮助/错误/legacy 文案、双拼输出与代表性导出期望，保存为测试固件（验证：金样文件纳入仓库测试数据且不含 C# 源码）
- [x] 1.4 编写外部手动差分校验脚本：从参考仓库构建/运行参考 CLI，对比 Rust CLI 的输出字节、计数与退出码，不进入 `make build/test/integration-test` 依赖（验证：脚本可生成差异报告，常规构建/测试不访问参考仓库）
- [x] 1.5 整理 GUI 功能检查清单与旧 WinForms 自动化脚本处置方案（验证：清单覆盖 desktop-gui 与 llm-configuration-ui 的全部需求）

## 2. 现代 Rust 工作区与版本机制

- [x] 2.1 创建 Cargo workspace（Rust 2024 edition、resolver 3）与 5 个 crate 骨架：`imewl-core`、`imewl-codedata`、`imewl-formats`、`imewl-app`（含 `imewlconverter` 二进制）、`imewl-gui`（含 `imewlconverter-gui` 二进制）（验证：`cargo check --workspace` 通过，产物名正确）
- [x] 2.2 配置 workspace 依赖并提交 `Cargo.lock`：clap、tokio、reqwest(rustls)、serde/serde_json、thiserror、tracing、encoding_rs、chardetng、zip、flate2、zstd、quick-xml、regex、unicode-segmentation、slint、rfd、directories、snap、crc32c、sysinfo、windows-sys 及 dev 依赖 insta/assert_cmd（验证：`cargo build --workspace` 成功且 `cargo tree` 审查无强制 C/C++ 系统库依赖）
- [x] 2.3 实现共享版本计算脚本与 `build.rs` 注入（tag、预发布、开发版本、无 git、浅克隆、多 tag 冲突、非法 tag、`Building version:` 日志）（验证：版本逻辑单元测试通过且 `--version` 输出符合 build-system 规格）
- [x] 2.4 配置 `cargo fmt`/`clippy` 与 Makefile 草稿目标（build/test/lint/format），支持 `make lint`（验证：故意违规时 lint 失败，修正后通过）
- [x] 2.5 实现格式注册宏、静态注册表骨架与元数据契约测试（验证：注册表测试断言 ID 唯一、排序稳定并符合 1.3 基线）
- [x] 2.6 平台构建 spike：用最小 Slint 应用验证 Windows x86/x64/arm64、Linux x64/arm64、macOS x64/arm64 目标构建（验证：记录各目标构建命令与 runner/交叉工具链方案，确认无阻断）

## 3. 核心领域与转换能力

- [x] 3.1 实现领域模型（`WordEntry`、`WordCode`、`CodeType`、`SortType`、`ChineseConversionMode`）、选项 DTO、`ConversionRequest`/`ConversionResult` 与 `CliError`/错误分类（验证：默认值、映射与退出码单元测试通过）
- [x] 3.2 实现 `imewl-codedata` 内嵌资源加载（`OnceLock` 只读表：WordPinyin、Shuangpin、Cangjie5、Zhengma、Erbi、Zhuyin、ChaoyinCodeMapping、ChineseCode、S2T、T2S 共 10 项）（验证：并发读取测试、条目数与样例断言、无外部文件依赖测试）
- [x] 3.3 实现过滤器与替换变换（FilterConfig 全量语义、9 个模块装配、FilterPipeline 顺序）（验证：word-filtering 规格场景表驱动测试通过）
- [x] 3.4 实现过滤条件 DSL 解析与百分比/首字 CJK/无字母编码规则（验证：规格场景测试含非法条件错误信息）
- [x] 3.5 实现简繁转换与词频生成（默认补零、固定覆盖、LLM 批量 50/内置提示词/失败传播，使用 reqwest 与测试 stub）（验证：单元测试覆盖成功、失败与缺少 Key 路径）
- [x] 3.6 实现全部编码生成器（拼音/Terra/Wanxiang、五笔 86/98/新世纪、郑码、仓颉五代、注音、四类二笔、超音、短语、自定义、后处理）与编码类型推断（验证：依据行为基线的各编码样例/表驱动测试通过）
- [x] 3.7 实现双拼方案解析（别名白名单与冲突校验）与双拼替换（验证：方案表/替换器测试与 `ni'hao→nihc`、`zhong'guo→vsgo` 样例通过）
- [x] 3.8 实现异步 `ConversionPipeline` 与词条阶段服务（阶段顺序、合并/逐文件/流、排序、错误累积、进度与取消）（验证：conversion-pipeline 规格场景测试与取消/流等价测试通过）

## 4. 全部 60 种格式实现

- [x] 4.1 实现全部文本格式与 `self` 自定义格式（spec 解析、编码检测、各格式默认编码与 BOM 行为）（验证：文本格式导出与 `tests/integration/test-cases/expected` 逐字节一致）
- [x] 4.2 实现常见单文件二进制格式（qpyd、bdict、bcd、uwl、qj、qqpyd 等）与 scel/qcel zip 容器及导出元数据选项（验证：数据夹具导入/导出/往返测试通过）
- [x] 4.3 实现特殊压缩/XML/数据库格式（libimebin zstd 字节兼容、gboard/gboardbin、ld2、rimedb、MsPinyin、MacPlist、Rime/Wanxiang 等）（验证：数据夹具 golden bytes 与往返测试通过）
- [x] 4.4 实现 WeType 目录型 LevelDB（表读写、Snappy、CRC32C、键值编解码、路径解析、备份、锁、进程保护、merge/replace、`--kill-ime`）（验证：临时目录模拟锁冲突/备份/两种模式测试通过）
- [x] 4.5 实现 `FormatDetectionService`（扩展名别名、元数据扩展名最长匹配、前 5 行内容嗅探）（验证：format-support 识别场景测试覆盖全部别名与嗅探样式）
- [x] 4.6 完成格式注册表全量 metadata 对照（60 ID、58 导入/51 导出、isBinary/isDirectory/extension/sort_order）（验证：快照测试对比 1.3 基线一致）
- [x] 4.7 完成全部格式的单元、往返与 golden 测试回归（验证：`cargo test` 格式相关测试全部通过，无未解释跳过）

## 5. 应用层与 CLI 契约

- [x] 5.1 实现参数映射（过滤条件、词频、双拼、自定义格式、编码类型、自定义码表）与 `ConversionRequestFactory`（验证：合法/非法输入单元测试覆盖并通过）
- [x] 5.2 实现 clap CLI 参数定义、校验、旧冒号参数检测与帮助/版本输出（验证：契约测试通过，帮助包含 USAGE/OPTIONS/EXAMPLES/格式列表，legacy 提示与金样一致）
- [x] 5.3 实现人类输出写入器（错误文案、成功摘要、legacy 迁移提示）与 JSON 写入器（schema=1 成功/失败/清单、字段顺序、null 省略）（验证：insta 快照对比 1.3 金样逐字段一致）
- [x] 5.4 实现退出码 0–4 映射、`--json` 进度静默、`--verbose`、`IMEWL_DEBUG` 堆栈控制、`IMEWL_LLM_KEY` 与 `--list-formats` 双模式（验证：cli-output-contract 全部场景测试通过）
- [x] 5.5 实现预览服务（截断阈值 200000/首尾 100000）与拆分/合并服务（ByLine/BySize/ByLength、原名NN、编码沿用、合并去重/CRLF/Unicode）（验证：单元测试与 desktop-gui 相关场景测试通过）
- [x] 5.6 将 `tests/integration` 脚本与 `cli-baseline.sh` 的执行命令切换到新构建的 `imewlconverter` 二进制并保留全部断言（验证：`make integration-test` 在 Linux 与 macOS 通过）
- [x] 5.7 更新 CLI 相关文档（`README.md`、`docs/MIGRATION.md`）中的二进制名与示例，保持契约说明一致（验证：文档中的示例命令构建后可原样运行）

## 6. Slint 桌面 GUI

- [x] 6.1 搭建 Slint 应用与主窗口（格式下拉排序、文件选择/拖放、双拼、WeType 选项显隐、合并/流式/直接导出/精简显示开关、进度条、预览与状态栏、取消）（验证：状态模型单元测试与启动冒烟核对 desktop-gui 场景）
- [x] 6.2 实现转换工作线程与进度/取消/结果预览/保存对话框（截断、二进制摘要、默认建议文件名）（验证：共享服务测试通过并完成三平台启动冒烟）
- [x] 6.3 实现过滤配置、简繁转换、词频/LLM 设置对话框与配置持久化（配置目录解析、JSON 存储、Key 掩码、重启恢复）（验证：配置读写单元测试与重启冒烟通过）
- [x] 6.4 实现格式与编码配置对话框（Rime、自定义格式/码表、二笔、小小、短语、ld2 编码、结果排序）（验证：各配置映射到请求选项的单元测试与界面冒烟通过）
- [x] 6.5 实现拆分/合并词库界面与 WeType GUI 写入流程（默认目录解析、进程互斥询问、锁冲突提示、备份提示、目录缺失错误）（验证：共享服务测试与模拟目录冒烟通过）
- [x] 6.6 实现 GUI 二进制命令行委托（Windows AttachConsole、退出码透传、无参数启动 GUI）与帮助/关于/版本/官网/捐赠入口（验证：带参数运行与 CLI 输出/退出码一致、关于版本与 `--version` 一致）
- [x] 6.7 更新 macOS app bundle、Windows/Linux 打包脚本（Info.plist 版本、图标、产物命名与压缩包）（验证：运行打包脚本并检查产物内容与版本字段）
- [x] 6.8 更新 GUI 验证方式（替代 WinForms UIAutomation 的冒烟脚本与人工清单）并记录相关文档（验证：冒烟脚本可执行且覆盖主流程）

## 7. 构建、CI/发布工作流与文档切换

- [x] 7.1 将 Makefile 重写为 Cargo 工具链目标（build/test/lint/format/integration-test/打包/app-mac 等），移除全部 dotnet 目标（验证：目标列表不含 dotnet 且本地各目标通过）
- [x] 7.2 重写 CI workflow（lint、build-and-test、平台构建、集成测试，使用 Rust 工具链与缓存）（验证：YAML 语法检查与本地等效命令通过）
- [x] 7.3 重写 Release workflow（tag 触发、平台矩阵构建 CLI+GUI、changelog、GitHub Release、预发布标记）（验证：workflow 语法检查与 dry-run/产物清单核对）
- [x] 7.4 更新 `README.md`、`docs/RELEASING.md`、`AGENTS.md`、`openspec/project.md`，移除 .NET 构建前置要求、过时结构说明与旧源码引用（验证：`rg` 检查无过时 dotnet 构建说明且文档命令可执行）

## 8. 差分校验、净室验收与最终验证

- [x] 8.1 运行外部全矩阵差分校验（全部导入/导出方向代表用例，过滤/编码/双拼/排序/JSON/退出码）并修复发现的所有差异（验证：差分报告输出 0 差异）
- [x] 8.2 净室隔离核查：仓库无 C# 源码/.NET 工程/旧单元测试残留，常规构建/测试不引用参考仓库，数据资产清单与来源说明完整（验证：`rg`/`find` 检查与脚本审查通过）
- [x] 8.3 在未安装 dotnet 的环境执行完整构建、测试、lint 与集成测试（验证：`make build-all`、`make test`、`make lint`、`make integration-test` 全部通过并记录结果）
- [x] 8.4 验证各平台版本与产物一致性（tag/开发版本、CLI `--version`、GUI 关于、macOS Info.plist、Windows 版本资源、压缩包内容）（验证：按 build-system 场景检查清单逐项核对通过）
- [x] 8.5 最终规格核对：逐条对照 8 个 delta spec 的 Requirement/Scenario 与实现/测试证据，更新过时文档（验证：`openspec-cn validate rewrite-in-rust --strict` 通过且核对无遗漏）

## Workflow follow-up

- 完成审查与用户验收后按 OpenSpec 流程归档本变更并验证归档结果。
