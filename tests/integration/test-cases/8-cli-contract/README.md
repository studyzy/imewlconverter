# 8-cli-contract：CLI 机器可读契约全覆盖

26 个用例，全部 `cli_mode: true`（参数完全由 `extra_args` 给出，运行器不追加 `-i/-o/-O/输入文件`），
用 `expect_exit` 断言退出码、`stdout_expected` 断言合并输出文本/JSON 金样。

## 覆盖内容

- 退出码：`0` 成功、`1` 用法/参数错误、`2` 输入错误；`4` 由错误路径在 `cli-baseline.sh` 覆盖。
- `--json`：`schema`/`ok`/`result`/`error.code`，覆盖 `unknown-format`、`missing-option`、
  `input-not-found`、`invalid-filter`、`invalid-spec`、`invalid-rank`、`invalid-shuangpin`、
  `internal-error`（`-r llm` 缺 Key 与冲突场景）。
- 人类模式错误文本、旧冒号参数迁移提示、`--help`、`--version`、`--list-formats`（人类与 JSON）。
- 参数接线：`--verbose`、`--kill-ime`、`--wetype-mode` 非法值、`-r llm` 与
  `--llm-key/--llm-endpoint/--llm-model`（词条均已有词频，不触发网络请求）。
- 管道模式：多文件合并输出、`-O` 以 `/` 结尾的逐文件目录输出。

## 路径约定

运行器把工作目录统一切到 `tests/integration`，因此用例里的
`test-cases/8-cli-contract/source/canon.csv`、`test-output/contract.out` 等相对路径
在 C# 与 Rust 两个分支含义一致；`--json` 金样中的 `path` 也是相对路径，可逐字节比对。

## 维护

重生成金样：`bash tests/integration/scripts/regenerate-all-goldens.sh`。
`--version` 输出随 Git tag 变化，只断言退出码 0，不设 `stdout_expected`。
