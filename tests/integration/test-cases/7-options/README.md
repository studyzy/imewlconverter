# 7-options：配置项全覆盖

53 个用例，逐项固化 CLI 配置对转换结果的影响；除注明外输出统一为 `-o self -F "213 ,nyyy"` CSV。

## 分组

| 前缀 | 数量 | 覆盖内容 |
|------|------|---------|
| `O-SP-*` | 16 | 双拼 9 种方案（xiaohe/ziranma/microsoft/abc/ziguang/pyjj/xingkong/daniu/xiaolang）及其别名、中文表头名，以及 full/quanpin/全拼 保持全拼 |
| `O-CT-*` | 15 | `-t` 全部编码类型：pinyin、五笔86/98/新世纪、郑码、仓颉5、注音、地球拼音、万象拼音、userdefine |
| `O-F-*` | 6 | `-F` 自定义格式的字段顺序与显示开关组合 |
| `O-FILTER-*` | 11 | `-f` 的 len/rank 区间、rm:eng/num/space/pun 及组合 |
| `O-CODE-*` | 2 | `-c` 自定义码表与 `-m` 多字词编码规则 |
| `O-RANK-*` | 2 | `-r` 固定词频 |
| `O-DICT-metadata` | 1 | `--dict-*` 四个 scel 元数据选项（`--dict-id` 同时固定二进制可比性） |

## 数据来源

全部在本套件 `source/` 内：`canon.csv`、`shuangpin.csv`、`filter-data.csv`、`words.txt`、
`code-table.txt`（Tab 分隔的汉字→编码）。`-c`/`-m` 用例里的码表路径以
`test-cases/7-options/source/...` 形式给出，运行器统一把工作目录切到 `tests/integration`。

## 已知缺口

简繁转换（`ChineseConversionMode`）在 C# 与 Rust 两版 CLI 均无参数、仅 GUI 提供，
因此不在 CLI 黑盒测试范围内；详见 `TEST-MATRIX.md`。
