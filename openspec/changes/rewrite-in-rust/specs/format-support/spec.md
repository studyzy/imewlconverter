# Spec Delta

## Purpose

定义深蓝词库转换对全部词库格式的注册、元数据、格式自动识别与导入导出行为，确保 Rust 净室重写后各格式 ID 与可观察转换结果和参考行为基线、保留的集成期望保持一致。

## ADDED Requirements

### Requirement: 格式注册表与元数据
系统 MUST 注册现有全部 60 个格式 ID，并为每个导入/导出实现提供稳定的 id、显示名、排序值、是否二进制、是否目录型与默认扩展名元数据；不得增删或重命名格式 ID。

#### Scenario: 格式清单与参考基线一致
- **WHEN** 用户运行 `--list-formats --json`
- **THEN** importFormats 与 exportFormats 的格式集合与参考行为基线一致，覆盖全部 60 个 ID：bcd、bdict、bdpy、bdpybin、bdsj、bdsje、bing、cjpt、cysl、dy、emoji、erbi、fit、gboard、gboardbin、ggpy、ifly、jd、jdmb、jdzm、ld2、libimebin、libimetxt、libpy、mspy、plist、pyim、pyjj、qcel、qingjiantsv、qj、qpyd、qqdy、qqpy、qqpye、qqsj、qqwb、rime、rimedb、scel、self、sgpy、sgpybin、sspy、sxpy、uwl、wanxiang、wb86、wb98、wbnewage、wetype、win10mspy、win10mspyss、win10mswb、word、xiaoxiao、xlpy、xywb、yahoo、zgpy
- **AND** 每个条目的 id、name、isBinary、extension、isDirectory 字段与参考行为基线一致，并按 sortOrder 升序排列

#### Scenario: 导入与导出方向能力保持
- **WHEN** 系统注册格式时
- **THEN** 58 个可导入格式与 51 个可导出格式的集合与参考行为基线一致，仅导出或仅导入的格式（如 erbi、emoji）不会出现在相反方向

### Requirement: 文本格式导入导出与字符编码
系统 MUST 按现有解析与输出规则处理所有文本格式，支持 BOM 与无 BOM 的 UTF-8、UTF-16LE/BE、GBK、GB2312、GB18030、Big5 等编码的输入检测与输出编码，并使输出内容、换行与 BOM 行为与现有期望文件一致。

#### Scenario: 导出文本格式编码与内容一致
- **WHEN** 将同一份 CSV 词库导出为 sgpy、qqpy、rime 等文本格式
- **THEN** 输出内容与 tests/integration/test-cases/expected 下对应期望文件逐字节一致（例如 qqpy 输出 UTF-16LE，dy 与 word 不写 UTF-8 BOM）

#### Scenario: 导入自动识别编码
- **WHEN** 导入一个无 BOM 的 GBK 或 UTF-16LE 文本词库文件
- **THEN** 系统正确识别编码并解析出与源文件一致的词条、编码与词频

#### Scenario: 自定义格式 self 读写
- **WHEN** 用户使用 `-F "213 ,nyyy"` 执行 self 格式导入或导出
- **THEN** 系统按自定义格式规范中的顺序、拼音分隔符、字段分隔符与字段位置读写词条

### Requirement: 二进制与压缩格式
系统 MUST 按现有二进制结构读写 scel、qcel、qpyd、bdict、bcd、uwl、qj、libimebin、gboard、gboardbin、ld2、rimedb 等二进制或压缩格式，正确处理 zip、zlib/deflate、zstd、Snappy 等容器与内嵌元数据，并在输入损坏时返回明确错误而非静默输出。

#### Scenario: 搜狗 scel 往返转换与元数据
- **WHEN** 导入一个合法 .scel 文件并导出为 scel，同时指定 `--dict-id`、`--dict-name`、`--dict-category`、`--dict-description`
- **THEN** 导出的 scel 可被再次导入且词条与指定元数据一致；未指定元数据时编号随机生成、名称默认“深蓝词库转换”、类别默认“自定义”

#### Scenario: 压缩格式读写
- **WHEN** 系统导入 qpyd（zlib）或 libimebin（zstd）词库，或导出 libimebin 词库
- **THEN** 解析或生成的字节结构与参考行为基线一致，并能完成导出后再导入的往返校验

#### Scenario: 损坏二进制输入报错
- **WHEN** 导入的二进制词库文件头或压缩流损坏
- **THEN** 转换返回转换失败错误并包含可读原因，不写出不完整的目标词库

### Requirement: 微信输入法目录型 LevelDB 格式
系统 MUST 支持 wetype 目录型词库的导入与导出：按平台默认路径解析词库目录、读写 LevelDB 风格键值与 Snappy/CRC32C 编码数据，并实现合并/覆盖写入、写入前备份、文件锁与输入法进程保护。

#### Scenario: 默认合并写入
- **WHEN** 用户在未指定覆盖模式且输入法进程未运行时导出到 wetype 文档
- **THEN** 系统保留既有词条，同键词频取较大值，并在写入前为词库目录创建备份

#### Scenario: 覆盖写入个人词条
- **WHEN** 用户使用 `--wetype-mode replace` 导出到 wetype 文档
- **THEN** 系统删除既有个人词条后写入导入词条，同时保留 bigram、prefix 等统计数据

#### Scenario: 词库被占用时阻止写入
- **WHEN** 词库目录被输入法进程占用或无法取得独占锁，且用户未指定 `--kill-ime`
- **THEN** 导出失败并返回提示用户关闭输入法进程的可读错误，不修改词库文件

#### Scenario: 允许结束输入法进程
- **WHEN** 词库被占用且用户指定 `--kill-ime`
- **THEN** 系统结束正在运行的输入法进程后重试写入，成功完成导出

### Requirement: 输入格式自动识别
系统 MUST 按“扩展名别名表 → 元数据扩展名最长匹配 → 文本内容嗅探”的顺序识别输入词库格式；文本嗅探基于前 5 行内容匹配现有已知文本词库样式，无法识别时返回空结果。

#### Scenario: 已知扩展名别名识别
- **WHEN** 用户选择 .scel、.qcel、.qpyd、.uwl、.bin、.dat、.bcd、.bdict、.ld2、.zip、.mb 文件
- **THEN** 系统分别识别为 scel、qcel、qpyd、uwl、sgpybin、win10mspy、bcd、bdict、ld2、gboard、jdmb

#### Scenario: 文本内容嗅探
- **WHEN** 用户选择无扩展名或未知扩展名的文本文件，其首行样式为 `ni'hao 你好`、`ni'hao,你好`、`ni'hao 你好 123`、`你ni好hao`、`你好\tni'hao\t100`、`你好\t100ni hao`、`你好 ni|hao 100`、`abcd 你好`、`nihao 你好` 之一
- **THEN** 系统分别识别为 sgpy、fit、qqpy、pyjj、zgpy、ggpy、bdsj、jd、xlpy

#### Scenario: 无法识别格式
- **WHEN** 文件扩展名不在别名与元数据扩展名中且前 5 行不匹配任何已知文本样式
- **THEN** 自动识别返回空结果，由调用方提示用户手动选择输入格式
