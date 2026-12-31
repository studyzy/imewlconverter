<div align="center">

# 深蓝词库转换

[![Stars](https://img.shields.io/github/stars/studyzy/imewlconverter)](https://github.com/studyzy/imewlconverter/stargazers)
![Actions Check](https://github.com/studyzy/imewlconverter/actions/workflows/ci.yml/badge.svg)
[![License](https://img.shields.io/badge/license-GPLNC--1.0%20(No%20Claude)-blue)](LICENSE)
![Repo size](https://img.shields.io/github/repo-size/studyzy/imewlconverter)
![Developed by dsh + DeepSeek](https://img.shields.io/badge/developed%20by-dsh%20%2B%20DeepSeek-blue)

[![Join the chat](https://badges.gitter.im/studyzy/imewlconverter.svg)](https://gitter.im/studyzy/imewlconverter?utm_source=badge&utm_medium=badge&utm_campaign=pr-badge&utm_content=badge)
[![Release](https://badgen.net/github/release/studyzy/imewlconverter)](https://github.com/studyzy/imewlconverter/releases)
![Downloads](https://badgen.net/github/assets-dl/studyzy/imewlconverter)

一款输入法词库转换软件，支持 58 种词库格式（56 种可导入、49 种可导出）

</div>

本程序支持批量转换（一次拖拽多个词库文件，或者按住 Ctrl 选择多个文件），支持命令行模式（在命令行下使用 -h 命令查看帮助），支持 Windows、Linux、macOS。

## 快速安装（命令行工具）

### 前置要求

- [Rust 工具链](https://rustup.rs/)（stable，支持 Rust 2024 edition；运行 `rustc --version` 与 `cargo --version` 确认已安装）
- 命令行工具为原生二进制，无运行时依赖；GUI 使用 Slint，各平台构建的依赖说明见 `docs/platform-build-spike.md`

### 从源码安装

```bash
# 1. 克隆仓库
git clone https://github.com/studyzy/imewlconverter.git
cd imewlconverter

# 2. 构建命令行工具（Release）
cargo build --release -p imewl-app

# 3. 验证安装（查看帮助）
./target/release/imewlconverter --help
```

构建完成后，命令行工具位于 `target/release/imewlconverter`（Windows 为 `target/release/imewlconverter.exe`）。将其所在目录加入 `PATH` 后即可用 `imewlconverter` 调用，也可直接使用完整路径：

```bash
./target/release/imewlconverter --list-formats
```

### 使用 Makefile（推荐）

项目提供 Makefile 包装 Cargo 命令（`make help` 查看全部目标）：

```bash
git clone https://github.com/studyzy/imewlconverter.git
cd imewlconverter
make build               # cargo build --workspace（同 build-all）
make build-release       # cargo build --workspace --release
make build-cli-release   # 构建 host 原生 Release CLI（集成测试使用）
make test                # cargo test --workspace
make lint                # cargo fmt --all -- --check + cargo clippy --workspace --all-targets -- -D warnings
make format              # cargo fmt --all
make integration-test    # 先构建 CLI，再运行 4 套件 29 个用例
make version             # 运行 CLI --version
```

### macOS 打开 GUI 提示“无法打开”或“已损坏”

**现象**：从 Release 页面下载 `.dmg`（或自己编译的 `.app`）后，将「深蓝词库转换」拖入「应用程序」，首次双击时 macOS 弹出“无法打开‘深蓝词库转换’，因为无法验证开发者”“Apple 无法检查其是否包含恶意软件”，甚至“已损坏，无法打开”。

**原因**：发布包未使用 Apple Developer 证书签名并经过苹果公证（Notarization）。macOS Gatekeeper 会给从浏览器、聊天软件等渠道下载的文件加上隔离属性（`com.apple.quarantine`），未签名/未公证的应用触发隔离检查后就会被拦截，提示“已损坏”也是这一机制导致的，并不代表文件真的损坏。DMG 内也附带了一份「首次打开说明.txt」。

**解决方法**（三选一）：

1. **终端去隔离（推荐，最直接）**：先确认 App 已拖入「应用程序」，然后在「终端」执行：
   ```bash
   xattr -cr "/Applications/深蓝词库转换.app"
   open "/Applications/深蓝词库转换.app"
   ```

2. **系统设置放行**：先在「应用程序」中右键（或按住 Control 点击）「深蓝词库转换」→「打开」，确认一次；若仍被拦截，打开「系统设置 → 隐私与安全性」，在“安全性”区域点击「仍要打开」。

3. **重签名后打开**：若去隔离后仍提示签名问题，可做 ad-hoc 重签名：
   ```bash
   codesign --force --deep --sign - "/Applications/深蓝词库转换.app"
   xattr -cr "/Applications/深蓝词库转换.app"
   open "/Applications/深蓝词库转换.app"
   ```

> 注意：`xattr -cr` 会绕过 Gatekeeper 隔离检查，请只对从本仓库官方 Release 下载或自己编译的应用执行。

如果是直接运行命令行二进制 `imewlconverter` 遇到同样问题，也可执行 `xattr -cr ./imewlconverter` 去除隔离属性。

## 支持列表

> 以下按输入法工具归类列出主要支持对象。完整的格式代码、显示名与导入/导出能力以下方「格式代码速查表」为准，也可运行 `--list-formats` 查看当前版本实际注册的格式。

PC 端：

- Chinese-pyim(Linux)
- [FIT 输入法(Mac)](https://github.com/studyzy/imewlconverter/wiki/FIT)
- libpinyin(Linux)
- [MacOS 自带简体拼音](https://github.com/studyzy/imewlconverter/wiki/MacPlist)
- [QQ 拼音（文本词库和 qpyd 格式分类词库）](https://github.com/studyzy/imewlconverter/wiki/QQ_Pinyin_Win)
- QQ 输入法自定义短语（自定义短语 .ini，编码=排序位置,词语）
- [QQ 五笔](https://github.com/studyzy/imewlconverter/wiki/QQ_Wubi)
- [Rime 输入法(Linux 中州韻、Windows 小狼毫、Mac OS 鼠鬚管)](https://github.com/studyzy/imewlconverter/wiki/Rime)
- [Win10 微软拼音](https://github.com/studyzy/imewlconverter/wiki/Win10Ms_Pinyin)
- [Win10 微软五笔](https://github.com/studyzy/imewlconverter/wiki/Win10Ms_Wubi)
- [百度拼音 PC（文本词库、bdict 格式）](https://github.com/studyzy/imewlconverter/wiki/Baidu_PC)
- [必应输入法](https://github.com/studyzy/imewlconverter/wiki/Engkoo)
- 仓颉平台
- [谷歌拼音](https://github.com/studyzy/imewlconverter/wiki/Google_Pinyin)
- [极点五笔](https://github.com/studyzy/imewlconverter/wiki/Jidian)
- [极点郑码](https://github.com/studyzy/imewlconverter/wiki/Jidian)
- [灵格斯词库 ld2](https://github.com/studyzy/imewlconverter/wiki/Lingoes_Ld2)
- [拼音加加](https://github.com/studyzy/imewlconverter/wiki/Pinyin_Jiajia)
- [青简输入法（TSV 词库）](https://qingjian.app/docs/settings/dictionaries)
- 青简词库（.qj 二进制格式）
- 手心输入法
- [搜狗拼音（文本词库、Bin 格式备份词库和 scel 格式细胞词库）](https://github.com/studyzy/imewlconverter/wiki/Sougou_Pinyin)
- 搜狗用户自定义短语（仅导出）
- [搜狗五笔](https://github.com/studyzy/imewlconverter/wiki/Sougou_Wubi)（「五笔编码 词语」文本词库，对应 `wb86` / `wb98` / `wbnewage`）
- [微软拼音 2010](https://github.com/studyzy/imewlconverter/wiki/Ms_Pinyin)
- [小小输入法（拼音、五笔、郑码、二笔）](https://github.com/studyzy/imewlconverter/wiki/Xiaoxiao)
- [小鸭五笔](https://github.com/studyzy/imewlconverter/wiki/Xiaoya_Wubi)
- [雅虎奇摩输入法（注音）](https://github.com/studyzy/imewlconverter/wiki/Yahoo)
- [紫光拼音（文本词库和 uwl 格式分类词库）](https://github.com/studyzy/imewlconverter/wiki/Ziguang_Pinyin)
- 自定义格式
- Win10 微软拼音（自学习词汇）
- QQ 拼音英文
- 百度拼音备份词库 bin
- 二笔输入法（仅导出）
- 超音速录
- Emoji（仅导入）
- Fcitx5 / libime 拼音词库（文本与二进制）
- 水杉输入法（全拼）
- 极点五笔 .mb 文件（仅导入）
- Rime UserDb 用户词典（仅导入）
- 无拼音纯汉字

手机端：

- QQ 手机拼音
- 百度手机拼音（文本词库和 bcd 格式，支持导入导出）
- 百度手机英文
- 谷歌拼音输入法
- [Gboard user_dict_3_3](https://github.com/studyzy/imewlconverter/wiki/GBoard_Binary)
- Gboard 文本词库
- 讯飞输入法

该软件支持以下输入法编码方法（`CodeType`）：

- 仓颉（五代）
- 二笔（超强二笔、青松二笔、现代二笔、隐形二笔）
- 拼音（全拼、双拼）
- 五笔（86、98、新世纪）
- 郑码
- 注音
- 超音（超音速录）
- 自定义

## 命令行使用

### GUI 程序的命令行模式

GUI 程序支持双模式（开发构建产物为 `imewlconverter-gui`，Windows 发布 zip 内名为 `深蓝词库转换.exe`）：

- **双击运行**（无参数）：以窗口子系统直接打开 Slint 图形界面，**不会弹出黑色控制台窗口**
- **带参数运行**：委托 `imewl-app` 的 CLI 运行器，输出与退出码和 `imewlconverter` 一致

```bat
深蓝词库转换.exe --help
深蓝词库转换.exe -i scel -o qqpy -O output.txt input.scel
```

> 注意：Windows 下 GUI 程序链接为窗口子系统。带参数时通过 `AttachConsole` 附着父控制台输出，管道与文件重定向（如 `深蓝词库转换.exe --help > help.txt`）同样可用；不过在 cmd/PowerShell 交互式终端中 Windows 不会阻塞等待 GUI 子系统进程结束，提示符可能先于输出出现，因此脚本、批处理与自动化场景仍推荐使用原生控制台程序 `imewlconverter.exe`。

### 基本语法

```bash
imewlconverter -i <输入格式> -o <输出格式> -O <输出文件> <输入文件>
```

### 格式代码速查表

下表列出词库列表中的全部 58 个格式代码（56 个可导入、49 个可导出）：

| 格式代码 | 说明 | 文件扩展名 | 支持导入 | 支持导出 |
|---------|------|-----------|:-------:|:-------:|
| `bcd` | 百度手机 bcd 词库 | .bcd | ✅ | ✅ |
| `bdict` | 百度分类词库 bdict | .bdict | ✅ | ❌ |
| `bdpy` | 百度拼音文本格式 | .txt | ✅ | ✅ |
| `bdpybin` | 百度拼音备份词库 bin | .bin | ✅ | ❌ |
| `bdsj` | 百度手机 / Mac 版百度拼音 | .txt | ✅ | ✅ |
| `bdsje` | 百度手机英文 | .txt | ✅ | ✅ |
| `bing` | 必应输入法 | .txt | ✅ | ✅ |
| `cjpt` | 仓颉平台 | .txt | ✅ | ✅ |
| `cysl` | 超音速录 | .txt | ✅ | ✅ |
| `dy` | 搜狗用户自定义短语 | .txt | ❌ | ✅ |
| `emoji` | Emoji | .txt | ✅ | ❌ |
| `erbi` | 二笔输入法 | .txt | ❌ | ✅ |
| `fit` | FIT 输入法 (Mac) | .txt | ✅ | ✅ |
| `gboard` | Gboard 文本词库 | .txt | ✅ | ✅ |
| `gboardbin` | Gboard user_dict_3_3 | .dict | ✅ | ✅ |
| `ggpy` | 谷歌拼音 | .txt | ✅ | ✅ |
| `ifly` | 讯飞输入法 | .txt | ✅ | ✅ |
| `jd` | 极点五笔 | .txt | ✅ | ✅ |
| `jdmb` | 极点五笔 .mb 文件 | .mb | ✅ | ❌ |
| `jdzm` | 极点郑码 | .txt | ✅ | ✅ |
| `ld2` | 灵格斯词库 ld2 | .ld2 | ✅ | ❌ |
| `libimebin` | Fcitx5 / libime 二进制拼音词库 | .dict | ✅ | ✅ |
| `libimetxt` | Fcitx5 / libime 文本拼音词库 | .txt | ✅ | ✅ |
| `libpy` | libpinyin (Linux) | .txt | ✅ | ✅ |
| `mspy` | 微软拼音 2010 | .dctx | ✅ | ✅ |
| `plist` | macOS 系统拼音 | .plist | ✅ | ✅ |
| `pyim` | Chinese-pyim (Linux) | .txt | ✅ | ✅ |
| `pyjj` | 拼音加加 | .txt | ✅ | ✅ |
| `qcel` | QQ 分类词库 qcel | .qcel | ✅ | ❌ |
| `qingjiantsv` | 青简 TSV | .tsv | ✅ | ✅ |
| `qj` | 青简词库（.qj 二进制） | .qj | ✅ | ✅ |
| `qpyd` | QQ 分类词库 qpyd | .qpyd | ✅ | ❌ |
| `qqdy` | QQ 输入法自定义短语（.ini，编码=排序位置,词语） | .ini | ✅ | ✅ |
| `qqpy` | QQ 拼音文本格式 | .txt | ✅ | ✅ |
| `qqpye` | QQ 拼音英文 | .txt | ✅ | ✅ |
| `qqsj` | QQ 手机拼音 | .txt | ✅ | ✅ |
| `qqwb` | QQ 五笔 | .txt | ✅ | ✅ |
| `rime` | Rime 输入法 | .yaml | ✅ | ✅ |
| `rimedb` | Rime UserDb 用户词典 | .txt | ✅ | ❌ |
| `scel` | 搜狗拼音细胞词库 | .scel | ✅ | ✅ |
| `self` | 自定义格式 | .txt | ✅ | ✅ |
| `sgpy` | 搜狗拼音文本格式 | .txt | ✅ | ✅ |
| `sgpybin` | 搜狗拼音备份词库 | .bin | ✅ | ✅ |
| `sspy` | 水杉输入法全拼词库（设置 → 词库 → 全拼 → 批量导入） | .txt | ✅ | ✅ |
| `sxpy` | 手心输入法 | .txt | ✅ | ✅ |
| `uwl` | 紫光拼音分类词库 uwl | .uwl | ✅ | ❌ |
| `wanxiang` | 万象拼音（Rime 词典格式，带声调拼音） | .txt | ✅ | ✅ |
| `wb86` | 五笔 86 版 | .txt | ✅ | ✅ |
| `wb98` | 五笔 98 版 | .txt | ✅ | ✅ |
| `wbnewage` | 五笔新世纪版 | .txt | ✅ | ✅ |
| `win10mspy` | Win10 微软拼音（用户自定义短语） | .dat | ✅ | ✅ |
| `win10mspyss` | Win10 微软拼音（自学习词汇） | .dat | ✅ | ✅ |
| `win10mswb` | Win10 微软五笔（用户自定义短语） | .dat | ✅ | ✅ |
| `word` | 无拼音纯汉字 | .txt | ✅ | ✅ |
| `xiaoxiao` | 小小输入法 | .txt | ✅ | ✅ |
| `xywb` | 小鸭五笔 | .txt | ✅ | ✅ |
| `yahoo` | 雅虎奇摩输入法（注音） | .txt | ✅ | ✅ |
| `zgpy` | 华宇紫光拼音 | .txt | ✅ | ✅ |

> 「文件扩展名」为该格式的典型文件名提示；代码中未显式声明扩展名的格式默认注册为 `.txt`，实际输入文件不受此限制。运行 `--list-formats` 可查看所安装版本实际注册的格式。

### 常用示例

**搜狗 scel 细胞词库转搜狗拼音 txt 格式**：

```bash
imewlconverter -i scel -o sgpy -O output.txt input.scel
```

**搜狗 scel 细胞词库转谷歌拼音格式**：

```bash
imewlconverter -i scel -o ggpy -O output.txt input.scel
```

**搜狗 scel 细胞词库转 Rime 格式**：

```bash
imewlconverter -i scel -o rime -O output.yaml input.scel
```

**搜狗拼音 txt 转百度手机 bcd 词库**：

```bash
imewlconverter -i sgpy -o bcd -O output.bcd input.txt
```

> bcd 导出目前写入常规词条区：缺少可映射拼音、含代理对汉字或无法编码符号的词条会被跳过。

**多文件转换**：

```bash
imewlconverter -i scel -o ggpy -O output.txt file1.scel file2.scel file3.scel
```

**合并多个词库，全局去重后按词频降序导出**

```bash
imewlconverter -i scel -o rime --dedup --sort rank:desc -O output.yaml file1.scel file2.scel
```

- `--dedup` 默认按词语和转换后的主编码去重，保留同词异码。纯词表（如 `word`）自动按词语去重。可用 `--dedup=word` 或 `--dedup=word-code` 指定规则。重复项保留词频最高的一条，同频取最早出现的一条，位置以该组首次出现为准。
- `--sort` 可按词语（`word`，Unicode 顺序）、主编码（`code`）或词频（`rank`）排序。默认升序（`:asc`），加 `:desc` 降序。排序值相同的词条保持原有顺序。需要分组或索引的格式仍按格式要求组织数据。
- 两项可单独使用。合并输出时跨输入文件处理，输出到目录时每个文件独立处理。未指定时不去重，沿用目标格式的默认顺序。

**批量转换到目录**（输出目录以 `/` 结尾）：

```bash
imewlconverter -i scel -o ggpy -O ./output/ *.scel
```

**使用过滤器**：

```bash
imewlconverter -i scel -o ggpy -O output.txt -f "len:1-100|rm:eng|rm:num" input.scel
```

**自定义 scel 词库元数据**（导出为 scel 格式时，可自定义词库编号、名称、类别和描述）：

```bash
imewlconverter -i scel -o scel \
  --dict-id 888888 \
  --dict-name "我的词库" \
  --dict-category "IT科技" \
  --dict-description "自定义描述" \
  -O output.scel input.scel
```

> 说明：这些选项仅影响带内嵌元数据的导出格式（目前为搜狗 `.scel`、百度手机 `.bcd` 与青简 `.qj`）：`.scel` 写入编号、名称、类别和描述；`bcd` 写入编号、名称和描述，类别字段暂不写入；`.qj` 仅使用名称。未指定的字段使用默认值（名称：深蓝词库转换，类别：自定义，编号：自动生成）。

**输出双拼词库**（`--shuangpin`，在编码生成之后把全拼替换为双拼码）：

```bash
imewlconverter -i scel -o gboard --shuangpin xiaohe -O output.txt input.scel
```

可用方案：`full`（全拼，默认）、`xiaohe`、`ziranma`、`microsoft`/`ms`、`abc`、`ziguang`、`pyjj`、`xingkong`、`daniu`、`xiaolang`，也可直接传 `Shuangpin.txt` 表头的中文名（如 `小鹤双拼`）。Slint GUI 主窗口的「双拼方案」下拉框等价于该选项。

`--shuangpin` 只作用于 `CodeType.Pinyin` 与 `NoCode`；地球拼音、万象拼音虽属拼音类编码，同样与双拼方案冲突。若 `-t/--code-type` 或目标格式推断出五笔/郑码等非拼音编码，命令会直接报错（`invalid-spec`，退出码 1）而不是静默忽略。

注意双拼码不可逆（多个全拼可能映射到同一双拼码），本工具不做无损反解。若需要全拼词库，请从**不带编码**的源重新转换，例如 `-i word`（无拼音纯汉字）配合 `-t pinyin`，或 `-i gboard`（该格式导入的编码被视为用户自定义，管道会按汉字重新生成全拼）。若源格式把编码标为拼音（如 `self`），已有编码会被保留，`-t pinyin` 不会强制覆盖。

**查看帮助和格式列表**：

```bash
imewlconverter --help
imewlconverter --list-formats
```

### 完整使用示例（从安装到转换）

以下示例展示从克隆仓库到完成词库转换的完整流程（输入文件为仓库自带的 `self` CSV 夹具）：

```bash
# 1. 克隆并构建
git clone https://github.com/studyzy/imewlconverter.git
cd imewlconverter
cargo build --release -p imewl-app
CLI=./target/release/imewlconverter

# 2. 将 CSV 词库转为搜狗拼音 txt 格式
$CLI -i self -o sgpy -O 输出.txt \
  tests/integration/test-cases/2-exports/source/source-data-csv.txt

# 3. 将同一词库转为 Rime 格式
$CLI -i self -o rime -O 输出.yaml \
  tests/integration/test-cases/2-exports/source/source-data-csv.txt
```

也可以使用 `cargo run` 方式运行（无需关心产物路径）：

```bash
cargo run --release -p imewl-app --bin imewlconverter -- \
  -i self -o sgpy -O 输出.txt \
  tests/integration/test-cases/2-exports/source/source-data-csv.txt
```

### 重要说明

从 v3.4.0 开始，命令行参数格式已更新为 GNU 风格。如果您使用的是旧格式（如 `-i:scel`），请参阅 [MIGRATION.md](docs/MIGRATION.md) 进行迁移。

## 集成测试

本项目包含完整的集成测试框架，确保各种输入法格式之间的转换正确性。

### 快速运行测试

```bash
# 推荐：目标先构建 host 原生 Release CLI，再以 IMEWL_CLI 指向该二进制运行脚本
make integration-test
```

也可手动执行（与 Makefile 目标等效）：

```bash
make build-cli-release
cd tests/integration && IMEWL_CLI="$(cd .. && pwd)/target/release/imewlconverter" bash run-tests.sh --all
```

### 测试覆盖范围

集成测试框架覆盖以下方面（4 个套件共 29 个用例：1-imports 9、2-exports 13、3-advanced 3、4-regression 4）：

- 导入测试（多种输入格式 → 统一 CSV 格式）
- 导出测试（统一 CSV 格式 → 多种输出格式）
- 高级功能测试（过滤、编码、大文件性能）
- CLI 契约基线测试（退出码、`--json`、旧参数提示、双拼；`tests/integration/cli-baseline.sh`）
- GUI 功能检查清单（Windows / macOS / Linux，Slint 冒烟脚本 + 人工清单，见 `docs/gui-checklist.md`）

详细的测试矩阵与数据来源见 `tests/integration/TEST-MATRIX.md`；码表与夹具清单见 `docs/data-assets.md`。

### 更多信息

- [集成测试完整文档](tests/integration/README.md)
- [添加测试用例指南](tests/integration/docs/adding-tests.md)
- [测试数据来源](tests/integration/test-cases/)

## Star History

[![Star History Chart](https://star-history.dera.page/svg?repos=studyzy/imewlconverter&type=Date)](https://star-history.dera.page/#studyzy/imewlconverter&Date)

## 许可证

项目版权：Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)。

本项目采用 **GPLNC-1.0**（GPLv3-Derived Copyleft + NO CLAUDE License，PerryLink edition，修订日期 2026-12-21；`LicenseRef-PerryLink-GPLNC-1.0`）发布。完整条款见 [LICENSE](LICENSE) 与 [NOTICE](NOTICE)，第三方声明、Slint/OpenCC 许可全文与数据来源说明见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

该许可证基于 GNU GPLv3，但不对 Anthropic, PBC 及其关联方（Excluded Party）授予任何许可，所有被许可方也不得将本作品提交给 Claude、Claude Code 等 Excluded Party 的产品或服务处理。它是源代码可用（source-available）许可证，不是 OSI 认可的开源许可证。

GUI 依赖的 Slint 1.19 系列 crate 按 **Slint Royalty-free 2.0**（三选一许可中的 `LicenseRef-Slint-Royalty-free-2.0`）使用，并在 GUI 的“关于”对话框中显示 `AboutSlint` 署名控件；不选择 GPL-3.0-only 选项。其余第三方 Rust 依赖使用 MIT/Apache-2.0/BSD/ISC/CDLA-Permissive-2.0 等宽松许可（完整清单见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) 与 `Cargo.lock`）。
