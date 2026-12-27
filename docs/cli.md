# Command-line guide

[Documentation](../README.md#documentation) · [Project home](../README.md)

English · [简体中文](zh-CN/cli.md) · [日本語](ja/cli.md)

This guide tracks `main`; see the [release notes](https://github.com/zydo/cc-switch-tui/releases/latest) for features available in the latest release.

## Getting started

```bash
cc-switch-tui provider list              # List providers
cc-switch-tui provider switch <id>       # Switch provider
cc-switch-tui use <id>                   # Switch provider (shortcut)
cc-switch-tui provider export <id>       # Export a Claude provider to a standalone settings file
cc-switch-tui provider stream-check <id> # Check provider endpoint connectivity
cc-switch-tui start claude <id>          # Launch Claude with this provider without switching globally (macOS/Linux)
cc-switch-tui start codex <id>           # Launch Codex with this provider without switching globally (macOS/Linux)
cc-switch-tui start codex <id> --shared-sessions # Share persistent Codex history across providers (macOS/Linux)
cc-switch-tui start claude <id> --dry-run # Preview the launch without starting Claude (macOS/Linux)
cc-switch-tui auth list                  # List managed ChatGPT/Codex OAuth accounts
cc-switch-tui sessions list --all        # Review saved assistant sessions
cc-switch-tui sessions sync-usage --all  # Import local session token/cost usage
cc-switch-tui config webdav show         # Inspect WebDAV sync settings
cc-switch-tui env tools                  # Check local CLI tools
cc-switch-tui mcp sync                   # Sync MCP servers
cc-switch-tui proxy show                 # Inspect proxy routes and status

# Use the global `--app` flag to target specific applications:
cc-switch-tui --app claude provider list    # Manage Claude providers
cc-switch-tui mcp sync                     # Sync MCP configuration across all supported apps
cc-switch-tui --app gemini prompts list     # List Gemini prompts
cc-switch-tui --app hermes provider list    # Manage Hermes providers
cc-switch-tui --app openclaw provider list  # Manage OpenClaw providers
cc-switch-tui --app grokbuild provider list # Manage Grok Build providers
cc-switch-tui --app agy provider list       # Manage Antigravity official accounts
cc-switch-tui --app pi provider list        # Manage Pi providers

# Supported apps: `claude` (default), `codex`, `gemini`, `grokbuild`, `agy`, `opencode`, `hermes`, `openclaw`, `pi`
```

On macOS/Linux, use `cc-switch-tui start` when you want different providers in multiple terminals. It only affects the Claude or Codex session launched by that command; `provider switch` and `use` still change the global provider. In the TUI, select a provider on the Providers page and press `o` for the same behavior.

Temporary CLI launches require an initialized, current-schema manager database and a provider that supports direct connections. Providers that require routing are rejected by a read-only check before startup recovery. If initialization or migration is needed, run the manager normally first. For routing-required providers, the TUI `o` menu also offers an explicitly labeled option to enable proxy, switch globally, and launch; that option is not an isolated temporary launch.

On macOS/Linux, add `--shared-sessions` to `start codex` to share the configured Codex home's sessions, archived sessions, and SQLite history index. Each provider uses a persistent, private directory under that home's `.cc-switch-tui-launches/`; these directories must remain in place because Codex records session paths through them. Different providers can run concurrently; a second shared launch of the same provider is rejected while the first is running. Codex's per-thread writer locks are shared too, so close an active session before resuming it from another provider. Login changes are saved back to that provider, while launch-specific configuration is kept out of the saved provider settings. Native `--model`, `resume`, and `fork` arguments are supported; `--config`, `--profile`, and `--oss` overrides are not supported in shared mode.

Shared launches use the existing unified `custom` provider identifier without changing the global history setting. To include older official sessions, use the existing **Unified Codex session history** setting and its optional migration. Cross-provider continuation still depends on the upstream accepting the old conversation's content, including encrypted reasoning. Direct-compatible providers retain the default isolated temporary-launch behavior.

See the command groups below for more examples.

## Provider Management

Manage API configurations for **Claude Code**, **Codex**, **Antigravity**, **Gemini**, **Grok Build**, **OpenCode**, **Hermes**, **OpenClaw**, and **Pi**. Grok Build (xAI) in this tool is the terminal, and its configuration is `~/.grok/config.toml`. The desktop app, formerly Cursor, is a separate surface. Grok Build follows the same switch semantics: the Grok Sign On card uses native xAI OAuth in direct mode (see [login reuse and routed refresh](accounts.md)), and third-party providers write only the selected `[model."<name>"]` profile plus `[models].default` into `~/.grok/config.toml`, preserving your global settings, other custom models, and `[mcp_servers]`.

Pi provider management follows Pi's native additive model: membership comes from `models.json.providers`. CC-Switch TUI does not modify Pi login credentials or its global default provider/model.
The Pi TUI keeps the same table/form/shortcut conventions as the other apps and exposes Presets, System Prompts, and Prompt Templates as separate pages.

**Features:** One-click switching, standalone Claude settings export, multi-endpoint support, API key management, remote model discovery, and per-app diagnostics such as speed testing or endpoint connectivity checks where supported.

For a custom Claude provider, use `--config-file` with a private JSON file containing the provider settings (including `env.ANTHROPIC_BASE_URL` and `env.ANTHROPIC_API_KEY`), or supply both `--base-url` and `--api-key`. The TUI also supports interactive setup.

```bash
cc-switch-tui provider list              # List all providers
cc-switch-tui provider current           # Show current provider
cc-switch-tui provider switch <id>       # Switch provider
cc-switch-tui use <id>                   # Switch provider (shortcut)
cc-switch-tui provider add --name "My Claude" --config-file ./claude-provider.json
cc-switch-tui provider edit <id>         # Edit existing provider
cc-switch-tui provider duplicate <id>    # Duplicate a provider
cc-switch-tui provider delete <id>       # Delete provider
cc-switch-tui provider export <id>       # Export to ./.claude/settings.local.json for Claude auto-load
cc-switch-tui provider speedtest <id>    # Test API latency
cc-switch-tui provider stream-check <id> # Check provider endpoint connectivity
cc-switch-tui provider fetch-models <id> # Fetch remote model list
cc-switch-tui provider export <id> --output ~/.claude/settings-demo.json # Custom settings file path
```

`stream-check` probes endpoint reachability; an HTTP response does not prove API-key validity, model availability or successful inference.

### Provider pool and dialects

Every provider lives in one pool. A provider added in one app is listed in every app that can use it: directly when the app speaks one of its endpoints' formats, otherwise through the local proxy. The copies share the key and endpoints, so editing it in one app updates the others, including their live configs where it is in use. Removing it from one app leaves the others.

A vendor preset (DeepSeek, Zhipu GLM, Kimi, Qwen, MiniMax, MiMo, ModelScope, OpenCode Go, OpenRouter) brings every endpoint the vendor serves, so each app talks to the vendor in its own format, and each app gets its own version of the preset (models, reasoning settings). Adding the same key at the same address in another app gives that app the provider already in the pool, not a second one; in the same app it adds another card (for other models, say). A different key is a separate account (named `Name (2)` and so on), for switching or failover. A signed-in ChatGPT or xAI subscription (cc-switch-tui's sign-in, or the Codex or Grok CLI's own) is listed in each other app that can use it; its own app keeps its **Sign On** card. Subscriptions are not added by hand; for OpenAI or xAI by API key, add a custom provider. Lists follow the sign-ins: after signing out of an app or a subscription, its Sign On cards are hidden until you sign in again (checked at startup and when you switch apps).

A custom provider starts with the endpoint you enter. If the vendor also serves another format, add it, and apps that went through the proxy talk to it directly:

```bash
cc-switch-tui provider pool list                         # Every pool provider and the apps that use it (✓ = current)
cc-switch-tui --app codex provider pool unbound          # Pool providers Codex can use but has not added
cc-switch-tui --app codex provider pool bind <pool-id>   # Add one to Codex (add --switch to use it right away)
cc-switch-tui provider dialect <id>                      # Show the dialect each endpoint speaks
cc-switch-tui provider dialect <id> kimi                 # Choose a dialect; `auto` follows the endpoint's host
cc-switch-tui provider add-endpoint <id> openai_chat https://api.example.com/v1  # Add an endpoint in another format
```

A dialect tells the proxy what an OpenAI- or Anthropic-compatible vendor accepts beyond the standard format: how reasoning is switched on, whether earlier reasoning must be sent back, and which fields it rejects. Built-in presets set it; for other providers it follows the endpoint's host (for example `api.deepseek.com` is DeepSeek). Choose one when a gateway serves a vendor under its own host. Subscriptions (ChatGPT, xAI, GitHub Copilot) take their dialect from the sign-in.

In the TUI's provider list, `b` adds a provider from the pool (one removed from this app), `D` chooses the selected provider's dialect and `E` adds an endpoint in another format. Quota and usage appear on the main page and through `provider quota`, whatever the source: a subscription's windows, a balance, a coding plan or a usage script.

In the TUI, editing an API-key provider in Claude Code, Codex, Grok Build or Antigravity shows all of its endpoints (OpenAI Chat, OpenAI Responses, Anthropic, Gemini), not only the one this app uses; editing them changes the provider in every app. A new provider needs at least one of OpenAI Chat, OpenAI Responses or Anthropic (Antigravity also accepts Gemini alone), and a preset fills in every endpoint the vendor serves. **This app uses** shows the endpoint the app talks to and whether it is direct or goes through the local proxy (noting when the proxy is not running). Under **Advanced**, **Endpoint to use** is **Auto** (prefer an endpoint the app reaches directly) or one specific endpoint, for this app only. Account pickers list the signed-in accounts by email, and an unbound card shows **Follow default** with the account it resolves to.

Database version 28 introduced the pool. Upgrading from an earlier version starts with an empty pool: providers found in the apps' live configs (each app's current one, and every provider listed by OpenCode, OpenClaw, Hermes and Pi) are imported again, and other providers need to be added again.

## MCP Server Management

Manage Model Context Protocol servers across Claude, Codex, Antigravity, Gemini, Grok Build, OpenCode, and Hermes.

**Features:** Unified management, multi-app support, stdio/http/sse transports, authenticated remote-server headers, automatic sync, and TOML/JSON live-config adapters.

```bash
cc-switch-tui mcp list                   # List all MCP servers
cc-switch-tui mcp add                    # Add new MCP server (interactive)
cc-switch-tui mcp edit <id>              # Edit MCP server
cc-switch-tui mcp delete <id>            # Delete MCP server
cc-switch-tui mcp enable <id> --app claude   # Enable for specific app
cc-switch-tui mcp disable <id> --app claude  # Disable for specific app
cc-switch-tui mcp validate <command>     # Validate command in PATH
cc-switch-tui mcp sync                   # Sync across all supported apps
cc-switch-tui mcp import                # Import from all supported app configs
```

`mcp sync` and `mcp import` operate across all supported apps; omit `--app` for these commands. Sync follows each server’s enabled-app settings and skips uninitialized apps.

## Prompts Management

Manage system prompt presets for AI coding assistants.

**Cross-app support:** Claude (`CLAUDE.md`), Codex (`AGENTS.md`), Antigravity (`AGENTS.md`), Gemini (`GEMINI.md`), Grok Build (`AGENTS.md`), OpenCode (`AGENTS.md`), Hermes (`AGENTS.md`), OpenClaw (`AGENTS.md`), Pi (`AGENTS.md`, native system prompts, and prompt templates).

```bash
cc-switch-tui prompts list               # List prompt presets
cc-switch-tui prompts current            # Show current active prompt
cc-switch-tui prompts activate <id>      # Activate prompt
cc-switch-tui prompts deactivate         # Deactivate current active prompt
cc-switch-tui prompts create [name]      # Create a prompt preset, optionally naming it up front
cc-switch-tui prompts rename <id> [name] # Rename prompt preset, interactive if name is omitted
cc-switch-tui prompts edit <id>          # Edit prompt preset
cc-switch-tui prompts show <id>          # Display full content
cc-switch-tui prompts delete <id>        # Delete prompt
cc-switch-tui --app pi prompts system edit append # Edit APPEND_SYSTEM.md
cc-switch-tui --app pi prompts templates list     # List Pi prompt templates
```

## Skills Management

Manage and extend Claude Code/Codex/Antigravity/Gemini/Grok Build/OpenCode/Hermes/Pi capabilities with community skills.

**Features:** SSOT-based skills store, multi-app enable/disable, sync to app directories, manual update checks/updates, unmanaged scan/import, repo discovery, skills.sh marketplace search.

```bash
cc-switch-tui skills list                # List installed skills
cc-switch-tui skills discover <query>      # Discover available skills (alias: search)
cc-switch-tui skills market <query>      # Search skills.sh marketplace
cc-switch-tui skills install <name>      # Install a skill
cc-switch-tui skills check-updates       # Manually check for updates
cc-switch-tui skills update <name>       # Update one repository-backed skill
cc-switch-tui skills update --all        # Update all detected updates
cc-switch-tui skills uninstall <name>    # Uninstall a skill
cc-switch-tui skills enable <name>       # Enable for current app (--app)
cc-switch-tui skills disable <name>      # Disable for current app (--app)
cc-switch-tui skills info <name>         # Show skill information
cc-switch-tui skills sync                # Sync enabled skills to app dirs
cc-switch-tui skills sync-method [m]     # Show/set sync method (auto|symlink|copy)
cc-switch-tui skills scan-unmanaged      # Scan unmanaged skills in app dirs
cc-switch-tui skills import-from-apps <directory> # Import a directory listed by scan-unmanaged
cc-switch-tui skills repos list          # List skill repositories
cc-switch-tui skills repos add <repo>    # Add repo (owner/name[@branch] or GitHub URL)
cc-switch-tui skills repos remove <repo> # Remove repo (owner/name or GitHub URL)
cc-switch-tui skills repos enable <repo> # Enable repo without changing branch
cc-switch-tui skills repos disable <repo> # Disable repo without changing branch
```

## Usage Overview

The TUI home page shows a responsive 30-day view by app and model, including token/cost breakdowns, proxy state, and background refresh.

## Session History & Usage Statistics

Review saved assistant sessions, resume a session with one command, delete old records, and import local session logs into token/cost statistics.

**Features:** complete paged history, cross-app scanning, message preview, copyable resume commands, safe deletion, JSON output, visible-page token/cost details, and usage sync for Claude, Codex, Gemini, Antigravity, OpenCode, and Pi. Hermes cost is shown when available.

```bash
cc-switch-tui sessions list --all        # List saved sessions across supported apps
cc-switch-tui sessions show <id>         # Show session metadata and messages
cc-switch-tui sessions resume <id>       # Resume a saved session
cc-switch-tui sessions delete <id>       # Delete a saved session
cc-switch-tui sessions sync-usage --all  # Sync local logs into usage statistics
```

## Environment & Local Tools

Inspect environment conflicts and whether required local CLIs are installed.

```bash
cc-switch-tui env check                  # Check environment conflicts
cc-switch-tui env list                   # List relevant environment variables
cc-switch-tui env tools                  # Check Claude/Codex/Antigravity/Gemini/Grok/OpenCode/Hermes/OpenClaw/Pi CLIs
```

## Multi-language Support

CLI help, prompts, errors, and the TUI follow the saved English or Chinese language setting. Messages from external tools and services may retain their original language.

- Default language: English
- Go to `Settings` menu to switch language

## Utilities

Shell completions, environment management, and other utilities.

```bash
# Shell completions
cc-switch-tui completions install --activate   # Recommended: install + activate for bash/zsh
cc-switch-tui completions install              # Conservative: install only, no rc edits
cc-switch-tui completions status               # Inspect managed completion status
cc-switch-tui completions uninstall            # Remove managed completion assets
cc-switch-tui completions bash                 # Compatibility raw generator path
cc-switch-tui completions fish                 # Raw generation still works for non-managed shells

# Environment management
cc-switch-tui env check                  # Check for environment conflicts
cc-switch-tui env list                   # List environment variables

# Self-update (use brew upgrade for Homebrew installations)
cc-switch-tui update                     # Update to latest release
cc-switch-tui update --version vX.Y.Z    # Update to a specific version
```

Automated install/activation currently targets `bash` and `zsh` only. Other shells remain available through the raw generator path, for example `cc-switch-tui completions fish`.

### Antigravity

Antigravity supports native Google subscription accounts and configurable API providers. See [Antigravity API providers](antigravity-providers.md) for shared vendor templates, direct/Proxy requirements and compatibility evidence. DeepSeek has real-service validation; other vendor presets follow their documented protocols and still need account-specific verification.

For Antigravity, install the native `agy` CLI and use `auth agy login` or explicitly import an existing login with `auth agy import-current`. Restart native clients after account switching. Official Quota requires native login and displays **used** percentages, while agy `/usage` displays remaining percentages. Refresh it with `r` on the provider row; the background query does not switch accounts. See [accounts and quota](accounts.md#antigravity-official-accounts).
