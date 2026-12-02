![CC-Switch TUI — one switchboard for every AI CLI](assets/screenshots/hero.png)

<div align="center">

## CC-Switch TUI

**Manage Claude Code, Codex, Gemini, OpenCode, Hermes, OpenClaw, and Pi from one interactive TUI or scriptable CLI.**

[![Version](https://img.shields.io/badge/version-0.1.0-blue.svg)](https://github.com/zydo/cc-switch-tui/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey.svg)](https://github.com/zydo/cc-switch-tui/releases)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-orange.svg)](https://www.rust-lang.org/)
[![License](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)

English | [中文](README_ZH.md) | [日本語](README_JA.md)

</div>

---

## 📖 About

This is **CC-Switch TUI**, an independently maintained downstream of [CC-Switch CLI](https://github.com/SaladDay/cc-switch-cli), forked from **v5.11.4** (`9a2bdf5a`). The original desktop project is [CC-Switch](https://github.com/farion1231/cc-switch). This fork is not an official upstream release.

The command is `cc-switch-tui`; its own data is stored in `~/.cc-switch-tui/` (override: `CC_SWITCH_TUI_CONFIG_DIR`). It does not automatically read or migrate `~/.cc-switch` or honor the old `CC_SWITCH_CONFIG_DIR`. Daemon resources and default proxy ports (15821–15824) are separate. **Both editions can still modify the same assistant configuration files; do not concurrently switch or take over the same assistant.** Sync defaults to the separate remote root `cc-switch-tui-sync`; using upstream sync data is an explicit user action, not automatic migration.

**Initial release preparation:** public installation links require publication of this fork. See [fork maintenance and release setup](docs/FORK.md) for Homebrew, signing and remote setup.

**Changelog:** [CHANGELOG.md](CHANGELOG.md)

---

## ❤️ Sponsor

The following sponsorship material is inherited from upstream; it does not imply sponsorship of this independent fork.

<table>
  <tr>
<td width="180"><a href="https://88api.ai/sign-up?aff=TeNl"><img src="assets/partners/logos/88api-banner-en.jpg" alt="88API" width="150"></a></td>
<td>Thanks to 88API Token Aggregation Platform for sponsoring this project! 88API is a one-stop multi-model API platform operated by a Hong Kong company, built mainly for developers, creators and AI application users. A unified interface gives access to text, image, speech and video models, covering common workflows such as AI coding, smart translation, content creation, voice-over, image generation and video generation. You can add it as a provider and switch to it right inside CC-Switch TUI. 88API supports major international payment methods, can issue invoices, and provides enterprise-grade stable service. Register via <a href="https://88api.ai/sign-up?aff=TeNl">this link</a> to receive exclusive bonus credits!</td>
</tr>
  <tr>
<td width="180"><a href="https://go.apimart.ai/gh-cc-switch-cli"><img src="assets/partners/logos/apimart.png" alt="APIMart" width="150"></a></td>
<td>Thanks to APIMart for sponsoring this project! APIMart is a low-cost API platform for AI image &amp; video generation — GPT-Image-2 from $0.006/image, 160+ images per dollar. One async API covers both image and video: submit a task, get an ID, fetch results via polling or callback. Batch tens of thousands of images without timeouts, switch models without changing code. Pay-as-you-go with no monthly fee — <a href="https://go.apimart.ai/gh-cc-switch-cli">sign up here</a> to get started.</td>
</tr>
  <tr>
    <td width="180">
      <a href="https://cubence.com/signup?code=SC3M1CAH&source=ccscli">
        <img src="assets/partners/logos/cubence.png" alt="Cubence" width="150">
      </a>
    </td>
    <td>
      Thanks to <b>Cubence</b> for sponsoring this project! Cubence is an API relay service provider dedicated to offering stable and efficient services to its customers. Operating since September 2025, it has provided support for various models such as Claude code, Codex, and Gemini. Register via <a href="https://cubence.com/signup?code=SC3M1CAH&source=ccscli">this link</a> and use the <code>CCSCLI</code> discount code when topping up to enjoy a 10% discount.
    </td>
  </tr>
  <tr>
    <td width="180">
      <a href="https://www.openmodel.ai/?ref=JGDNqZl8">
        <img src="assets/partners/logos/openmodel.jpg" alt="OpenModel" width="150">
      </a>
    </td>
    <td>
      One API, every top model! <a href="https://www.openmodel.ai/?ref=JGDNqZl8"><b>OpenModel</b></a> is a production-grade, high-availability AI API gateway that makes your applications truly fast and stable: automatic failover, smart routing to the best-performing channel, and a production-grade SLA. An SLA that far surpasses any single provider — making stability your core competitive advantage. Works directly with Claude Code, Codex, and Gemini CLI. Register via <a href="https://www.openmodel.ai/?ref=JGDNqZl8">this link</a> to get started.
    </td>
  </tr>


  <tr>
    <td width="180">
      <a href="https://www.packyapi.com/register?aff=cc-switch-cli">
        <img src="assets/partners/logos/packycode.png" alt="PackyCode" width="150">
      </a>
    </td>
    <td>
      Thanks to <b>PackyCode</b> for sponsoring this project! PackyCode is a reliable and efficient API relay service provider, offering relay services for Claude Code, Codex, Gemini, and more. <br/>
      PackyCode provides special discounts for our software users: register via <a href="https://www.packyapi.com/register?aff=cc-switch-cli">this link</a> and use promo code <code>cc-switch-cli</code> when recharging to get <b>10% off</b>.
    </td>
  </tr>
  <tr>
    <td width="180">
      <a href="https://www.ipwo.net/?ref=githubswitchcli">
        <img src="assets/partners/logos/ipwo.png" alt="IPWO" width="150">
      </a>
    </td>
    <td>
      Thanks to <b>IPWO</b> for sponsoring this project! IPWO offers a free trial and access to over <b>90 million active residential IPs across 195+ countries and regions</b>. It supports rotating, static, and unlimited-bandwidth residential proxies, with HTTP(S) and SOCKS5 compatibility.<br/>
      From AI tool development and cross-region network access to API debugging and data collection, IPWO gives developers flexible residential proxy options for applications in different regions.<br/>
      Visit <a href="https://www.ipwo.net/?ref=githubswitchcli">IPWO</a> and use promo code <code>0200</code> for <b>10% off</b>.
    </td>
  </tr>
  <tr>
    <td width="180">
      <a href="https://ddshub.short.gy/ccscli">
        <img src="assets/partners/logos/DDSHub.png" alt="DDS" width="150">
      </a>
    </td>
    <td>
      Thanks to <b>DDS</b> for sponsoring this project! DDS Hub is a reliable and high-performance Claude API proxy service. DDS Hub provides cost-effective domestic Claude direct acceleration services for both individual and enterprise users. We offer stable and low-latency Claude Max number pools, with full support for <b>Claude Haiku, Opus, Sonnet</b> and other flagship models. Invoices are available for recharges of 1000 RMB or more. Enterprise customers can also enjoy customized grouping and dedicated technical support services. <br/>
      Exclusive benefit for CC-Switch TUI users: register via <a href="https://ddshub.short.gy/ccscli">this link</a> and enjoy <b>an extra 10% credit</b> on your first recharge (please contact the group admin to claim after recharging)!
    </td>
  </tr>
</table>

---

## 📸 Screenshots

<div align="center">
  <h3>Home</h3>
  <img src="assets/screenshots/home-en.png" alt="Home" width="70%"/>
</div>

<br/>

<table>
  <tr>
    <th>Switch</th>
    <th>Settings</th>
  </tr>
  <tr>
    <td><img src="assets/screenshots/switch-en.png" alt="Switch" width="100%"/></td>
    <td><img src="assets/screenshots/settings-en.png" alt="Settings" width="100%"/></td>
  </tr>
</table>

## 🚀 Quick Start

**TUI Mode (Recommended)**
```bash
cc-switch-tui
```
Use the full-screen interface to switch providers, manage accounts, review sessions, and inspect proxy status.

**Command-Line Mode**
```bash
cc-switch-tui provider list              # List providers
cc-switch-tui provider switch <id>       # Switch provider
cc-switch-tui use <id>                   # Switch provider (shortcut)
cc-switch-tui provider export <id>       # Export a Claude provider to a standalone settings file
cc-switch-tui provider stream-check <id> # Check provider stream health
cc-switch-tui start claude <id>          # Launch Claude with this provider without switching globally
cc-switch-tui start codex <id>           # Launch Codex with this provider without switching globally
cc-switch-tui start codex <id> --shared-sessions # Share persistent Codex history across providers
cc-switch-tui start claude <id> --dry-run # Preview the launch without starting Claude
cc-switch-tui auth list                  # List managed ChatGPT/Codex OAuth accounts
cc-switch-tui sessions list --all        # Review saved assistant sessions
cc-switch-tui sessions sync-usage --all  # Import local session token/cost usage
cc-switch-tui config webdav show         # Inspect WebDAV sync settings
cc-switch-tui env tools                  # Check local CLI tools
cc-switch-tui mcp sync                   # Sync MCP servers
cc-switch-tui proxy show                 # Inspect proxy routes and status

# Use the global `--app` flag to target specific applications:
cc-switch-tui --app claude provider list    # Manage Claude providers
cc-switch-tui --app codex mcp sync          # Sync Codex MCP servers
cc-switch-tui --app gemini prompts list     # List Gemini prompts
cc-switch-tui --app hermes provider list    # Manage Hermes providers
cc-switch-tui --app openclaw provider list  # Manage OpenClaw providers
cc-switch-tui --app pi provider list        # Manage Pi providers

# Supported apps: `claude` (default), `codex`, `gemini`, `opencode`, `hermes`, `openclaw`, `pi`
```

Use `cc-switch-tui start` when you want different providers in multiple terminals. It only affects the Claude or Codex session launched by that command; `provider switch` and `use` still change the global provider. In the TUI, select a provider on the Providers page and press `o` for the same behavior.

On macOS/Linux, add `--shared-sessions` to `start codex` to share the configured Codex home's sessions, archived sessions, and SQLite history index. Each provider uses a persistent, private directory under that home's `.cc-switch-tui-launches/`; these directories must remain in place because Codex records session paths through them. Different providers can run concurrently; a second shared launch of the same provider is rejected while the first is running. Codex's per-thread writer locks are shared too, so close an active session before resuming it from another provider. Login changes are saved back to that provider, while launch-specific configuration is kept out of the saved provider settings. Native `--model`, `resume`, and `fork` arguments are supported; `--config`, `--profile`, and `--oss` overrides are not supported in shared mode.

Shared launches use the existing unified `custom` provider identifier without changing the global history setting. To include older official sessions, use the existing **Unified Codex session history** setting and its optional migration. Cross-provider continuation still depends on the upstream accepting the old conversation's content, including encrypted reasoning. The default temporary launch and the TUI `o` shortcut remain unchanged.

See the "Features" section for full command list.

---

## 📥 Installation

### Method 1: Quick Install (macOS / Linux)

> Windows users: see Manual Installation below.

```bash
curl -fsSL https://github.com/zydo/cc-switch-tui/releases/latest/download/install.sh | bash
```

This installs `cc-switch-tui` to `~/.local/bin`. Set `CC_SWITCH_TUI_INSTALL_DIR` to change the target directory.

- If the target already exists, the installer prompts in TTY and refuses to overwrite in non-interactive shells unless `CC_SWITCH_TUI_FORCE=1` is set.
- On Linux, auto mode uses the static musl build and never falls back to glibc. Set `CC_SWITCH_TUI_LINUX_LIBC=glibc` only when you explicitly need a compatible glibc build.

<details>
<summary>Manual Installation</summary>

#### macOS

```bash
# Download Universal Binary (recommended, supports Apple Silicon + Intel)
curl -LO https://github.com/zydo/cc-switch-tui/releases/latest/download/cc-switch-tui-darwin-universal.tar.gz

# Extract
tar -xzf cc-switch-tui-darwin-universal.tar.gz

# Add execute permission
chmod +x cc-switch-tui

# Move to PATH
sudo mv cc-switch-tui /usr/local/bin/

# If you encounter "cannot be verified" warning
xattr -cr /usr/local/bin/cc-switch-tui
```

#### Linux (x64)

```bash
# Download
curl -LO https://github.com/zydo/cc-switch-tui/releases/latest/download/cc-switch-tui-linux-x64-musl.tar.gz

# Extract
tar -xzf cc-switch-tui-linux-x64-musl.tar.gz

# Add execute permission
chmod +x cc-switch-tui

# Move to PATH
sudo mv cc-switch-tui /usr/local/bin/
```

#### Linux (ARM64)

```bash
# For Raspberry Pi or ARM servers
curl -LO https://github.com/zydo/cc-switch-tui/releases/latest/download/cc-switch-tui-linux-arm64-musl.tar.gz
tar -xzf cc-switch-tui-linux-arm64-musl.tar.gz
chmod +x cc-switch-tui
sudo mv cc-switch-tui /usr/local/bin/
```

#### Windows

```powershell
# Download the zip file
# https://github.com/zydo/cc-switch-tui/releases/latest/download/cc-switch-tui-windows-x64.zip

# After extracting, move cc-switch-tui.exe to a PATH directory, e.g.:
move cc-switch-tui.exe C:\Windows\System32\

# Or run directly
.\cc-switch-tui.exe
```

</details>

### Method 2: Install via Homebrew
If you are using Homebrew on your machine, you can use Homebrew to install cc-switch-tui.
```
brew tap zydo/tui https://github.com/zydo/cc-switch-tui.git
brew install --HEAD zydo/tui/cc-switch-tui
```

Update:
```
brew upgrade --fetch-HEAD zydo/tui/cc-switch-tui
```
If you installed cc-switch-tui via Homebrew, please use Homebrew to upgrade cc-switch-tui, instead of the built-in update feature, as this breaks Homebrew formulae’s own upgrade functionality.

### Method 3: Build from Source

**Prerequisites:**
- Rust 1.91.1+ ([install via rustup](https://rustup.rs/))

**Build:**
```bash
git clone https://github.com/zydo/cc-switch-tui.git
cd cc-switch-tui/src-tauri
cargo build --release

# Binary location: ./target/release/cc-switch-tui
```

**Install to System:**
```bash
# macOS/Linux
sudo cp target/release/cc-switch-tui /usr/local/bin/

# Windows
copy target\release\cc-switch-tui.exe C:\Windows\System32\
```

---

## ✨ Features

### 🔌 Provider Management

Manage API configurations for **Claude Code**, **Codex**, **Gemini**, **OpenCode**, **Hermes**, **OpenClaw**, and **Pi**.

Pi provider management follows Pi's native additive model: membership comes from `models.json.providers`. CC-Switch TUI does not modify Pi login credentials or its global default provider/model.
The Pi TUI keeps the same table/form/shortcut conventions as the other apps and exposes Presets, System Prompts, and Prompt Templates as separate pages.

**Features:** One-click switching, standalone Claude settings export, multi-endpoint support, API key management, remote model discovery, and per-app diagnostics such as speed testing or stream health checks where supported.

```bash
cc-switch-tui provider list              # List all providers
cc-switch-tui provider current           # Show current provider
cc-switch-tui provider switch <id>       # Switch provider
cc-switch-tui use <id>                   # Switch provider (shortcut)
cc-switch-tui provider add               # Add new provider
cc-switch-tui provider edit <id>         # Edit existing provider
cc-switch-tui provider duplicate <id>    # Duplicate a provider
cc-switch-tui provider delete <id>       # Delete provider
cc-switch-tui provider export <id>       # Export to ./.claude/settings.local.json for Claude auto-load
cc-switch-tui provider speedtest <id>    # Test API latency
cc-switch-tui provider stream-check <id> # Run stream health check
cc-switch-tui provider fetch-models <id> # Fetch remote model list
cc-switch-tui provider export <id> --output ~/.claude/settings-demo.json # Custom settings file path
```

### 🔐 Managed Accounts

Manage ChatGPT/Codex OAuth accounts locally and reuse them across provider profiles, including using a Codex OAuth account as a Claude Code provider through the local proxy.

**Features:** device-flow login, account listing, default account selection, account removal, and provider binding without copying long-lived tokens into each provider.

```bash
cc-switch-tui auth status                # Show managed account status
cc-switch-tui auth login                 # Sign in with ChatGPT/Codex OAuth
cc-switch-tui auth login --account-id <id> # Reauthenticate an existing account, preserving bindings
cc-switch-tui auth list                  # List signed-in accounts
cc-switch-tui auth default <account-id>  # Set the default account
cc-switch-tui auth remove <account-id>   # Remove an account
```

Members of the same ChatGPT workspace have separate local account IDs. Managed accounts saved by older versions require reauthentication: find the ID with `cc-switch-tui auth list`, then run `cc-switch-tui auth login --account-id <id>`, or choose **Reauthenticate** in the TUI account menu. Sign in as the original user in the same workspace to preserve provider bindings.

### 🛠️ MCP Server Management

Manage Model Context Protocol servers across Claude, Codex, Gemini, OpenCode, and Hermes.

**Features:** Unified management, multi-app support, stdio/http/sse transports, authenticated remote-server headers, automatic sync, and TOML/JSON live-config adapters.

```bash
cc-switch-tui mcp list                   # List all MCP servers
cc-switch-tui mcp add                    # Add new MCP server (interactive)
cc-switch-tui mcp edit <id>              # Edit MCP server
cc-switch-tui mcp delete <id>            # Delete MCP server
cc-switch-tui mcp enable <id> --app claude   # Enable for specific app
cc-switch-tui mcp disable <id> --app claude  # Disable for specific app
cc-switch-tui mcp validate <command>     # Validate command in PATH
cc-switch-tui mcp sync                   # Sync to live files
cc-switch-tui mcp import --app claude    # Import from live config
```

### 💬 Prompts Management

Manage system prompt presets for AI coding assistants.

**Cross-app support:** Claude (`CLAUDE.md`), Codex (`AGENTS.md`), Gemini (`GEMINI.md`), OpenCode (`AGENTS.md`), Hermes (`AGENTS.md`), OpenClaw (`AGENTS.md`), Pi (`AGENTS.md`, native system prompts, and prompt templates).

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

### 🎯 Skills Management

Manage and extend Claude Code/Codex/Gemini/OpenCode/Hermes/Pi capabilities with community skills.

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
cc-switch-tui skills import-from-apps    # Import unmanaged skills into SSOT
cc-switch-tui skills repos list          # List skill repositories
cc-switch-tui skills repos add <repo>    # Add repo (owner/name[@branch] or GitHub URL)
cc-switch-tui skills repos remove <repo> # Remove repo (owner/name or GitHub URL)
cc-switch-tui skills repos enable <repo> # Enable repo without changing branch
cc-switch-tui skills repos disable <repo> # Disable repo without changing branch
```

### 📊 Usage Overview

The TUI home page shows a responsive 30-day view by app and model, including token/cost breakdowns, proxy state, and background refresh.

### 🕘 Session History & Usage Statistics

Review saved assistant sessions, resume a session with one command, delete old records, and import local session logs into token/cost statistics.

**Features:** complete paged history, cross-app scanning, message preview, copyable resume commands, safe deletion, JSON output, visible-page token/cost details, and usage sync for Claude, Codex, Gemini, OpenCode, and Pi. Hermes cost is shown when available.

```bash
cc-switch-tui sessions list --all        # List saved sessions across supported apps
cc-switch-tui sessions show <id>         # Show session metadata and messages
cc-switch-tui sessions resume <id>       # Resume a saved session
cc-switch-tui sessions delete <id>       # Delete a saved session
cc-switch-tui sessions sync-usage --all  # Sync local logs into usage statistics
```

### ⚙️ Configuration Management

Manage configuration backups, imports, and exports.

**Features:** Custom backup naming, interactive backup selection, automatic rotation (keep 10), import/export, common snippets, WebDAV sync.

```bash
cc-switch-tui config show                # Display configuration
cc-switch-tui config path                # Show config file paths
cc-switch-tui config validate            # Validate config file

# Claude: open the TUI, edit a provider, then open its JSON editor
cc-switch-tui --app claude
# Read a legacy common snippet to copy into the configuration editor if needed
cc-switch-tui --app claude config common show

# Codex / Gemini still support common snippets
cc-switch-tui --app codex config common set --snippet 'model_reasoning_effort = "high"'
cc-switch-tui --app codex config common clear

# Backup
cc-switch-tui config backup              # Create backup (auto-named)
cc-switch-tui config backup --name my-backup  # Create backup with custom name

# Restore
cc-switch-tui config restore             # Interactive: select from backup list
cc-switch-tui config restore --backup <id>    # Restore specific backup by ID
cc-switch-tui config restore --file <path>    # Restore from external file

# Import/Export
cc-switch-tui config export <path>       # Export to external file
cc-switch-tui config import <path>       # Import from external file

# WebDAV sync
cc-switch-tui config webdav show
cc-switch-tui config webdav set --base-url <url> --username <user> --password <password> --enable
cc-switch-tui config webdav jianguoyun --username <user> --password <password>
cc-switch-tui config webdav check-connection
cc-switch-tui config webdav upload
cc-switch-tui config webdav download
cc-switch-tui config webdav migrate-v1-to-v2

cc-switch-tui config reset               # Reset to default configuration
```

### 🌉 Proxy Management & Model Relay

Inspect and control daemon-managed per-app proxy routes for supported apps.

**Features:** independent enable/disable per app, per-app listen ports, daemon-managed workers, current route inspection, dashboard telemetry, token accounting, and foreground serve mode for debugging.

The local proxy can route Claude Code, Codex, and Gemini through CC-Switch TUI, adapt OpenAI Responses API and Chat Completions providers, let Codex use Anthropic Messages-compatible providers, and connect mainstream OpenAI-compatible models such as DeepSeek, Kimi, Qwen, OpenRouter, xAI, Groq, and Mistral where supported.

```bash
cc-switch-tui proxy show                              # Show proxy configuration, routes, and daemon worker status
cc-switch-tui proxy enable                            # Enable the Claude proxy route (default app)
cc-switch-tui --app codex proxy enable                # Enable the Codex proxy route
cc-switch-tui --app gemini proxy disable              # Disable the Gemini proxy route
cc-switch-tui --app claude proxy config --listen-port 15821
cc-switch-tui --app codex proxy config --listen-port 15822
cc-switch-tui proxy serve --takeover claude           # Foreground debug mode; refused while daemon-managed routes are active
```

Normal CLI/TUI proxy enable/disable actions are routed through the daemon. The daemon auto-starts when the first app proxy route is activated, runs one worker per active supported app (Claude, Codex, Gemini), and exits automatically when no proxy routes remain active.

> **Platform support:** The daemon-managed proxy relies on a Unix-domain-socket supervisor and is available **only on macOS and Linux**. On Windows, `proxy enable` / `proxy disable` and the `daemon` subcommand are unavailable and fail with `managed sessions are only supported on unix`. To run the local proxy on Windows, use the foreground mode instead, which starts the relay without the supervisor:
>
> ```bash
> cc-switch-tui proxy serve --takeover claude
> ```
>
> `proxy show` and `proxy config` work on all platforms. See [#294](https://github.com/zydo/cc-switch-tui/issues/294).

### 🧪 Environment & Local Tools

Inspect environment conflicts and whether required local CLIs are installed.

```bash
cc-switch-tui env check                  # Check environment conflicts
cc-switch-tui env list                   # List relevant environment variables
cc-switch-tui env tools                  # Check Claude/Codex/Gemini/OpenCode/Hermes/OpenClaw/Pi CLIs
```

### 🌐 Multi-language Support

Interactive mode supports English and Chinese, language settings are automatically saved.

- Default language: English
- Go to `⚙️ Settings` menu to switch language

### 🔧 Utilities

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

# Self-update
cc-switch-tui update                     # Update to latest release
cc-switch-tui update --version vX.Y.Z    # Update to a specific version
```

Automated install/activation currently targets `bash` and `zsh` only. Other shells remain available through the raw generator path, for example `cc-switch-tui completions fish`.

---

## 🏗️ Architecture

### Core Design

- **SQLite-backed state**: Core data lives in `~/.cc-switch-tui/cc-switch-tui.db` by default (or under `$CC_SWITCH_TUI_CONFIG_DIR/` when set); legacy `config.json` is kept only for older import and migration paths
- **Skills SSOT**: Skill source files live in `~/.cc-switch-tui/skills/` by default (or under `$CC_SWITCH_TUI_CONFIG_DIR/skills/` when set), while install state and app enablement stay in the database
- **Safe Live Sync (Default)**: Skip writing live files for apps that haven't been initialized yet (prevents creating `~/.claude`, `~/.codex`, `~/.gemini`, `~/.config/opencode`, `~/.hermes`, or `~/.openclaw` unexpectedly)
- **Atomic Writes**: Temp file + rename pattern prevents corruption
- **Service Layer Reuse**: 100% reused from original GUI version
- **Concurrency Safe**: RwLock with scoped guards

### Configuration Files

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
- OpenCode: `~/.config/opencode/opencode.json` (providers + MCP + runtime config), `~/.config/opencode/AGENTS.md` (prompts)
- Hermes: `<Hermes home>/config.yaml` (providers + MCP + memory settings), `AGENTS.md` (prompts), `skills/`, and `memories/`. Directory priority: `hermesConfigDir` in CC-Switch TUI settings, then nonblank `HERMES_HOME`, then the platform default (`~/.hermes` on macOS/Linux; `%LOCALAPPDATA%\hermes` on Windows). Launch CC-Switch TUI from an environment that exports the same `HERMES_HOME` as Hermes.
- OpenClaw: `~/.openclaw/openclaw.json` (providers + env/tools/agents defaults), `~/.openclaw/AGENTS.md` (prompts)
- Pi: `~/.pi/agent/models.json` (additive providers), `~/.pi/agent/settings.json` (read-only defaults/session location), `~/.pi/agent/AGENTS.md`, `SYSTEM.md`, `APPEND_SYSTEM.md`, `prompts/`, `skills/`, and `sessions/`

---

## ❓ FAQ (Frequently Asked Questions)

<details>
<summary><b>Why doesn't my configuration take effect after switching providers?</b></summary>

<br>

First, make sure the target CLI has been initialized at least once (i.e. its config directory exists). CC-Switch TUI may skip live sync for uninitialized apps; you will see a warning. Run the target CLI once (e.g. `claude --help`, `codex --help`, `gemini --help`, `opencode --help`, `openclaw --help`) or create `~/.hermes` for Hermes, then switch again.

This is usually caused by **environment variable conflicts**. If you have API keys set in system environment variables (like `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`), they will override CC-Switch TUI's configuration.

**Solution:**

1. Check for conflicts:
   ```bash
   cc-switch-tui env check --app claude
   ```

2. List all related environment variables:
   ```bash
   cc-switch-tui env list --app claude
   ```

3. If conflicts are found, manually remove them:
   - **macOS/Linux**: Edit your shell config file (`~/.bashrc`, `~/.zshrc`, etc.)
     ```bash
     # Find and delete the line with the environment variable
     nano ~/.zshrc
     # Or use your preferred text editor: vim, code, etc.
     ```
   - **Windows**: Open System Properties → Environment Variables and delete the conflicting variables

4. Restart your terminal for changes to take effect.

</details>

<details>
<summary><b>Proxy startup fails with `Address already in use`. What should I do?</b></summary>

<br>

This means another process is already listening on the proxy port. A common case after upgrading or debugging is that an old `cc-switch-tui daemon` / `cc-switch-tui proxy serve` process is still running in the background, but the new process did not attach to it.

First check the current proxy port with `cc-switch-tui proxy show`, for example `configured 15822`.

**macOS / Linux:**

```bash
# See which process owns the port. Replace 15822 with your proxy port.
lsof -nP -iTCP:15822 -sTCP:LISTEN

# List cc-switch-tui processes and identify the daemon / proxy worker.
ps -axo pid,ppid,stat,command | grep '[c]c-switch'

# If the daemon is reachable, stop it cleanly first.
cc-switch-tui daemon stop

# If the daemon is not reachable but the port is still occupied, terminate the matching PIDs.
kill <worker-pid> <daemon-pid>

# If they still do not exit, force terminate them.
kill -9 <worker-pid> <daemon-pid>
```

Only terminate processes that are clearly shown as `cc-switch-tui daemon start` or `cc-switch-tui proxy serve`. Do not kill unrelated apps just because they use a nearby port.

**Windows:**

```powershell
netstat -ano | findstr :15822
taskkill /PID <pid> /F
```

Then restart:

```bash
cc-switch-tui proxy show
cc-switch-tui
```

</details>

<details>
<summary><b>Which apps are supported?</b></summary>

<br>

CC-Switch TUI currently supports seven AI coding assistants:
- **Claude Code** (`--app claude`, default)
- **Codex** (`--app codex`)
- **Gemini** (`--app gemini`)
- **OpenCode** (`--app opencode`)
- **Hermes** (`--app hermes`)
- **OpenClaw** (`--app openclaw`)
- **Pi** (`--app pi`)

Use the global `--app` flag to specify which app to manage:
```bash
cc-switch-tui --app codex provider list
```

</details>

<details>
<summary><b>How do I report bugs or request features?</b></summary>

<br>

Please open an issue on our [GitHub Issues](https://github.com/zydo/cc-switch-tui/issues) page with:
- Detailed description of the problem or feature request
- Steps to reproduce (for bugs)
- Your system information (OS, version)
- Relevant logs or error messages

</details>

---

## 🛠️ Development

### Requirements

- **Rust**: 1.85+ ([rustup](https://rustup.rs/))
- **Cargo**: Bundled with Rust

### Commands

```bash
cd src-tauri

cargo run                            # Development mode
cargo run -- provider list           # Run specific command
cargo build --release                # Build release

cargo fmt                            # Format code
cargo clippy                         # Lint code
cargo test                           # Run tests
```

### Library-only Builds

Embedding consumers can omit CLI/TUI dependencies:

```toml
cc-switch-tui = { git = "https://github.com/zydo/cc-switch-tui.git", default-features = false }
```

The `cli` feature is enabled by default and is required for the `cc-switch-tui` binary.

### Code Structure

```
src-tauri/src/
├── cli/
│   ├── commands/          # CLI subcommands (provider, mcp, prompts, skills, proxy, env, ...)
│   ├── tui/               # Interactive TUI mode (ratatui)
│   ├── interactive/       # Interactive entrypoint / TTY gate
│   └── ui/                # UI utilities (tables, colors)
├── services/              # Business logic (provider, mcp, prompt, webdav, ...)
├── database/              # SQLite storage, migrations, backup
├── main.rs                # CLI entry point
└── ...                    # App-specific configs, proxy, error handling
```


## 🤝 Contributing

Contributions welcome! This fork focuses on CLI functionality.

**Before submitting PRs:**
- ✅ Pass format check: `cargo fmt --check`
- ✅ Pass linter: `cargo clippy`
- ✅ Pass tests: `cargo test`
- 💡 Open an issue for discussion first

---

## 📜 License

- MIT © Original Author: Jason Young
- CLI Fork Maintainer: saladday
