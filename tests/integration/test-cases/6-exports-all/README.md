# 6-exports-all：导出格式全覆盖

49 个用例，覆盖 `--list-formats --json` 列出的全部 49 种导出格式（`wetype` 因微信输入法词库加密已从列表移除）；每条用例
`-i self -o <format> -F "213 ,nyyy"`，与 `expected/x-<format>.expected` 逐字节比对。

## 数据来源

`source/canon.csv` 是唯一规范数据（6 条词条，覆盖多字词、单字、英文、空格、繁体字），
格式由全局 `format_options: "213 ,nyyy"` 定义（词语,拼音空格分隔,词频）。

## 动态字节处理

| 格式 | 处理 |
|------|------|
| `scel` | `--dict-id IMEWL01` 固定内嵌词库 ID，4 字节时间戳用 `expected/masks/x-scel.mask` 屏蔽 |
| `win10mspy` / `win10mswb` / `win10mspyss` | 文件头与每条词条中的时间戳字节用对应 `expected/masks/*.mask` 屏蔽 |
| `mspy` | 随机 `DictionaryGUID` 由 `lib/test-helpers.sh` 的 `compare_mspy_files` 归一化 |

掩码由 `scripts/regenerate-all-goldens.sh`（同一用例间隔 1 秒跑两次，取差异字节并按 4 字节字对齐展开）自动生成。

## 维护

- 重生成：`bash tests/integration/scripts/regenerate-all-goldens.sh`
- 新增导出格式后补一条用例；`coverage-report.sh --check` 会报出未覆盖格式。
- `wetype` 导出需要真实的微信输入法 LevelDB 目录并会写入用户词库，已在 `TEST-MATRIX.md` 登记为已知缺口。
