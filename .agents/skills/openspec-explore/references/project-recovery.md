# 项目检查失败时

若某条 OpenSpec JSON 错误带 `recovery: agent`，按它的 `fix` 执行，告诉用户你做了什么，然后重试失败的命令。若恢复失败或需要你没有的权限，停下并报告错误。若 `recovery: user`，停下并把该错误及其 `fix` 展示给用户。

若 `"root": null` 且某条 `status` 错误消息以 `中声明` 或 `中的 store 声明无效` 开头，并指向本项目的 `openspec/config.yaml`（或 `config.yml`），说明项目确实在使用 OpenSpec，但其声明的 store 无法解析。在写入前停下，把该错误的 `message` 和 `fix` 展示给用户。不要走下面的分支。

否则，在没有根目录的情况下，接下来怎么做取决于这个工作流是如何被触发的：

- **自动选用**：这个工作流是你自己选的，用户没有明确要求 OpenSpec。停止使用 OpenSpec，按没安装 OpenSpec 时的平常方式回答请求，不要提及 OpenSpec 配置。
- **明确要求 OpenSpec**：用户提到了 OpenSpec、点名了这个 skill，或按名字调用了这个 skill。在写入前停下并询问如何继续：为本项目做配置（`openspec-cn init`）、指向他们已有的某个 store（`--store <id>`），还是本次请求不使用 OpenSpec 继续。等待他们的答复。

无论走哪个分支，都绝不能把创建根目录当作副作用：不要手工创建 `openspec/` 文件，也不要让 `openspec-cn new change` 之类的命令创建它。