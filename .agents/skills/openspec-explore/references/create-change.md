# 创建新变更

创建该变更，以及用户请求或接受的制品。

1. 运行 `openspec-cn instructions create --json`。若返回 `lifecycleError`，报告其 `issues` 与 `fix`，并在创建任何文件前停下。若返回 `lifecycle`，按 `lifecycle.handling` 执行下一步前后的动作。若某个动作失败，保留该变更并报告发生的情况。
2. 运行 `openspec-cn new change "<name>"`。
3. 按依赖顺序，对每个请求的制品运行 `openspec-cn instructions "<artifact-id>" --change "<name>" --json`，并遵循其 `instruction` 与 `template`。写入 `resolvedOutputPath`。当它是 glob 时，在 `changeRoot` 内选定一个具体路径，并验证解析符号链接后它仍位于 `changeRoot` 之内；若不是，停下并告知用户。

当某制品自身的 `instruction` 声明此变更不需要它时跳过，并告知用户。仅因被跳过的制品而 `blocked` 的制品仍可写入。若请求的制品被用户未请求的前置制品阻塞，解释该依赖并在创建之前询问。

当 `openspec-cn status --change "<name>" --json` 显示每个请求的制品都为 `done`，或按上述方式跳过时停下。说明还剩哪些规划工作，以及实现要从离开探索模式后的任务开始。