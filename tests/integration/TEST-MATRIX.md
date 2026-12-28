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

每个套件一个 `test-config.yaml`，`suite_name` 与目录名一致；`./run-tests.sh --all` 运行全部 213 个用例，`-s <套件名>` 运行单个套件。

## 全覆盖套件（5–8）

设计目标：**同一批静态用例与金样可直接用于验证任意 CLI 实现**（例如 Rust 重写版），无需改动用例。
`IMEWL_CLI` 环境变量指定被测二进制，未设置时默认调用 `target/release/imewlconverter`。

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
| 导入格式 | 56/57（98.2%） | 5-imports-all + 历史套件 |
| 导出格式 | 49/50（98.0%） | 6-exports-all + 历史套件 |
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

### GUI 等价性复用

本框架的用例与金样同时驱动 GUI 等价门禁，无第二套测试数据
（设计见 `docs/plans/2026-12-28-gui-equivalence-integration-tests-design.md`）：

| 门禁 | 用例范围 | 承载者 | 验证对象 |
|------|---------|--------|---------|
| L1 委托通道 | 全部 213 条 | `IMEWL_CLI` 指向 `imewlconverter-gui` 跑 `run-tests.sh --all --xml --xml-output reports/gui-delegation-results.xml`，另跑 `cli-baseline.sh`（23 条基线） | GUI 带参数时委托 `imewl_app::runner`，逐字节等价、退出码与 `--json` 契约 |
| L2 共享层映射 | 1~7 套件的 187 条转换类用例 | `gui-manifest.json` + `crates/imewl-gui/tests/gui_equivalence.rs` | `cli::parse_from` → `runner::run_with` → `assembly::convert` → `ConversionPipeline` 共享链路 |

`8-cli-contract` 的 26 条由 L1 覆盖（L2 排除）；`wetype`、`简繁转换`、`-r llm`
等已知缺口在两层中同样保持缺口状态，不为 GUI 门禁新增实现代码。

`gui-manifest.json` 由 `scripts/export-gui-manifest.sh` 消费
`extract_test_cases_simple` 的 14 字段 US 记录生成，改了 `test-config.yaml`
必须重新生成并提交，`make gui-equivalence-test` 内含 `git diff --exit-code` 漂移门禁。
适配层复刻 shell 比较语义（`compare_mask` 偏移清零、`mspy` GUID 归一化、
`diff -w --strip-trailing-cr`、`-f:` 清空 `-F`、输入文件在 argv 末尾）。
