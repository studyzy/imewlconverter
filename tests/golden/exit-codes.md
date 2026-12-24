# 退出码实测表

采集方式见 `README.md`；命令中的 `$REF`、`$SRC`、`$FMT` 同 `README.md` 的变量定义。所有退出码均为实际运行参考 CLI 后记录的 `$?`（非从文档推断）。

| 退出码 | 含义 | 触发命令 | 实测 | 对应金样 |
|---|---|---|---|---|
| 0 | 成功 | `"$REF" --list-formats --json` | 0 | `formats/list-formats.json` |
| 0 | 成功 | `"$REF" --json -i self -o sgpy -O /tmp/golden-collect/out-sgpy.txt -F "$FMT" "$SRC"` | 0 | `json/success.json` |
| 1 | 用法/参数错误 | `"$REF" --json`（缺 `--input-format`，error.code=`missing-option`） | 1 | `json/error-missing-option.json` |
| 1 | 用法/参数错误 | `"$REF" --json -i no-such-format -o sgpy -O /tmp/golden-collect/err-out.txt -F "$FMT" "$SRC`（`unknown-format`） | 1 | `json/error-unknown-format.json` |
| 1 | 用法/参数错误 | `"$REF" --json -i self -o sgpy -O /tmp/golden-collect/err-out.txt -F "$FMT" -f "bogus:1" "$SRC`（`invalid-filter`） | 1 | `json/error-invalid-filter.json` |
| 1 | 用法/参数错误 | `"$REF" -i:scel "$SRC`（旧冒号参数迁移提示） | 1 | `cli/legacy-migration.txt` |
| 2 | 输入错误 | `"$REF" --json -i self -o sgpy -O /tmp/golden-collect/err-out.txt -F "$FMT" /tmp/golden-collect/no-such-file.txt`（`input-not-found`） | 2 | `json/error-input-not-found.json` |
| 2 | 输入错误 | `"$REF" --json -i wetype -o sgpy -O /tmp/golden-collect/perfile/ -F "$FMT" /tmp/golden-collect/wetype-dir`（`conversion-failed`，「目录型格式不支持逐文件模式」） | 2 | `json/error-conversion-failed.json` |
| 3 | 部分失败 | `"$REF" --json -i scel -o self -O /tmp/golden-collect/partial.csv -F "213 ,nyyy" "$T/唐诗300首【官方推荐】.scel" /tmp/golden-collect/garbage.bin`（1 文件成功 + 1 文件损坏） | 3 | `json/success-partial.json` |
| 4 | 未捕获内部错误 | `"$REF" --json -i self -o sgpy -O /tmp/golden-collect/nonexistent-dir-xyz/out.txt -F "$FMT" "$SRC`（`internal-error`，输出目录不存在） | 4 | `json/error-internal-error.json` |

## error.code → 退出码映射（实测）

| error.code | 退出码 | 金样 |
|---|---|---|
| `missing-option` | 1 | `json/error-missing-option.json` |
| `unknown-format` | 1 | `json/error-unknown-format.json` |
| `invalid-filter` | 1 | `json/error-invalid-filter.json` |
| `invalid-spec` | 1 | `json/error-invalid-spec.json` |
| `invalid-rank` | 1 | `json/error-invalid-rank.json` |
| `invalid-shuangpin` | 1 | `json/error-invalid-shuangpin.json` |
| `input-not-found` | 2 | `json/error-input-not-found.json` |
| `conversion-failed` | 2 | `json/error-conversion-failed.json` |
| `internal-error` | 4 | `json/error-internal-error.json` |

退出码 3 不产生失败 JSON：`--json` 下仍输出 `ok=true` 的 `result`（含非空 `errors[]`），人类可读模式则把各文件错误写入 stderr（`错误: 处理 <file> 失败: <message>` + `使用 --help 查看帮助信息`）。
