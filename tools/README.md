# tools/ — 外部手动差分校验工具

本目录只放**手动调用的净室重写开发工具**。其中的脚本不参与任何常规构建、测试或 CI 流程。

## diff-reference.sh

从外部 C# 参考仓库运行参考 CLI，与本地 Rust CLI（`imewlconverter`）做全矩阵差分，输出一份可归档的差异报告。

### 为什么是手动工具

- `make build` / `make test` / `make integration-test` 及其依赖链、`.github/workflows/*`、`tests/integration/*.sh` 均不引用本脚本（脚本内的「隔离核查」章节会逐次验证这一点）。
- 脚本**必须显式传 `--run`** 才会执行，避免被通配脚本或工具链意外触发。
- 参考仓库 `/code/studyzy/imewlconverter_csharp` 只读：不复制任何 C# 源码进本仓库；若参考 CLI 未预构建，只在参考仓库生成 `bin/` / `obj/` 构建产物，不改动其源码。
- 该步骤需要 .NET SDK，仅用于开发验证；常规构建/测试/集成测试在无 dotnet 的环境也能运行。

### 前置条件

`bash`、`jq`、`cmp`/`diff`，以及一个已构建的 Rust `imewlconverter`。
参考 CLI 优先复用参考仓库已有的 `src/ImeWlConverterCmd/bin/Debug/net10.0/ImeWlConverterCmd.dll`；不存在时需要 `dotnet` 构建。

### 用法

```bash
# 全矩阵（契约 + 51 种导出格式 + 导入矩阵 + 代表性选项）
./tools/diff-reference.sh --run

# 报告同时写入文件（路径自选，例如 reports/diff-reference.txt）
./tools/diff-reference.sh --run --report reports/diff-reference.txt

# 快速检查：跳过全格式矩阵
./tools/diff-reference.sh --run --no-matrix

# 强制重建参考 CLI / 保留排查工件 / 逐用例状态
./tools/diff-reference.sh --run --rebuild --keep-artifacts -v
```

`--help` 打印用法；不带 `--run` 只打印帮助并以 2 退出。

### 环境变量

| 变量 | 说明 |
| --- | --- |
| `IMEWL_REFERENCE_REPO` | 参考仓库路径，默认 `/code/studyzy/imewlconverter_csharp` |
| `IMEWL_REFERENCE_DLL` | 已构建的参考 CLI dll；设置后跳过查找与构建 |
| `IMEWL_RUST_CLI` | Rust CLI 路径；默认依次查 `PATH`、`target/debug`、`target/release` |
| `IMEWL_FIXTURE_DIR` | 迁移后的夹具目录，优先于此目录解析旧 `Test/` 夹具文件名 |
| `IMEWL_DIFF_TIMEOUT` | 单用例超时秒数，默认 60 |
| `NO_COLOR=1` | 关闭彩色状态输出 |

### 比较维度

每个用例以**完全相同**的 argv 分别运行参考 CLI 与 Rust CLI（各自独立 cwd，`-O` 用相对路径以保证 `--json` 的 `outputs[].path` 可比），比较：

1. 退出码（0/1/2/3/4）
2. `stdout` 字节、`stderr` 字节
3. `--json` 结构（`jq -S .` 归一化键顺序与空白后比较）
4. 导入 / 过滤 / 导出计数（取自 `--json result`，或人读摘要「转换完成: 导入 X 条, 过滤 Y 条, 导出 Z 条」）
5. 导出产物字节（`cmp`）

已知随机字段做等价规范化：`mspy` 的 `DictionaryGUID`、`win10mspyss` 头部 4 字节时间戳；`scel` 通过 `--dict-id 123456` 消除随机词库编号。

### 覆盖范围

| 组 | 内容 |
| --- | --- |
| 1. 契约/退出码 | `--list-formats`（人读/JSON，含元数据排序）、`--help`、成功/失败 `--json`、unknown-format / missing-option / input-not-found / invalid-filter / invalid-rank / invalid-shuangpin / invalid-spec / legacy 冒号参数 / 部分失败 / `--json --verbose` |
| 2. 导出矩阵 | 从参考 `--list-formats --json` 动态推导全部 `exportFormats`（51 种），`self CSV → 各格式`，含二进制、XML、目录型 |
| 3. 导入矩阵 | 已有数据夹具 → `self CSV`，覆盖 `scel/qpyd/qcel/qqpy/qqpye/rime/word/bdict/ld2/sgpybin/bdpybin/mspy/uwl/bcd/jdmb/rimedb/gboard/gboardbin/win10mspyss/win10mswb/jd/qqdy/qqwb` 及 GBK、UTF-8 无 BOM、UTF-16LE 编码样本 |
| 4. 代表性选项 | 过滤 DSL（长度/词频/组合 rm）、编码样本、双拼全方案与非法方案、字段顺序 spec、编码类型 `-t`、`-r` 固定词频、自定义码表 `-c`/`-m`、多输入合并/部分失败、`scel` 元数据选项、`--json --verbose` |

用例数据全部取自 `tests/integration/test-cases` 下已有夹具与 `data/fixtures/`（任务 1.2 后测试夹具的迁移位置，可用 `IMEWL_FIXTURE_DIR` 覆盖）；解析不到的夹具记为 SKIP 并给出原因，不臆造输入文件。
CLI 本身没有排序选项（`SortType` 仅 GUI / MergeSplit 使用），排序契约通过 `--list-formats` 的格式顺序与 `-F` 字段顺序用例覆盖。

### 报告与退出码

报告默认输出到 stdout，`--report` 另存一份；含每用例 `[PASS]/[DIFF]/[SKIP]`、差异维度的 `diff -u` 摘录、隔离核查结果与汇总。**0 差异时明确打印「✓ 0 差异：参考 CLI 与 Rust CLI 全部可观察行为一致」**。

- `0` — 0 差异
- `1` — 存在差异或隔离核查失败
- `2` — 环境/参数错误（缺 `jq`、找不到 CLI、未传 `--run` 等）
