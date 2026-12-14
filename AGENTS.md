# AGENTS.md

This file is the canonical repository guide for coding agents.

## Quick routing

- Any task that runs the app or tests: read **Host safety** first.
- Adding or changing a command: see **CLI architecture**.
- Changing live config writes, credentials, the database schema or user-data sync: independent review, see **Verification and review**.
- Changing user-facing docs: see **Documentation**; no review gate.

## Host safety

The developer runs CC-Switch TUI, upstream CC-Switch and the managed apps on this machine with their real accounts. Their state lives under the host HOME: `~/.cc-switch-tui` (or `$CC_SWITCH_TUI_CONFIG_DIR`), upstream `~/.cc-switch` (or `$CC_SWITCH_CONFIG_DIR`, which this project never reads but must not disturb), and every app directory listed under **State and configuration model**, including `$CLAUDE_CONFIG_DIR` and `$CODEX_HOME`. Changing, importing or overwriting any of it breaks the developer's working setup, often silently.

Running the binary is not read-only: most commands call `AppState::try_new_with_startup_recovery()`, which imports live app configs, recovers proxy takeovers and writes the database. `cargo test` is not safe either, because tests that miss isolation fall back to the real HOME.

- **Safe on the host:** `cargo fmt`, `cargo fmt --check`, `cargo clippy`, `cargo check`, `cargo build`.
- **Sandbox only:** `cargo run`, the built binary, and `cargo test`. Use `scripts/sandbox.sh` (below).
- Container and VM tests receive only Git-tracked or explicitly allowlisted source, never the whole checkout: it holds ignored credentials and signing keys, and read-only mounts or UID mappings do not stop a process from reading them. Verify secret directories and real user state are absent before running test code; `scripts/sandbox.sh` does this.

### Sandbox runs

`scripts/sandbox.sh` streams a tracked-files snapshot into a disposable `rust:1.91.1` container (no host directory mounts, no `.git`), runs as the unprivileged `tester` user with `--init`, points HOME and every app config override into the container, and serializes tests like CI. Cargo registry and build output persist in named Docker volumes.

```bash
scripts/sandbox.sh                                        # CI suite: lib, bin and integration tests
scripts/sandbox.sh -- cargo test --test provider_commands # one integration target
scripts/sandbox.sh -- cargo run -- provider list          # run a command against sandbox state
scripts/sandbox.sh --shell                                # interactive shell (TUI via cargo run)
scripts/sandbox.sh --ref main --target-volume cc-switch-tui-sandbox-base -- cargo test --lib
```

- New files reach the sandbox only when tracked; mark them with `git add -N`.
- Some tests fail on unmodified code in some environments. When a failure looks unrelated, run the same command with `--ref <base>` and compare the sets of failing test names, not counts.
- Runs sharing a `--target-volume` take turns; give a parallel run (for example a baseline) its own volume.
- The default suite runs every stage even after a failure and ends with a per-stage summary.

## Commands

The Rust crate lives in `src-tauri/`. Run Cargo commands from that directory unless a command explicitly targets repository-root assets or scripts.

```bash
cd src-tauri

cargo fmt                                  # Format Rust code
cargo fmt --check                          # Check formatting, matching CI
cargo clippy                               # Run lints
cargo build --release                      # Build release binary at target/release/cc-switch-tui

# Sandbox only (prefix with scripts/sandbox.sh -- from the repository root):
cargo run                                  # Interactive mode
cargo run -- provider list                 # A specific CLI command
cargo run -- --app codex provider list     # A command for a specific app
cargo run -- proxy show                    # Inspect proxy state
cargo run -- env tools                     # Check local CLI tools
cargo test provider_switch                 # Tests whose names contain provider_switch
cargo test --test provider_commands        # A single integration test target
cargo test --test route_matrix             # End-to-end proxy route matrix
```

The repository pins Rust through `src-tauri/rust-toolchain.toml` to Rust 1.91.1 with `rustfmt` and `clippy`. Ordinary CI runs formatting, unit and integration tests, and Linux/Windows compilation checks. The separate `Release validation` workflow runs unsigned packaging and installer checks on manual dispatch. Only the tag-triggered `Release` workflow signs and publishes.

## Documentation

`README.md` and the user guides in `docs/` are the English source of truth, with translations in `README.zh-CN.md`, `README.ja.md`, `docs/zh-CN/` and `docs/ja/`.

- When you change an English page, update both translations in the same change, keeping equivalent sections, commands, platform caveats and links. A translation-only fix does not require touching English.
- Every guide starts with the same header under its title: a line linking the docs index and project home, a blank line, then the language line in the order English · 简体中文 · 日本語 with the current language unlinked. English (`docs/<page>.md`): `[Documentation](../README.md#documentation) · [Project home](../README.md)` and `English · [简体中文](zh-CN/<page>.md) · [日本語](ja/<page>.md)`. Translations use `[文档](../../README.zh-CN.md#文档) · [项目首页](../../README.zh-CN.md)` or `[ドキュメント](../../README.ja.md#ドキュメント) · [プロジェクトのトップ](../../README.ja.md)`, then for example `[English](../<page>.md) · 简体中文 · [日本語](../ja/<page>.md)`.
- Maintenance notes, changelog and license records may remain English-only; label them as such in translated navigation.

## Project overview

CC-Switch TUI is a Rust command-line management tool for Claude Code, Codex, Antigravity, Gemini, Grok Build, OpenCode, Hermes, OpenClaw, and Pi. It manages provider configurations, MCP servers, prompts, skills, WebDAV sync, local proxy routes, failover, daemon/start flows, deep-link imports, workspace memory files, and environment checks. The repository root holds docs, assets, install/update scripts, packaging metadata and Nix files; `docs/architecture.md` describes storage for users.

Module boundaries that are not obvious from the tree (paths under `src-tauri/src/`):

- `main.rs` creates startup state for most commands and dispatches; `cli/mod.rs` defines the Clap tree and the global `--app` flag.
- `cli/commands/` holds command I/O and prompts; durable logic shared with the TUI or other commands belongs in `services/`.
- `commands/` holds library helpers that are not Clap subcommands, such as the OpenClaw workspace operations.
- `cli/interactive/` and `cli/tui/` contain the ratatui UI, forms, overlays and route state.
- `database/` owns a mutex-wrapped rusqlite connection, schema creation and migration, backups and the DAO modules.
- `domain/` is the provider model shared by every app: a pool provider's credential, endpoints (wire format plus dialect) and `resolve`, which decides whether an app reaches a provider directly, through the proxy, or not at all. `pool/` splits an app's provider into a pool provider plus that app's settings and projects it back (`apps.rs`); `provider_preset_builtin.rs` holds the vendor presets and their endpoints, and `services/provider/pool.rs` shares providers between apps and keeps the Sign On cards.
- `app_config.rs`, `provider.rs` (the per-app provider row) and the per-app modules (`claude_*`, `codex_config.rs`, `gemini_*`, `grok_config.rs`, `agy_config.rs`, `hermes_config.rs`, `opencode_config.rs`, `openclaw_config.rs`, `pi_config/`) are the live-file adapters.
- `store.rs` defines `AppState`: database, in-memory `MultiAppConfig` snapshot, startup imports/recovery and `ProxyService`.
- `deeplink/` implements `ccswitch-tui://v1/import?...`; `daemon/` the Unix supervisor; `proxy/` the local multi-app proxy.

## State and configuration model

Core state lives in SQLite at `~/.cc-switch-tui/cc-switch-tui.db`, or `$CC_SWITCH_TUI_CONFIG_DIR/cc-switch-tui.db` when set, beside `settings.json`, `skills/` (installed skill sources) and `backups/` (rotating backups).

Legacy `config.json` and `skills.json` are migration/import sources only. `AppState::try_new()` validates and migrates legacy files into SQLite when needed, exports database state into a `MultiAppConfig` snapshot, seeds defaults, migrates old common-config semantics, and constructs `ProxyService`. `AppState::try_new_with_startup_recovery()` also imports live provider configs and recovers proxy takeovers. `AppState::save()` persists the snapshot back to SQLite.

Live config files are separate from CC-Switch TUI storage and are only synced or imported for initialized apps:

- Claude: `~/.claude/settings.json`, `~/.claude.json`, `~/.claude/CLAUDE.md`
- Codex: `~/.codex/auth.json`, `~/.codex/config.toml`, `~/.codex/AGENTS.md`
- Gemini: `~/.gemini/.env`, `~/.gemini/settings.json`, `~/.gemini/GEMINI.md`
- Grok Build: `~/.grok/config.toml`
- Antigravity: `~/.gemini/config/` (MCP, prompts, skills), `~/.gemini/antigravity-cli/` (native sessions/settings); native Google credentials use the OS keychain or native file storage.
- OpenCode: `~/.config/opencode/opencode.json`, `~/.config/opencode/AGENTS.md`
- Hermes: Hermes config directory from settings or default app location, with app-specific provider/prompt/MCP handling
- OpenClaw: `~/.openclaw/openclaw.json`, `~/.openclaw/AGENTS.md`
- Pi: `~/.pi/agent/models.json`, under the configured Pi agent directory

`CC_SWITCH_TUI_CONFIG_DIR`, `CLAUDE_CONFIG_DIR` and `CODEX_HOME` override those locations; tests also set `HOME`, `USERPROFILE`, `XDG_CONFIG_HOME`, `XDG_RUNTIME_DIR` and `XDG_STATE_HOME`.

## CLI architecture

Adding or changing a user-facing command usually requires updates in three layers:

1. Define the Clap shape in `src/cli/mod.rs` or the relevant `src/cli/commands/*.rs` file.
2. Implement command I/O and prompts in `src/cli/commands/`, keeping durable logic in `src/services/` when behavior is shared with the TUI or other commands.
3. Add or update tests under `src-tauri/tests/` or module-local `#[cfg(test)]` tests.

The global `--app` flag selects an `AppType`; Claude is the default. Supported app labels are `claude`, `codex`, `agy`, `gemini`, `grokbuild`, `opencode`, `hermes`, `openclaw`, and `pi`. OpenCode, Hermes, OpenClaw and Pi use additive provider workflows, while Claude, Codex, Antigravity, Gemini and Grok Build primarily switch a current provider. Grok Build here is the terminal (`grok`, `~/.grok`). The desktop app, formerly Cursor, shares that brand. Do not add `--app cursor`, and do not rename `grokbuild` or `auth xai`.

`update`, `completions`, `internal` and Unix `daemon` commands bypass startup state so they still run when the database has a future schema version or daemon-specific logging applies. Commands running under the daemon socket environment also skip it so the daemon-owned process coordinates state.

OpenClaw workspace helpers (`src/commands/workspace.rs`) restrict file access to the workspace allowlist (`AGENTS.md`, `SOUL.md`, `USER.md`, `IDENTITY.md`, `TOOLS.md`, `MEMORY.md`, `HEARTBEAT.md`, `BOOTSTRAP.md`, `BOOT.md`) and daily memory files, and deliberately reject symlinks and path traversal.

## TUI interaction guidance

- Keep primary TUI surfaces focused on fields, current values/status, and available actions.
- Put feature explanations, behavioral caveats, validation rules, and other long-form hints in the contextual `?` help for the focused control.
- Do not add persistent instruction or description panels when the same information can live in `?` help.

## Proxy architecture

The proxy command surface is `src/cli/commands/proxy.rs`, orchestration is `src/services/proxy.rs`, and the HTTP server is `src/proxy/server.rs` and `src/proxy/handlers.rs`. Requests flow through `HandlerContext`, `ProviderRouter`, `RequestForwarder`, provider adapters in `src/proxy/providers/`, and response handlers in `src/proxy/response*.rs`. Every format conversion goes through the IR hub in `src/proxy/hub/`: client dialect, client format, IR, upstream format, upstream dialect, skipping the IR when the formats match; dialect quirks live in the edges, not in per-route converters. `/p/<app>/<card id>/v1/responses` serves a subscription card to the apps the proxy does not take over (OpenCode, Hermes, OpenClaw, Pi), only to loopback peers; the daemon runs a card worker for it on `127.0.0.1:15826` (`CARD_WORKER` in `daemon/supervisor.rs`) while any of those apps has a subscription card in its config, started and stopped by `ProviderService::sync_card_worker`. Proxy tests are the focused integration targets `src-tauri/tests/proxy_*.rs`. `src-tauri/tests/route_matrix.rs` drives every app-format × upstream-format/dialect route over HTTP against a mock upstream (text, tool calls, MCP namespaces, reasoning, images, errors, failover, request logs); its expectations are per-format summaries in `route_matrix/proto.rs`, and `route_matrix/spec.rs` is the only part that knows how providers are stored. Keep it green across routing changes and add a `route!` line for each new route. Reasoning that crosses formats travels in envelopes inside the client's opaque fields; `src/proxy/hub/scope.rs` binds each envelope to the provider that served it and strips the others from requests, so reasoning never reaches a different provider after a failover or switch. A new envelope prefix must be added there. Subscription origins and OAuth tokens are stubbed through `src/test_hooks.rs`, compiled only with the `test-hooks` feature, which the crate's self dev-dependency enables for its own tests.

## Antigravity and managed subscriptions

User-facing behavior and verification status are in `docs/antigravity-providers.md`. When changing it:

- Reuse shared vendor presets rather than duplicating endpoints or models.
- Keep native client wire protocol separate from upstream API format: OpenAI and Anthropic routes share agy's native Chat transport, Gemini routes stay separate.
- Managed Codex/xAI subscriptions need native Chat transport plus the local Responses bridge; credentials and quota stay account-scoped. Grok Build reaches managed Codex subscriptions through its Responses route.
- Keep the shared Needs Proxy classification and English/Chinese activation behavior consistent with other apps.

## Testing requirements

Tests run under `src-tauri/`, through `scripts/sandbox.sh` when they execute code. Integration tests that touch HOME, app config directories or live config files isolate filesystem state with `ensure_test_home()`, `reset_test_fs()` and `lock_test_mutex()` from `src-tauri/tests/support.rs`; unit tests use `src/test_support.rs`. Prefer temporary directories and explicit environment overrides for tests of live config sync/import, so a missed override fails inside the sandbox rather than reaching a real directory.

## Verification and review

Before declaring a code change complete, verify it yourself: tests for what changed, the full fmt, clippy and test suite on the final candidate, a real run of changed runtime behavior through `scripts/sandbox.sh`, and a final read of the complete diff. Documentation, comment, formatting and translation changes need none of this beyond checking links.

Changes that write live app config, handle credentials or secrets, change the database schema or migrations, or import, export or sync user data also get one independent reviewer: a fresh subagent told the requirements but not the implementation approach. The user can ask for one on any change. Procedure: [docs/maintenance/verification.md](docs/maintenance/verification.md).
