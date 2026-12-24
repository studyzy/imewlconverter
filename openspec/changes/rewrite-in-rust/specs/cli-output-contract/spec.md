# Spec Delta

## Purpose

定义 CLI 面向脚本与 AI 代理的稳定输出契约：退出码、机器可读 JSON、格式清单、人类可读文案、进度通道与调试环境变量行为。

## ADDED Requirements

### Requirement: CLI 退出码契约
系统 MUST 使用稳定的退出码：0 表示成功；1 表示用法或参数错误（缺失必填项、未知格式 ID、过滤/格式规范/词频/双拼参数语法错误）；2 表示输入错误（输入文件不存在或不可读、转换失败）；3 表示部分失败（至少一个文件成功且至少一个文件失败）；4 表示未捕获内部错误。

#### Scenario: 成功转换退出码为 0
- **WHEN** 用户执行合法的 scel 到 self 转换命令
- **THEN** 进程退出码为 0

#### Scenario: 用法错误退出码为 1
- **WHEN** 用户缺少必填选项、指定未知输入格式或传入非法过滤参数
- **THEN** 进程退出码为 1

#### Scenario: 输入错误退出码为 2
- **WHEN** 用户指定的输入文件不存在
- **THEN** 进程退出码为 2

#### Scenario: 部分失败退出码为 3
- **WHEN** 多文件转换中部分文件失败且至少一个文件成功
- **THEN** 进程退出码为 3

#### Scenario: 内部错误退出码为 4
- **WHEN** 转换过程中发生未捕获的内部错误
- **THEN** 进程退出码为 4，且默认不输出堆栈

#### Scenario: 错误码到退出码的映射
- **WHEN** 转换以 `error.code` 为 conversion-failed 或 input-not-found 的结果失败
- **THEN** 进程退出码为 2；`error.code` 为 internal-error 时退出码为 4；其余 error.code 退出码为 1

### Requirement: JSON 成功输出契约
系统 MUST 在指定 `--json` 且成功时向标准输出写入单个 JSON 对象，包含 `schema`（值为 1）、`ok`（true）与 `result` 对象，其中包含 `imported`、`exported`、`filtered`、`outputs`（每项含 `path` 与 `entries`）与 `errors`（每项含 `file`、`message`、`exceptionType`）。

#### Scenario: JSON 成功输出结构
- **WHEN** 用户以 `--json` 执行一次成功转换并指定输出路径
- **THEN** 标准输出为包含 schema=1、ok=true 与 result 各字段的格式化 JSON，outputs 包含该输出路径与导出条数

#### Scenario: JSON 模式下不混入进度文本
- **WHEN** 用户以 `--json` 执行转换且未指定 `--verbose`
- **THEN** 标准输出仅包含合法 JSON，标准错误不输出进度文本

### Requirement: JSON 失败输出契约
系统 MUST 在指定 `--json` 且失败时向标准输出写入包含 `schema`（1）、`ok`（false）与 `error` 对象的 JSON，其中 `error.code` 取值为 missing-option、unknown-format、invalid-filter、invalid-spec、invalid-rank、invalid-shuangpin、input-not-found、conversion-failed、internal-error 之一，并包含 `target`（适用时）与 `message`。

#### Scenario: 未知格式的 JSON 错误
- **WHEN** 用户以 `--json -i no-such-format` 执行转换
- **THEN** 标准输出 JSON 的 ok 为 false、error.code 为 unknown-format，进程退出码为 1

#### Scenario: 非法词频参数的 JSON 错误
- **WHEN** 用户以 `--json -r baidu` 执行转换
- **THEN** 标准输出 JSON 的 error.code 为 invalid-rank，target 指向 `--rank-generator`，进程退出码为 1

#### Scenario: 输入文件不存在的 JSON 错误
- **WHEN** 用户以 `--json` 指定不存在的输入文件
- **THEN** 标准输出 JSON 的 error.code 为 input-not-found，进程退出码为 2

### Requirement: 格式清单输出契约
系统 MUST 在 `--list-formats` 时按 sortOrder 升序输出导入与导出格式清单；人类可读模式输出“支持的输入格式：”与“支持的输出格式：”两段，每行以两个空格开头、id 左对齐 15 列后接显示名；JSON 模式输出 schema、ok、importFormats 与 exportFormats，每项含 id、name、isBinary、extension、isDirectory。

#### Scenario: 人类可读格式清单
- **WHEN** 用户执行 `--list-formats`
- **THEN** 标准输出包含两段标题及按排序输出的格式行，进程退出码为 0

#### Scenario: JSON 格式清单
- **WHEN** 用户执行 `--list-formats --json`
- **THEN** 标准输出为包含 schema=1、ok=true、importFormats 与 exportFormats 的 JSON，条目字段完整且顺序与人类可读模式一致

### Requirement: 人类可读输出与错误消息
系统 MUST 在人类可读模式下把成功摘要写入标准输出（“转换完成: 导入 X 条, 过滤 Y 条, 导出 Z 条”），把错误写入标准错误并对可读错误输出“错误: <消息>”与“使用 --help 查看帮助信息”；检测到旧冒号参数格式时输出迁移提示（含旧/新参数对照与 MIGRATION.md 指引）并以退出码 1 结束。

#### Scenario: 成功摘要文案
- **WHEN** 转换完成且未指定 `--json`
- **THEN** 标准输出包含格式为“转换完成: 导入 N 条, 过滤 M 条, 导出 K 条”的摘要行

#### Scenario: 错误消息格式
- **WHEN** 用户以未知输入格式执行转换
- **THEN** 标准错误包含“错误: <可读消息>”与“使用 --help 查看帮助信息”，且错误消息包含问题定位信息

#### Scenario: 旧参数格式检测
- **WHEN** 用户执行 `imewlconverter -i:scel input.scel`
- **THEN** 系统输出旧参数迁移提示，包含 `-i:<format>  →  --input-format <format>  或  -i <format>` 等对照行，进程退出码为 1

### Requirement: 进度输出与详细日志
系统 MUST 把进度消息写入标准错误：消息以「正在导入文件 i/N: <文件名>」（每个输入文件一次）、「正在生成词频...」（一次）、「正在生成编码...」（按词条约 1% 间隔节流，可多次）与「正在导出 N 条词条...」（一次）为准，过滤、简繁转换、双拼与去空编码阶段不输出进度；标准错误连接到终端且未指定 `--verbose` 时以回车行内刷新；标准错误被重定向时默认静默，指定 `--verbose` 时逐行输出；`--json` 模式下默认不输出进度，指定 `--verbose` 时恢复逐行进度输出。

#### Scenario: 终端进度行内刷新
- **WHEN** 标准错误连接到终端且未指定 `--json`
- **THEN** 进度以回车行内刷新方式更新同一行，不逐行累积输出

#### Scenario: 重定向时默认安静
- **WHEN** 用户在脚本中重定向标准错误运行转换且未指定 `--verbose`
- **THEN** 标准错误不出现进度行

#### Scenario: 详细模式输出进度
- **WHEN** 用户指定 `--verbose` 或以 `--json --verbose` 运行转换
- **THEN** 标准错误逐行输出进度消息，依次为「正在导入文件 1/N: <文件名>」、「正在生成词频...」、按词条/批次多次出现的「正在生成编码...」与「正在导出 N 条词条...」，且不出现过滤、简繁转换、双拼、去空编码阶段消息

### Requirement: 环境变量与调试输出
系统 MUST 支持环境变量 `IMEWL_LLM_KEY` 作为 `--llm-key` 的缺省 API Key，并支持 `IMEWL_DEBUG=1` 在内部错误时输出堆栈信息；未设置 `IMEWL_DEBUG` 时错误输出不得泄漏堆栈帧。

#### Scenario: 环境变量提供 LLM Key
- **WHEN** 用户设置 `IMEWL_LLM_KEY` 并执行 `-r llm` 且未传 `--llm-key`
- **THEN** 系统使用环境变量中的 Key 调用 LLM，不报缺少 Key 错误

#### Scenario: 默认不泄漏堆栈
- **WHEN** 用户触发内部错误且未设置 `IMEWL_DEBUG`
- **THEN** 错误输出仅包含可读消息，不包含 backtrace 帧或堆栈帧标记

#### Scenario: 调试模式输出堆栈
- **WHEN** 用户设置 `IMEWL_DEBUG=1` 并触发内部错误
- **THEN** 错误输出包含堆栈信息以便定位问题
