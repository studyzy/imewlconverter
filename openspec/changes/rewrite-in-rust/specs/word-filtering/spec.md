# Spec Delta

## Purpose

定义词条过滤条件 DSL 的解析规则、FilterConfig 各开关的过滤与替换语义，以及过滤器链的执行顺序与错误报告方式。

## ADDED Requirements

### Requirement: 过滤条件 DSL 解析
系统 MUST 解析以 `|` 分隔的过滤条件串，支持 `len:min-max`、`len:min`、`rank:min-max`、`rank:min`、`rm:eng`、`rm:num`、`rm:space`、`rm:pun`；缺省上限分别为 9999 与 999999，空条件串表示不启用过滤。

#### Scenario: 解析合法过滤条件串
- **WHEN** 用户执行 `-f "len:1-100|rank:2-9999|rm:eng|rm:num"`
- **THEN** 系统生成启用长度 1-100、词频 2-9999、移除含英文与移除含数字过滤的配置

#### Scenario: 解析单边区间
- **WHEN** 用户执行 `-f "len:2"` 或 `-f "rank:5"`
- **THEN** 长度条件使用上下限 2-9999，词频条件使用上下限 5-999999

#### Scenario: 非法过滤条件返回可读错误
- **WHEN** 用户执行 `-f "len:abc-10"` 或包含未知条件的过滤串
- **THEN** 系统不抛出未处理异常，返回 invalid-filter 错误且消息包含非法片段（如 `len:abc-10`），CLI 退出码为 1

### Requirement: FilterConfig 移除类过滤
系统 MUST 支持按词条文本长度、词频值、英文、数字、空格、中文/英文标点、首字符是否为 CJK 字符以及编码是否包含非小写字母进行移除类过滤；NoFilter 为 true 时不应用任何过滤器。长度过滤以词条文本长度为口径，词频过滤以词条 Rank 数值为口径。

#### Scenario: 移除含英文、数字与空格的词条
- **WHEN** FilterConfig 启用 IgnoreEnglish、IgnoreNumber、IgnoreSpace 并输入词条“abc”“你好1”“你 好”“中国”
- **THEN** 仅“中国”被保留

#### Scenario: 移除含标点词条
- **WHEN** 启用 IgnorePunctuation，输入包含中文标点（如“，”“。”）或英文标点（如“!”、“...”、“--”）的词条与纯汉字词条
- **THEN** 含中文或英文标点的词条被移除，纯汉字词条保留

#### Scenario: 首字符非 CJK 与编码含非字母过滤
- **WHEN** 启用 IgnoreFirstCJK 时词条以字母或符号开头，或启用 IgnoreNoAlphabetCode 时词条编码含大写字母、数字或标点
- **THEN** 对应词条被移除；首字符为 CJK 或扩展 B-F 区汉字、编码全为小写字母或没有编码的词条被保留

#### Scenario: NoFilter 关闭所有过滤
- **WHEN** FilterConfig.NoFilter 为 true
- **THEN** 即使其他过滤开关为 true，也不应用任何过滤器或替换变换

### Requirement: FilterConfig 替换类变换
系统 MUST 支持从词条文本中移除英文、数字、空白字符与中英文标点的替换变换；变换后文本为空的词条被丢弃，非空词条仅修改 Word 文本并保留编码与词频。

#### Scenario: 替换移除英文与数字
- **WHEN** 启用 ReplaceEnglish 与 ReplaceNumber，输入词条“你好abc123”
- **THEN** 词条文本变为“你好”

#### Scenario: 替换后为空则丢弃
- **WHEN** 启用 ReplaceEnglish，输入词条“abc”
- **THEN** 该词条被丢弃

### Requirement: 过滤器执行顺序与批量过滤
系统 MUST 先应用全部单条过滤器，再按顺序应用全部替换变换，最后应用批量过滤器；批量过滤按词频降序保留前 `条数 × 百分比 / 100`（向下取整）条词条，百分比为 100 时不过滤。

#### Scenario: 按词频百分比保留词条
- **WHEN** 输入 10 条词频各不相同的词条并设置 WordRankPercentage 为 30
- **THEN** 仅保留词频最高的 3 条词条
