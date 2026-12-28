# 词库转换集成测试框架

这是一个基于Shell脚本的集成测试框架，用于验证 ImeWlConverter 词库转换工具的功能正确性。

## 特点

- **零依赖**: 仅使用Shell脚本和系统自带工具（Bash、diff、AWK、Python3）
- **黑盒测试**: 不依赖被测代码的内部实现，通过CLI接口测试
- **易于维护**: Shell脚本简单直观，学习曲线低
- **跨平台**: 支持 Windows（Git Bash）、Linux、macOS
- **CI友好**: 生成JUnit XML报告，无缝集成GitHub Actions
- **真实数据**: 直接使用 `data/fixtures/` 中的真实测试文件

## 快速开始

### 前置条件

1. 已构建 CLI 工具：
   ```bash
   make build-cli-release
   ```

2. 系统要求：
   - Bash 4.0+ 或 Zsh
   - diff 工具
   - AWK
   - Python 3（用于路径规范化）

### 运行测试

```bash
# 进入测试目录
cd tests/integration

# 运行所有测试（8 个套件，213 个用例）
./run-tests.sh --all

# 运行单个测试套件（套件名必须与 test-cases/ 下的目录名一致）
./run-tests.sh -s 1-imports
./run-tests.sh -s 2-exports
./run-tests.sh -s 3-advanced
./run-tests.sh -s 4-regression

# 运行带详细输出的测试
./run-tests.sh -s 1-imports -v

# 运行特定标签的测试
./run-tests.sh -t basic

# 保留测试输出文件用于调试
./run-tests.sh -s 1-imports --keep-output

# 生成JUnit XML报告（用于CI）
./run-tests.sh --all --xml
```

### 对另一实现（如 Rust 版）跑同一套用例

用例、样本、金样全部是静态文件，运行器通过 `IMEWL_CLI` 指向被测二进制即可，用例零改动：

```bash
# 绝对路径、相对仓库根目录的路径，或 PATH 中的命令名
IMEWL_CLI=/path/to/imewlconverter ./run-tests.sh --all --xml
IMEWL_CLI=/path/to/imewlconverter ./cli-baseline.sh
IMEWL_CLI=/path/to/imewlconverter ./coverage-report.sh --check

# 检查另一实现是否产出与金样一致的产物（不写回仓库）
IMEWL_CLI=/path/to/imewlconverter ./scripts/regenerate-all-goldens.sh
git diff --exit-code -- test-cases/
```

> 默认 `IMEWL_CLI` 未设置时调用 `target/release/imewlconverter`（host 原生 Rust 二进制）；
> 运行器会统一把工作目录切到 `tests/integration`，因此 `cli_mode` 用例里的相对路径在任何调用位置都一致。

### GUI 等价性门禁

同一批用例与金样还用于验证 GUI 路径，分两层（设计见
`docs/plans/2026-12-28-gui-equivalence-integration-tests-design.md`）：

**L1 委托通道**：`imewlconverter-gui` 带参数时委托共享 CLI runner，直接复用全部 213 用例：

```bash
IMEWL_CLI=$(pwd)/../../target/release/imewlconverter-gui \
  ./run-tests.sh --all --xml --xml-output reports/gui-delegation-results.xml
IMEWL_CLI=$(pwd)/../../target/release/imewlconverter-gui bash cli-baseline.sh
```

`--xml-output` 让 GUI 报告与 CLI 基线报告 `reports/test-results.xml` 分离。
仅 Linux/macOS 可用：Windows 的 `AttachConsole` 失败会回退 GUI 窗口模式。

**L2 共享层映射**：`crates/imewl-gui/tests/gui_equivalence.rs` 消费
`gui-manifest.json`（由 `scripts/export-gui-manifest.sh` 从 1~7 套件的
`extract_test_cases_simple` 14 字段记录导出，187 条转换类用例），走
`cli::parse_from` → `runner::run_with` → `assembly::convert` 共享链路后比对同一金样：

```bash
# 仓库根目录：manifest 漂移检查 + 187 条用例 + 适配层单测
make gui-equivalence-test
# 只重新生成清单（改了 test-config.yaml 后必须重新提交 gui-manifest.json）
bash tests/integration/scripts/export-gui-manifest.sh
```

manifest 的路径字段为仓库相对路径（保证 `git diff --exit-code` 门禁在本机与 CI 可复现），
`extra_args` 中的 `-c:` 相对路径逐字保留，workdir 固定为 `tests/integration`。
适配层显式复刻 shell 语义：`extra_args` 顺序与 `-F` 清空规则、`compare_mask` 偏移清零、
`mspy` GUID 归一化、`diff -w --strip-trailing-cr`、`<base>-to-<format>.txt` 输出名。

### 查看覆盖度与重生成金样

```bash
./coverage-report.sh             # 打印导入/导出格式与 CLI 选项覆盖度、列出缺口
./coverage-report.sh --check     # 除已登记缺口外有未覆盖格式时非 0 退出（CI 门禁）
./scripts/regenerate-all-goldens.sh   # 依据 test-config.yaml 重跑全部用例并写回金样/掩码
```

### 查看帮助

```bash
./run-tests.sh -h
```

## 目录结构

```
tests/integration/
├── run-tests.sh              # 主测试运行器（CLI 黑盒测试）
├── coverage-report.sh        # 覆盖度报告与 --check 门禁
├── cli-baseline.sh           # CLI 退出码 / --json 契约基线测试
├── gui-manifest.json         # GUI 等价性用例清单（由 export-gui-manifest.sh 生成并提交）
├── lib/                      # 辅助函数库
│   ├── test-helpers.sh       # 核心测试辅助函数
│   ├── yaml-parser.sh        # YAML配置解析
│   ├── color-output.sh       # 彩色终端输出
│   └── report-generator.sh   # 测试报告生成
├── scripts/                  # 预期输出重生成脚本
│   ├── export-gui-manifest.sh        # 导出 GUI 等价性用例清单（14 字段 US 记录）
│   ├── regenerate-all-goldens.sh     # 全量重生成（含动态字节掩码）
│   ├── regenerate-expected-csv.sh
│   └── regenerate-expected-exports.sh
├── docs/                     # 文档
│   └── adding-tests.md       # 添加测试用例指南
├── test-cases/               # 测试用例目录（8 个套件，共 213 个用例）
│   ├── 1-imports/            # 导入测试（→ self CSV，9 个用例）
│   ├── 2-exports/            # 导出测试（CSV → 各格式，13 个用例）
│   ├── 3-advanced/           # 过滤等高级功能（3 个用例）
│   ├── 4-regression/         # 回归测试（4 个用例）
│   ├── 5-imports-all/        # 导入格式全覆盖（57 个用例）
│   ├── 6-exports-all/        # 导出格式全覆盖（50 个用例）
│   ├── 7-options/            # 配置项全覆盖（53 个用例）
│   └── 8-cli-contract/       # CLI 契约全覆盖（26 个用例）
├── test-output/              # 测试临时输出（.gitignore）
├── reports/                  # 测试报告目录
└── TEST-MATRIX.md            # 测试矩阵设计文档
```

**注意**：`test-cases/` 下当前按 8 个套件组织，`run-tests.sh -s` 的套件名必须与目录名完全一致，`--all` 自动发现全部套件。

## 测试用例配置

每个测试套件在其目录下包含一个 `test-config.yaml` 文件，定义测试用例：

```yaml
suite_name: "1-imports"
description: "导入格式 → self CSV（词语,拼音,词频）"

test_cases:
  - name: "T01-搜狗细胞词库导入"
    description: "基础转换功能测试"
    enabled: true
    timeout: 15
    expect_failure: false
    input:
      file: "../../../../data/fixtures/唐诗300首【官方推荐】.scel"
      format: "scel"
      encoding: "UTF-8"
    output:
      format: "self"
      expected: "expected/t01-scel-to-csv.expected"
      encoding: "UTF-8"
    tags: ["basic", "sougou", "csv-output"]
```

### 配置字段说明

- **suite_name**: 套件名称（必须与 test-cases/ 下目录名一致）
- **description**: 套件描述

- **test_cases**: 测试用例列表
  - `name`: 测试用例名称
  - `description`: 测试用例描述
  - `enabled`: 是否启用（true/false）
  - `timeout`: 超时时间（秒）
  - `expect_failure`: 是否预期转换失败（true/false）
  - `input.file`: 输入文件路径（支持相对路径）
  - `input.format`: 输入格式 ID（如 scel、qqpy、qpyd、qcel、bdict、rime；完整列表见 --list-formats）
  - `output.format`: 输出格式 ID（如 sgpy、qqpy、rime、mspy、self；完整列表见 --list-formats）
  - `expected`: 期望输出文件路径（与 `-O` 产物逐字节比对）
  - `tags`: 标签列表，用于过滤测试
  - `expect_exit`: 期望退出码（默认 0），用于契约测试
  - `cli_mode`: true 时不自动生成 `-i/-o/-O/输入文件`，参数完全由 `extra_args` 给出
  - `stdout_expected`: stdout 金样路径（`cli_mode` 下常用；金样不含尾部换行）
  - `compare_mask`: 字节掩码文件路径，每行一个十进制偏移，比较前两侧统一清零（用于含时间戳的二进制格式）
  - `extra_args`: 额外 CLI 参数列表，每个元素一个 argv；元素内可含空格或 `|`

## 添加新测试用例

详见 [docs/adding-tests.md](docs/adding-tests.md) 获取详细指南。

### 快速步骤

1. **选择或创建测试套件目录**:
   ```bash
   mkdir -p test-cases/new-format
   ```

2. **使用现有测试文件**（推荐）:
   - 在 `test-config.yaml` 中使用相对路径引用 `data/fixtures/` 中的文件
   - 例如：`file: "../../../../data/fixtures/example.scel"`

3. **生成预期输出**:
   ```bash
   # 在仓库根目录执行
   target/release/imewlconverter \
     -i scel -o ggpy -O tests/integration/test-cases/new-format/example.expected \
     data/fixtures/example.scel
   ```

4. **创建配置文件**:
   ```bash
   # 复制模板并修改
   cp test-cases/1-imports/test-config.yaml test-cases/new-format/test-config.yaml
   # 编辑 test-config.yaml，更新测试用例信息
   ```

5. **运行测试验证**:
   ```bash
   ./run-tests.sh -s new-format
   ```

6. **添加文档**:
   ```bash
   # 创建 README.md 说明测试数据来源和用途
   vim test-cases/new-format/README.md
   ```

## 测试报告

### 终端报告

测试完成后，会显示如下格式的报告：

```
============================================================
测试报告
============================================================
测试套件: 搜狗拼音 .scel 格式转换测试

通过: 2 / 2 (100.0%)
失败: 0
跳过: 0
总用时: 5.2秒

============================================================
```

### JUnit XML报告

使用 `--xml` 参数可生成JUnit格式的XML报告，适用于CI系统：

```bash
./run-tests.sh --all --xml
# 报告生成在: reports/test-results.xml
```

## CI集成

### GitHub Actions

- 工作流文件: `.github/workflows/ci.yml`（build-linux / build-macos job 内的 make integration-test 步骤）
- 触发条件: push / pull_request / 手动触发
- 运行平台: Ubuntu (x64)、macOS (arm64)；Windows 不运行集成测试
- 产物: `reports/test-results.xml`（CLI 基线）、`reports/gui-delegation-results.xml`（L1 GUI 委托通道）；L2 用 `cargo test` 输出，不产 XML
- GUI 等价门禁：同两个 job 内追加 L1（`--xml-output` + `cli-baseline.sh`）与 L2（`make gui-equivalence-test`），报告一并上传

每次推送到主分支或创建Pull Request时，会自动：
1. 构建项目
2. 运行完整测试套件
3. 生成测试报告
4. 上传测试结果

### 本地模拟CI环境

```bash
# 模拟CI环境运行测试
CI=true ./run-tests.sh --all --xml

# 检查生成的XML报告
cat reports/test-results.xml
```

## 故障排查

### 常见问题

1. **找不到 CLI 二进制**
   - 确保已构建项目：`make build-cli-release`
   - 检查可执行文件路径：`ls target/release/imewlconverter`
   - 或用 `IMEWL_CLI=/path/to/imewlconverter` 显式指定

2. **测试失败但diff显示无差异**
   - 可能是行尾符问题（CRLF vs LF）
   - 使用 `--keep-output` 保留输出文件，手动检查
   - 使用十六进制编辑器查看文件：`hexdump -C file`

3. **测试超时**
   - 检查 `timeout` 配置是否足够
   - 对于大文件，建议设置 `timeout: 60` 或更高

4. **编码问题**
   - 确保输入文件编码正确（UTF-8、GBK等）
   - 检查系统locale设置：`locale`

5. **路径问题**
   - 相对路径从 `test-config.yaml` 所在目录开始解析
   - 使用 `-v` 参数查看实际使用的绝对路径

6. **XML报告格式校验失败**
   - 确认 `xmllint` 可用（macOS: `brew install libxml2`）
   - 临时跳过校验可移除本地 `xmllint` 命令

### 调试技巧

```bash
# 查看详细执行日志
./run-tests.sh -s 1-imports -v

# 保留测试输出文件
./run-tests.sh -s 1-imports --keep-output
# 输出在: test-output/<suite-name>/<test-name>.actual

# 手动运行转换命令
../../target/release/imewlconverter \
  -i scel -o ggpy -O test-output.txt test-input.scel

# 比较输出差异
diff -u expected.txt actual.txt
```

## 性能基准

### 预期性能指标

- **单个测试**（文件<1MB）: <10秒
- **完整测试套件**（8 个套件、213 个用例）: <2分钟
- **单套件执行时间**：以 `./run-tests.sh -s 1-imports` 的实际输出为准
- **大文件测试**（诗词名句大全.scel ~3MB）: <60秒

### 性能优化建议

1. **并行执行**: 未来可考虑实现测试并行执行
2. **增量测试**: 仅运行受影响的测试套件
3. **缓存机制**: 缓存转换结果用于重复测试

## 设计决策

### 为什么选择Shell脚本？

1. **黑盒测试特性**: 测试框架不需要访问被测代码的内部实现
2. **零依赖**: 不需要安装额外的测试框架或运行时
3. **跨平台**: Shell脚本在所有主流操作系统上都可运行
4. **简单直观**: 易于理解和维护，学习曲线低
5. **CI友好**: 可直接在CI环境中运行，无需额外配置

### 数据复用策略

本测试框架直接引用 `data/fixtures/` 中的测试文件，而不是复制到集成测试目录。

**优点**：
- **单一数据源**: 避免数据不一致
- **自动同步**: 单元测试数据更新时，集成测试自动使用最新数据
- **减少仓库体积**: 避免重复存储相同文件
- **维护简单**: 只需维护一份测试数据

**实现方式**：
- 在 `test-config.yaml` 中使用相对路径：`../../../../data/fixtures/文件名`
- YAML解析器自动规范化路径为绝对路径
- 详见各测试套件的 README 了解具体路径配置

## 测试覆盖范围

当前共 8 个测试套件、213 个用例（`./run-tests.sh --all` 全部执行）：

| 套件 | 用例数 | 说明 |
|------|--------|------|
| 1-imports | 9 | 真实样本：各输入法格式 → self CSV |
| 2-exports | 13 | CSV → sgpy/qqpy/rime/mspy/ggpy/bdpy/pyjj/zgpy/libpy/fit/plist/scel 等格式 |
| 3-advanced | 3 | 词频过滤、短词过滤、长词过滤 |
| 4-regression | 4 | Issue #395：纯汉字 → wb98/wb86/jd/wbnewage |
| 5-imports-all | 56 | 56/57 种导入格式 → 统一 CSV 金样（静态样本放在套件内） |
| 6-exports-all | 49 | 49/50 种导出格式的逐字节金样（含动态字节掩码） |
| 7-options | 53 | 双拼/全拼、编码类型、自定义格式、过滤、词频、自定义码表、导出元数据 |
| 8-cli-contract | 26 | 退出码、--json schema 与 error.code、帮助/版本/格式清单、旧参数迁移、多文件与目录输出 |

格式与参数覆盖度用 `./coverage-report.sh` 查看、`./coverage-report.sh --check` 作为门禁；完整覆盖矩阵与已知缺口见 [TEST-MATRIX.md](TEST-MATRIX.md)。CLI 退出码 / --json 契约另见 `cli-baseline.sh`。

## 贡献指南

### 添加新格式支持

1. 在 `test-cases/` 下创建新目录
2. 准备测试数据和预期输出
3. 创建 `test-config.yaml` 配置文件
4. 添加 `README.md` 说明
5. 运行测试验证
6. 提交Pull Request

### 代码规范

- 遵循 [Google Shell Style Guide](https://google.github.io/styleguide/shellguide.html)
- 使用 shellcheck 进行静态检查
- 所有注释和文档使用中文
- 函数名使用下划线分隔：`function_name()`
- 变量使用大写：`VARIABLE_NAME`

## 许可证

本测试框架与主项目相同，采用 **GPLNC-1.0**（GPLv3-Derived Copyleft + NO CLAUDE License，PerryLink edition，修订日期 2026-12-21；`LicenseRef-PerryLink-GPLNC-1.0`）发布。完整条款见根目录 [LICENSE](../../LICENSE) 与 [NOTICE](../../NOTICE)，第三方声明见 [THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md)。

## 相关资源

- [项目主页](../../README.md)
- [添加测试指南](docs/adding-tests.md)
- [故障排查](#故障排查)（见本文件"故障排查"章节）
- [ImeWlConverter 文档](https://github.com/studyzy/imewlconverter)

## 联系方式

如有问题或建议，请提交 Issue 或 Pull Request。
