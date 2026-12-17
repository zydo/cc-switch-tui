# Proxy management

[Documentation](../README.md#documentation) · [Project home](../README.md)

English · [简体中文](zh-CN/proxy.md) · [日本語](ja/proxy.md)

This guide tracks `main`; see the [release notes](https://github.com/zydo/cc-switch-tui/releases/latest) for features available in the latest release.

Inspect and control daemon-managed per-app proxy routes for supported apps.

**Features:** independent enable/disable per app, per-app listen ports, daemon-managed workers, current route inspection, dashboard telemetry, token accounting, and foreground serve mode for debugging.

The local proxy can route Claude Code, Codex, Gemini, Grok Build, and Antigravity API providers through CC-Switch TUI, adapt OpenAI Responses API and Chat Completions providers, let Codex use Anthropic Messages-compatible providers, and connect mainstream OpenAI-compatible models such as DeepSeek, Kimi, Qwen, OpenRouter, xAI, Groq, and Mistral where supported.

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

**Listen address.** The proxy listens on `127.0.0.1` by default. It adds your stored API keys and signed-in subscriptions to every request it receives and asks clients for no key, so `proxy config --listen-address 0.0.0.0` (or another non-local address) lets every device that can reach this machine use them. Subscription card addresses (`/p/…`) answer only this machine either way.

**Web pages and loops.** Every route refuses requests from web pages: a request carrying an `Origin` header or a `Sec-Fetch-Site`, `Sec-Fetch-Mode` or `Sec-Fetch-Dest` header, or one from this machine whose `Host` header names something other than a local name (DNS rebinding), gets 403, so an open browser tab cannot spend your keys. Agents send none of these. A provider whose URL points back at the proxy's own listener is refused with 400 instead of looping, and usage scripts may not call the proxy's ports.

Normal CLI/TUI proxy enable/disable actions are routed through the daemon. The daemon auto-starts when the first app proxy route is activated, runs one worker per active supported app (Claude, Codex, Gemini, Grok Build, Antigravity), and exits automatically when no proxy routes remain active.

> **Platform support:** The daemon-managed proxy relies on a Unix-domain-socket supervisor and is available **only on macOS and Linux**. On Windows, the CLI omits the `daemon` subcommand, and `proxy enable` reports `managed sessions are only supported on unix`. To run the local proxy on Windows, use the foreground mode instead, which starts the relay without the supervisor:
>
> ```bash
> cc-switch-tui proxy serve --takeover claude
> ```
>
> `proxy show` and `proxy config` work on all platforms. See upstream issue [#294](https://github.com/SaladDay/cc-switch-cli/issues/294).

See [managed accounts and xAI routing](accounts.md) for OAuth setup and [troubleshooting](troubleshooting.md) for port conflicts.

Antigravity supports native Google subscription accounts and configurable API providers. See [Antigravity API providers](antigravity-providers.md) for shared vendor templates, direct/Proxy requirements and compatibility evidence. DeepSeek has real-service validation; other vendor presets follow their documented protocols and still need account-specific verification.
