# AGENTS.md

This file is the canonical repository guide for coding agents.

## Commands

The Rust crate lives in `src-tauri/`. Run Cargo commands from that directory unless a command explicitly targets repository-root assets or scripts.

```bash
cd src-tauri

cargo run                                  # Run cc-switch-tui in interactive mode
cargo run -- provider list                 # Run a specific CLI command
cargo run -- --app codex provider list     # Run a command for a specific app
cargo run -- proxy show                    # Inspect proxy state
cargo run -- env tools                     # Check local CLI tools
cargo build --release                      # Build release binary at target/release/cc-switch-tui

cargo fmt                                  # Format Rust code
cargo fmt --check                          # Check formatting, matching CI
cargo clippy                               # Run lints
cargo test                                 # Run all tests
cargo test provider_switch                 # Run tests whose names contain provider_switch
cargo test --test provider_commands        # Run a single integration test target
cargo test --features test-hooks           # Run tests with the test-hooks feature enabled
```

The repository pins Rust through `src-tauri/rust-toolchain.toml` to Rust 1.91.1 with `rustfmt` and `clippy`. Ordinary CI runs formatting, unit and integration tests, and Linux/Windows compilation checks. The separate `Release validation` workflow runs unsigned packaging and installer checks on manual dispatch. Only the tag-triggered `Release` workflow signs and publishes.

## Documentation

`README.md` and the user guides in `docs/` are the English source of truth, with translations in `README.zh-CN.md`, `README.ja.md`, `docs/zh-CN/` and `docs/ja/`.

- When you change an English page, update both translations in the same change, keeping equivalent sections, commands, platform caveats and links. A translation-only fix does not require touching English.
- Every guide starts with the same header under its title: a line linking the docs index and project home, a blank line, then the language line in the order English · 简体中文 · 日本語 with the current language unlinked. English (`docs/<page>.md`): `[Documentation](../README.md#documentation) · [Project home](../README.md)` and `English · [简体中文](zh-CN/<page>.md) · [日本語](ja/<page>.md)`. Translations use `[文档](../../README.zh-CN.md#文档) · [项目首页](../../README.zh-CN.md)` or `[ドキュメント](../../README.ja.md#ドキュメント) · [プロジェクトのトップ](../../README.ja.md)`, then for example `[English](../<page>.md) · 简体中文 · [日本語](../ja/<page>.md)`.
- Maintenance notes, changelog and license records may remain English-only; label them as such in translated navigation.

## Project overview

CC-Switch TUI is a Rust command-line management tool for Claude Code, Codex, Antigravity, Gemini, Grok Build, OpenCode, Hermes, OpenClaw, and Pi. It manages provider configurations, MCP servers, prompts, skills, WebDAV sync, local proxy routes, failover, daemon/start flows, deep-link imports, workspace memory files, and environment checks.

The main crate is `src-tauri/`; the repository root contains docs, assets, install/update scripts, packaging metadata, and Nix files.

Key Rust entry points:

- `src/main.rs` parses CLI arguments, initializes logging, creates startup state for most commands, and dispatches to command handlers.
- `src/lib.rs` declares crate modules and re-exports public types used by integration tests and command code.
- `src/cli/mod.rs` defines the top-level Clap CLI, global `--app` flag, and command enum.
- `src/cli/commands/` contains direct command implementations for providers, MCP, prompts, skills, config/WebDAV, proxy, failover, Hermes, start, daemon, env, update, completions, and internal commands.
- `src/commands/` contains library command helpers that are not top-level Clap subcommands, including OpenClaw workspace file and daily memory operations.
- `src/cli/interactive/` and `src/cli/tui/` contain the interactive ratatui UI, runtime action handlers, forms, overlays, route state, and UI rendering.
- `src/services/` contains durable business logic used by commands and the TUI: providers, auth, MCP, prompts, skills, proxy, WebDAV sync, stream checks, speed tests, environment checks, visible apps, subscription/coding-plan quota checks, and state coordination.
- `src/database/` is the SQLite persistence layer. `Database` owns a mutex-wrapped rusqlite connection, schema creation/migration, backups, and DAO modules for providers, MCP, prompts, skills, settings, proxy state, stream checks, universal providers, and failover queues.
- `src/app_config.rs`, `src/provider.rs`, and app-specific config modules (`claude_*`, `codex_config.rs`, `gemini_*`, `grok_config.rs`, `agy_config.rs`, `hermes_config.rs`, `opencode_config.rs`, `openclaw_config.rs`, `pi_config/mod.rs`) define the shared configuration model and live-file adapters for supported apps.
- `src/deeplink/` implements the `ccswitch://v1/import?...` import protocol for provider resources and is exported through `lib.rs` for tests and callers.
- `src/proxy/` implements the local multi-app proxy with Axum handlers, request forwarding, provider routing/failover, provider-specific transformations, response/stream handling, usage logging, model mapping, cache/thinking rectifiers, circuit breaking, and metrics.
- `src/daemon/` implements the Unix supervisor daemon, IPC protocol, logging, pidfile, and restart support.
- `src/store.rs` defines `AppState`, which ties together the database, an in-memory `MultiAppConfig` snapshot, startup live-config imports/recovery, and `ProxyService`.

## State and configuration model

CC-Switch TUI stores core state in SQLite at `~/.cc-switch-tui/cc-switch-tui.db` by default, or under `$CC_SWITCH_TUI_CONFIG_DIR/cc-switch-tui.db` when `CC_SWITCH_TUI_CONFIG_DIR` is set. `~/.cc-switch-tui/settings.json` stores app settings, `~/.cc-switch-tui/skills/` stores installed skill source files, and `~/.cc-switch-tui/backups/` holds rotating backups.

Legacy `config.json` and `skills.json` are migration/import sources only. `AppState::try_new()` validates and migrates legacy files into SQLite when needed, exports database state into a `MultiAppConfig` snapshot, seeds defaults, migrates old common-config semantics, and constructs `ProxyService`. `AppState::try_new_with_startup_recovery()` also imports live provider configs and recovers proxy takeovers when needed. `AppState::save()` persists the in-memory snapshot back to SQLite.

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

Environment overrides matter when testing or running commands: `CC_SWITCH_TUI_CONFIG_DIR` controls CC-Switch TUI storage, `CLAUDE_CONFIG_DIR` controls Claude config directory, and `CODEX_HOME` controls Codex config. Tests also commonly set `HOME`, `XDG_CONFIG_HOME`, `XDG_RUNTIME_DIR`, and `XDG_STATE_HOME`.

## CLI architecture

Adding or changing a user-facing command usually requires updates in three layers:

1. Define the Clap shape in `src/cli/mod.rs` or the relevant `src/cli/commands/*.rs` file.
2. Implement command I/O and prompts in `src/cli/commands/`, keeping durable logic in `src/services/` when behavior is shared with the TUI or other commands.
3. Add or update tests under `src-tauri/tests/` or module-local `#[cfg(test)]` tests.

The global `--app` flag selects an `AppType`; Claude is the default. Supported app labels are `claude`, `codex`, `agy`, `gemini`, `grokbuild`, `opencode`, `hermes`, `openclaw`, and `pi`. OpenCode, Hermes, OpenClaw and Pi use additive provider workflows, while Claude, Codex, Antigravity, Gemini and Grok Build primarily switch a current provider.

Commands that normally create startup state call `AppState::try_new_with_startup_recovery()` before dispatch. `update`, `completions`, `internal`, and Unix `daemon` commands intentionally bypass normal startup state so they can run even when the user database has a future schema version or daemon-specific logging needs apply. When commands run under the daemon socket environment, startup state is also skipped so the daemon-owned process can coordinate state.

OpenClaw workspace helpers live under `src/commands/workspace.rs`, not the Clap command tree. They restrict file access to the OpenClaw workspace allowlist (`AGENTS.md`, `SOUL.md`, `USER.md`, `IDENTITY.md`, `TOOLS.md`, `MEMORY.md`, `HEARTBEAT.md`, `BOOTSTRAP.md`, `BOOT.md`) and daily memory files, and deliberately reject symlinks/path traversal.

## TUI interaction guidance

- Keep primary TUI surfaces focused on fields, current values/status, and available actions.
- Put feature explanations, behavioral caveats, validation rules, and other long-form hints in the contextual `?` help for the focused control.
- Do not add persistent instruction or description panels when the same information can live in `?` help.

## Proxy architecture

The proxy command surface is in `src/cli/commands/proxy.rs`, orchestration lives in `src/services/proxy.rs`, and the HTTP server is in `src/proxy/server.rs` and `src/proxy/handlers.rs`.

Request handling flows through `HandlerContext`, `ProviderRouter`, `RequestForwarder`, provider adapters in `src/proxy/providers/`, and response builders/handlers in `src/proxy/response*.rs`. Claude `/v1/messages` traffic may be transformed between Anthropic and OpenAI-compatible formats; Codex/OpenAI, Gemini, Copilot, and streaming-response routes are handled by provider-specific adapters. Proxy tests are split across focused integration targets such as `proxy_claude_streaming`, `proxy_claude_openai_chat`, `proxy_claude_response_parity`, `proxy_claude_forwarder_alignment`, `proxy_multi_app_passthrough`, `proxy_takeover`, `proxy_service`, and `proxy_daemon`.

## Independent blind review gate

Before development, define the requirements, acceptance criteria, and task boundaries. Keep changes minimal and avoid unrelated refactoring or behavior changes. When a confirmed issue also exists upstream and fixing it would expand the task, prefer upstream parity over an unrelated local fix.

Apply this gate after any code change, before declaring the work complete. Documentation, comment, formatting and translated-text changes skip it. A test-only change that does not alter production behavior skips a new review round after its affected tests pass.

1. First round: freeze a reproducible full range. Use `main...HEAD` for committed work, or for uncommitted work the working tree against its merge base with `main`, with new files marked by `git add -N`. Do not commit or edit while a reviewer runs.
2. Choose reviewers by risk. Start one fresh, independent subagent with no inherited conversation context. Start two when the change touches database schema or migrations, writes to live app configuration files, proxy routing or failover, concurrency, credentials or other security-sensitive paths, or import, export and sync of user data.
3. Brief each reviewer with neutral context: goal, intended behavior, acceptance criteria, task boundaries, constraints, repository path and layout, architectural boundaries, authoritative contracts or documentation, the exact review range, read-only validation commands, and dimensions to inspect (correctness, regressions, data integrity, concurrency, security, performance, compatibility, UI state, i18n, tests). Before the review starts, tell the user the requirements, criteria and boundaries given to the reviewer.
4. Do not tell reviewers the implementation approach, what changed or was fixed, design rationale, self-assessment, known concerns, prior findings, or another reviewer's conclusions. Reviewers are read-only and infer how the code meets the requirements.
5. Require prioritized findings: severity (blocker, high, medium or low), confidence, exact file and line, concrete failure scenario, reasoning, and recommended direction; an explicit "no findings" result when applicable. Data integrity is a category at any severity. Style-only comments are not findings unless they create a maintenance or correctness risk.
6. Validate every finding independently against source and tests; do not apply reviewer suggestions mechanically. A problem the change causes or worsens is in scope wherever it appears. A validated pre-existing or unrelated problem outside the task boundaries is recorded and reported, not fixed, and does not block completion. Record deliberate decisions and reasons for any in-scope finding left unfixed. Later reviewers receive deliberate decisions as intended behavior and out-of-boundary problems as task boundaries. Leaving an in-scope finding unfixed never satisfies step 10: an unfixed validated blocker, high-severity or data-integrity finding still blocks completion.
7. Fix confirmed in-scope issues, confirm each fixed failure scenario with a test or a reproduction, and run targeted regression tests. Batch all fixes from one round before the next review. Then freeze the reproducible fix range and start one new blind reviewer on it, briefed as in steps 3 to 5, with the deliberate decisions and accepted limitations that remain in force. Review the full working-tree range again only when a fix changes architecture, shared state or data flow, database schema, credentials, or live-config ownership, or when the fix range cannot be isolated.
8. Track findings by underlying invariant or failure scenario, not wording. If fixes conflict or the same problem recurs, reassess ownership, component boundaries, state, data flow and tests, then continue a coherent correction within the user's scope. There is no fixed review-round or design-correction limit; keep validating and reviewing until the completion criteria are met.
9. Scale validation to the round: run targeted tests for each fix; run the full formatting, lint and test suite on the final candidate or before merging. Rebuild or redeploy runtime artifacts only when the fix changes runtime behavior.
10. Completion requires no validated in-scope blocker, high-severity or data-integrity finding, all relevant checks passing, and a final primary-agent audit of the complete diff.

The reviewer count is a review-quality gate, not a requirement to split the implementation into multiple pull requests.

## Testing requirements

All test cases should be executed under `src-tauri/`.

When adding integration tests that touch HOME, app config directories, or live config files, isolate filesystem state with helpers in `src-tauri/tests/support.rs`. Use `ensure_test_home()`, `reset_test_fs()`, and `lock_test_mutex()` patterns rather than writing to real user directories. Unit tests inside the crate can also use `src/test_support.rs` helpers for test home/settings isolation.

### IMPORTANT

- **NEVER** change the host configuration in `$CC_SWITCH_TUI_CONFIG_DIR/` or the upstream `$CC_SWITCH_CONFIG_DIR/`.
- **NEVER** change the host configuration in `$CLAUDE_CONFIG_DIR/`.
- **NEVER** change the host configuration in `$CODEX_HOME/`.
- Create a sandbox before executing test cases or commands that write app configuration.
- Container/VM tests must receive only Git-tracked or explicitly allowlisted source snapshots, never the entire checkout with ignored credentials or signing keys. Read-only mounts and host UID/mode mappings do not provide read isolation. Verify secret directories and real user state are absent before running test code.
- Prefer temporary directories and explicit environment overrides for tests that exercise live config sync/import paths.

## Antigravity support status

Antigravity supports native Google account workflows plus Gemini, OpenAI Chat Completions, proxied Anthropic Messages, and managed Codex/xAI subscription providers. Managed subscriptions require native Chat transport and a local Responses bridge; credentials and quota remain account-scoped. Grok Build also supports managed Codex subscriptions through its Responses route. Reuse shared vendor presets rather than duplicating endpoints/models. Native client wire protocol and upstream API format are distinct: OpenAI and Anthropic routes share native Chat transport, while Gemini routes remain separate. Keep the shared Needs Proxy classification and EN/ZH activation behavior consistent with other apps. DeepSeek is verified with real agy conversations/tools; other vendor presets have documentation and mock coverage, not real-account validation. Details: docs/antigravity-providers.md.
