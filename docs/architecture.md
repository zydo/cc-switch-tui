# Architecture and storage

[Documentation](../README.md#documentation) · [Project home](../README.md)

English · [简体中文](zh-CN/architecture.md) · [日本語](ja/architecture.md)

## Core Design

- **SQLite-backed state**: Core data lives in `~/.cc-switch-tui/cc-switch-tui.db` by default (or under `$CC_SWITCH_TUI_CONFIG_DIR/` when set); legacy `config.json` is kept only for older import and migration paths
- **Skills SSOT**: Skill source files live in `~/.cc-switch-tui/skills/` by default (or under `$CC_SWITCH_TUI_CONFIG_DIR/skills/` when set), while install state and app enablement stay in the database
- **Provider pool**: Providers live once in the database (`pool_providers`, `pool_endpoints`) with a credential, one endpoint per wire format and its dialect; `app_bindings` adds a provider to an app with that app's own settings. Each app's live config is generated from the pool and its binding (`src-tauri/src/pool/`), so a provider shared by several apps is edited once
- **Conversion hub**: The local proxy converts between wire formats through one intermediate representation (`src-tauri/src/proxy/hub/`); the endpoint's dialect says what a vendor accepts beyond the standard format
- **Safe Live Sync (Default)**: Skip writing live files for apps that haven't been initialized yet (prevents creating `~/.claude`, `~/.codex`, `~/.gemini`, `~/.grok`, `~/.config/opencode`, `~/.hermes`, or `~/.openclaw` unexpectedly)
- **Atomic Writes**: Temp file + rename pattern prevents corruption
- **Shared Services**: CLI and TUI workflows use the business logic in `src-tauri/src/services/`
- **Write Coordination**: In-process locks and file locks coordinate state and live-configuration updates

## Providers, sign-ins and apps

A provider is a way to pay for model access, shared by every app that can use it. It has two parts: what every app shares, and what each app sets for itself.

**Shared: the credential and the endpoints.** The credential is one of:

- **A sign-in (Sign On).** A subscription account: the app's own login (Claude Code, Codex, Grok Build, Antigravity CLI, Gemini CLI), or an account signed in to cc-switch-tui (ChatGPT, xAI, GitHub Copilot). Each signed-in account is a provider of its own and shows its account (email) where an API-key provider shows its address. Cards are named after the sign-in: "Claude Code Sign On", "Codex Sign On", "Grok Sign On", "Antigravity CLI Sign On", "Gemini CLI Sign On", "GitHub Copilot Sign On".
- **An API key** with one to four endpoints, one per wire format: OpenAI Chat Completions, OpenAI Responses, Anthropic Messages and Gemini.

Every app's form shows all of a provider's endpoints; editing one edits it for every app.

**Per app: the binding.** Adding a provider to an app binds it there with that app's settings (models and model mapping, context and compaction windows, reasoning and other agent options), filled from the app's defaults and editable. The binding also records which endpoint the app uses: Auto, or one the user picked under Advanced.

**Which apps a provider serves.** For each app, a provider resolves to one of three outcomes (`src-tauri/src/domain/resolve.rs`):

- **Direct**: the app speaks one of the provider's endpoints itself and the credential needs no proxy.
- **Through the local proxy**: the proxy converts the app's format to an endpoint's (`src-tauri/src/proxy/hub/`), or adds a subscription's tokens.
- **Unavailable**: the credential may not be used in that app, or no endpoint fits.

A provider added in one app is offered to every app where it resolves. Signing in adds one card per account to every app the subscription may serve. Which subscription may serve which app follows [Which third-party coding agents can use your AI subscription?](subscription-compatibility.md): every combination except those marked "Direct use of subscription credentials restricted" or "Personal subscription access ended". Today that means:

| Sign-in | Apps |
|---|---|
| Claude Code's login | Claude Code |
| ChatGPT (Codex) | Codex (its own login, or another account it signs in with), Claude Code, Grok Build, Antigravity CLI, OpenCode, Hermes, OpenClaw, Pi |
| xAI (Grok) | Grok Build (its own login; other accounts through the proxy), Claude Code, Codex, Antigravity CLI, OpenCode, Hermes, OpenClaw, Pi |
| Antigravity CLI's login | Antigravity CLI |
| GitHub Copilot | Claude Code |

Here, xAI (Grok) and Grok Build mean the terminal in `~/.grok`. The Grok Build desktop app, formerly Cursor, is outside this tool.

Gemini CLI does not use other subscriptions yet.

**Several accounts.** ChatGPT and xAI keep any number of accounts in cc-switch-tui; each is its own card in every app it serves. A GitHub Copilot card picks one of its accounts. An app's own login is its "Sign On" card. In Codex, another ChatGPT account is a card that signs Codex in with that account (written into `auth.json`); in Grok Build another xAI account goes through the proxy. Antigravity CLI keeps several Google accounts and switches between them inside its sign-in card. Claude Code and Gemini CLI show the one account they are signed in with.

**Apps the proxy does not take over.** OpenCode, Hermes, OpenClaw and Pi read their providers from their own config files. A subscription card there names its address at the local proxy, `http://127.0.0.1:<port>/p/<app>/<card id>/v1`, with a placeholder key; the proxy answers that address with the card's subscription. The address is the card worker's port, 15826 by default: while any of these apps has a subscription card in its config, the proxy daemon runs a worker for card addresses on `127.0.0.1` there, and stops it when none does. It takes over no app. cc-switch-tui starts it when it starts (TUI or a `provider` command), when a subscription is signed in, and when you switch apps after signing in elsewhere, and when a card is added to an app's config; it stops it when the last such card is removed from the configs or deleted, or at the next of those points after the cards are hidden. A card entry still written for the main port (15821, by an earlier version) is rewritten to this address at the same points. Card addresses answer only connections from this machine. On Windows, which has no daemon, run `cc-switch-tui proxy serve --listen-port 15826` while these apps use a subscription.

## Format conversion and dialects

The local proxy speaks four wire formats: Anthropic Messages, OpenAI Chat Completions, OpenAI Responses and Gemini. Every request takes the same fixed path, so routing computes it instead of searching for a converter:

```
client dialect → client format → IR → upstream format → upstream dialect
Claude Code    → Anthropic     → IR → OpenAI Chat     → DeepSeek
Codex          → Responses     →      Responses       → xAI          (same format: no IR)
```

- **One intermediate representation.** The IR (`src-tauri/src/proxy/hub/`) is modelled on [Open Responses](https://www.openresponses.org/specification), with typed vendor extensions for what the standard has no field for. Each wire format has one codec that decodes into the IR and encodes out of it, for whole replies and for streams. When the client and upstream formats match, the IR is skipped; when the dialects match too, the request passes through unchanged.
- **Dialects.** A dialect is what one vendor accepts beyond the standard format: how reasoning is switched on and how much effort is asked for, whether earlier reasoning is sent back, prompt-cache markers, hosted tool types, fields it rejects, stream-only replies (`src-tauri/src/domain/dialect.rs`). The encoder reads these capabilities while it encodes, so nothing a vendor needs is dropped before it is known. Known dialects include OpenAI, the ChatGPT backend used by Codex logins, xAI, GitHub Copilot, DeepSeek, Kimi, GLM, Qwen, MiniMax, MiMo, StepFun, OpenRouter, SiliconFlow, OpenCode Zen and Bedrock; anything else is Standard, which sends only what the format itself defines.
- **Where a dialect comes from.** Each endpoint stores its dialect. A vendor preset sets it; an endpoint not made from a preset gets the dialect its host implies; model names are not used to guess it. `cc-switch-tui provider dialect <id> [dialect|auto]`, or `D` in the TUI's provider list, overrides it (see [Provider pool and dialects](cli.md#provider-pool-and-dialects)).
- **Reasoning stays with its provider.** Opaque reasoning (signed thinking, encrypted reasoning items) is bound to the provider that produced it and is replayed only to that provider, so a failover or a switch never sends one vendor's reasoning to another.
- **Usage.** Token usage is read by wire format, not by app, and every quota query returns one shared result shape.

The rules the hub keeps, and the tests that check them (`src-tauri/tests/ir_cases.rs`, `src-tauri/tests/route_matrix.rs`), are listed in the [IR hub acceptance inventory](maintenance/ir-hub-acceptance.md).

## The v0.1.4 redesign

v0.1.4 rebuilt how providers are stored and how the proxy converts requests. What changed, compared with v0.1.3:

| Area | Up to v0.1.3 | From v0.1.4 |
|---|---|---|
| Storage | Each app had its own provider rows; the same key used in three apps was three providers, edited separately | One shared pool (database schema v28: `pool_providers`, `pool_endpoints`, `app_bindings`); a provider is edited once and every app that can use it lists it |
| API-key provider | One base URL and one protocol per app entry | One credential with one to four endpoints, one per wire format, each with its dialect; per-app settings (models, model mapping, windows, reasoning) live in the app's binding |
| Format conversion | Separate converters for each pair of formats, plus special cases for vendors | One IR hub modelled on Open Responses, one codec per format, vendor behaviour as declared dialects |
| Vendor behaviour | Partly inferred from model names | Taken from the preset or the endpoint's host, and overridable per endpoint |
| Subscriptions | One OAuth entry per app with an account picker inside | One Sign On card per signed-in account, shown with its account in every app it may serve |
| OpenCode, Hermes, OpenClaw, Pi | No subscription use | Subscription cards at a local card address, answered by a daemon worker on `127.0.0.1:15826` |

**Upgrading from v0.1.3.** The first start of v0.1.4 creates a database backup in `~/.cc-switch-tui/backups/` (or `$CC_SWITCH_TUI_CONFIG_DIR/backups/`). Schema v28 drops the old provider rows. Startup rebuilds the pool from providers still present in live app configs and matches Sign On cards to signed-in accounts. Re-enter any providers saved only in the old database. To look them up, use a compatible older version such as v0.1.3 with a copy of the pre-upgrade `.db` backup in a separate configuration directory. Importing an old SQL dump into the current version also drops those rows.

**No longer imported.** Upstream cc-switch's `ccswitch://` deep links and its SQL backups, and `config.json` files in the old v1 shape, are not imported. Use `ccswitch-tui://` links and this project's own exports.

## Configuration Files

**CC-Switch TUI Storage** (default: `~/.cc-switch-tui`, override: `CC_SWITCH_TUI_CONFIG_DIR`):
- `~/.cc-switch-tui/cc-switch-tui.db` - Main database for providers, MCP, prompts, and app state
- `~/.cc-switch-tui/settings.json` - Settings
- `~/.cc-switch-tui/skills/` - Installed skill sources (SSOT)
- `~/.cc-switch-tui/backups/` - Auto-rotation (keep 10)
- `~/.cc-switch-tui/config.json` - Legacy JSON kept for compatibility and import flows

When `CC_SWITCH_TUI_CONFIG_DIR` is set, CC-Switch TUI uses that directory as its config root; existing data under `~/.cc-switch-tui` is not migrated automatically.

**Live Configs:**
- Claude: `~/.claude/settings.json` (provider/common config), `~/.claude.json` (MCP), `~/.claude/CLAUDE.md` (prompts)
  - Directory: `CLAUDE_CONFIG_DIR`, then `claudeConfigDir` in CC-Switch TUI settings, then `~/.claude`.
  - The MCP file follows `claudeConfigDir` when that override is set (a sibling `<directory name>.json`). Otherwise it is `~/.claude.json`. `CLAUDE_CONFIG_DIR` does not move the MCP file.
- Codex: `~/.codex/auth.json` (auth state), `~/.codex/config.toml` (provider/common config + MCP), `~/.codex/AGENTS.md` (prompts)
  - Directory: `codexConfigDir` in CC-Switch TUI settings, then `$CODEX_HOME` when it points to an existing directory, otherwise `$HOME/.codex`.
- Gemini: `~/.gemini/.env` (provider env), `~/.gemini/settings.json` (settings + MCP), `~/.gemini/GEMINI.md` (prompts)
  - Directory: `geminiConfigDir` in CC-Switch TUI settings, then `~/.gemini`.
- Grok Build: `~/.grok/config.toml` (model profiles, default model, and MCP)
  - Directory: `grokConfigDir` in CC-Switch TUI settings, then `~/.grok`.
- Antigravity: `~/.gemini/config/` (MCP, prompts and skills), `~/.gemini/antigravity-cli/` (native sessions and settings). Native credentials remain in Antigravity’s OS keychain or its own file-storage mode; managed account copies remain in CC-Switch TUI’s private directory. These paths use `~/.gemini` under the home directory. They do not follow the Gemini `geminiConfigDir` override.
- OpenCode: `~/.config/opencode/opencode.json` (providers + MCP + runtime config), `~/.config/opencode/AGENTS.md` (prompts)
  - Directory: `opencodeConfigDir` in CC-Switch TUI settings, then `~/.config/opencode`.
- Hermes: `<Hermes home>/config.yaml` (providers + MCP + memory settings), `AGENTS.md` (prompts), `skills/`, and `memories/`. Directory priority: `hermesConfigDir` in CC-Switch TUI settings, then nonblank `HERMES_HOME`, then the platform default (`~/.hermes` on macOS/Linux; `%LOCALAPPDATA%\hermes` on Windows). Launch CC-Switch TUI from an environment that exports the same `HERMES_HOME` as Hermes.
- OpenClaw: `~/.openclaw/openclaw.json` (providers + env/tools/agents defaults), `~/.openclaw/AGENTS.md` (prompts)
  - Directory: `openclawConfigDir` in CC-Switch TUI settings, then `~/.openclaw`.
- Pi: `~/.pi/agent/models.json` (additive providers), `~/.pi/agent/settings.json` (read-only defaults/session location), `~/.pi/agent/AGENTS.md`, `SYSTEM.md`, `APPEND_SYSTEM.md`, `prompts/`, `skills/`, and `sessions/`
  - Agent directory: `piConfigDir` in CC-Switch TUI settings, then `PI_CODING_AGENT_DIR`, then `~/.pi/agent`.
  - Session directory: `PI_CODING_AGENT_SESSION_DIR` when it is set, otherwise `sessionDir` in Pi's own settings.
