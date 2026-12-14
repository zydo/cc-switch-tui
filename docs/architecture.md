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

Gemini CLI does not use other subscriptions yet.

**Several accounts.** ChatGPT and xAI keep any number of accounts in cc-switch-tui; each is its own card in every app it serves. A GitHub Copilot card picks one of its accounts. An app's own login is its "Sign On" card. In Codex, another ChatGPT account is a card that signs Codex in with that account (written into `auth.json`); in Grok Build another xAI account goes through the proxy. Antigravity CLI keeps several Google accounts and switches between them inside its sign-in card. Claude Code and Gemini CLI show the one account they are signed in with.

**Apps the proxy does not take over.** OpenCode, Hermes, OpenClaw and Pi read their providers from their own config files. A subscription card there names its address at the local proxy, `http://127.0.0.1:<port>/p/<app>/<card id>/v1`, with a placeholder key; the proxy answers that address with the card's subscription. The address is the card worker's port, 15826 by default: while any of these apps has a subscription card in its config, the proxy daemon runs a worker for card addresses on `127.0.0.1` there, and stops it when none does. It takes over no app. cc-switch-tui starts it when it starts (TUI or a `provider` command), when a subscription is signed in, and when you switch apps after signing in elsewhere, and when a card is added to an app's config; it stops it when the last such card is removed from the configs or deleted, or at the next of those points after the cards are hidden. A card entry still written for the main port (15821, by an earlier version) is rewritten to this address at the same points. Card addresses answer only connections from this machine. On Windows, which has no daemon, run `cc-switch-tui proxy serve --listen-port 15826` while these apps use a subscription.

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
- Codex: `~/.codex/auth.json` (auth state), `~/.codex/config.toml` (provider/common config + MCP), `~/.codex/AGENTS.md` (prompts)
  - Codex config directory uses CC-Switch TUI's manual override first. If no override is configured, CC-Switch TUI follows Codex's `$CODEX_HOME` when it points to an existing directory, otherwise it uses `$HOME/.codex`.
- Gemini: `~/.gemini/.env` (provider env), `~/.gemini/settings.json` (settings + MCP), `~/.gemini/GEMINI.md` (prompts)
- Grok Build: `~/.grok/config.toml` (model profiles, default model, and MCP)
- Antigravity: `~/.gemini/config/` (MCP, prompts and skills), `~/.gemini/antigravity-cli/` (native sessions and settings). Native credentials remain in Antigravity’s OS keychain or its own file-storage mode; managed account copies remain in CC-Switch TUI’s private directory.
- OpenCode: `~/.config/opencode/opencode.json` (providers + MCP + runtime config), `~/.config/opencode/AGENTS.md` (prompts)
- Hermes: `<Hermes home>/config.yaml` (providers + MCP + memory settings), `AGENTS.md` (prompts), `skills/`, and `memories/`. Directory priority: `hermesConfigDir` in CC-Switch TUI settings, then nonblank `HERMES_HOME`, then the platform default (`~/.hermes` on macOS/Linux; `%LOCALAPPDATA%\hermes` on Windows). Launch CC-Switch TUI from an environment that exports the same `HERMES_HOME` as Hermes.
- OpenClaw: `~/.openclaw/openclaw.json` (providers + env/tools/agents defaults), `~/.openclaw/AGENTS.md` (prompts)
- Pi: `~/.pi/agent/models.json` (additive providers), `~/.pi/agent/settings.json` (read-only defaults/session location), `~/.pi/agent/AGENTS.md`, `SYSTEM.md`, `APPEND_SYSTEM.md`, `prompts/`, `skills/`, and `sessions/`
