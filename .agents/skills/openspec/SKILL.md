---
name: openspec
description: 任何 OpenSpec 工作的起点。对 openspec/config.yaml 的任何编辑，哪怕只改一条规则，都使用本 skill。当用户提出 OpenSpec 相关请求却没有点名某个 skill、不确定在 OpenSpec 里该怎么做、询问某个变更的进展或下一步、或一次要求多个 OpenSpec 步骤时使用。用户只说 "openspec" 且没有更具体的 OpenSpec skill 匹配时也使用。
allowed-tools: Bash(openspec-cn:*)
license: MIT
compatibility: 需要 openspec-cn CLI。
metadata:
  author: openspec
  version: "1.0"
  references: "dfe216e60806"
---

OpenSpec 帮助人与编程 Agent 就软件该做什么达成一致，并在代码变化后保持这份共识为真。每个变更都规划为对 specs 的一次更新，在写代码前经过评审，构建完成后再合并进 specs。

使用与请求匹配的 reference 或工作流 skill。

**OpenSpec 如何组织**

- `openspec/specs/` 记录系统当下的行为。
- `openspec/changes/<name>/` 存放一个计划中的变更：proposal、spec 更新、design 和 tasks。
- 一个变更通常经历：探索（可选）、提案、实施、验证（可选）、归档。归档会更新 specs，并把变更移到 `openspec/changes/archive/`。

**项目检查：** 常规帮助、安装与故障排查（`references/answers.md`）不需要项目根目录。对于项目相关的请求，在回答、判断 OpenSpec 是否适用或挑选工作流之前先检查根目录：运行 `openspec-cn list --json`（当选择了 store 时加上 `--store <id>`，因为此时 store 就是根目录）。即使命令以非零状态退出，也要读取 JSON。

若某条 OpenSpec JSON 错误带 `recovery: agent`，就按它的 `fix` 执行，告诉用户你做了什么，然后重试失败的命令。若恢复失败或需要你没有的权限，就停下并报告错误。若为 `recovery: user`，就停下并把该错误及其 `fix` 展示给用户。

若 `root` 是对象，继续。若 `"root": null`，在假定项目未初始化之前先检查状态。像 `openspec-cn new change` 这样的命令会把创建根目录当作副作用。

若 `"root": null` 且某条 `status` 错误消息包含 `中声明` 或 `中的 store 声明无效`，并指向本项目的 `openspec/config.yaml`（或 `config.yml`），说明本项目确实通过它声明的某个 store 在使用 OpenSpec，只是本机无法解析该 store（store 未注册，或 `store:` 行格式有误）。停下，把该错误的 `message` 和 `fix` 展示给用户。不要走下面的分支。

否则，在没有根目录的情况下，接下来怎么做取决于这个工作流是如何被触发的：

- **自动选用**：这个工作流是你自己选的，用户没有提到 OpenSpec、没有点名这个 skill，也没有按名字调用这个 skill。停止使用 OpenSpec，按平常方式回答请求，就像没安装 OpenSpec 一样。不要要求他们做任何配置，也不要提及 OpenSpec 配置。
- **明确要求 OpenSpec**：用户提到了 OpenSpec、点名了这个 skill，或按名字调用了这个 skill。停下并询问如何继续：为本项目做配置（`openspec-cn init`）、指向他们已有的某个 store（`--store <id>`），还是本次请求不使用 OpenSpec 继续。等待他们的答复。

无论走哪个分支，都绝不能把创建根目录当作副作用：在用户要求之前不要运行 `openspec-cn init`，不要手工创建 `openspec/` 文件，也不要让任何命令创建它。

**读取匹配的参考**

- 进展或下一步 → `references/where-things-stand.md`
- 在 `openspec/config.yaml` 或 `config.yml` 中写入或编辑项目指引 → `references/project-config.md`
- 常规帮助、设置、lifecycle 动作或故障排查 → `references/answers.md`

**挑选 skill**

当用户要求做事时，找到匹配的那一行，然后使用对应的 skill 并按它的步骤操作。

| 用户想要 | 使用 |
|---|---|
| 在决定构建什么之前，把一个想法或问题想清楚 | `openspec-explore` |
| 描述要构建什么，并一次拿到完整计划：proposal、specs、design、tasks | `openspec-propose` |
| 启动一个变更，逐个制品撰写计划 | `openspec-new-change` |
| 撰写变更的下一个制品 | `openspec-continue-change` |
| 一次写完所有剩余制品 | `openspec-ff-change` |
| 修订已有变更的计划 | `openspec-update-change` |
| 实施变更的任务 | `openspec-apply-change` |
| 归档前把代码与变更逐项核对 | `openspec-verify-change` |
| 从变更更新主 specs，同时保持变更开启 | `openspec-sync-specs` |
| 完成变更并归档 | `openspec-archive-change` |
| 一次归档多个已完成的变更 | `openspec-bulk-archive-change` |
| 在引导下完整走一遍 OpenSpec | `openspec-onboard` |

- 如果一个请求可能对应多行，就点名这些选项，问用户要哪一个。
- 如果所需的 skill 不可用，就在该步停下，告诉用户用 `openspec-cn config profile` 添加哪个 skill，再运行 `openspec-cn update`。除非用户明确要求替代方案，否则不要换用其他工作流。

**一次做多步**

如果请求包含多步，例如"实现这个变更，然后归档它"，就按顺序、一次一个 skill 地完成。遵循每个 skill 的指令，完成一个再开始下一个。若某个 skill 需要用户输入或不可用，就停下并说明还剩下什么。若已知后续某个 skill 不可用，在开始前就提出来。
