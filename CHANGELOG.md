# Changelog

Changes to the independently maintained **CC-Switch TUI** project are recorded here.
Its version sequence is separate from upstream CC-Switch CLI.

## Unreleased

## 0.1.6 — 2026-12-28

- Keep native Claude and Codex reasoning isolated across provider switches, failover and subsequent turns.
- Preserve unrelated edits from other sessions, flag conflicting changes and protect unreadable settings, Windows file replacements and oversized Pi configurations.
- Block restores during proxy takeovers and show warnings when a restore succeeds but a later step fails.
- Publish WebDAV and S3 snapshots with separate files per generation. Check restore limits before upload, retain recovery copies when rollback fails and preserve safe executable permissions for skills. Update all devices sharing a sync profile before uploading.
- Save all seven MCP picker rows and let users retry incomplete removals after repairing a live configuration.
- Read OpenCode transcripts and usage across both database layouts during migration. Recognize model slugs and skip empty identifiers during model discovery.

## 0.1.5 — 2026-12-26

- Refresh provider presets for GLM-5.4, MiniMax M4, Claude Opus and Sonnet 5.6, and Gemini Helium. Use the selected catalog model’s default reasoning effort in new Codex configurations.
- Verify the subscription card worker before publishing local addresses, fix localhost binding and route reporting, and limit decompressed proxy request sizes.
- Preserve restore inputs, keep SQL exports private, and report follow-up failures separately when local changes have already succeeded.
- Include Antigravity in bulk skill changes, show all skill and MCP targets, and accept the documented CLI app names.
- Reject directory targets in installers. Document S3 sync, snapshot replacement and safe development commands in all three languages.
- Apply MITNC-1.0 to new original contributions after `dc1c2c1f`. Earlier MIT work retains its license. See [LICENSE](LICENSE) for the scope and both texts.

## 0.1.4 — 2026-12-13

- Convert every pair of wire formats (Anthropic Messages, OpenAI Chat, OpenAI Responses, Gemini) through one intermediate representation modelled on Open Responses, replacing the pairwise converters.
- Describe vendor behaviour (reasoning switch and effort, reasoning replay, cache markers, hosted tools, rejected fields) as declared dialects taken from presets or the endpoint's host instead of model names; choose one with `provider dialect` or `D` in the TUI.
- Store providers once in a shared pool (schema v28) with one to four endpoints per credential and per-app bindings; a provider added in one app is offered to every app that can use it. v0.1.3 databases are backed up and migrated on first start.
- Show one Sign On card per signed-in account; ChatGPT and xAI subscriptions now also serve OpenCode, Hermes, OpenClaw and Pi through card addresses answered by a daemon worker on `127.0.0.1:15826`.
- Recognise vendors by address, keep one provider per account, and route the Fable role to GPT-6.3 Astra.
- Warn when the proxy listens beyond this machine; card addresses answer only local connections.
- Refuse proxy requests from web pages (an `Origin` header, or a non-local `Host` from this machine) on every route, refuse provider URLs that point back at the proxy, and keep usage scripts off the proxy's ports with responses capped at 2 MiB.
- Fix proxy hot switches that panicked without a Tokio runtime, Codex OAuth replies that lost JSON types and upstream errors reasoning replayed to the wrong provider, temporary Claude launches that inherited the global provider's credential, model or `apiKeyHelper`, GitHub Copilot reasoning that was dropped, and OpenCode Go at its `/inference/go` address going unrecognised; forward Antigravity's reasoning effort.
- Stop importing upstream cc-switch `ccswitch://` links, its SQL backups and v1 `config.json` files.

## 0.1.3 — 2026-12-07

- Keep Antigravity sign-in on the in-app `agy acp --login` flow and remove unused alternative login paths and other dead code.
- Identify Gemini and Antigravity Google OAuth providers by their `official` category.
- Compile release packages and benchmarks from a clean target directory; skip CI for documentation-only changes.
- Link the supported agent icons in the README to their official websites.

## 0.1.2 — 2026-12-05

- Add Antigravity official Google account login, explicit import, binding and switching, with native model discovery, MCP, prompts, skills, sessions and usage.
- Query native Antigravity subscription quota with separate Gemini and Claude/GPT windows, localized TUI/CLI displays and terminal-independent background queries.
- Add shared Antigravity vendor presets, custom OpenAI/Gemini gateways, Anthropic Messages routing, compatible failover, and consistent localized Needs Proxy prompts. Validate direct and routed conversations/tools against DeepSeek; other vendors still require real-account validation.
- Add managed Codex and xAI subscription routes for Grok Build and Antigravity, including account binding, model publication, quota and native Codex login reuse.
- Publish the account's visible GPT models as separate peers, hide the app's native models, and offer per-model context-window choices where the client supports them.
- Publish managed routes on enable, hot switch, edit, import and failover; restore the enable-time live configuration on disable even after a client-side default change.
- Unbind deleted or logged-out accounts across apps, preserve extra native Codex auth fields, and harden streaming error and malformed-request handling.
- Clarify disabled, unavailable, failed and unconfigured states across CLI/TUI prompts; preserve diagnostic causes and avoid success toasts for failed queries.
- Add the official Antigravity icon and synchronize the English, Chinese and Japanese guides, using 简体中文 consistently.

## 0.1.1 — 2026-12-03

- Add Grok Build provider management and xAI OAuth support.
- Reuse verified native Grok logins, preserve account bindings, and coordinate OAuth refreshes.
- Preserve Grok search capabilities and record Responses API token usage through the proxy.
- Show routing requirements consistently and prompt on explicit TUI activation rather than provider creation.
- Align English and Chinese runtime messages across CLI and TUI workflows.
- Publish signed stable Homebrew formula updates directly from the release workflow.
- Use metadata-only dependency automation with supported GitHub workflow triggers.
- Refresh screenshots and documentation for the current TUI.

## 0.1.0 — 2026-12-02

- Establish the independent `cc-switch-tui` command, package and release identity.
- Separate manager storage, runtime resources, update signing and distribution from upstream.
- Publish prebuilt packages, signed checksums, installers and a stable Homebrew formula.
- Remove inherited release automation, old release documents and legacy version tags; keep the fork-start archive branch.
- Retain the existing TUI and scriptable CLI. The rename avoids naming conflicts; it does not introduce a new TUI.

## Fork starting point

This project starts from **CC-Switch CLI v5.11.4** (`9a2bdf5a`). The original tree,
including its historical changelog and release notes, is retained in the fixed
[`upstream-base/v5.11.4` archive branch](https://github.com/zydo/cc-switch-tui/tree/upstream-base/v5.11.4).
The independent release series begins with [0.1.0](https://github.com/zydo/cc-switch-tui/releases/tag/v0.1.0), published on December 2, 2026.
