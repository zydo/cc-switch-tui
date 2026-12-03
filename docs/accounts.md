# Managed accounts and xAI routing

[Documentation](../README.md#documentation) · [Project home](../README.md)

English · [中文](zh/accounts.md) · [日本語](ja/accounts.md)

This guide tracks `main`; see the [release notes](https://github.com/zydo/cc-switch-tui/releases/latest) for features available in the latest release.

## Managed Accounts

Manage ChatGPT/Codex OAuth accounts locally and reuse them across provider profiles, including using a Codex OAuth account as a Claude Code provider through the local proxy.

**Features:** device-flow login, account listing, default account selection, account removal, and provider binding without copying long-lived tokens into each provider.

```bash
cc-switch-tui auth status                # Show ChatGPT/Codex account status
cc-switch-tui auth login                 # Sign in with ChatGPT/Codex OAuth
cc-switch-tui auth login --account-id <id> # Reauthenticate an existing account, preserving bindings
cc-switch-tui auth list                  # List signed-in accounts
cc-switch-tui auth default <account-id>  # Set the default account
cc-switch-tui auth remove <account-id>   # Remove an account
cc-switch-tui auth logout                # Remove all ChatGPT/Codex auth data
```

The bare `auth` subcommands manage ChatGPT/Codex accounts and stay backward
compatible. The same operations are available symmetrically per provider:

```bash
cc-switch-tui auth codex login           # Same as `auth login` (alias: auth openai ...)
cc-switch-tui auth xai login             # Sign in to xAI (Grok) with the device flow
cc-switch-tui auth xai status
cc-switch-tui auth xai logout            # Remove managed xAI auth data
```

Members of the same ChatGPT workspace have separate local account IDs. Managed accounts saved by older versions require reauthentication: find the ID with `cc-switch-tui auth list`, then run `cc-switch-tui auth login --account-id <id>`, or choose **Reauthenticate** in the TUI account menu. Sign in as the original user in the same workspace to preserve provider bindings.

## xAI / Grok OAuth routing

Claude Code and Codex's `xai-oauth` templates require the local proxy. Grok Build Official can use its native login directly, or use the proxy for managed routing.

### Reuse an existing login

If you already signed in with `grok login`, a route without an explicit account binding can reuse that login when no usable managed xAI account is available. A successful token refresh must verify the account identity before adoption. An explicitly bound provider never silently switches to a different native account; native credentials can repair only the same account. Otherwise, sign in separately with `cc-switch-tui auth xai login`.

Native credential refreshes can update `~/.grok/auth.json`, while preserving a concurrently changed login. Switching providers or disabling routing does not sign you out of Grok. `cc-switch-tui auth xai logout` clears the manager's xAI account store, not Grok's native login; a subsequent route can adopt that native login again.

### Configure routes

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

The Codex template publishes a Grok model catalog and does not require ChatGPT login. Quota queries use the bound account and report the weekly window, without inventing a five-hour window. Native official quota queries can read Grok's auth file without modifying it when no managed account is available.

Grok Build Official also supports a managed route:

```bash
cc-switch-tui --app grokbuild provider switch grokbuild-official
cc-switch-tui --app grokbuild proxy enable
grok -p "Reply with exactly GROK-OK; do not use tools."
cc-switch-tui --app grokbuild proxy disable
```

Disabling this route removes the private live-only model profile and restores native configuration. Restart Grok Build if it has cached the previous configuration.

### TUI selection and proxy requirements

Providers that require routing show a **Needs Proxy** badge. Choosing a template or saving, editing, or copying a provider does not open a routing prompt. Adding or copying a routing-dependent provider saves the record without activating it. Explicitly selecting or starting such a provider prompts for routing when needed. Editing an already active provider still synchronizes its configuration when its route is ready. CLI commands may also print routing notices; use `proxy enable` to activate the route.

### Search and usage

The Grok Official proxy profile enables backend search and preserves MCP servers and user search-model settings. The proxy does not force tool priority: Grok may still choose a configured skill such as Tavily.

The **Proxy Dashboard** shows request activity. **Usage** records tokens reported in upstream responses, including Responses API JSON and streaming responses; missing token counts are not estimated, and cached tokens are not counted twice. Subscription **quota** is a separate account-level limit, so these displays need not change together.

### Credentials and troubleshooting

`proxy serve` alone starts a debugging server without rewriting client configuration. Prefer `proxy enable`, or explicitly use `proxy serve --takeover claude` / `--takeover codex` when no managed session is active. Managed OAuth tokens are stored privately (0600), separately from client configuration; an adopted native login also remains in Grok's credential file. Workers coordinate refreshes under a cross-process lock. API requests remain pinned to the xAI origin even if a provider's editable URL or API format changes.

After updating the binary, restart old TUI sessions and disable/re-enable managed routes so workers load the update. HTTP 403 `personal-team-blocked:spending-limit` indicates an account spending-limit rejection, not successful model generation. Check account limits and subscription quota before retrying.

See [proxy management](proxy.md) for daemon controls and platform support.
