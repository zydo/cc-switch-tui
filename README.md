<div align="center">

## CC-Switch TUI

[![CI](https://raw.githubusercontent.com/zydo/cc-switch-tui/main/assets/badges/ci.svg)](https://github.com/zydo/cc-switch-tui/actions/workflows/ci.yml)
[![Version](https://raw.githubusercontent.com/zydo/cc-switch-tui/main/assets/badges/version.svg)](https://github.com/zydo/cc-switch-tui/releases/latest)
[![Platform](https://raw.githubusercontent.com/zydo/cc-switch-tui/main/assets/badges/platform.svg)](docs/installation.md)
[![Built with Rust](https://raw.githubusercontent.com/zydo/cc-switch-tui/main/assets/badges/rust.svg)](https://www.rust-lang.org/)
[![License](https://raw.githubusercontent.com/zydo/cc-switch-tui/main/assets/badges/license.svg)](LICENSE)

English | [简体中文](README.zh-CN.md) | [日本語](README.ja.md)

</div>

<h3 align="center">Manage multiple coding agents from one interactive TUI or scriptable CLI.</h3>

<p align="center"><strong>Currently supported agents</strong></p>

<table align="center">
  <tr>
    <td align="center" width="160">
      <a href="https://claude.com/product/claude-code#gh-light-mode-only"><img src="assets/agents/claude-code-light.png" alt="Claude Code" width="48" height="48"></a>
      <a href="https://claude.com/product/claude-code#gh-dark-mode-only"><img src="assets/agents/claude-code-dark.png" alt="Claude Code" width="48" height="48"></a>
      <br><strong>Claude Code</strong>
    </td>
    <td align="center" width="160">
      <a href="https://openai.com/codex#gh-light-mode-only"><img src="assets/agents/codex-light.png" alt="Codex" width="48" height="48"></a>
      <a href="https://openai.com/codex#gh-dark-mode-only"><img src="assets/agents/codex-dark.png" alt="Codex" width="48" height="48"></a>
      <br><strong>Codex</strong>
    </td>
    <td align="center" width="160">
      <a href="https://antigravity.google"><img src="assets/agents/antigravity.svg" alt="Antigravity" width="48" height="48"></a>
      <br><strong>Antigravity</strong>
    </td>
  </tr>
  <tr>
    <td align="center" width="160">
      <a href="https://docs.grok.com/build/overview#gh-light-mode-only"><img src="assets/agents/grok-light.png" alt="Grok Build" width="48" height="48"></a>
      <a href="https://docs.grok.com/build/overview#gh-dark-mode-only"><img src="assets/agents/grok-dark.png" alt="Grok Build" width="48" height="48"></a>
      <br><strong>Grok Build</strong>
    </td>
    <td align="center" width="160">
      <a href="https://opencode.ai#gh-light-mode-only"><img src="assets/agents/opencode-light.svg" alt="OpenCode" width="38" height="48"></a>
      <a href="https://opencode.ai#gh-dark-mode-only"><img src="assets/agents/opencode-dark.svg" alt="OpenCode" width="38" height="48"></a>
      <br><strong>OpenCode</strong>
    </td>
    <td align="center" width="160">
      <a href="https://hermes-agent.nousresearch.com#gh-light-mode-only"><img src="assets/agents/hermes-light.svg" alt="Hermes" height="48"></a>
      <a href="https://hermes-agent.nousresearch.com#gh-dark-mode-only"><img src="assets/agents/hermes-dark.svg" alt="Hermes" height="48"></a>
      <br><strong>Hermes</strong>
    </td>
  </tr>
  <tr>
    <td align="center" width="160">
      <a href="https://openclaw.ai"><img src="assets/agents/openclaw.svg" alt="OpenClaw" width="48" height="48"></a>
      <br><strong>OpenClaw</strong>
    </td>
    <td align="center" width="160">
      <a href="https://pi.dev#gh-light-mode-only"><img src="assets/agents/pi-light.svg" alt="Pi" width="48" height="48"></a>
      <a href="https://pi.dev#gh-dark-mode-only"><img src="assets/agents/pi-dark.svg" alt="Pi" width="48" height="48"></a>
      <br><strong>Pi</strong>
    </td>
    <td align="center" width="160">
      <a href="https://geminicli.com"><img src="assets/agents/gemini.svg" alt="Gemini CLI" width="48" height="48"></a>
      <br><strong>Gemini CLI</strong>
    </td>
  </tr>
</table>

Antigravity official accounts, models and quota: [setup guide](docs/accounts.md#antigravity-official-accounts).


CC-Switch TUI brings **provider switching, managed accounts, MCP servers, prompts,
skills, session history, and local proxy controls** into one terminal interface (CLI and TUI).
It is an independently maintained fork of [CC-Switch CLI](https://github.com/SaladDay/cc-switch-cli),
which derives from [CC-Switch](https://github.com/farion1231/cc-switch).
See [project background](docs/project-background.md) for naming, isolation, and release context.

<p align="center">
<img src="assets/screenshots/home-en.png" alt="Home" width="100%"/>
</p>

## Release

Prebuilt releases are available for macOS, Linux, and Windows. See the
[latest release notes and downloads](https://github.com/zydo/cc-switch-tui/releases/latest).

## Installation

**[Homebrew](https://github.com/zydo/homebrew-tap) (macOS / Linux)**

```sh
brew install zydo/tap/cc-switch-tui
```

**macOS / Linux installer**

```sh
curl -fsSL https://github.com/zydo/cc-switch-tui/releases/latest/download/install.sh | bash
```

**Windows PowerShell**

```powershell
irm https://github.com/zydo/cc-switch-tui/releases/latest/download/install.ps1 | iex
```

See [installation](docs/installation.md) for source builds, upgrades, pinned versions,
and verification details.

## Quick Start

Start the interactive TUI:

```sh
cc-switch-tui
```

Select an assistant to manage its providers, accounts, prompts, skills, and settings.
Press `?` for contextual help. For scripts and individual commands, see the
[command-line guide](docs/cli.md).

## Features

- **Providers and accounts** — switch API providers and manage OAuth logins.
  [Provider commands](docs/cli.md#provider-management) · [Managed accounts](docs/accounts.md)
- **MCP, prompts, and skills** — manage assistant tools and reusable instructions.
  [Commands and supported apps](docs/cli.md#mcp-server-management)
- **Sessions and usage** — browse conversation history and review token/cost statistics.
  [Session guide](docs/cli.md#session-history--usage-statistics)
- **Local proxy** — manage per-app routes and relay between supported API formats.
  [Proxy guide](docs/proxy.md)
- **Configuration and sync** — back up, import, export, and sync settings with WebDAV or S3-compatible storage.
  [Configuration guide](docs/configuration.md)

## Documentation

- [Installation](docs/installation.md)
- [Command-line guide](docs/cli.md)
- [Managed accounts and xAI routing](docs/accounts.md)
- [Antigravity API providers](docs/antigravity-providers.md)
- [Which third-party coding agents can use your AI subscription?](docs/subscription-compatibility.md)
- [Proxy management](docs/proxy.md)
- [Configuration, backups, and sync](docs/configuration.md)
- [Troubleshooting and FAQ](docs/troubleshooting.md)
- [Architecture and storage](docs/architecture.md)
- [Development and contributing](docs/development.md)
- [Maintenance and release setup](docs/FORK.md)
- [Changelog](CHANGELOG.md)

## License

[MIT](LICENSE) continues to cover CC-Switch, CC-Switch CLI and this fork’s changes through `dc1c2c1f`, including releases through v0.1.4. Only new original contributions after that commit use [MITNC-1.0](LICENSE), a source-available license that excludes Anthropic. Third-party material keeps its own terms.

The [crawler policy](robots.txt) asks ClaudeBot to skip training collection. Search and user-requested browsing remain enabled. This preference does not narrow the license exclusions.

Copyright © 2025 Jason Young, © 2025 saladday, and © 2026 zydo.

[Third-party notices](THIRD_PARTY_NOTICES.md)
