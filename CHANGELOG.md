# Changelog

Changes to the independently maintained **CC-Switch TUI** project are recorded here.
Its version sequence is separate from upstream CC-Switch CLI.

## Unreleased

- Clarify disabled, unavailable, failed and unconfigured states across CLI/TUI prompts; preserve diagnostic causes and avoid success toasts for failed queries.

- Add Antigravity official Google account login, explicit import, binding and switching, with native model discovery, MCP, prompts, skills, sessions and usage.
- Query native Antigravity subscription quota with separate Gemini and Claude/GPT windows, localized TUI/CLI displays and terminal-independent background queries.
- Add shared Antigravity vendor presets, custom OpenAI/Gemini gateways, Anthropic Messages routing, compatible failover, and consistent localized Needs Proxy prompts. Validate direct and routed conversations/tools against DeepSeek; other vendors still require real-account validation.
- Add the official Antigravity icon and synchronize the English, Chinese and Japanese guides.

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
- Keep third-party provider presets without upstream affiliation flags, referral links or promotional styling.
- Replace inherited promotional material with fork-specific documentation and explicit upstream attribution.

## Fork starting point

This project starts from **CC-Switch CLI v5.11.4** (`9a2bdf5a`). The original tree,
including its historical changelog and release notes, is retained in the fixed
[`upstream-base/v5.11.4` archive branch](https://github.com/zydo/cc-switch-tui/tree/upstream-base/v5.11.4).
The independent release series begins with [0.1.0](https://github.com/zydo/cc-switch-tui/releases/tag/v0.1.0), published on December 2, 2026.
