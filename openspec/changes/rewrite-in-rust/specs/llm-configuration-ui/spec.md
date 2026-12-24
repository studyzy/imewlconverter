# Spec Delta

## MODIFIED Requirements

### 需求：API Key 屏蔽显示
系统在显示 API Key 时必须使用掩码（如星号）隐藏真实内容，防止泄露。

#### 场景：查看配置
- **当** 用户打开配置窗口查看已保存的设置
- **那么** API Key 文本框必须以密码字符显示内容

## REMOVED Requirements

### 需求：LLM 参数配置界面 (GUI)
**Reason**: WinForms 与 Avalonia (Mac) 两套 GUI 被统一的 Slint 跨平台 GUI 替换。
**Migration**: 使用新增需求“统一 GUI 的 LLM 配置界面”，LLM 配置迁移到统一用户配置存储。

## ADDED Requirements

### Requirement: 统一 GUI 的 LLM 配置界面
系统 MUST 在统一的 Slint 跨平台 GUI（Windows、macOS、Linux）的词频生成设置中提供 LLM API 地址（Endpoint）、API Key 和模型名称（Model Name）控件，并将配置持久化到用户配置目录供下次启动加载。

#### Scenario: 在统一 GUI 中保存 LLM 配置
- **WHEN** 用户在统一 Slint GUI 的 LLM 设置中输入有效的 Endpoint、Key 和 Model 并确认
- **THEN** 系统持久化这些设置并在下次打开配置界面或重启应用后恢复
- **AND** 后续词频生成使用保存的 LLM 配置

#### Scenario: 任一平台应用 LLM 配置
- **WHEN** 用户在 Windows、macOS 或 Linux 任一平台 GUI 中输入有效 LLM 配置并确认
- **THEN** 系统应用这些设置并按其生成词频
