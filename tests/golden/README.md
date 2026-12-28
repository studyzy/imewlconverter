# 契约金样（CLI 行为基线）

本目录是任务 1.3 的产出：从**外部参考仓库** `/code/studyzy/imewlconverter_csharp` 运行参考 CLI 采集的**可观察行为**基线，供 Rust 净室重写的契约/快照测试使用。

净室约束：目录内只有数据/文本（JSON、txt、md），**不含任何 C# 源码、注释或生成代码**；常规构建与测试不依赖参考仓库，采集是一次性开发动作。金样均为参考 CLI 的 stdout/stderr 或导出产物的**逐字节副本**（未做格式化改写，例外见「已知非确定性」）。

## 采集方式

- 采集日期：2026-12-24
- 采集环境：Linux x64；dotnet SDK 11.0.100（实际运行 `net10.0` 程序集于 `Microsoft.NETCore.App 10.0.15`）
- 参考 CLI（外部仓库只读，未修改其源码）：`/code/studyzy/imewlconverter_csharp/src/ImeWlConverterCmd/bin/Debug/net10.0/ImeWlConverterCmd`（该 `bin/Debug/net10.0` 产物与参考仓库源码同一时间戳，直接复用未重新构建）
- 运行前置：`export DOTNET_ROOT=/data/home/devinyzeng/.dotnet`（apphost 需要此变量才能定位 10.0 运行时）
- 工作目录：`/tmp/golden-collect`；每条命令的 stdout、stderr 分别重定向到文件后记录 `$?`；因输出被重定向，.NET Console 不写入 ANSI 颜色码（已核验全部文本文件无 `ESC` 字节）
- 机器可读的命令/退出码清单见 `manifest.json`

命令中使用的变量：

```sh
REF=/code/studyzy/imewlconverter_csharp/src/ImeWlConverterCmd/bin/Debug/net10.0/ImeWlConverterCmd
SRC=/code/studyzy/imewlconverter/tests/integration/test-cases/2-exports/source/source-data-csv.txt
FMT="213',nyyy"        # 传入时为 -F "$FMT"
T=/code/studyzy/imewlconverter_csharp/src/ImeWlConverterCoreTest/Test  # 仅退出码 3 用例用到
```

## 目录结构

| 路径 | 内容 |
|---|---|
| `formats/` | `--list-formats` 的 JSON 与人类可读清单 |
| `json/` | `--json` 成功、部分失败与 9 种 error.code 的失败输出 |
| `cli/` | `--help`、`--version`、人读成功摘要/错误文案、legacy 迁移提示、`--verbose` 进度 |
| `shuangpin/` | 10 个双拼方案输出 + 规范样例（`ni'hao`、`zhong'guo`） |
| `exports/` | 13 种代表性文本格式导出产物（原始字节） |
| `exit-codes.md` | 0/1/2/3/4 的触发命令与实测退出码 |
| `manifest.json` | 每个金样的来源命令、退出码与 stdout/stderr 对应文件 |

## 逐项来源命令

### 格式清单（`formats/`）

| 文件 | 命令 | 退出码 |
|---|---|---|
| `formats/list-formats.json` | `"$REF" --list-formats --json` | 0 |
| `formats/list-formats.txt` | `"$REF" --list-formats` | 0 |

JSON 为 `schema=1`、`ok=true`、`importFormats`/`exportFormats` 的 pretty JSON（2 空格、非 ASCII 不转义），每项字段顺序固定为 `id`、`name`、`isBinary`、`extension`、`isDirectory`；数组顺序即 `sortOrder` 升序。实测 `importFormats` 57 项、`exportFormats` 50 项、并集 **59 个 ID**，且 ID 集合与 `crates/imewl-formats/tests/registry.rs` 中列出的 59 个 ID 完全一致（无缺无多）。人类可读模式以「支持的输入格式：」/「支持的输出格式：」两段开头，每行两个空格 + id 左对齐 15 列 + 显示名。

### `--json` 输出（`json/`）

公共前缀：`"$REF" --json`，stdout 为单个 JSON 对象，stderr 为空（`--json` 默认不输出进度）。

| 文件 | 追加参数 | 退出码 |
|---|---|---|
| `json/success.json` | `-i self -o sgpy -O /tmp/golden-collect/out-sgpy.txt -F "$FMT" "$SRC"` | 0 |
| `json/success-partial.json` | `-i scel -o self -O /tmp/golden-collect/partial.csv -F "213 ,nyyy" "$T/唐诗300首【官方推荐】.scel" /tmp/golden-collect/garbage.bin` | 3 |
| `json/error-missing-option.json` | 无（仅 `--json`） | 1 |
| `json/error-unknown-format.json` | `-i no-such-format -o sgpy -O /tmp/golden-collect/err-out.txt -F "$FMT" "$SRC"` | 1 |
| `json/error-invalid-filter.json` | `-i self -o sgpy -O /tmp/golden-collect/err-out.txt -F "$FMT" -f "bogus:1" "$SRC"` | 1 |
| `json/error-invalid-spec.json` | `-i self -o sgpy -O /tmp/golden-collect/err-out.txt -F "abc" "$SRC"` | 1 |
| `json/error-invalid-rank.json` | `-i self -o sgpy -O /tmp/golden-collect/err-out.txt -F "$FMT" -r baidu "$SRC"` | 1 |
| `json/error-invalid-shuangpin.json` | `-i self -o sgpy -O /tmp/golden-collect/err-out.txt -F "$FMT" --shuangpin nosuch "$SRC"` | 1 |
| `json/error-input-not-found.json` | `-i self -o sgpy -O /tmp/golden-collect/err-out.txt -F "$FMT" /tmp/golden-collect/no-such-file.txt` | 2 |
| `json/error-conversion-failed.json` | `-i wetype -o sgpy -O /tmp/golden-collect/perfile/ -F "$FMT" /tmp/golden-collect/wetype-dir` | 2 |
| `json/error-internal-error.json` | `-i self -o sgpy -O /tmp/golden-collect/nonexistent-dir-xyz/out.txt -F "$FMT" "$SRC"` | 4 |

说明：

- 9 种 error.code **全部采集成功**。失败对象字段顺序 `code`、`target`（无值时省略，见 `DefaultIgnoreCondition.WhenWritingNull`）、`message`。
- 成功对象字段顺序 `schema`、`ok`、`result`；`result` 内为 `imported`、`exported`、`filtered`、`outputs`（`path`、`entries`）、`errors`（`file`、`message`、`exceptionType`）。
- `conversion-failed` 用目录型导入格式（`wetype`）配合以 `/` 结尾的 `-O` 触发「目录型格式不支持逐文件模式」；`internal-error` 用不存在的输出目录触发未捕获的 `DirectoryNotFoundException`。
- `success-partial.json` 中 `garbage.bin` 是采集时临时生成的 10 字节损坏文件（`\x00\x01\x02garbage\xff\xfe`），配合合法的 scel 夹具产生「1 成功 + 1 失败」，用于固化 `errors[]` 字段与退出码 3；`wetype-dir` 为采集时创建的空目录。
- `outputs[].path` 的值就是 `-O` 实参（采集时的 `/tmp/golden-collect/...` 绝对路径），消费方做契约测试时应按自己的输出路径替换该字段，其余字段逐字节对齐。

### 帮助、文案与进度（`cli/`）

| 文件 | 命令 | 退出码 / 来源 |
|---|---|---|
| `cli/help.txt` | `"$REF" --help` | 0 / stdout |
| `cli/version.txt` | `"$REF" --version` | 0 / stdout |
| `cli/success-summary.txt` | `"$REF" -i self -o sgpy -O /tmp/golden-collect/human-out.txt -F "$FMT" "$SRC"` | 0 / stdout |
| `cli/error-missing-option.stderr.txt` | `"$REF"`（无参数） | 1 / stderr |
| `cli/error-unknown-format.stderr.txt` | `"$REF" -i no-such-format -o sgpy -O /tmp/golden-collect/x.txt -F "$FMT" "$SRC"` | 1 / stderr |
| `cli/error-input-not-found.stderr.txt` | `"$REF" -i self -o sgpy -O /tmp/golden-collect/z.txt -F "$FMT" /tmp/golden-collect/nope.txt` | 2 / stderr |
| `cli/legacy-migration.txt` | `"$REF" -i:scel "$SRC"` | 1 / stdout（stderr 为空） |
| `cli/verbose-progress.stderr.txt` | `"$REF" --json --verbose -i self -o sgpy -O /tmp/golden-collect/verbose-out.txt -F "$FMT" "$SRC"` | 0 / stderr |

人读错误固定为两行：`错误: <消息>` + `使用 --help 查看帮助信息`。`cli/legacy-migration.txt` 含旧/新参数对照表与 `MIGRATION.md` 指引。

> GPLNC-1.0 合规扩展（2026-12-28）：`cli/help.txt` 与 `cli/version.txt` 在参考 CLI 文本基础上追加了项目版权行、GPLNC-1.0 名称、NO WARRANTY 免责声明及 LICENSE/NOTICE/THIRD_PARTY_NOTICES.md 位置；`cli/version.txt` 首行仍为参考版本号占位（实际输出首行由构建注入）。

### 双拼（`shuangpin/`）

- `shuangpin/input.txt`：本次采集手写的小夹具（纯数据，2 行 `你好,ni'hao,1` / `中国,zhong'guo,2`），用于规范样例。
- `shuangpin/<scheme>.txt`（`full`、`xiaohe`、`ziranma`、`microsoft`、`abc`、`ziguang`、`pyjj`、`xingkong`、`daniu`、`xiaolang`）：
  `"$REF" --json -i self -o self -O /tmp/golden-collect/sp-<scheme>.txt -F "$FMT" --shuangpin <scheme> "$SRC"`，退出码 0；保存的是 `-O` 产物，stdout 中的 `schema=1` 成功 JSON 与 `json/success.json` 同形（`imported=exported=7`、`filtered=0`）。
- `shuangpin/canonical-<scheme>.txt`（`xiaohe`、`ziranma`、`abc`）：同上命令但输入为 `shuangpin/input.txt`。`canonical-xiaohe.txt` 给出 `ni'hao → ni'hc`、`zhong'guo → vs'go`（分隔符为 `'`），与 design 中 3.7 的样例对应。

`xiaohe`/`ziranma`/`microsoft` 对这份输入产生相同编码，属参考行为，不是采集错误。

### 代表性导出（`exports/`）

统一命令：`"$REF" --json -i self -o <fmt> -O /tmp/golden-collect/exports/<fmt>.out -F "$FMT" "$SRC"`，退出码均为 0；保存的是 `-O` 产物原始字节。

- 与 `tests/integration/test-cases/2-exports/expected/` 已有期望文件逐字节一致的（忽略行尾 CR）：`sgpy`、`qqpy`、`rime`、`ggpy`、`bdpy`、`pyjj`、`zgpy`、`libpy`、`fit`、`plist`。
- 额外代表性格式：`word`、`dy`（均不写 UTF-8 BOM）、`qqdy`（UTF-16LE BOM `FF FE`）。

编码要点：`sgpy` 输出 GBK；`qqpy`/`qqdy` 输出 UTF-16LE；`sgpy`/`qqpy`/`ggpy` 等使用 CRLF 换行，而 `tests/integration` 的期望文件使用 LF，集成脚本 `compare_files` 以 `diff --strip-trailing-cr` 归一化后比较。

## 已知非确定性与限制

- **mspy 未纳入金样**：其 XML 中 `DictionaryGUID` 每次由参考 CLI 随机生成，产物不确定；`tests/integration` 的 `e04-csv-to-mspy.expected` 用 `{*}` 占位并由 `compare_mspy_files` 掩码后比较，可直接沿用该期望文件。
- `cli/version.txt` 是参考仓库 Git tag/commit 派生值（`3.7.1-dev.21+8ee0c9b69eefa314546c3e46bfef39fb3bb74dc4`），Rust 侧版本由 build-system 规格的版本注入逻辑决定，不应逐字节照抄。
- **进度文案口径已与规格一致**：`"$REF" --json --verbose ...`（stderr 重定向）输出 11 行进度，见 `cli/verbose-progress.stderr.txt`：导入文件 1/1、生成词频 1 次、生成编码 8 次（按词条节流）、导出 1 次；`cli-output-contract` 规格与 Rust 实现按此文案对齐，`--verbose`（含 `--json --verbose`）逐行输出、`--json` 默认不输出进度。参考在非 `--json --verbose`（stderr 重定向）时 stderr 为空，Rust 侧按规格仍逐行输出，属既有差异。
- 部分成功/内部错误的 `message` 含 .NET 异常文本与采集时绝对路径；它们是参考实测原文，消费方若做跨平台契约测试需按平台/路径归一化。
- `--list-formats --json` 不含 `sortOrder` 字段，排序信息只体现在数组顺序中。

## 验证命令

```sh
# 1. 金样 JSON 全部可解析且 error.code 覆盖 9 种
python3 -c "
import json,glob
for p in glob.glob('tests/golden/json/*.json') + ['tests/golden/formats/list-formats.json']:
    json.load(open(p,encoding='utf-8'))
d=json.load(open('tests/golden/formats/list-formats.json',encoding='utf-8'))
assert len(d['importFormats'])==58 and len(d['exportFormats'])==51
assert len(set(x['id'] for x in d['importFormats'])|set(x['id'] for x in d['exportFormats']))==60
print('OK')
"
# 2. 导出金样与集成期望一致（忽略行尾 CR）
diff -u --strip-trailing-cr \
  tests/integration/test-cases/2-exports/expected/e01-csv-to-sgpy.expected \
  tests/golden/exports/sgpy.out
# 3. 金样目录不含 C# 源码/工程文件
find tests/golden -type f \( -name '*.cs' -o -name '*.csproj' -o -name '*.sln' \) -print
```
