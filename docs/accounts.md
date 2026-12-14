# Managed accounts and xAI routing

[Documentation](../README.md#documentation) · [Project home](../README.md)

English · [简体中文](zh-CN/accounts.md) · [日本語](ja/accounts.md)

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

<a id="cross-subscription-routing"></a>

## Use another subscription in Grok Build or Antigravity

Subscription cards are not added by hand; they appear when the subscription is signed in. Each signed-in account is a card of its own, named after the sign-in (**Codex Sign On**, **Grok Sign On**) and showing its account where other cards show their URL. With ChatGPT signed in (`cc-switch-tui auth codex login`, or `codex login` in the Codex CLI), Claude Code, Grok Build, Antigravity, OpenCode, Hermes, OpenClaw and Pi list a **Codex Sign On** card per account. With xAI signed in (`cc-switch-tui auth xai login`, or `grok login`), Claude Code, Codex, Antigravity, OpenCode, Hermes, OpenClaw and Pi list a **Grok Sign On** card per account. The subscription's own app signs in itself: its **Sign On** card is its own login (Codex Sign On in Codex, Grok Sign On in Grok Build). Another account is a card there too: in Codex it signs Codex in with that account; in Grok Build it goes through the proxy. Claude Code and Antigravity sign-ins serve only their own app. Before any account is stored in cc-switch-tui, the app's own login is offered as one card that follows the default account. Cards routed through the proxy show **Needs Proxy**; selecting one prompts you to enable routing. In OpenCode, Hermes, OpenClaw and Pi a subscription card names its address at the local proxy, which the proxy daemon answers with a worker of its own (port 15826) while any of them has such a card in its config ([Architecture](architecture.md#providers-sign-ins-and-apps)). To use OpenAI or xAI models by API key instead, add a custom provider with that key.

```bash
cc-switch-tui auth codex login
cc-switch-tui --app grokbuild provider list   # Lists the Codex card
cc-switch-tui --app agy provider list         # Lists Codex Sign On cards, and Grok Sign On once xAI is signed in
```

Select the saved provider and enable that app's proxy before starting `grok` or `agy`. Credentials stay in the managed account store; native client configuration contains only a placeholder. A Codex route with no explicit account uses the default managed account, or an existing `codex login` when no managed account is stored. Provider quota uses that account. While the route is selected, Grok Build and Antigravity list that account's visible GPT models (such as Sol, Terra, Luna, and Astra) as separate choices and hide the app's own models. Grok Build also offers `/context-window` choices per peer that stay within that model's maximum: 256K and 500K for models whose maximum is at least 500K, plus 1M for models that reach 1M; smaller models keep their single window. The stored template still defaults to GPT-6.2 Sol with a 1M context window until the account catalog is available; once it is, each model's own maximum becomes the default. xAI uses Grok 4.7 with 500K. Editing and saving preserves model settings for the selected profile. Claude Code's Codex template maps Fable to Astra, Opus/Sonnet to Sol, and Haiku to Luna. The same activation rule applies to every provider marked as needing local routing: selecting it records the choice, and enabling that app's proxy publishes it. Changing the default managed account or removing an account does not rewrite an active route; re-enable the route or restart the proxy daemon afterwards so the published models and requests use the new account.

Provider permission for routing a ChatGPT/Codex or xAI/Grok subscription through this tool has not been verified. See [subscription compatibility](subscription-compatibility.md).


## xAI / Grok OAuth routing

`cc-switch-tui auth xai login` and `grok login` stay the sign-in commands. The account may be on The X Subscription, or on a SuperGrok, Grok Build, or X Premium plan that is still renewing. This tool reads the quota the account reports and leaves the plan as it is. Here, Grok Build is the terminal (`grok`, `~/.grok`). The desktop app is a separate Grok Build surface. See [subscription compatibility](subscription-compatibility.md).

Claude Code and Codex's Grok Sign On cards require the local proxy. Grok Sign On in Grok Build can use its native login directly, or use the proxy for managed routing.

### Reuse an existing login

If you already signed in with `grok login`, a route without an explicit account binding can reuse that login when no usable managed xAI account is available. A successful token refresh must verify the account identity before adoption. An explicitly bound provider never silently switches to a different native account; native credentials can repair only the same account. Otherwise, sign in separately with `cc-switch-tui auth xai login`.

Native credential refreshes can update `~/.grok/auth.json`, while preserving a concurrently changed login. Switching providers or disabling routing does not sign you out of Grok. `cc-switch-tui auth xai logout` clears the manager's xAI account store, not Grok's native login; a subsequent route can adopt that native login again.

### Configure routes

```bash
cc-switch-tui --app claude provider list            # The Grok Sign On card's ID
cc-switch-tui --app claude provider switch <id>
cc-switch-tui --app claude proxy enable
cc-switch-tui --app claude provider quota <id>
```

Codex works the same way with `--app codex`. Its card publishes a Grok model catalog and does not require ChatGPT login. Quota queries use the bound account and report the weekly window, without inventing a five-hour window. Native official quota queries can read Grok's auth file without modifying it when no managed account is available.

Grok Sign On in Grok Build also supports a managed route:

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

The Grok Sign On proxy profile enables backend search and preserves MCP servers and user search-model settings. The proxy does not force tool priority: Grok may still choose a configured skill such as Tavily.

The **Proxy Dashboard** shows request activity. **Usage** records tokens reported in upstream responses, including Responses API JSON and streaming responses; missing token counts are not estimated, and cached tokens are not counted twice. Subscription **quota** is a separate account-level limit, so these displays need not change together.

### Credentials and troubleshooting

`proxy serve` alone starts a debugging server without rewriting client configuration. Prefer `proxy enable`, or explicitly use `proxy serve --takeover claude` / `--takeover codex` when no managed session is active. Managed OAuth tokens are stored privately (0600), separately from client configuration; an adopted native login also remains in Grok's credential file. Workers coordinate refreshes under a cross-process lock. API requests remain pinned to the xAI origin even if a provider's editable URL or API format changes.

After updating the binary, restart old TUI sessions and disable/re-enable managed routes so workers load the update. HTTP 403 `personal-team-blocked:spending-limit` indicates an account spending-limit rejection, not successful model generation. Check account limits and subscription quota before retrying.

See [proxy management](proxy.md) for daemon controls and platform support.

## Antigravity official accounts

Antigravity supports native Google subscription accounts and configurable API providers. See [Antigravity API providers](antigravity-providers.md) for shared vendor templates, direct/Proxy requirements and compatibility evidence. DeepSeek has real-service validation; other vendor presets follow their documented protocols and still need account-specific verification.

Select Antigravity with `--app agy` (aliases: `antigravity`, `antigravity-cli`). Google subscription accounts use the installed `agy` CLI's native browser login. Install that CLI before starting a new login.

```bash
cc-switch-tui auth agy status
cc-switch-tui auth agy login
cc-switch-tui auth agy import-current
cc-switch-tui auth agy list
cc-switch-tui auth agy switch <account-id>
cc-switch-tui auth agy remove <account-id>
cc-switch-tui --app agy
```

Existing native logins are collected only when explicitly imported. Removing a managed account does not sign out the native client. In the TUI managed-account screen, `i` imports the current native login and `p` accepts the browser callback URL during login.

Antigravity MCP, prompts and skills use `~/.gemini/config/`; they are separate from Gemini CLI's `.env` and OAuth credentials. Managed account records stay under CC-Switch TUI's private configuration directory.

Saving or renaming a provider does not switch Google's native account; explicitly activate the provider to apply its account binding. After a switch, restart existing Antigravity CLI/Desktop sessions.

Interrupted activations keep a private recovery record. Recovery never overwrites native credentials automatically. If the account and committed configuration cannot be reconciled, the error gives `auth agy list`, `auth agy switch <account-id>` and `auth agy import-current` as explicit recovery choices. Account commands remain available independently of application database startup; then activate the intended provider again.

Antigravity session history is available through the TUI Sessions page and the existing session commands:

```bash
cc-switch-tui --app agy sessions list
cc-switch-tui --app agy sessions sync-usage
cc-switch-tui --app agy provider fetch-models agy-official
cc-switch-tui --app agy provider quota agy-official
```

Native subscription model discovery uses `agy models`. It reads the current native account’s catalog without changing the account or selecting a model.

Usage is imported from native session logs. Native desktop/ACP sessions can be read; deletion and CLI resume are offered only for supported CLI session sources. Upstream manager-private profile directories are not scanned automatically.

Antigravity CLI Sign On cards expose Quota without configuring a usage script. Queries use native `agy --print /usage --output-format json`: Gemini and Claude/GPT shared groups each retain separate five-hour and weekly limits (plus the separate Gemini Argon window when returned). CLI and TUI show used percentages and reset times; a full bucket without a scheduled reset has no countdown. Explicit account bindings are preserved: inactive accounts use their last cached quota rather than switching the native login. Live official quota is unavailable while an API gateway is active. See the [official model quota documentation](https://antigravity.google/docs/cli/commands/usage).
