# 在 `openspec/config.yaml` 中写入项目指引

仅在用户明确要求设定长期项目规则时保存指引。请求明确时无需再次确认。

如果设置了 `root.store_id`，指引将作用于整个 store。除非请求覆盖该范围，否则写入前先询问。

只收录会改变 Agent 编写制品或执行工作流方式的约束。不要写入项目文档以及 Agent 可从代码中读取的事实，例如技术栈。

- 共享约束放在 `context` 中。每个制品都会获得这些约束，create、apply 和 archive 也一样。
- 针对单个制品的说明放在 `rules` 下，以制品 ID 为键。
- 关于如何 apply 或 archive 变更，使用 `operations.apply.guidance` 或 `operations.archive.guidance`。

```yaml
schema: spec-driven
context: |
  Write all artifacts in Spanish.
rules:
  proposal:
    - State what is out of scope.
```

先检查 `<root.path>/openspec/config.yaml`，再检查 `config.yml`。读取找到的第一个文件并保留无关设置。如果两者都不存在，则使用 `config.yaml`。
