# Spec Delta

## Purpose

定义内置码表与简繁映射数据的离线可用性，以及各编码类型生成、多字词编码规则、后处理、自定义码表、自定义格式与双拼转换的行为。

## ADDED Requirements

### Requirement: 内置码表与简繁映射资源
系统 MUST 将现有码表与映射数据（WordPinyin、Shuangpin、Cangjie5、Zhengma、Erbi、Zhuyin、ChaoyinCodeMapping、ChineseCode、S2T、T2S）作为只读内嵌资源随二进制发布，运行时不得依赖外部文件或网络访问，且各格式转换之间不得共享可变状态。

#### Scenario: 离线运行无需外部码表
- **WHEN** 在无网络且仓库码表资源目录不可访问的机器上运行二进制并执行拼音、五笔、双拼或简繁转换
- **THEN** 所有依赖内置码表的转换仍能正确完成

### Requirement: 编码类型与生成规则
系统 MUST 支持现有编码类型的代码生成：拼音（含 TerraPinyin、WanxiangPinyin）、五笔 86/98/新世纪、郑码、仓颉五代、注音、青松/超强/现代/隐形二笔、超音、短语编码、自定义编码、英文与无编码；每个生成器按现有码表查询与取码规则为词条生成编码，未支持或无编码类型保持导入编码不变。

#### Scenario: 常见编码类型生成一致
- **WHEN** 对同一词条分别以拼音、五笔 86、五笔 98、五笔新世纪、郑码、仓颉五代、注音、二笔与超音为编码类型生成编码
- **THEN** 生成的编码结果与参考行为基线及保留的数据夹具/期望输出一致

#### Scenario: 无编码类型跳过生成
- **WHEN** 目标编码类型为 NoCode 或编码类型不被生成服务支持（如 UserDefinePhrase）
- **THEN** 系统不按汉字重新生成编码，保留导入时携带的编码与编码类型

### Requirement: 目标编码类型推断与覆盖
系统 MUST 在未显式指定编码类型时按输出格式推断目标编码类型：wb86/wb98/wbnewage 对应同名五笔，jd/qqwb/xywb 对应五笔 86，jdzm 对应郑码，cjpt 对应仓颉五代，wanxiang 对应万象拼音，qqdy 对应用户自定义短语，word 对应 NoCode，其余默认为拼音；显式指定的编码类型覆盖推断结果。

#### Scenario: 输出格式推断编码类型
- **WHEN** 用户未指定 `--code-type` 而输出格式为 jdzm
- **THEN** 系统按郑码生成词条编码

#### Scenario: 显式编码类型覆盖推断
- **WHEN** 用户输出格式为 rime 且指定 `--code-type wubi`
- **THEN** 系统按五笔 86 生成编码而不是默认拼音

### Requirement: 多字词编码规则与编码后处理
系统 MUST 支持多字词编码规则（如 `code_e2=p11+p12+p21+p22,code_e3=p11+p21+p31+p32,code_a4=p11+p21+p31+n11`）驱动短语编码生成，并支持编码后处理选项：是否保留英文、数字、标点，全角转半角，数字转中文，英文加下划线前缀；编码生成后为空的词条被移除。

#### Scenario: 多字词规则生成编码
- **WHEN** 用户为自定义编码指定多字词规则并转换二字词与三字词
- **THEN** 系统按规则中各部件位置拼接各字的编码部件生成对应词条编码

#### Scenario: 编码后处理开关
- **WHEN** 编码生成结果包含英文、数字、标点或全角字符，且对应后处理开关启用或禁用
- **THEN** 编码按开关组合保留或转换（如全角转半角、数字转中文、英文加下划线）

### Requirement: 自定义码表与自定义格式
系统 MUST 支持通过 `-c/--code-file` 加载 Tab 分隔的汉字→编码映射文件生成 UserDefine 编码，并支持通过 `-F/--custom-format` 解析自定义格式规范（至少 7 个字符，前 3 位为字段顺序，随后为拼音分隔符、字段分隔符、位置指示与拼音/词条/词频显示开关，如 `"213 ,nyyy"`）。

#### Scenario: 加载自定义码表生成编码
- **WHEN** 用户指定 `-t userdefine -c code.txt` 转换词库
- **THEN** 系统使用 code.txt 中每个汉字的映射为词条生成自定义编码

#### Scenario: 非法自定义格式规范
- **WHEN** 用户传入长度不足 7 或格式非法的 `-F` 值
- **THEN** 系统返回 invalid-spec 错误并说明期望格式，CLI 退出码为 1

### Requirement: 双拼方案转换
系统 MUST 在编码生成之后把拼音编码按 Shuangpin.txt 方案表替换为双拼码，支持 9 种方案（小鹤双拼、自然码、微软双拼、智能ABC、紫光拼音、拼音加加、星空键道、大牛双拼、小浪双拼）及别名 full/quanpin/xiaohe/ziranma/microsoft/ms/abc/zhinengabc/ziguang/pyjj/xingkong/daniu/xiaolang 与中文表头名；全拼表示不转换。

#### Scenario: 小鹤双拼转换
- **WHEN** 用户指定 `--shuangpin xiaohe` 把拼音词库导出为支持拼音编码的格式
- **THEN** “你好”的拼音编码替换为小鹤双拼码，例如 ni'hao → nihc，zhong'guo → vsgo

#### Scenario: 未知双拼方案
- **WHEN** 用户传入未知的 `--shuangpin` 值
- **THEN** 系统返回 invalid-shuangpin 错误，CLI 退出码为 1

#### Scenario: 双拼与不兼容编码类型冲突
- **WHEN** 用户同时指定双拼方案与非拼音编码类型
- **THEN** 系统返回 invalid-spec 错误，CLI 退出码为 1
