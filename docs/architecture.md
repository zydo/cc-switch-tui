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
