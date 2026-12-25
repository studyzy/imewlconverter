# 集成测试矩阵设计

## 设计原则

1. **一个测试用例 = 一条转换路径**：输入格式A → 输出格式B
2. **优先文本输出**：便于验证和diff比较
3. **覆盖主要格式**：测试最常用的输入法格式
4. **最小化测试数量**：避免冗余测试

## 测试矩阵

### 核心转换路径测试（文本输出）

| 测试ID | 输入格式 | 输入文件 | 输出格式 | 说明 | 词条数 |
|--------|---------|---------|---------|------|--------|
| T1 | 搜狗.scel | 唐诗300首.scel | 搜狗文本 | 最常用格式 | 3,563 |
| T2 | QQ拼音.txt | QQPinyin.txt | 搜狗文本 | QQ文本→搜狗 | 4 |
| T3 | QQ拼音.qpyd | 成语.qpyd | 搜狗文本 | QQ分类→搜狗 | 1,657 |
| T4 | QQ拼音.qcel | 星际战甲.qcel | 搜狗文本 | QQ英文→搜狗 | 4,675 |
| T5 | 百度.bdict | travel.bdict | 搜狗文本 | 百度→搜狗 | ~200 |
| T6 | Rime | luna_pinyin_export.txt | self CSV | Rime→self CSV | 17 |
| T7 | 灵格斯.ld2 | i.ld2 | 搜狗文本 | 灵格斯→搜狗 | 大量 |
| T8 | 自定义 | array30.txt | 搜狗文本 | 行列30→搜狗 | 大量 |
| T9 | 纯汉字 | 纯汉字.txt | self CSV | 无拼音→self CSV | 59 |

### 二进制格式输出测试

| 测试ID | 输入格式 | 输入文件 | 输出格式 | 说明 |
|--------|---------|---------|---------|------|
| T10 | 搜狗文本 | 唐诗300首(已转) | 搜狗.scel | 验证二进制导出 |
| T11 | 搜狗文本 | 唐诗300首(已转) | QQ.qpyd | 验证QQ二进制导出 |

### 特殊场景测试

| 测试ID | 场景 | 输入文件 | 输出格式 | 说明 |
|--------|------|---------|---------|------|
| T12 | 编码GBK | gbzy.txt | 搜狗文本 | GBK编码 |
| T13 | UTF-8无BOM | u8nobomzy.txt | 搜狗文本 | UTF-8无BOM |
| T14 | 英文词条 | QQPinyin_English.txt | 搜狗文本 | 包含英文 |
| T15 | 大文件性能 | 诗词名句大全.scel | 搜狗文本 | 13MB, 342K词条 |

## 测试套件组织（当前结构）

```
test-cases/
├── 1-imports/       #   9 个用例：真实样本，各格式 → self CSV（历史基线）
├── 2-exports/       #  13 个用例：CSV → 各导出格式（历史基线）
├── 3-advanced/      #   3 个用例：过滤
├── 4-regression/    #   4 个用例：五笔编码回归
├── 5-imports-all/   #  57 个用例：全部可导入格式 → self CSV 金样
├── 6-exports-all/   #  50 个用例：统一 CSV → 全部可导出格式金样
├── 7-options/       #  53 个用例：双拼/编码/过滤/词频/自定义格式/元数据
└── 8-cli-contract/  #  26 个用例：退出码、--json、帮助、格式清单、参数错误
```

每个套件一个 `test-config.yaml`，`suite_name` 与目录名一致；`./run-tests.sh --all` 运行全部 215 个用例，`-s <套件名>` 运行单个套件。

## 全覆盖套件（5–8）

设计目标：**同一批静态用例与金样可直接用于验证任意 CLI 实现**（例如 Rust 重写版），无需改动用例。
`IMEWL_CLI` 环境变量指定被测二进制，未设置时默认调用 .NET 版 `ImeWlConverterCmd.dll`。

- **统一规范数据**：`6-exports-all/source/canon.csv`，6 条词条覆盖多字词、单字、英文、空格、繁体字，
  以 `-F "213 ,nyyy"`（词语,拼音空格分隔,词频）作为统一中间表示。
- **样本来源**：`5-imports-all/source/gen/*.sample` 由 6-exports-all 的导出金样复制而来，
  构成"导出 → 导入"回读链路；仅导入格式（bdpybin/qcel/qpyd/bdict/rimedb/uwl/jdmb/ld2）
  使用 `source/real/` 下提交的真实样本，emoji 用合成样本。所有样本都放在套件目录内，
  因此用例不依赖各分支的 `src/ImeWlConverterCoreTest/Test/` 或 `data/fixtures/` 路径。
- **金样**：文本/二进制产物逐字节比对；含时间戳等动态字节的格式用 `compare_mask` 指向
  `expected/masks/*.mask` 所列字节偏移（比较前两侧统一清零）；微软拼音 `.dctx` 的随机 GUID
  由 `compare_mspy_files` 归一化。
- **重生成**：`scripts/regenerate-all-goldens.sh` 依据 `test-config.yaml` 重跑全部用例并写入金样与掩码；
  `coverage-report.sh [--check]` 依据 `--list-formats --json` 计算格式与参数覆盖度。

### 覆盖矩阵

| 维度 | 覆盖 | 用例来源 |
|------|------|---------|
| 导入格式 | 57/58（98.3%） | 5-imports-all + 历史套件 |
| 导出格式 | 50/51（98.0%） | 6-exports-all + 历史套件 |
| CLI 选项 | 24/24（100%） | 7-options、8-cli-contract、`cli-baseline.sh` |
| 双拼/全拼 | 9 种方案 + 别名 + 中文表头名 + full/quanpin/全拼 | 7-options (O-SP-*) |
| 编码类型 `-t` | pinyin / wubi86 / wubi98 / WubiNewAge / zhengma / cangjie5 / zhuyin / TerraPinyin / WanxiangPinyin / userdefine | 7-options (O-CT-*) |
| 自定义格式 `-F` | 6 种字段顺序/显示开关组合 | 7-options (O-F-*) |
| 过滤 `-f` | len / rank / rm:eng / rm:num / rm:space / rm:pun 及其组合 | 7-options (O-FILTER-*) |
| 编码生成 | `-c` 码表、`-m` 多字词规则、`-t` 各生成器 | 7-options (O-CODE-*、O-CT-*) |
| 词频 `-r` | 固定词频、llm 参数接线、非法值 | 7-options、8-cli-contract |
| 导出元数据 | `--dict-id/--dict-name/--dict-category/--dict-description` | 7-options (O-DICT-metadata) |
| CLI 契约 | 退出码 0/1/2、`--json` schema 与各 `error.code`、帮助/版本/格式清单/旧参数迁移、多文件合并与目录输出 | 8-cli-contract、`cli-baseline.sh` |

### 已知缺口

| 缺口 | 原因 |
|------|------|
| `wetype` 导入/导出 | 目录型 LevelDB 格式，需要真实的微信输入法用户词库目录与进程环境，CLI 黑盒不可达 |
| 简繁转换 | C# 与 Rust 两版 CLI 都无对应参数，仅 WinForms/macOS GUI 通过 `ChineseConversionMode` 提供；不为测试改动实现代码 |
| `-r llm` 真实在线词频 | 需要真实 LLM API Key 与网络；已覆盖参数接线与缺 Key 的 `invalid-rank` 错误路径 |
| 退出码 3（部分成功）/ 4（内部错误）的精确触发 | 3 需要"运行中"的逐文件失败，4 需要未捕获异常；契约已由文档与 `cli-baseline.sh` 固化 |

`coverage-report.sh --check` 会把除已登记缺口外的任何未覆盖格式视为失败，可用于 CI 门禁。

---

# GUI 转换矩阵（windows-gui-matrix.ps1）

驱动 WinForms GUI 完成"填路径 → 选导入格式 → 配置框 → 选导出格式 → 转换 → 保存对话框"的完整用户路径，覆盖 CLI 测试无法触及的 GUI 接线（格式注册、配置框、保存流程）。

## 设计

- **错位导出**：格式1的词库导出为格式2，格式2导出为格式3，以此类推，同时覆盖多种导出格式
- **GUI 单实例循环**：启动一次 GUI 执行全部用例；崩溃或失败自动重启
- **校验**：文本产物检查关键词/行数（自动识别 UTF-8/UTF-16/GBK 编码）；二进制产物检查大小
- **SKIP 机制**：C 组缺样本文件的用例自动跳过并列出待准备清单

## A 组：真实词库（12 条）

源文件均来自 `src/ImeWlConverterCoreTest/Test/`。

| ID | 导入格式 | 源文件 | 导出格式 | 校验 |
|----|---------|--------|---------|------|
| A1 | 搜狗细胞词库scel | 唐诗300首【官方推荐】.scel | QQ拼音 | 文本 ≥100 行 |
| A2 | QQ拼音 | QQPinyin.txt（UTF-16LE 编码检测） | 谷歌拼音 | 含"深蓝词库转换" |
| A3 | QQ拼音英文 | QQPinyin_English.txt | 搜狗拼音txt | 含 imewlconverter |
| A4 | QQ分类词库qpyd | 成语.qpyd | Rime中州韵 | 文本 ≥100 行 |
| A5 | QQ分类词库qcel | 星际战甲.qcel | 手心输入法 | 文本 ≥100 行 |
| A6 | 百度分类词库bdict | travel.bdict（旧版头部） | 无拼音纯汉字 | 文本 ≥100 行 |
| A6B | 百度分类词库bdict | 百度官网.bdict（官网下载） | 搜狗拼音txt | 文本 ≥5 行 |
| A7 | 灵格斯ld2 | i.ld2 | 微软拼音(.dctx) | 二进制 ≥64 字节 |
| A8 | Rime中州韵 | luna_pinyin_export.txt | Mac简体拼音 | 含"阿扁" |
| A9 | 搜狗拼音备份词库bin | 搜狗备份.bin（搜狗"导出词库"备份） | 百度拼音 | 文本 ≥10 行 |
| A10 | 无拼音纯汉字 | 纯汉字.txt | 极点五笔 | 含"阿扁"（五笔码生成） |
| A6C | 极点五笔 | 极点五笔_freeime_user.txt（用户词文本） | 搜狗拼音txt | 文本 ≥20 行 |

弹配置框的格式（ld2 编码、Rime）由脚本自动点"确定"。

实测发现（调试记录）：
- **bdict 解析器 Bug（已修复）**：`BaiduBdictImporter` 原先只读头部 0x60 处的词条区结束偏移，而旧版头部该字段为 0，导致 travel.bdict 及百度官网下载的词库全部导入 0 条。修复后改用 0x44 处的词条区长度推算（0x350 + len），经 travel.bdict（302 条）/ movie.bdict（65476 条）/ 百度官网.bdict（9 条）三文件验证一致
- 搜狗备份.bin 已补齐并由 A9 用例使用（旧 sougoubak.bin 与当前解析器不兼容，已弃用）
- "自定义"格式作为导出目标时，配置框默认值下导出 0 条词条（疑似默认配置问题），故未纳入错位导出目标

## B 组：合成文本样本（15 条）

脚本内按各 Importer 的解析格式合成 3 词条小样本，统一验证含"深蓝词库转换"。导出按"搜狗拼音txt → QQ拼音 → 无拼音纯汉字"轮转。

| ID | 导入格式 | 样本编码/格式 |
|----|---------|--------------|
| B1 | 搜狗拼音txt | GBK，`'py'py 词` |
| B2 | QQ拼音 | UTF-16LE，`py'py 词 词频` |
| B3 | 谷歌拼音 | GBK，`词\t词频\tpy1 py2` |
| B4 | QQ五笔 | UTF-16LE，`码 词` |
| B5 | 五笔86版 | UTF-16LE，`码\t词` |
| B6 | 五笔98版 | UTF-16LE，`码\t词` |
| B7 | 五笔新世纪版 | UTF-16LE，`码\t词` |
| B8 | 小鸭五笔 | UTF-16LE，`码 词` |
| B9 | 极点五笔 | UTF-16LE，`码 词` |
| B10 | 百度拼音 | UTF-16LE，`词\tpy\t词频` |
| B11 | 新浪拼音 | GBK，`py'py 词` |
| B12 | 手心输入法 | UTF-16LE，`词\tpy\t词频` |
| B13 | 拼音加加 | UTF-16LE，`深shen蓝lan...` 交错 |
| B14 | 必应输入法 | UTF-16LE，`词 py1 py2` |
| B15 | FIT输入法 | UTF-8 无BOM，`py'py,词` |

## C 组：二进制格式样本（缺样本自动 SKIP）

全部样本已补齐并启用（C1–C10 及 C7B，共 11 条），样本位于 `src/ImeWlConverterCoreTest/Test/`（导出均为搜狗拼音txt）。

| ID | 导入格式 | 样本文件 | 状态 |
|----|---------|---------|------|
| C1 | 紫光拼音词库uwl | 华宇紫光economics.uwl（7737 条） | ✅ 已启用 |
| C2 | 百度手机bcd | 记者必备.bcd（1398 条） | ✅ 已启用 |
| C3 | 百度手机或Mac版百度拼音 | 合成文本样本（`词(pin|yin)` 格式） | ✅ 已启用 |
| C4 | 百度拼音备份词库bin | 百度拼音备份.bin（1 条） | ✅ 已启用 |
| C5 | 极点五笔.mb文件 | 极点五笔.mb（手工构造，3 条；头 "Freeime Dictionary" + 0x23 码类型 + 0x1B620 词条区） | ✅ 已启用 |
| C6 | Rime UserDb 用户词典 | rime_luna_pinyin_export.txt（17 条） | ✅ 已启用 |
| C7 | Gboard（文本词典导出） | GBoard_dictionary.txt（2 条） | ✅ 已启用 |
| C7B | Gboard user_dict_3_3 | gboard_user_dict.dict（CLI 自搜狗txt 导出生成，3 条） | ✅ 已启用 |
| C8 | Win10微软拼音（自学习词汇） | Win10拼音自学习_ChsPinyinUDL.dat（2 条） | ✅ 已启用 |
| C9 | Win10微软五笔（用户自定义短语） | 微软五笔UserDefinedPhrase.dat（2 条） | ✅ 已启用 |
| C10 | 微软拼音 | 微软拼音.dctx（CLI 自搜狗txt 导出生成，3 条） | ✅ 已启用 |

> 样本生成方式（2026-09-29）：C7B/C10 由 CLI `-i sgpy -o gboardbin/mspy` 从 GBK 编码搜狗txt 样本导出（**源文件必须 GBK**——sgpy 导入器硬编码 GBK，UTF-8 源会导致词面乱码、字数与拼音段数不齐而导出失败）；C5 按导入器规格手工构造二进制。三者均经 CLI 回读验证无损。

> 注意：搜狗备份.bin 已补齐（A9 使用）；旧 sougoubak.bin 与当前解析器不兼容，勿再使用。

另见 `windows-ime-e2e.ps1`：无拼音纯汉字 → Win10微软拼音 UDP 的实机候选验证（T 矩阵之外的独立端到端测试）。
