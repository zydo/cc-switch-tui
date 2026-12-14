# Which third-party coding agents can use your AI subscription?

[Documentation](../README.md#documentation) · [Project home](../README.md)

English · [简体中文](zh-CN/subscription-compatibility.md) · [日本語](ja/subscription-compatibility.md)

Research date: December 14, 2026.

This report covers four subscriptions across nine coding agents: supported connections, restrictions and unverified combinations.

## 1. Support matrix

Columns show the subscription; rows show the agent. Native clients are included for comparison. The table covers direct subscription credentials and provider-authorized connections.

- 🟢 Explicit provider support, under the linked conditions.
- 🟡 Client support documented; provider permission not fully verified.
- ⚪ Explicit permission not verified.
- 🔴 Direct use of subscription credentials restricted.
- ⏹ Personal subscription access ended.

| Agent | Claude personal subscription | OpenAI ChatGPT / Codex | Google AI Pro / Ultra | The X Subscription and legacy Grok plans |
|---|---|---|---|---|
| Claude Code | [🟢 Native](https://code.claude.com/docs/en/legal-and-compliance) | ⚪ Unverified | [🔴 Direct restricted](https://antigravity.google/terms) | ⚪ Unverified |
| Codex CLI | [🔴 Direct restricted](https://code.claude.com/docs/en/legal-and-compliance) | [🟢 Native](https://learn.chatgpt.com/codex/auth.md) | [🔴 Direct restricted](https://antigravity.google/terms) | ⚪ Unverified |
| Antigravity CLI | [🔴 Direct restricted](https://code.claude.com/docs/en/legal-and-compliance) | ⚪ Unverified | [🟢 Native](https://antigravity.google/docs/install?tab=cli) | ⚪ Unverified |
| Grok Build | [🔴 Direct restricted](https://code.claude.com/docs/en/legal-and-compliance) | ⚪ Unverified | [🔴 Direct restricted](https://antigravity.google/terms) | [🟢 Native](https://grok.com/news/grok-build-cli) |
| OpenCode | [🔴 Direct OAuth restricted¹](https://code.claude.com/docs/en/legal-and-compliance) | [🟢 Officially listed open-source client](https://learn.chatgpt.com/docs/sign-in-with-chatgpt) | [🔴 Direct restricted](https://antigravity.google/terms) | [🟢 Official support](https://grok.com/news/grok-opencode) |
| Hermes Agent | [🔴 Direct OAuth restricted¹](https://code.claude.com/docs/en/legal-and-compliance) | [🟢 Official plan access](https://learn.chatgpt.com/docs/sign-in-with-chatgpt) | [🔴 Direct restricted](https://antigravity.google/terms) | [🟢 Official support](https://grok.com/news/grok-hermes) |
| OpenClaw | [🔴 Direct OAuth restricted¹](https://code.claude.com/docs/en/legal-and-compliance) | [🟢 Officially listed open-source client](https://learn.chatgpt.com/docs/sign-in-with-chatgpt) | [🔴 Direct restricted](https://antigravity.google/terms) | [🟢 Official support](https://grok.com/news/grok-openclaw) |
| Pi | [🔴 Direct restricted](https://code.claude.com/docs/en/legal-and-compliance) | [🟢 Officially listed open-source client](https://learn.chatgpt.com/docs/sign-in-with-chatgpt) | [🔴 Direct restricted](https://antigravity.google/terms) | [🟡 Client support; permission unverified](https://docs.pi.dev/latest/subscriptions#supergrok-or-x-premium) |
| Gemini CLI | [🔴 Direct restricted](https://code.claude.com/docs/en/legal-and-compliance) | ⚪ Unverified | [⏹ Personal subscription access ended](https://developers.google.com/gemini-code-assist/docs/deprecations/code-assist-individuals) | ⚪ Unverified |

¹ OpenCode, Hermes Agent and OpenClaw also have official Claude Code integrations, described below.

## 2. Conditions that matter

### Claude

Signed-in official Claude Code, Agent SDK and `claude -p` can use subscription quota. The announced SDK billing change was paused. [Billing details](https://support.claude.com/en/articles/15036540-use-the-claude-agent-sdk-with-your-claude-plan)

Anthropic restricts third-party Claude.ai sign-in, collection or relay of subscription credentials, and requests made with those credentials. Users may sign in to unmodified official Claude Code. Third-party hosting must preserve authentication choices, user-owned credentials and direct billing by Anthropic. [Terms](https://code.claude.com/docs/en/legal-and-compliance)

| Client | Official Claude Code integration |
|---|---|
| OpenCode | `Claude Agent` invokes local Claude Code. [Docs](https://opencode.ai/docs/claude-agent) |
| Hermes Agent | An experimental DirectSDK plugin invokes official Claude Code. Its optional relay and `upstream_url` settings need separate review. [Docs](https://hermes-agent.nousresearch.com/marketplace/claude-subscription-directsdk) |
| OpenClaw | The `claude-cli` runtime invokes local Claude Code. Saved-token modes are separate. [Docs](https://docs.openclaw.ai/gateway/cli-backends) |

These are client-documented implementations; specific Anthropic approval of each implementation was not verified.

### OpenAI

OpenAI lists Hermes Agent as an application using ChatGPT plan quota, and OpenCode, OpenClaw and Pi as open-source integrations. [Official directory](https://learn.chatgpt.com/docs/sign-in-with-chatgpt)

SIWC (Sign in with ChatGPT) requires:

- The application's own identity and supported authorization flow, with user-controlled local token storage.
- Quota use for that user, without sharing, resale or account rotation to bypass limits.
- No general-purpose API access for other tools or unrelated requests. Connecting more applications does not increase total quota.

Eligible plans and Business administrator approval requirements are in the [terms](https://openai.com/policies/sign-in-with-chatgpt-terms/) and [integration guide](https://developers.openai.com/siwc/token-sharing-open-source).

### Google

Gemini CLI's free/individual, Google AI Pro and Ultra access ended on June 18, 2026. Enterprise Code Assist and API usage are separate. [Retirement notice](https://developers.google.com/gemini-code-assist/docs/deprecations/code-assist-individuals)

Antigravity permits task calls to the unmodified official `agy` through supported interfaces. It prohibits extracting subscription credentials for another agent, or using `agy` only as a model backend while another agent controls the execution loop. [Terms §6](https://antigravity.google/terms), [FAQ](https://antigravity.google/docs/faq#can-i-use-third-party-software-such-as-claude-code-openclaw-or-opencode-with-my-antigravity-account)

### Grok

Grok Build is one product brand. In this tool the Grok Build row is the terminal (`grok`, configuration under `~/.grok`). The desktop app, formerly Cursor, is the same brand and the same subscription family. This tool manages the terminal. [Cursor is now Grok Build](https://grok.com/news/cursor-is-now-grok-build). [Terminal UI](https://docs.grok.com/build/overview).

New self-serve customers buy [The X Subscription](https://docs.grok.com/x-subscription/overview): Grok, Grok Build, and X on one bill. Monthly prices are Free $0, Plus $8, Premium $30, Super $100, and Ultra $200. Annual prices are on the [pricing page](https://docs.grok.com/x-subscription/pricing). Grok and Grok Build share one weekly included pool for Grok models. Grok Bot is included on Premium, Super, and Ultra and draws from that same pool. Claude, GPT, and other third-party models inside Grok Build are billed at API list prices from prepaid credit, starting with the first request. A Grok Sign On card in this tool serves that account's Grok models. Those third-party models stay in Grok Build's own model picker.

The October 12, 2026 announcement still says Cursor. Current subscription docs say Grok Build. This page uses the current names. [Announcement](https://grok.com/news/x-subscription).

Existing SuperGrok, Grok Build (the plan formerly sold as Cursor), and X Premium plans keep running until the subscriber switches. Switching is optional. After checkout it is permanent. Signing in leaves the plan unchanged. [Do I have to switch?](https://docs.grok.com/x-subscription/do-i-have-to-switch)

Grok documents subscription connections for [OpenCode](https://grok.com/news/grok-opencode), [Hermes Agent](https://grok.com/news/grok-hermes) and [OpenClaw](https://grok.com/news/grok-openclaw). Those pages still name SuperGrok and X Premium.

Pi documents SuperGrok/X Premium sign-in, but matching Grok-side authorization was not found. [Pi subscriptions](https://docs.pi.dev/latest/subscriptions#supergrok-or-x-premium)

Plan coverage varies by connection. The original Grok Build announcement lists SuperGrok and X Premium Plus. Permission for Claude Code, Codex CLI, Antigravity CLI or Gemini CLI to use a Grok OAuth proxy remains unverified. [Grok Build announcement](https://grok.com/news/grok-build-cli)
