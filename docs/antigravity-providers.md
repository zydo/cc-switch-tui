# Antigravity API providers

[Documentation](../README.md#documentation) · [Project home](../README.md)

English · [简体中文](zh-CN/antigravity-providers.md) · [日本語](ja/antigravity-providers.md)

This guide covers API providers in Antigravity CLI. For native Google subscription accounts and their Gemini/Claude model quotas, see [managed accounts](accounts.md#antigravity-official-accounts).


Managed Codex and xAI subscriptions are also available through the local proxy: see [managed accounts](accounts.md). Antigravity Chat requests, tool calls and streaming responses are translated to the subscription provider’s Responses API. A provider that serves only the Responses or Anthropic API is reached the same way, through the proxy (the card shows **Needs Proxy**). Provider permission for this connection is not verified; see [subscription compatibility](subscription-compatibility.md).

## Choose a provider

In the Antigravity app, add a provider using DeepSeek, Zhipu GLM, Zhipu GLM en (Z.ai), Kimi, Qwen, or Custom. Vendor presets reuse the shared provider definitions. Enter your API key and select a model available to that account. Qwen's preset uses the international endpoint; replace it with the regional or workspace endpoint from your console when required.

| Upstream format | agy connection | Proxy requirement |
| --- | --- | --- |
| OpenAI Chat Completions (`openai`) | Native OpenAI gateway | Direct for an origin or a base ending in `/v1`; other API base paths require Proxy |
| Anthropic Messages (`anthropic`) | Native OpenAI gateway, translated by CC-Switch TUI | Always requires Proxy |
| Gemini API (`genai`) | Native Gemini gateway | Direct or passthrough Proxy |

Enter an **API base URL**, not the complete `/chat/completions` or `/messages` request URL. OpenAI paths are resolved relative to that base; Anthropic uses `/v1/messages` (an existing trailing `/v1` is retained). This supports prefixes such as GLM's `/api/coding/paas/v4` without appending a second `/v1`.

A provider that needs routing displays **Needs Proxy**. Choosing a template, editing fields or saving a new card does not open an activation prompt. Explicitly selecting it prompts to enable Proxy when necessary. Labels, prompts and errors follow the saved English/Chinese language setting.

## CLI examples

```bash
cc-switch-tui --app agy provider add --template deepseek --name DeepSeek --id deepseek --api-key "$DEEPSEEK_API_KEY"
cc-switch-tui --app agy provider switch deepseek
agy
```

Other vendor templates are `glm`, `glm-en`, `kimi` and `qwen`. The GLM presets reuse their existing Anthropic endpoint configuration and therefore require Proxy.

```bash
cc-switch-tui --app agy provider add --name "Custom Messages" --id custom-messages --base-url https://api.example.com/anthropic --api-key "$PROVIDER_API_KEY" --model your-model --api-format anthropic
cc-switch-tui --app agy provider switch custom-messages
cc-switch-tui --app agy proxy enable
agy
```

For a custom OpenAI-compatible provider, use `--api-format openai` and its Chat Completions API base URL. Provider model discovery uses that provider's credentials and upstream API, not the native Google account. You can also enter model IDs manually when a service does not expose model discovery.

## Routing behavior and limits

- Anthropic routing translates system instructions, text/images, function tools, tool results, JSON responses and streaming text/tool-call deltas. It sends the upstream provider's API key, not the local proxy credential.
- OpenAI and Anthropic candidates share agy's native Chat wire format and can participate in the same failover queue. Gemini-format candidates use a separate wire format. Official Google accounts and custom-CA profiles are excluded from proxy failover.
- A candidate keeps a requested model listed in its configured catalog. If it does not list that model, its configured default is used; configure each candidate's models/default before enabling failover.
- Configure a provider's model before starting agy, and restart the native client after changing live settings. Native Google subscription quota is unavailable while a gateway is active; managed Codex/xAI provider quota remains available; native session Usage remains separate from subscription quota.
- Managed Proxy uses macOS/Linux. Windows can use foreground `proxy serve --takeover agy`; see [proxy management](proxy.md).
- An endpoint keeps the format it was added with: a Responses-only endpoint is reached through the proxy, never written into agy as a Chat Completions URL. This integration does not infer a protocol from the provider name or turn an arbitrary API into a compatible coding model. Service-specific thinking parameters, model availability and tool support still depend on the upstream service.

## Compatibility evidence

Real agy conversations and tool execution were verified with DeepSeek through direct OpenAI, proxied OpenAI, and proxied Anthropic connections. Isolated tests cover protocol conversion, fragmented streams, credential separation and failover. GLM, Kimi and Qwen configurations follow their documented API formats; real-account tests for those services have not been performed.

Official references: [DeepSeek Anthropic compatibility](https://api-docs.deepseek.com/guides/anthropic_api), [GLM coding endpoints](https://docs.z.ai/devpack/quick-start), [Kimi protocol compatibility](https://platform.moonshot.ai/docs/api), [Qwen OpenAI compatibility](https://www.alibabacloud.com/help/en/model-studio/compatibility-of-openai-with-dashscope).

## API balance queries

DeepSeek API providers use the same **Balance** query as Claude Code and Codex, not Google subscription quota. New API providers keep Usage Query disabled until you enable it. In the provider editor, open **Usage Query**, select **Balance**, enable it and save; then press `r` on the provider row. The query uses that card’s saved API key and calls DeepSeek’s balance API. Other services need a supported balance/coding-plan query or a custom usage script; OpenAI/Anthropic inference compatibility alone does not provide a quota API.

```bash
cc-switch-tui --app agy provider usage-query set deepseek --template balance --enabled
cc-switch-tui --app agy provider quota deepseek
```
