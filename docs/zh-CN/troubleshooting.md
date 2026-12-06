# 故障排查与常见问题

[文档](../../README.zh-CN.md#文档) · [项目首页](../../README.zh-CN.md)

[English](../troubleshooting.md) · 简体中文 · [日本語](../ja/troubleshooting.md)

本指南对应 `main` 分支；最新发行版包含的功能请参阅[发布说明](https://github.com/zydo/cc-switch-tui/releases/latest)。

<details>
<summary><b>为什么切换供应商后配置没有生效？</b></summary>

<br>

首先确认目标 CLI 已经至少运行过一次（即对应配置目录已存在）。如果应用未初始化，CC-Switch TUI 会出于安全原因跳过写入 live 文件，并提示一条 warning。请先运行一次目标 CLI（例如 `claude --help` / `codex --help` / `gemini --help` / `opencode --help` / `openclaw --help`），或为 Hermes 创建 `~/.hermes` 目录，然后再切换一次供应商。

这通常是由**环境变量冲突**引起的。如果你在系统环境变量中设置了 API 密钥（如 `ANTHROPIC_API_KEY`、`OPENAI_API_KEY`），它们会覆盖 CC-Switch TUI 的配置。

**解决方案：**

1. 检查冲突：
   ```bash
   cc-switch-tui env check --app claude
   ```

2. 列出所有相关环境变量：
   ```bash
   cc-switch-tui env list --app claude
   ```

3. 如果发现冲突，手动删除它们：
   - **macOS/Linux**：编辑 shell 配置文件（`~/.bashrc`、`~/.zshrc` 等）
     ```bash
     # Find and delete the line with the environment variable
     nano ~/.zshrc
     # Or use your preferred text editor: vim, code, etc.
     ```
   - **Windows**：打开系统属性 → 环境变量，删除冲突的变量

4. 重启终端使更改生效。

</details>

<details>
<summary><b>代理启动时报 `Address already in use`，该怎么处理？</b></summary>

<br>

这表示代理监听端口已经被其他进程占用。常见场景是升级或调试后，旧版 `cc-switch-tui daemon` / `cc-switch-tui proxy serve` 仍在后台运行，但新版进程没有接管到它。

先确认当前代理端口。默认可从 `cc-switch-tui proxy show` 里查看，例如 `configured 15822`。

**macOS / Linux：**

```bash
# See which process owns the port. Replace 15822 with your proxy port.
lsof -nP -iTCP:15822 -sTCP:LISTEN

# List cc-switch-tui processes and identify the daemon / proxy worker.
ps -axo pid,ppid,stat,command | grep '[c]c-switch'

# If the daemon is reachable, stop it cleanly first.
cc-switch-tui daemon stop

# If the daemon is not reachable but the port is still occupied, terminate the matching PIDs.
kill <worker-pid> <daemon-pid>

# If they still do not exit, force terminate them.
kill -9 <worker-pid> <daemon-pid>
```

只结束命令里明确显示为 `cc-switch-tui daemon start` 或 `cc-switch-tui proxy serve` 的进程。不要按端口号盲目结束其他应用。

**Windows：**

```powershell
netstat -ano | findstr :15822
taskkill /PID <pid> /F
```

清理后重新运行：

```bash
cc-switch-tui proxy show
cc-switch-tui
```

</details>

<details>
<summary><b>支持哪些应用？</b></summary>

<br>

CC-Switch TUI 目前支持九个 AI 编程助手：
- **Claude Code** (`--app claude`，默认)
- **Codex** (`--app codex`)
- **Antigravity** (`--app agy`)
- **Gemini** (`--app gemini`)
- **Grok Build** (`--app grokbuild`)
- **OpenCode** (`--app opencode`)
- **Hermes** (`--app hermes`)
- **OpenClaw** (`--app openclaw`)
- **Pi** (`--app pi`)

使用全局 `--app` 参数指定要管理的应用：
```bash
cc-switch-tui --app codex provider list
```

</details>

<details>
<summary><b>如何报告 bug 或请求新功能？</b></summary>

<br>

请在我们的 [GitHub Issues](https://github.com/zydo/cc-switch-tui/issues) 页面提交问题，并包含：
- 问题或功能请求的详细描述
- 复现步骤（针对 bug）
- 你的系统信息（操作系统、版本）
- 相关日志或错误信息

</details>

### Antigravity

使用 Antigravity 前请安装原生 `agy` CLI，通过 `auth agy login` 登录，或用 `auth agy import-current` 显式导入已有登录。切换账号后重启原生客户端。官方额度查询需要原生登录，显示的是**已用**百分比，agy `/usage` 显示剩余百分比。在供应商行按 `r` 刷新；后台查询不会切换账号。参见[账号与额度](accounts.md#antigravity-official-accounts)。
