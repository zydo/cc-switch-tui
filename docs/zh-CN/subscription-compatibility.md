# AI 订阅还能用于哪些第三方编程助手？

[文档](../../README.zh-CN.md#文档) · [项目首页](../../README.zh-CN.md)

[English](../subscription-compatibility.md) · 简体中文 · [日本語](../ja/subscription-compatibility.md)

调研日期：2026 年 12 月 14 日。

这份调研只看四类订阅在九个编程助手中的支持情况：哪些能接入、有哪些限制、哪些还没核实。

## 1. 支持矩阵

横轴是订阅，纵轴是 Agent。原生客户端也列出，方便对照。表中统计直接使用订阅凭据，或使用厂商认可的连接方式。

- 🟢 厂商明确支持，按链接中的条件接入。
- 🟡 客户端确认支持，厂商许可尚未核实完整。
- ⚪ 暂未核实明确许可。
- 🔴 直接使用订阅凭据受限。
- ⏹ 个人订阅接入已停止。

| Agent | Claude 个人订阅 | OpenAI ChatGPT / Codex | Google AI Pro / Ultra | The X Subscription 与仍在续费的旧 Grok 套餐 |
|---|---|---|---|---|
| Claude Code | [🟢 原生](https://code.claude.com/docs/en/legal-and-compliance) | ⚪ 未核实 | [🔴 直接接入受限](https://antigravity.google/terms) | ⚪ 未核实 |
| Codex CLI | [🔴 直接接入受限](https://code.claude.com/docs/en/legal-and-compliance) | [🟢 原生](https://learn.chatgpt.com/codex/auth.md) | [🔴 直接接入受限](https://antigravity.google/terms) | ⚪ 未核实 |
| Antigravity CLI | [🔴 直接接入受限](https://code.claude.com/docs/en/legal-and-compliance) | ⚪ 未核实 | [🟢 原生](https://antigravity.google/docs/install?tab=cli) | ⚪ 未核实 |
| Grok Build | [🔴 直接接入受限](https://code.claude.com/docs/en/legal-and-compliance) | ⚪ 未核实 | [🔴 直接接入受限](https://antigravity.google/terms) | [🟢 原生](https://grok.com/news/grok-build-cli) |
| OpenCode | [🔴 直接 OAuth 受限¹](https://code.claude.com/docs/en/legal-and-compliance) | [🟢 官方列出的开源客户端](https://learn.chatgpt.com/docs/sign-in-with-chatgpt) | [🔴 直接接入受限](https://antigravity.google/terms) | [🟢 官方支持](https://grok.com/news/grok-opencode) |
| Hermes Agent | [🔴 直接 OAuth 受限¹](https://code.claude.com/docs/en/legal-and-compliance) | [🟢 官方支持使用订阅额度](https://learn.chatgpt.com/docs/sign-in-with-chatgpt) | [🔴 直接接入受限](https://antigravity.google/terms) | [🟢 官方支持](https://grok.com/news/grok-hermes) |
| OpenClaw | [🔴 直接 OAuth 受限¹](https://code.claude.com/docs/en/legal-and-compliance) | [🟢 官方列出的开源客户端](https://learn.chatgpt.com/docs/sign-in-with-chatgpt) | [🔴 直接接入受限](https://antigravity.google/terms) | [🟢 官方支持](https://grok.com/news/grok-openclaw) |
| Pi | [🔴 直接接入受限](https://code.claude.com/docs/en/legal-and-compliance) | [🟢 官方列出的开源客户端](https://learn.chatgpt.com/docs/sign-in-with-chatgpt) | [🔴 直接接入受限](https://antigravity.google/terms) | [🟡 客户端支持，厂商许可未确认](https://docs.pi.dev/latest/subscriptions#supergrok-or-x-premium) |
| Gemini CLI | [🔴 直接接入受限](https://code.claude.com/docs/en/legal-and-compliance) | ⚪ 未核实 | [⏹ 个人订阅接入已停止](https://developers.google.com/gemini-code-assist/docs/deprecations/code-assist-individuals) | ⚪ 未核实 |

¹ OpenCode、Hermes Agent、OpenClaw 还有调用官方 Claude Code 的方式，见下文。

## 2. 需要注意的接入条件

### Claude

已登录的官方 Claude Code、Agent SDK 和 `claude -p` 可以使用订阅额度。此前公布的 SDK 计费调整已暂停。[计费说明](https://support.claude.com/en/articles/15036540-use-the-claude-agent-sdk-with-your-claude-plan)

Anthropic 限制第三方自行提供 Claude.ai 登录、收集或中转订阅凭据，再用这些凭据请求模型。用户可以登录未经修改的官方 Claude Code；第三方托管时需保留认证选项，由用户提供凭据并直接向 Anthropic 付费。[条款](https://code.claude.com/docs/en/legal-and-compliance)

| 客户端 | 调用官方 Claude Code 的方式 |
|---|---|
| OpenCode | `Claude Agent` 调用本机 Claude Code。[文档](https://opencode.ai/docs/claude-agent) |
| Hermes Agent | 实验性 DirectSDK 插件调用官方 Claude Code；可选的本地转发和 `upstream_url` 设置需另行核对。[文档](https://hermes-agent.nousresearch.com/marketplace/claude-subscription-directsdk) |
| OpenClaw | `claude-cli` 运行时调用本机 Claude Code。保存 Token 的模式需单独看待。[文档](https://docs.openclaw.ai/gateway/cli-backends) |

这些实现由客户端文档确认，尚未核实到 Anthropic 对每个实现的专项认可。

### OpenAI

OpenAI 官方目录将 Hermes Agent 列为使用 ChatGPT 套餐额度的应用，将 OpenCode、OpenClaw、Pi 列为开源集成。[官方目录](https://learn.chatgpt.com/docs/sign-in-with-chatgpt)

SIWC（Sign in with ChatGPT）的主要要求是：

- 使用应用自己的身份和受支持的授权流程，令牌由用户本地管理。
- 只为该用户使用额度，不能分享、转售，或通过账号轮换绕过限额。
- 不能把订阅连接变成供其他工具或无关请求使用的通用 API。连接更多应用不会增加总额度。

适用套餐和 Business 管理员审批要求见[条款](https://openai.com/policies/sign-in-with-chatgpt-terms/)及[接入说明](https://developers.openai.com/siwc/token-sharing-open-source)。

### Google

Gemini CLI 的个人免费档及 Google AI Pro／Ultra 接入已于 2026 年 6 月 18 日停止。企业 Code Assist 和 API 使用另算。[退役公告](https://developers.google.com/gemini-code-assist/docs/deprecations/code-assist-individuals)

Antigravity 允许通过受支持的接口调用未经修改的官方 `agy` 完成任务。禁止提取订阅凭据供其他 Agent 使用，也禁止让其他 Agent 控制整个执行流程、只把 `agy` 当作模型接口。[条款第 6 条](https://antigravity.google/terms)、[FAQ](https://antigravity.google/docs/faq#can-i-use-third-party-software-such-as-claude-code-openclaw-or-opencode-with-my-antigravity-account)

### Grok

Grok Build 是同一个产品品牌。本工具里的 Grok Build 一行是终端（`grok`，配置在 `~/.grok`）。桌面应用原名 Cursor，现在与终端同属这一品牌和同一订阅族。本工具管理的是终端。[Cursor is now Grok Build](https://grok.com/news/cursor-is-now-grok-build)。[终端说明](https://docs.grok.com/build/overview)。

新的自助用户购买的是 [The X Subscription](https://docs.grok.com/x-subscription/overview)：Grok、Grok Build 和 X 共用一张账单。月费为 Free $0、Plus $8、Premium $30、Super $100、Ultra $200。年付价格见[定价页](https://docs.grok.com/x-subscription/pricing)。Grok 与 Grok Build 共用一个每周包含额度，只覆盖 Grok 模型。Grok Bot 含在 Premium、Super 和 Ultra 中，并从同一额度扣除。Grok Build 里的 Claude、GPT 和其他第三方模型从第一次请求起按 API 标价从预存余额扣费。本工具的 Grok Sign On 卡片提供的是该账号的 Grok 模型。那些第三方模型留在 Grok Build 自己的模型选择里。

2026 年 10 月 12 日的公告仍写 Cursor。现行订阅文档写的是 Grok Build。本页采用现行名称。[公告](https://grok.com/news/x-subscription)。

仍在续费的 SuperGrok、Grok Build（原先以 Cursor 销售的套餐）和 X Premium 会一直有效，直到订阅者更换。更换是可选的。结账完成后不可撤销。登录本身不改变套餐。[是否必须更换](https://docs.grok.com/x-subscription/do-i-have-to-switch)。

Grok 已明确公布 [OpenCode](https://grok.com/news/grok-opencode)、[Hermes Agent](https://grok.com/news/grok-hermes)、[OpenClaw](https://grok.com/news/grok-openclaw) 的订阅接入方式。这几页仍写 SuperGrok 和 X Premium。

Pi 文档确认支持 SuperGrok／X Premium 登录，但本次未找到 Grok 原厂的同等授权说明。[Pi 文档](https://docs.pi.dev/latest/subscriptions#supergrok-or-x-premium)

不同接入方式覆盖的套餐可能不同。最初的 Grok Build 公告列的是 SuperGrok 和 X Premium Plus；Claude Code、Codex CLI、Antigravity CLI、Gemini CLI 通过 Grok OAuth 代理使用订阅的许可仍未确认。[Grok Build 公告](https://grok.com/news/grok-build-cli)
