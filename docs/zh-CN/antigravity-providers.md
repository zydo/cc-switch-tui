# Antigravity API 供应商

[文档](../../README.zh-CN.md#文档) · [项目首页](../../README.zh-CN.md)

[English](../antigravity-providers.md) · 简体中文 · [日本語](../ja/antigravity-providers.md)

本指南介绍 Antigravity CLI 的 API 供应商配置。Google 原生订阅账号及其 Gemini／Claude 模型额度见[托管账号](accounts.md#antigravity-official-accounts)。


Antigravity 也可通过本地代理使用托管的 Codex 和 xAI 订阅，详见[账号管理](accounts.md)。代理会转换 Chat 请求、工具调用和流式响应。只提供 Responses 或 Anthropic API 的供应商也以同样方式经代理使用（卡片显示“需要路由”）。该连接的供应商许可尚未核实，参见[订阅兼容性](subscription-compatibility.md)。

## 选择供应商

在 Antigravity 应用中添加供应商，可选 DeepSeek、Zhipu GLM、Zhipu GLM en（Z.ai）、Kimi、Qwen 或自定义。厂商预设复用共享供应商定义。填入 API Key，选择该账号可用的模型。Qwen 预设使用国际端点；如账号需要地区或工作空间端点，请按控制台信息修改。

| 上游格式 | agy 连接方式 | 代理要求 |
| --- | --- | --- |
| OpenAI Chat Completions（`openai`） | 原生 OpenAI 网关 | 根地址或以 `/v1` 结尾的基础地址可直连；其它 API 基础路径需要代理 |
| Anthropic Messages（`anthropic`） | 原生 OpenAI 网关，由 CC-Switch TUI 转换 | 始终需要代理 |
| Gemini API（`genai`） | 原生 Gemini 网关 | 可直连或通过代理透传 |

填写 **API 基础 URL**，不要填写完整的 `/chat/completions` 或 `/messages` 请求地址。OpenAI 路径相对该基础地址拼接；Anthropic 使用 `/v1/messages`，已有的末尾 `/v1` 会保留。GLM 的 `/api/coding/paas/v4` 等前缀不会被重复添加 `/v1`。

需要路由的供应商显示 **需要路由**。选择模板、编辑字段或保存新卡片时不会弹出激活提示；显式选择供应商时，才会按需提示开启代理。标签、提示和错误遵循保存的中英文语言设置。

## CLI 示例

```bash
cc-switch-tui --app agy provider add --template deepseek --name DeepSeek --id deepseek --api-key "$DEEPSEEK_API_KEY"
cc-switch-tui --app agy provider switch deepseek
agy
```

其它厂商模板为 `glm`、`glm-en`、`kimi` 和 `qwen`。GLM 预设复用已有的 Anthropic 端点配置，因此需要代理。

```bash
cc-switch-tui --app agy provider add --name "Custom Messages" --id custom-messages --base-url https://api.example.com/anthropic --api-key "$PROVIDER_API_KEY" --model your-model --api-format anthropic
cc-switch-tui --app agy provider switch custom-messages
cc-switch-tui --app agy proxy enable
agy
```

自定义 OpenAI 兼容供应商使用 `--api-format openai` 和其 Chat Completions API 基础 URL。模型发现使用该供应商自己的凭据和上游 API，不使用 Google 原生账号。服务未提供模型发现时，也可手动填写模型 ID。

## 路由行为与限制

- Anthropic 路由转换系统指令、文本／图片、函数工具、工具结果、JSON 响应及流式文本／工具调用增量。发送的是上游供应商 API Key，不是本地代理凭据。
- OpenAI 和 Anthropic 候选共享 agy 原生 Chat 格式，可加入同一故障转移队列。Gemini 格式的候选使用独立协议。Google 官方账号和自定义 CA 配置不参与代理故障转移。
- 请求模型在候选的模型目录中时保持不变；不在目录中时使用该候选配置的默认模型。启用故障转移前，请配置各候选的模型和默认值。
- 启动 agy 前先配置供应商模型；修改实时配置后重启原生客户端。启用网关时无法查询 Google 原生订阅额度；托管 Codex/xAI 供应商仍可查询其绑定账号的额度；原生会话 Usage 与订阅额度分开。
- 托管代理支持 macOS/Linux。Windows 可使用前台 `proxy serve --takeover agy`，见[代理管理](proxy.md)。
- 端点保持添加时的格式：仅提供 Responses 的端点经代理使用，不会作为 Chat Completions 地址写入 agy。本功能不会根据厂商名称猜测协议，也不会将任意 API 变成兼容的编码模型。服务专属的思考参数、模型可用性和工具支持仍由上游决定。

## 兼容性验证

已用真实 agy 和 DeepSeek 验证 OpenAI 直连、OpenAI 代理、Anthropic 代理下的对话和工具执行。隔离测试覆盖协议转换、分片流、凭据分离和故障转移。GLM、Kimi、Qwen 配置依据其官方 API 文档；尚未进行这些服务的真实账号测试。

官方参考：[DeepSeek Anthropic 兼容](https://api-docs.deepseek.com/guides/anthropic_api)、[GLM 编码端点](https://docs.z.ai/devpack/quick-start)、[Kimi 协议兼容](https://platform.moonshot.ai/docs/api)、[Qwen OpenAI 兼容](https://www.alibabacloud.com/help/en/model-studio/compatibility-of-openai-with-dashscope)。

## API 余额查询

DeepSeek API 供应商与 Claude Code、Codex 一样使用 **余额（Balance）** 查询，不是 Google 订阅额度。新建 API 供应商的用量查询默认关闭，需要手动启用。在供应商编辑页面打开 **用量查询**，选择 **余额**、启用并保存，然后在供应商行按 `r`。查询使用该卡片保存的 API Key 调用 DeepSeek 余额 API。其它服务需要受支持的余额／套餐查询或自定义用量脚本；仅兼容 OpenAI／Anthropic 推理接口并不代表存在额度 API。

```bash
cc-switch-tui --app agy provider usage-query set deepseek --template balance --enabled
cc-switch-tui --app agy provider quota deepseek
```
