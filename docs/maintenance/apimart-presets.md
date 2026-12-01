# APIMart presets

APIMart is an ordinary third-party provider preset. Provider availability and
list order do not imply a commercial relationship or recommendation. Existing
provider records are not rewritten.

Endpoint sources (checked 2026-10-16):

- [Claude Messages](https://docs.apimart.ai/cn/api-reference/texts/general/claude-messages):
  `https://api.apimart.ai/v1/messages`; the Anthropic SDK base URL is
  `https://api.apimart.ai`, with API-key authentication.
- [Gemini native API](https://docs.apimart.ai/cn/api-reference/texts/gemini/quickstart):
  `https://api.apimart.ai/v1beta/models/...`; the base URL is
  `https://api.apimart.ai`.
- [OpenAI Responses](https://docs.apimart.ai/cn/api-reference/texts/openai/responses)
  and [OpenAI-compatible SDKs](https://docs.apimart.ai/cn):
  use `https://api.apimart.ai/v1` for Codex, OpenCode, OpenClaw, Hermes and Pi.
  Pi uses the Responses protocol and the documentation's `gpt-5.2-pro` example.

Presets reuse existing CLI/TUI provider configuration paths. Model selection for
other applications follows the existing template behavior and can be edited.
The preset does not add image/video task APIs to the CLI. Informational links
point to the provider's ordinary website, without an upstream referral URL.
