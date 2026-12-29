# 架构与存储

[文档](../../README.zh-CN.md#文档) · [项目首页](../../README.zh-CN.md)

[English](../architecture.md) · 简体中文 · [日本語](../ja/architecture.md)

<a id="core-design"></a>

## 核心设计

- **SQLite 持久化**：核心数据默认存放在 `~/.cc-switch-tui/cc-switch-tui.db`（若设置 `CC_SWITCH_TUI_CONFIG_DIR` 则改为 `$CC_SWITCH_TUI_CONFIG_DIR/` 下）；旧版 `config.json` 仅保留给兼容与迁移路径使用
- **Skills SSOT**：技能源文件默认保存在 `~/.cc-switch-tui/skills/`（若设置 `CC_SWITCH_TUI_CONFIG_DIR` 则改为 `$CC_SWITCH_TUI_CONFIG_DIR/skills/`），安装状态和启用状态由数据库统一记录
- **供应商池**：供应商在数据库中只保存一份（`pool_providers`、`pool_endpoints`），包含凭据、每种线路格式一个端点及其方言；`app_bindings` 将供应商添加到应用，并保存该应用自己的设置。各应用的 live 配置由池和绑定生成（`src-tauri/src/pool/`），因此多个应用共用的供应商只需编辑一次
- **转换中枢**：本地代理通过同一个中间表示在各线路格式之间转换（`src-tauri/src/proxy/hub/`）；端点的方言说明厂商在标准格式之外还接受什么
- **安全 Live 同步（默认）**：若目标应用尚未初始化，将跳过写入 live 文件（避免意外创建 `~/.claude`、`~/.codex`、`~/.gemini`、`~/.grok`、`~/.config/opencode`、`~/.hermes` 或 `~/.openclaw`）
- **原子写入**：临时文件 + 重命名模式防止损坏
- **共享服务**：CLI 和 TUI 工作流共用 `src-tauri/src/services/` 中的业务逻辑
- **写入协调**：进程内锁与文件锁共同协调状态和实时配置更新

<a id="providers-sign-ins-and-apps"></a>

## 供应商、登录与应用

供应商是一种获取模型访问的方式，能用它的应用共用同一份。它由两部分组成：所有应用共用的部分，和每个应用自己的设置。

**共用部分：凭据和端点。**凭据二选一：

- **登录（Sign On）。**订阅账号：应用自己的登录（Claude Code、Codex、Grok Build、Antigravity CLI、Gemini CLI），或登录到 cc-switch-tui 的账号（ChatGPT、xAI、GitHub Copilot）。每个登录的账号都是一个独立的供应商，在 API Key 供应商显示地址的位置显示它的账号（邮箱）。卡片按登录命名："Claude Code Sign On"、"Codex Sign On"、"Grok Sign On"、"Antigravity CLI Sign On"、"Gemini CLI Sign On"、"GitHub Copilot Sign On"。
- **API Key**，带一到四个端点，每种线路格式一个：OpenAI Chat Completions、OpenAI Responses、Anthropic Messages 和 Gemini。

每个应用的表单都显示供应商的全部端点；改一个端点，所有应用都跟着改。

**每个应用：绑定。**把供应商添加到应用，就是用该应用的设置把它绑定到那里（模型与模型映射、上下文与压缩窗口、推理等智能体选项），按该应用的默认值填好，可以修改。绑定还记录应用使用哪个端点：自动，或在"高级"里选定的端点。

**供应商能服务哪些应用。**对每个应用，供应商的结果是三者之一（`src-tauri/src/domain/resolve.rs`）：

- **直连**：应用自己能使用供应商的某个端点，凭据也不需要代理。
- **经本地代理**：代理把应用的格式转换成端点的格式（`src-tauri/src/proxy/hub/`），或加上订阅的令牌。
- **不可用**：该凭据不允许在这个应用里使用，或没有合适的端点。

在一个应用里添加的供应商，会提供给所有能用它的应用。登录后，订阅能服务的每个应用都会为每个账号添加一张卡片。哪种订阅能服务哪个应用，依据[哪些第三方编码智能体可以使用你的 AI 订阅？](subscription-compatibility.md)：除标为"限制直接使用订阅凭据"或"个人订阅访问已终止"的组合外都可以。目前是：

| 登录 | 应用 |
|---|---|
| Claude Code 的登录 | Claude Code |
| ChatGPT（Codex） | Codex（它自己的登录，或用另一个账号登录它）、Claude Code、Grok Build、Antigravity CLI、OpenCode、Hermes、OpenClaw、Pi |
| xAI（Grok） | Grok Build（它自己的登录；其他账号经代理）、Claude Code、Codex、Antigravity CLI、OpenCode、Hermes、OpenClaw、Pi |
| Antigravity CLI 的登录 | Antigravity CLI |
| GitHub Copilot | Claude Code |

这里的 xAI（Grok）和 Grok Build 指 `~/.grok` 里的终端。Grok Build 桌面应用原名 Cursor，不在本工具的管理范围内。

Gemini CLI 暂不使用其他订阅。

**多个账号。**ChatGPT 和 xAI 可以在 cc-switch-tui 里保存任意多个账号，每个账号在它能服务的每个应用里都是一张独立的卡片。GitHub Copilot 卡片在它的账号中选一个。应用自己的登录就是它的 "Sign On" 卡片。在 Codex 里，另一个 ChatGPT 账号是一张用该账号登录 Codex 的卡片（写入 `auth.json`）；在 Grok Build 里，另一个 xAI 账号经代理使用。Antigravity CLI 保存多个 Google 账号，在它的登录卡片里切换。Claude Code 和 Gemini CLI 显示它们当前登录的那一个账号。

**代理不接管的应用。**OpenCode、Hermes、OpenClaw 和 Pi 从它们自己的配置文件读取供应商。订阅卡片在这些应用里写的是它在本地代理上的地址 `http://127.0.0.1:<端口>/p/<应用>/<卡片 ID>/v1` 和一个占位 Key；代理在这个地址上用该卡片的订阅应答。这个地址是订阅卡工作进程的端口，默认 15826：只要这些应用中有任何一个的配置里写着订阅卡片，代理守护进程就在 `127.0.0.1` 的这个端口运行一个专门应答卡片地址的工作进程，都不再使用时停止。它不接管任何应用。cc-switch-tui 在启动时（TUI 或 `provider` 命令）、订阅登录时，在别处登录后切换应用时，以及卡片被加入应用配置时启动它；在最后一张这样的卡片被移出配置或删除时，或卡片被隐藏后的下一个上述时机停止它。早期版本按主端口（15821）写入的卡片条目，会在同样的时机改写为这个地址。卡片地址只应答来自本机的连接。Windows 没有守护进程，这些应用使用订阅时请运行 `cc-switch-tui proxy serve --listen-port 15826`。

<a id="format-conversion-and-dialects"></a>

## 格式转换与方言

本地代理支持四种线路格式：Anthropic Messages、OpenAI Chat Completions、OpenAI Responses 和 Gemini。每个请求都走同一条固定路径，因此路由是直接算出来的，而不是去查找某个转换器：

```
客户端方言  → 客户端格式 → IR → 上游格式    → 上游方言
Claude Code → Anthropic  → IR → OpenAI Chat → DeepSeek
Codex       → Responses  →      Responses   → xAI        （格式相同：不经过 IR）
```

- **同一个中间表示。** IR（`src-tauri/src/proxy/hub/`）以 [Open Responses](https://www.openresponses.org/specification) 为模型，标准里没有字段的内容用带类型的厂商扩展表示。每种线路格式只有一个编解码器，负责解码进 IR、从 IR 编码出去，完整回复和流式回复都覆盖。客户端和上游格式相同时跳过 IR；方言也相同时，请求原样转发。
- **方言。** 方言描述某个厂商在标准格式之外还接受什么：怎样开启推理、怎样指定推理强度、是否要回传之前的推理内容、提示缓存标记、托管工具类型、会拒绝的字段、是否只返回流式回复（`src-tauri/src/domain/dialect.rs`）。编码器在编码时读取这些能力，所以厂商需要的信息不会在得知之前就被丢掉。已知方言包括 OpenAI、Codex 登录使用的 ChatGPT 后端、xAI、GitHub Copilot、DeepSeek、Kimi、GLM、Qwen、MiniMax、MiMo、StepFun、OpenRouter、SiliconFlow、OpenCode Zen 和 Bedrock；其他一律是 Standard，只发送格式本身定义的内容。
- **方言从哪里来。** 每个端点都保存自己的方言。厂商预设会设定它；不是从预设创建的端点，按主机地址推断；不再根据模型名猜测。可以用 `cc-switch-tui provider dialect <id> [dialect|auto]` 或 TUI 供应商列表里的 `D` 修改（见[供应商池与方言](cli.md#provider-pool-and-dialects)）。
- **推理内容跟着供应商走。** 不透明的推理内容（带签名的 thinking、加密的 reasoning 条目）绑定到产生它的供应商，只回传给这个供应商。故障转移或切换供应商时，不会把一家厂商的推理内容发给另一家。
- **用量。** 按线路格式而不是按应用读取 token 用量，所有额度查询返回同一种结果结构。

中枢需要遵守的规则以及检查这些规则的测试（`src-tauri/tests/ir_cases.rs`、`src-tauri/tests/route_matrix.rs`）列在 [IR hub 验收清单](../maintenance/ir-hub-acceptance.md)中（英文）。

<a id="the-v0-1-4-redesign"></a>

## v0.1.4 架构改造

v0.1.4 重做了供应商的存储方式和代理的转换方式。与 v0.1.3 相比：

| 方面 | v0.1.3 及以前 | v0.1.4 起 |
|---|---|---|
| 存储 | 每个应用有自己的供应商记录；同一个 key 用在三个应用里就是三个供应商，要分别编辑 | 一个共享池（数据库 schema v28：`pool_providers`、`pool_endpoints`、`app_bindings`）；供应商只需编辑一次，所有能用它的应用都会列出它 |
| API key 供应商 | 每个应用条目一个 Base URL、一种协议 | 一份凭据加一到四个端点，每种线路格式一个，各带方言；各应用自己的设置（模型、模型映射、窗口、推理）保存在该应用的绑定里 |
| 格式转换 | 每对格式一个转换器，外加各厂商的特殊处理 | 一个以 Open Responses 为模型的 IR 中枢，每种格式一个编解码器，厂商行为由声明的方言描述 |
| 厂商行为 | 部分根据模型名推断 | 来自预设或端点的主机地址，可按端点修改 |
| 订阅 | 每个应用一个 OAuth 条目，在里面选账号 | 每个已登录账号一张 Sign On 卡，在它能服务的每个应用里显示对应账号 |
| OpenCode、Hermes、OpenClaw、Pi | 不能使用订阅 | 订阅卡使用本地卡片地址，由守护进程在 `127.0.0.1:15826` 上的工作进程应答 |

**从 v0.1.3 升级。** v0.1.4 首次启动时会在 `~/.cc-switch-tui/backups/`（或 `$CC_SWITCH_TUI_CONFIG_DIR/backups/`）备份数据库。迁移到 schema v28 时会删除旧供应商记录。启动时会从各应用当前配置中仍存在的供应商重建供应商池，并将 Sign On 卡与已登录的账号对应起来。仅保存在旧数据库中的供应商需要手动重新添加。如需查看这些记录，请在独立的配置目录中使用 v0.1.3 等兼容的旧版本打开升级前的 `.db` 备份副本。将旧版 SQL 导出文件导入当前版本也会丢弃这些记录。

**不再导入。** 上游 cc-switch 的 `ccswitch://` 深链和 SQL 备份，以及旧 v1 结构的 `config.json`，都不再导入。请使用 `ccswitch-tui://` 链接和本项目自己的导出。

<a id="configuration-files"></a>

## 配置文件

**CC-Switch TUI 存储**（默认：`~/.cc-switch-tui`，可用 `CC_SWITCH_TUI_CONFIG_DIR` 覆盖）：
- `~/.cc-switch-tui/cc-switch-tui.db` - 供应商、MCP、提示词和应用状态的主数据库
- `~/.cc-switch-tui/settings.json` - 设置
- `~/.cc-switch-tui/skills/` - 已安装技能源码（SSOT）
- `~/.cc-switch-tui/backups/` - 自动轮换（保留 10 个）
- `~/.cc-switch-tui/config.json` - 为兼容与导入流程保留的旧版 JSON

设置 `CC_SWITCH_TUI_CONFIG_DIR` 后，CC-Switch TUI 会改用该目录作为配置根目录；这不会自动迁移 `~/.cc-switch-tui` 中的现有数据。

**实时配置：**
- Claude: `~/.claude/settings.json`（供应商 / 通用配置）, `~/.claude.json`（MCP）, `~/.claude/CLAUDE.md`（提示词）
  - 目录优先级：`CLAUDE_CONFIG_DIR`，然后是 CC-Switch TUI 设置中的 `claudeConfigDir`，最后是 `~/.claude`。
  - MCP 文件在设置了 `claudeConfigDir` 时跟随该目录（同级的 `<目录名>.json`）；否则为 `~/.claude.json`。`CLAUDE_CONFIG_DIR` 不会移动 MCP 文件。
- Codex: `~/.codex/auth.json`（认证状态）, `~/.codex/config.toml`（供应商 / 通用配置 + MCP）, `~/.codex/AGENTS.md`（提示词）
  - 目录优先级：CC-Switch TUI 设置中的 `codexConfigDir`，然后是指向已存在目录的 `$CODEX_HOME`，否则是 `$HOME/.codex`。
- Gemini: `~/.gemini/.env`（供应商环境变量）, `~/.gemini/settings.json`（设置 + MCP）, `~/.gemini/GEMINI.md`（提示词）
  - 目录优先级：CC-Switch TUI 设置中的 `geminiConfigDir`，然后是 `~/.gemini`。
- Grok Build: `~/.grok/config.toml`（模型档案、默认模型和 MCP）
  - 目录优先级：CC-Switch TUI 设置中的 `grokConfigDir`，然后是 `~/.grok`。
- Antigravity：`~/.gemini/config/`（MCP、提示词、技能），`~/.gemini/antigravity-cli/`（原生会话和设置）。原生凭据保留在 Antigravity 的系统钥匙串或其文件存储模式中；托管账号副本保存在 CC-Switch TUI 私有目录。这些路径使用主目录下的 `~/.gemini`，不跟随 Gemini 的 `geminiConfigDir` 覆盖。
- OpenCode: `~/.config/opencode/opencode.json`（供应商 + MCP + 运行时配置）, `~/.config/opencode/AGENTS.md`（提示词）
  - 目录优先级：CC-Switch TUI 设置中的 `opencodeConfigDir`，然后是 `~/.config/opencode`。
- Hermes: `<Hermes home>/config.yaml`（供应商、MCP 和内存设置）、`AGENTS.md`（提示词）、`skills/` 和 `memories/`。目录优先级依次为 CC-Switch TUI 设置中的 `hermesConfigDir`、非空的 `HERMES_HOME`、平台默认路径（macOS/Linux 为 `~/.hermes`，Windows 为 `%LOCALAPPDATA%\hermes`）。启动 CC-Switch TUI 时，请使用与 Hermes 相同的 `HERMES_HOME` 环境变量。
- OpenClaw: `~/.openclaw/openclaw.json`（供应商 + Env/Tools/Agents Defaults）, `~/.openclaw/AGENTS.md`（提示词）
  - 目录优先级：CC-Switch TUI 设置中的 `openclawConfigDir`，然后是 `~/.openclaw`。
- Pi: `~/.pi/agent/models.json`（增量供应商）, `~/.pi/agent/settings.json`（只读默认项 / 会话位置）, `~/.pi/agent/AGENTS.md`、`SYSTEM.md`、`APPEND_SYSTEM.md`、`prompts/`、`skills/` 与 `sessions/`
  - Agent 目录优先级：CC-Switch TUI 设置中的 `piConfigDir`，然后是 `PI_CODING_AGENT_DIR`，最后是 `~/.pi/agent`。
  - 会话目录：若设置了 `PI_CODING_AGENT_SESSION_DIR` 则使用它，否则使用 Pi 自身设置中的 `sessionDir`。
