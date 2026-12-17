# 代理管理

[文档](../../README.zh-CN.md#文档) · [项目首页](../../README.zh-CN.md)

[English](../proxy.md) · 简体中文 · [日本語](../ja/proxy.md)

本指南对应 `main` 分支；最新发行版包含的功能请参阅[发布说明](https://github.com/zydo/cc-switch-tui/releases/latest)。

查看并控制由守护进程管理的按应用代理路由。

**功能：** 每个应用可独立启用/禁用代理、每个应用可配置监听端口、由 daemon 管理 worker、当前路由检查、首页遥测、token 统计，以及用于调试的前台运行模式。

本地代理可将 Claude Code、Codex、Gemini、Grok Build 和 Antigravity API 供应商路由到 CC-Switch TUI，适配 OpenAI Responses API 与 Chat Completions 供应商，让 Codex 使用 Anthropic Messages-compatible 供应商，并在支持的路径下接入 DeepSeek、Kimi、Qwen、OpenRouter、xAI、Groq、Mistral 等主流 OpenAI-compatible 模型。

```bash
cc-switch-tui proxy show                              # Show proxy configuration, routes, and daemon worker status
cc-switch-tui proxy enable                            # Enable the Claude proxy route (default app)
cc-switch-tui --app codex proxy enable                # Enable the Codex proxy route
cc-switch-tui --app gemini proxy disable              # Disable the Gemini proxy route
cc-switch-tui --app grokbuild proxy disable           # Disable the Grok Build proxy route
cc-switch-tui --app claude proxy config --listen-port 15821
cc-switch-tui --app codex proxy config --listen-port 15822
cc-switch-tui proxy serve --takeover claude           # Foreground debug mode; refused while daemon-managed routes are active
```

**监听地址。**代理默认监听 `127.0.0.1`。它会给收到的每个请求加上你保存的 API Key 和已登录的订阅，且不要求客户端提供密钥，因此 `proxy config --listen-address 0.0.0.0`（或其他非本机地址）会让所有能访问这台机器的设备使用它们。订阅卡片地址（`/p/…`）无论如何都只应答本机。

**网页请求与循环。**所有路由都拒绝来自网页的请求：带 `Origin` 头，或带 `Sec-Fetch-Site`、`Sec-Fetch-Mode`、`Sec-Fetch-Dest` 头的请求，或从本机发出、但 `Host` 头不是本地名称的请求（DNS 重绑定），都会得到 403，因此打开的浏览器页面无法花掉你的密钥。智能体不会发送这些头。供应商地址如果指回代理自己的监听地址，会以 400 拒绝，而不是无限循环；用量脚本也不能访问代理的端口。

普通 CLI/TUI 的代理启用/禁用操作都会通过 daemon 执行。首次启用任一应用代理路由时 daemon 会自动启动；每个活跃的受支持应用（Claude、Codex、Gemini、Grok Build、Antigravity）各有一个 worker；当没有任何活跃代理路由时 daemon 会自动退出。

> **平台支持：** 由 daemon 托管的代理依赖 Unix 域 socket 的 supervisor，**仅在 macOS 和 Linux 上可用**。Windows CLI 不提供 `daemon` 子命令，`proxy enable` 会返回 `managed sessions are only supported on unix`。Windows 上如需本地代理，请改用前台模式直接启动中转（不依赖 supervisor）：
>
> ```bash
> cc-switch-tui proxy serve --takeover claude
> ```
>
> `proxy show` 与 `proxy config` 在所有平台均可用。参见上游 issue [#294](https://github.com/SaladDay/cc-switch-cli/issues/294)。

OAuth 配置见[托管账号与 xAI 路由](accounts.md)，端口冲突处理见[故障排查](troubleshooting.md)。

Antigravity 支持 Google 原生订阅账号和可配置的 API 供应商。共享厂商模板、直连／代理要求及兼容性验证见 [Antigravity API 供应商](antigravity-providers.md)。DeepSeek 已完成真实服务验证；其它厂商预设遵循其官方协议，仍需使用对应账号验证。
