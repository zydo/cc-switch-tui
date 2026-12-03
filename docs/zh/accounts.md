# 托管账号与 xAI 路由

[文档](../../README_ZH.md#文档) · [项目首页](../../README_ZH.md) · [English](../accounts.md)

本指南对应 `main` 分支；最新发行版包含的功能请参阅[发布说明](https://github.com/zydo/cc-switch-tui/releases/latest)。

<a id="managed-accounts"></a>

## 托管账号

本地管理 ChatGPT/Codex OAuth 账号，并在供应商配置中复用；也可以通过本地代理将 Codex OAuth 账号作为 Claude Code 供应商使用。

**功能：** 设备码登录、账号列表、默认账号选择、账号移除，以及无需在每个供应商里复制长期 token 的账号绑定。

```bash
cc-switch-tui auth status                # Show ChatGPT/Codex account status
cc-switch-tui auth login                 # Sign in with ChatGPT/Codex OAuth
cc-switch-tui auth login --account-id <id> # Reauthenticate an existing account, preserving bindings
cc-switch-tui auth list                  # List signed-in accounts
cc-switch-tui auth default <account-id>  # Set the default account
cc-switch-tui auth remove <account-id>   # Remove an account
cc-switch-tui auth logout                # Remove all ChatGPT/Codex auth data
```

不带供应商的 `auth` 子命令管理 ChatGPT/Codex 账号，保持向后兼容。相同的操作也按供应商对称提供：

```bash
cc-switch-tui auth codex login           # Same as `auth login` (alias: auth openai ...)
cc-switch-tui auth xai login             # Sign in to xAI (Grok) with the device flow
cc-switch-tui auth xai status
cc-switch-tui auth xai logout            # Remove managed xAI auth data
```

同一 ChatGPT workspace 的不同成员使用独立的本地账号 ID。旧版托管账号升级后需要重新认证：运行 `cc-switch-tui auth list` 获取 ID，再执行 `cc-switch-tui auth login --account-id <id>`；也可以在 TUI 的账号操作菜单选择「重新认证」。请登录原账号对应的 workspace 和用户，原有供应商绑定会保留。

<a id="xai--grok-oauth-routing"></a>

## xAI / Grok OAuth 路由

Claude Code 和 Codex 的 `xai-oauth` 模板需要本地代理。Grok Build Official 可以直接使用原生登录，也可以通过代理使用托管路由。

### 复用已有登录

如果已经执行过 `grok login`，未显式绑定账号的路由在没有可用托管 xAI 账号时可以复用该登录。接管前必须成功刷新 token 并验证账号身份。显式绑定的供应商不会悄悄切换到另一个原生账号；原生凭据只能修复同一账号。也可以单独执行 `cc-switch-tui auth xai login` 登录。

刷新原生凭据时可能更新 `~/.grok/auth.json`，同时保留并发发生的登录变更。切换供应商或关闭路由不会退出 Grok 登录。`cc-switch-tui auth xai logout` 清除的是管理器的 xAI 账号存储，不会清除 Grok 原生登录；后续路由仍可能再次接管该登录。

### 配置路由

```bash
cc-switch-tui --app claude provider add --name "xAI Grok" --id xai-claude --template xai-oauth
cc-switch-tui --app claude provider switch xai-claude
cc-switch-tui --app claude proxy enable

cc-switch-tui --app codex provider add --name "xAI Grok" --id xai-codex --template xai-oauth
cc-switch-tui --app codex provider switch xai-codex
cc-switch-tui --app codex proxy enable

cc-switch-tui --app claude provider quota xai-claude
cc-switch-tui --app codex provider quota xai-codex
```

Codex 模板会发布 Grok 模型目录，不需要 ChatGPT 登录。额度查询使用绑定账号并显示周窗口，不会虚构五小时窗口。没有托管账号时，原生官方额度查询可以只读方式读取 Grok 的凭据文件。

Grok Build Official 也支持托管路由：

```bash
cc-switch-tui --app grokbuild provider switch grokbuild-official
cc-switch-tui --app grokbuild proxy enable
grok -p "Reply with exactly GROK-OK; do not use tools."
cc-switch-tui --app grokbuild proxy disable
```

关闭此路由会移除仅用于实时配置的私有模型档案，并恢复原生配置。如果 Grok Build 缓存了旧配置，请重启它。

### TUI 选择与代理要求

需要路由的供应商显示 **需要路由** 标记。选择模板或保存、编辑、复制供应商时不会弹出路由提示。添加或复制需要路由的供应商只保存记录，不会激活。显式选择或启动这类供应商时，才会按需提示开启路由。编辑已激活的供应商且路由就绪时，仍会同步其配置。CLI 命令也可能输出路由提示；使用 `proxy enable` 激活路由。

### 搜索与用量

Grok Official 代理档案启用后端搜索，并保留 MCP 服务器及用户的搜索模型设置。代理不会强制工具优先级：Grok 仍可能选择 Tavily 等已配置的 skill。

**Proxy Dashboard** 显示请求活动。**Usage** 记录上游响应提供的 token 数，包括 Responses API 的 JSON 和流式响应；缺失的 token 数不会被估算，缓存 token 不会重复计数。订阅**额度**是独立的账号级限制，因此这些显示不一定同步变化。

### 凭据与故障排查

单独的 `proxy serve` 只启动调试服务器，不改写客户端配置。通常使用 `proxy enable`；没有托管会话时，也可显式使用 `proxy serve --takeover claude` / `--takeover codex`。托管 OAuth token 私密保存（0600），与客户端配置分开；被接管的原生登录也仍保存在 Grok 凭据文件中。worker 通过跨进程锁协调刷新。即使修改供应商的 URL 或 API 格式，API 请求仍固定发往 xAI 官方地址。

更新二进制后，请重启旧 TUI 会话并关闭再开启托管路由，让 worker 加载更新。HTTP 403 `personal-team-blocked:spending-limit` 表示账号支出限制拒绝请求，不代表模型生成成功。重试前请检查账号限制和订阅额度。

daemon 控制与平台支持见[代理管理](proxy.md)。
