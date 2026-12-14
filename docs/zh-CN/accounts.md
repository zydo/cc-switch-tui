# 托管账号与 xAI 路由

[文档](../../README.zh-CN.md#文档) · [项目首页](../../README.zh-CN.md)

[English](../accounts.md) · 简体中文 · [日本語](../ja/accounts.md)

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

<a id="cross-subscription-routing"></a>

## 在 Grok Build 或 Antigravity 中使用其它订阅

订阅卡片无需手动添加，订阅登录后会自动出现。每个登录的账号都是一张独立的卡片，按登录命名（**Codex Sign On**、**Grok Sign On**），在其他卡片显示 URL 的位置显示它的账号。登录 ChatGPT 后（`cc-switch-tui auth codex login`，或在 Codex CLI 中 `codex login`），Claude Code、Grok Build、Antigravity、OpenCode、Hermes、OpenClaw 和 Pi 会为每个账号列出一张 **Codex Sign On** 卡片；登录 xAI 后（`cc-switch-tui auth xai login`，或 `grok login`），Claude Code、Codex、Antigravity、OpenCode、Hermes、OpenClaw 和 Pi 会为每个账号列出一张 **Grok Sign On** 卡片。订阅所属的应用自己登录：它的 **Sign On** 卡片就是它自己的登录（Codex 中的 Codex Sign On，Grok Build 中的 Grok Sign On）。其他账号在那里也是卡片：在 Codex 中，它用该账号登录 Codex；在 Grok Build 中，它经代理使用。Claude Code 和 Antigravity 的登录只用于它们自己。在 cc-switch-tui 保存任何账号之前，应用自己的登录会作为一张跟随默认账号的卡片提供。经代理的卡片显示“需要路由”；选中时会提示开启代理。在 OpenCode、Hermes、OpenClaw 和 Pi 中，订阅卡片写的是它在本地代理上的地址，只要其中任何一个应用的配置里写着这样的卡片，代理守护进程就会用一个专门的工作进程（端口 15826）应答这个地址（[架构](architecture.md#providers-sign-ins-and-apps)）。如需按 API 用量使用 OpenAI 或 xAI 模型，请用对应的 key 添加自定义供应商。

```bash
cc-switch-tui auth codex login
cc-switch-tui --app grokbuild provider list   # 列出 Codex 卡片
cc-switch-tui --app agy provider list         # 列出 Codex Sign On 卡片；登录 xAI 后还有 Grok Sign On
```

启动 `grok` 或 `agy` 前，选中保存的供应商并开启对应应用的代理。令牌保存在托管账号中，客户端配置只写占位凭据。未显式绑定账号时使用默认托管账号；如果还没有托管账号，则使用已经完成的 `codex login`。额度查询使用该账号。选中这条路由时，Grok Build 和 Antigravity 会把该账号可见的 GPT 模型（例如 Sol、Terra、Luna、Astra）作为各自独立的选项列出，并隐藏应用自己的模型。Grok Build 还会为每个模型提供不超过其最大窗口的 `/context-window` 选项：最大窗口至少为 500K 的模型可选 256K 和 500K，最大窗口达到 1M 的模型另可选 1M；更小的模型只保留单一窗口。账号目录尚未就绪时，保存的模板仍默认使用 GPT-6.2 Sol 和 1M 上下文；目录就绪后，默认值改用各模型自己的最大窗口。xAI 使用 Grok 4.7 和 500K。编辑保存会保留所选模型的设置。Claude Code 的 Codex 模板将 Fable 映射到 Astra，Opus/Sonnet 映射到 Sol，Haiku 映射到 Luna。所有标记为需要本地路由的供应商都遵循同样的激活规则：选中只记录选择，开启该应用的代理后才会写入。更改默认托管账号或移除账号不会重写已激活的路由；之后请重新开启路由或重启代理守护进程，使发布的模型和请求使用新账号。

通过本工具路由 ChatGPT/Codex 或 xAI/Grok 订阅的供应商许可尚未得到核实。参见[订阅兼容性](subscription-compatibility.md)。


<a id="xai--grok-oauth-routing"></a>

## xAI / Grok OAuth 路由

`cc-switch-tui auth xai login` 和 `grok login` 仍是登录命令。账号可以在 The X Subscription 上，也可以在仍在续费的 SuperGrok、Grok Build 或 X Premium 上。本工具读取账号报告的额度，套餐保持原样。这里的 Grok Build 是终端（`grok`，`~/.grok`）。桌面应用是另一个 Grok Build 界面。参见[订阅兼容性](subscription-compatibility.md)。

Claude Code 和 Codex 的 Grok Sign On 卡片需要本地代理。Grok Build 的 Grok Sign On 可以直接使用原生登录，也可以通过代理使用托管路由。

### 复用已有登录

如果已经执行过 `grok login`，未显式绑定账号的路由在没有可用托管 xAI 账号时可以复用该登录。接管前必须成功刷新 token 并验证账号身份。显式绑定的供应商不会悄悄切换到另一个原生账号；原生凭据只能修复同一账号。也可以单独执行 `cc-switch-tui auth xai login` 登录。

刷新原生凭据时可能更新 `~/.grok/auth.json`，同时保留并发发生的登录变更。切换供应商或关闭路由不会退出 Grok 登录。`cc-switch-tui auth xai logout` 清除的是管理器的 xAI 账号存储，不会清除 Grok 原生登录；后续路由仍可能再次接管该登录。

### 配置路由

```bash
cc-switch-tui --app claude provider list            # 查看 Grok Sign On 卡片的 ID
cc-switch-tui --app claude provider switch <id>
cc-switch-tui --app claude proxy enable
cc-switch-tui --app claude provider quota <id>
```

Codex 用法相同，改用 `--app codex`。Codex 的卡片会发布 Grok 模型目录，不需要 ChatGPT 登录。额度查询使用绑定账号并显示周窗口，不会虚构五小时窗口。没有托管账号时，原生官方额度查询可以只读方式读取 Grok 的凭据文件。

Grok Build 的 Grok Sign On 也支持托管路由：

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

Grok Sign On 代理档案启用后端搜索，并保留 MCP 服务器及用户的搜索模型设置。代理不会强制工具优先级：Grok 仍可能选择 Tavily 等已配置的 skill。

**Proxy Dashboard** 显示请求活动。**Usage** 记录上游响应提供的 token 数，包括 Responses API 的 JSON 和流式响应；缺失的 token 数不会被估算，缓存 token 不会重复计数。订阅**额度**是独立的账号级限制，因此这些显示不一定同步变化。

### 凭据与故障排查

单独的 `proxy serve` 只启动调试服务器，不改写客户端配置。通常使用 `proxy enable`；没有托管会话时，也可显式使用 `proxy serve --takeover claude` / `--takeover codex`。托管 OAuth token 私密保存（0600），与客户端配置分开；被接管的原生登录也仍保存在 Grok 凭据文件中。worker 通过跨进程锁协调刷新。即使修改供应商的 URL 或 API 格式，API 请求仍固定发往 xAI 官方地址。

更新二进制后，请重启旧 TUI 会话并关闭再开启托管路由，让 worker 加载更新。HTTP 403 `personal-team-blocked:spending-limit` 表示账号支出限制拒绝请求，不代表模型生成成功。重试前请检查账号限制和订阅额度。

daemon 控制与平台支持见[代理管理](proxy.md)。

<a id="antigravity-official-accounts"></a>

## Antigravity 官方账号

Antigravity 支持 Google 原生订阅账号和可配置的 API 供应商。共享厂商模板、直连／代理要求及兼容性验证见 [Antigravity API 供应商](antigravity-providers.md)。DeepSeek 已完成真实服务验证；其它厂商预设遵循其官方协议，仍需使用对应账号验证。

使用 `--app agy` 选择 Antigravity，别名为 `antigravity`、`antigravity-cli`。Google 订阅账号通过已安装的 `agy` CLI 原生浏览器流程登录；新登录前请先安装该 CLI。

```bash
cc-switch-tui auth agy status
cc-switch-tui auth agy login
cc-switch-tui auth agy import-current
cc-switch-tui auth agy list
cc-switch-tui auth agy switch <account-id>
cc-switch-tui auth agy remove <account-id>
cc-switch-tui --app agy
```

仅在显式导入时收录已有原生登录。删除托管账号不会注销原生客户端。在 TUI 托管账号页面，`i` 导入当前原生登录，登录期间按 `p` 粘贴浏览器回调 URL。

Antigravity 的MCP、提示词和技能使用 `~/.gemini/config/`，与 Gemini CLI 的 `.env` 和 OAuth 凭据分开。托管账号记录保存在 CC-Switch TUI 私有配置目录中。

保存或重命名供应商不会切换 Google 原生账号；请显式激活供应商以应用账号绑定。切换后请重启已有 Antigravity CLI／桌面会话。

中断的激活会保留私有恢复记录。自动恢复不会覆盖原生凭据；若账号与已提交配置无法核对，错误提示会给出 `auth agy list`、`auth agy switch <account-id>` 和 `auth agy import-current` 等显式恢复操作。账号命令不依赖应用数据库启动恢复，完成后请重新激活所需供应商。

可在 TUI 的会话页面或现有会话命令中查看 Antigravity 历史：

```bash
cc-switch-tui --app agy sessions list
cc-switch-tui --app agy sessions sync-usage
cc-switch-tui --app agy provider fetch-models agy-official
cc-switch-tui --app agy provider quota agy-official
```

原生订阅模型发现使用 `agy models`，只读取当前原生账号的模型目录，不切换账号，也不选择模型。

用量从原生会话日志导入。原生桌面端／ACP 会话可读取；仅对支持的 CLI 会话来源提供删除和 CLI 恢复。不自动扫描上游管理器的私有 profile 目录。

Antigravity CLI Sign On 卡片无需配置用量脚本即可查询额度。查询使用原生 `agy --print /usage --output-format json`：Gemini 与 Claude/GPT 共享组分别保留五小时和周额度（若返回 Gemini Argon 的独立窗口，也单独显示）。CLI 和 TUI 显示已用百分比及重置时间；全满且没有计划重置时间的额度不显示倒计时。查询保留显式账号绑定：非当前账号使用最近缓存的额度，不会切换原生登录。API 网关启用期间不实时查询官方额度。参见[官方模型额度文档](https://antigravity.google/docs/cli/commands/usage)。
