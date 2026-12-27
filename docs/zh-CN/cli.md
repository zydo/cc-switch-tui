# 命令行指南

[文档](../../README.zh-CN.md#文档) · [项目首页](../../README.zh-CN.md)

[English](../cli.md) · 简体中文 · [日本語](../ja/cli.md)

本指南对应 `main` 分支；最新发行版包含的功能请参阅[发布说明](https://github.com/zydo/cc-switch-tui/releases/latest)。

<a id="getting-started"></a>

## 入门

```bash
cc-switch-tui provider list              # List providers
cc-switch-tui provider switch <id>       # Switch provider
cc-switch-tui use <id>                   # Switch provider (shortcut)
cc-switch-tui provider export <id>       # Export a Claude provider to a standalone settings file
cc-switch-tui provider stream-check <id> # Check provider endpoint connectivity
cc-switch-tui start claude <id>          # Launch Claude with this provider without switching globally (macOS/Linux)
cc-switch-tui start codex <id>           # Launch Codex with this provider without switching globally (macOS/Linux)
cc-switch-tui start codex <id> --shared-sessions # Share persistent Codex history across providers (macOS/Linux)
cc-switch-tui start claude <id> --dry-run # Preview the launch without starting Claude (macOS/Linux)
cc-switch-tui auth list                  # List managed ChatGPT/Codex OAuth accounts
cc-switch-tui sessions list --all        # Review saved assistant sessions
cc-switch-tui sessions sync-usage --all  # Import local session token/cost usage
cc-switch-tui config webdav show         # Inspect WebDAV sync settings
cc-switch-tui env tools                  # Check local CLI tools
cc-switch-tui mcp sync                   # Sync MCP servers
cc-switch-tui proxy show                 # Inspect proxy routes and status

# Use the global `--app` flag to target specific applications:
cc-switch-tui --app claude provider list    # Manage Claude providers
cc-switch-tui mcp sync                     # Sync MCP configuration across all supported apps
cc-switch-tui --app gemini prompts list     # List Gemini prompts
cc-switch-tui --app hermes provider list    # Manage Hermes providers
cc-switch-tui --app openclaw provider list  # Manage OpenClaw providers
cc-switch-tui --app grokbuild provider list # Manage Grok Build providers
cc-switch-tui --app agy provider list       # Manage Antigravity official accounts
cc-switch-tui --app pi provider list        # Manage Pi providers

# Supported apps: `claude` (default), `codex`, `gemini`, `grokbuild`, `agy`, `opencode`, `hermes`, `openclaw`, `pi`
```

在 macOS/Linux 上，需要在多个终端同时使用不同供应商时，请使用 `cc-switch-tui start`。它只影响由该命令启动的 Claude 或 Codex 会话；`provider switch` 和 `use` 仍会切换全局供应商。在 TUI 的供应商页选中供应商后按 `o`，效果相同。

临时 CLI 启动要求管理器数据库已初始化且结构版本为当前版本，并且供应商支持直连。需要路由的供应商会在启动恢复之前被只读检查拒绝；如需初始化或迁移数据库，请先正常运行管理器。对于需要路由的供应商，TUI 的 `o` 菜单还提供明确标注的“开启 Proxy、全局切换并启动”选项；该选项不是隔离的临时启动。

在 macOS/Linux 上，为 `start codex` 添加 `--shared-sessions`，即可共享当前配置的 Codex 目录中的会话、归档会话和 SQLite 历史索引。各供应商使用该目录下 `.cc-switch-tui-launches/` 中独立、持久化的私有目录；Codex 会通过这些目录记录会话路径，因此请保留它们。不同供应商可以并行运行；同一供应商已有共享实例运行时，会拒绝第二次共享启动。原生 Codex 的会话写锁也会共享，因此切换供应商继续同一会话前，请先退出原会话。登录变更会回写到对应供应商，启动专用配置不会写回供应商设置。支持透传 `--model`、`resume` 和 `fork`；共享模式不支持 `--config`、`--profile` 和 `--oss` 覆盖。

共享启动复用已有的统一 `custom` 供应商标识，不改变全局历史设置。若需纳入旧的官方会话，请使用现有的「统一 Codex 会话历史」设置及其可选迁移。跨供应商继续对话仍取决于上游能否接受原会话内容，包括加密推理内容。兼容直连的供应商仍使用原有的隔离临时启动方式。

各类命令的示例见下文。

<a id="provider-management"></a>

## 供应商管理

管理 **Claude Code**、**Codex**、**Antigravity**、**Gemini**、**Grok Build**、**OpenCode**、**Hermes**、**OpenClaw** 与 **Pi** 的 API 配置。本工具里的 Grok Build (xAI) 是终端，配置在 `~/.grok/config.toml`。桌面应用原名 Cursor，是另一个界面。Grok Build 遵循相同的切换语义：Grok Sign On 卡片在直连模式使用原生 xAI OAuth（参见[登录复用与路由刷新](accounts.md)）；第三方供应商只把选中的 `[model."<name>"]` 档案和 `[models].default` 写入 `~/.grok/config.toml`，保留全局设置、其它自定义模型和 `[mcp_servers]`。

Pi 供应商遵循原生的增量管理模型：是否启用完全取决于 `models.json.providers` 中的成员关系。CC-Switch TUI 不会修改 Pi 的登录凭据或全局默认供应商/模型。
Pi TUI 延续其他应用的表格、表单与快捷键交互，并将预设、系统提示词和 Prompt Templates 分为独立页面。

**功能：** 一键切换、Claude 独立 settings 导出、多端点支持、API 密钥管理、远端模型发现，以及按应用提供的速度测试、端点连通性检查等诊断能力。

添加自定义 Claude 供应商时，可用 `--config-file` 指定仅本人可读的供应商配置 JSON 文件（包含 `env.ANTHROPIC_BASE_URL` 和 `env.ANTHROPIC_API_KEY`），也可同时提供 `--base-url` 和 `--api-key`。TUI 还支持交互式添加。

```bash
cc-switch-tui provider list              # List all providers
cc-switch-tui provider current           # Show current provider
cc-switch-tui provider switch <id>       # Switch provider
cc-switch-tui use <id>                   # Switch provider (shortcut)
cc-switch-tui provider add --name "My Claude" --config-file ./claude-provider.json
cc-switch-tui provider edit <id>         # Edit existing provider
cc-switch-tui provider duplicate <id>    # Duplicate a provider
cc-switch-tui provider delete <id>       # Delete provider
cc-switch-tui provider export <id>       # Export to ./.claude/settings.local.json for Claude auto-load
cc-switch-tui provider speedtest <id>    # Test API latency
cc-switch-tui provider stream-check <id> # Check provider endpoint connectivity
cc-switch-tui provider fetch-models <id> # Fetch remote model list
cc-switch-tui provider export <id> --output ~/.claude/settings-demo.json # Custom settings file path
```

`stream-check` 只探测端点连通性；收到 HTTP 响应不代表 API Key 有效、模型可用或推理成功。

<a id="provider-pool-and-dialects"></a>

### 供应商池与方言

所有供应商都保存在同一个池中。在一个应用中添加的供应商，会出现在所有能使用它的应用中：应用支持它某个端点的格式时直连，否则通过本地代理路由。各应用的副本共享密钥和端点，在任一应用中编辑，其他应用会同步更新，正在使用它的应用的 live 配置也会一并更新。从一个应用中删除不影响其他应用。

厂商预设（DeepSeek、智谱 GLM、Kimi、Qwen、MiniMax、MiMo、ModelScope、OpenCode Go、OpenRouter）会带上该厂商提供的全部端点，每个应用都用自己的格式直连，并使用该应用自己版本的预设（模型、推理设置）。在另一个应用中以相同地址添加相同密钥，会直接使用池中已有的供应商，而不是再建一个；在同一个应用中则会多一张卡片（例如用于其他模型）。不同的密钥视为另一个账号（命名为 `名称 (2)` 等），可用于切换或故障转移。已登录的 ChatGPT 或 xAI 订阅（cc-switch-tui 的登录，或 Codex、Grok CLI 自己的登录）会自动出现在其他能使用它的应用中；订阅所属的应用保留它自己的 **Sign On** 卡片。订阅不能手动添加；按 API 用量使用 OpenAI 或 xAI，请添加自定义供应商。列表跟随登录状态：退出某个应用或订阅的登录后，它的 Sign On 卡片会隐藏，重新登录后再显示（启动时和切换应用时检查）。

自定义供应商从你填写的端点开始。如果厂商还提供另一种格式，可以补充端点，原本通过代理路由的应用会改为直连：

```bash
cc-switch-tui provider pool list                         # 池中每个供应商及使用它的应用（✓ = 当前）
cc-switch-tui --app codex provider pool unbound          # Codex 可用但尚未添加的池中供应商
cc-switch-tui --app codex provider pool bind <pool-id>   # 添加到 Codex（加 --switch 立即切换）
cc-switch-tui provider dialect <id>                      # 查看每个端点使用的方言
cc-switch-tui provider dialect <id> kimi                 # 指定方言；`auto` 按端点主机推断
cc-switch-tui provider add-endpoint <id> openai_chat https://api.example.com/v1  # 添加另一种格式的端点
```

方言告诉代理：一个兼容 OpenAI 或 Anthropic 格式的厂商在标准格式之外还接受什么——如何开启推理、是否需要回传之前的推理内容、会拒绝哪些字段。内置预设会设置方言；其他供应商按端点主机推断（例如 `api.deepseek.com` 即 DeepSeek）。当网关用自己的主机提供某个厂商的模型时，请手动指定。订阅（ChatGPT、xAI、GitHub Copilot）的方言由登录方式决定。

在 TUI 的供应商列表中，按 `b` 从池中添加供应商（已从本应用删除的），按 `D` 为选中的供应商指定方言，按 `E` 添加另一种格式的端点。额度与用量显示在主页，也可通过 `provider quota` 查询，无论来源是订阅的用量窗口、余额、编程套餐还是用量脚本。

在 TUI 中，于 Claude Code、Codex、Grok Build 或 Antigravity 编辑 API Key 供应商时，会显示它的全部端点（OpenAI Chat、OpenAI Responses、Anthropic、Gemini），而不只是本应用使用的那个；修改端点会同步到所有应用里的这个供应商。新增供应商至少要填写 OpenAI Chat、OpenAI Responses 或 Anthropic 之一（Antigravity 也可只填 Gemini），预设会填入厂商提供的全部端点。**本应用使用**显示本应用实际连接的端点，以及是直连还是经本地代理（代理未运行时会注明）。在**高级**中，**使用的端点**可选**自动**（优先选本应用可直连的端点）或指定某个端点，只影响本应用。账号选择列表按邮箱列出已登录账号，未绑定账号的卡片显示**跟随默认账号**及其对应账号。

数据库第 28 版引入了供应商池。从更早版本升级后，池从空开始：各应用 live 配置中的供应商（每个应用的当前供应商，以及 OpenCode、OpenClaw、Hermes、Pi 列出的全部供应商）会重新导入，其他供应商需要重新添加。

<a id="mcp-server-management"></a>

## MCP 服务器管理

跨 Claude、Codex、Antigravity、Gemini、Grok Build、OpenCode 与 Hermes 管理模型上下文协议服务器。

**功能：** 统一管理、多应用支持、stdio/http/sse 传输、远程服务器认证 headers、自动同步，以及 TOML/JSON live 配置适配。

```bash
cc-switch-tui mcp list                   # List all MCP servers
cc-switch-tui mcp add                    # Add new MCP server (interactive)
cc-switch-tui mcp edit <id>              # Edit MCP server
cc-switch-tui mcp delete <id>            # Delete MCP server
cc-switch-tui mcp enable <id> --app claude   # Enable for specific app
cc-switch-tui mcp disable <id> --app claude  # Disable for specific app
cc-switch-tui mcp validate <command>     # Validate command in PATH
cc-switch-tui mcp sync                   # Sync across all supported apps
cc-switch-tui mcp import                # Import from all supported app configs
```

`mcp sync` 和 `mcp import` 跨所有受支持的应用操作，请不要用 `--app` 限定这两个命令。同步遵循每个服务器的应用启用设置，并跳过尚未初始化的应用。

<a id="prompts-management"></a>

## Prompts 管理

管理 AI 编码助手的系统提示词预设。

**跨应用支持：** Claude (`CLAUDE.md`)、Codex (`AGENTS.md`)、Antigravity (`AGENTS.md`)、Gemini (`GEMINI.md`)、Grok Build (`AGENTS.md`)、OpenCode (`AGENTS.md`)、Hermes (`AGENTS.md`)、OpenClaw (`AGENTS.md`)、Pi（`AGENTS.md`、原生系统提示词和 prompt templates）。

```bash
cc-switch-tui prompts list               # List prompt presets
cc-switch-tui prompts current            # Show current active prompt
cc-switch-tui prompts activate <id>      # Activate prompt
cc-switch-tui prompts deactivate         # Deactivate current active prompt
cc-switch-tui prompts create [name]      # Create a prompt preset, optionally naming it up front
cc-switch-tui prompts rename <id> [name] # Rename prompt preset, interactive if name is omitted
cc-switch-tui prompts edit <id>          # Edit prompt preset
cc-switch-tui prompts show <id>          # Display full content
cc-switch-tui prompts delete <id>        # Delete prompt
cc-switch-tui --app pi prompts system edit append # Edit APPEND_SYSTEM.md
cc-switch-tui --app pi prompts templates list     # List Pi prompt templates
```

<a id="skills-management"></a>

## Skills 管理

通过社区技能扩展 Claude Code/Codex/Antigravity/Gemini/Grok Build/OpenCode/Hermes/Pi 的能力。

**功能：** SSOT 技能仓库、多应用启用/禁用、同步到应用目录、手动检查/执行更新、扫描/导入未管理技能、仓库发现、skills.sh 市场搜索。

```bash
cc-switch-tui skills list                # List installed skills
cc-switch-tui skills discover <query>      # Discover available skills (alias: search)
cc-switch-tui skills market <query>      # Search skills.sh marketplace
cc-switch-tui skills install <name>      # Install a skill
cc-switch-tui skills check-updates       # Manually check for updates
cc-switch-tui skills update <name>       # Update one repository-backed skill
cc-switch-tui skills update --all        # Update all detected updates
cc-switch-tui skills uninstall <name>    # Uninstall a skill
cc-switch-tui skills enable <name>       # Enable for current app (--app)
cc-switch-tui skills disable <name>      # Disable for current app (--app)
cc-switch-tui skills info <name>         # Show skill information
cc-switch-tui skills sync                # Sync enabled skills to app dirs
cc-switch-tui skills sync-method [m]     # Show/set sync method (auto|symlink|copy)
cc-switch-tui skills scan-unmanaged      # Scan unmanaged skills in app dirs
cc-switch-tui skills import-from-apps <directory> # Import a directory listed by scan-unmanaged
cc-switch-tui skills repos list          # List skill repositories
cc-switch-tui skills repos add <repo>    # Add repo (owner/name[@branch] or GitHub URL)
cc-switch-tui skills repos remove <repo> # Remove repo (owner/name or GitHub URL)
cc-switch-tui skills repos enable <repo> # Enable repo without changing branch
cc-switch-tui skills repos disable <repo> # Disable repo without changing branch
```

<a id="usage-overview"></a>

## 用量概览

TUI 首页按应用与模型展示响应式的 30 天视图，包括 token/cost 明细、代理状态和后台刷新。

<a id="session-history--usage-statistics"></a>

## 历史会话与用量统计

查看历史会话，一键 resume，删除旧会话，并将本地会话日志导入 token / cost 统计，方便管理用量。

**功能：** 完整历史分页、跨应用扫描、消息预览、可复制的 resume 命令、安全删除、JSON 输出、当前页 token/cost，以及 Claude、Codex、Gemini、Antigravity、OpenCode、Pi 的用量同步。Hermes cost 可用时也会显示。

```bash
cc-switch-tui sessions list --all        # List saved sessions across supported apps
cc-switch-tui sessions show <id>         # Show session metadata and messages
cc-switch-tui sessions resume <id>       # Resume a saved session
cc-switch-tui sessions delete <id>       # Delete a saved session
cc-switch-tui sessions sync-usage --all  # Sync local logs into usage statistics
```

<a id="environment--local-tools"></a>

## 环境与本地工具

检查环境变量冲突，以及 Claude/Codex/Antigravity/Gemini/Grok/OpenCode/Hermes/OpenClaw/Pi CLI 是否已经装好。

```bash
cc-switch-tui env check                  # Check environment conflicts
cc-switch-tui env list                   # List relevant environment variables
cc-switch-tui env tools                  # Check Claude/Codex/Antigravity/Gemini/Grok/OpenCode/Hermes/OpenClaw/Pi CLIs
```

<a id="multi-language-support"></a>

## 多语言支持

CLI 帮助、提示、错误及 TUI 均使用已保存的简体中文或英文设置。外部工具和服务返回的原始消息可能保留其原有语言。

- 默认语言：English
- 进入 `Settings`（设置） 菜单切换语言

<a id="utilities"></a>

## 实用工具

Shell 补全、环境管理等实用功能。

```bash
# Shell completions
cc-switch-tui completions install --activate   # Recommended: install + activate for bash/zsh
cc-switch-tui completions install              # Conservative: install only, no rc edits
cc-switch-tui completions status               # Inspect managed completion status
cc-switch-tui completions uninstall            # Remove managed completion assets
cc-switch-tui completions bash                 # Compatibility raw generator path
cc-switch-tui completions fish                 # Raw generation still works for non-managed shells

# Environment management
cc-switch-tui env check                  # Check for environment conflicts
cc-switch-tui env list                   # List environment variables

# Self-update (use brew upgrade for Homebrew installations)
cc-switch-tui update                     # Update to latest release
cc-switch-tui update --version vX.Y.Z    # Update to a specific version
```

自动安装 / 激活当前只支持 `bash` 和 `zsh`。其他 shell 仍然可以通过 raw generator 路径使用，例如 `cc-switch-tui completions fish`。

### Antigravity

Antigravity 支持 Google 原生订阅账号和可配置的 API 供应商。共享厂商模板、直连／代理要求及兼容性验证见 [Antigravity API 供应商](antigravity-providers.md)。DeepSeek 已完成真实服务验证；其它厂商预设遵循其官方协议，仍需使用对应账号验证。

使用 Antigravity 前请安装原生 `agy` CLI，通过 `auth agy login` 登录，或用 `auth agy import-current` 显式导入已有登录。切换账号后重启原生客户端。官方额度查询需要原生登录，显示的是**已用**百分比，agy `/usage` 显示剩余百分比。在供应商行按 `r` 刷新；后台查询不会切换账号。参见[账号与额度](accounts.md#antigravity-official-accounts)。
