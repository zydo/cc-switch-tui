# Installation

[Documentation](../README.md#documentation) · [Project home](../README.md)

English · [简体中文](zh-CN/installation.md) · [日本語](ja/installation.md)

This guide tracks `main`; see the [release notes](https://github.com/zydo/cc-switch-tui/releases/latest) for features available in the latest release.

Releases provide prebuilt packages for macOS, Windows and Linux. Install with Homebrew or the scripts below, or download a package from the [release page](https://github.com/zydo/cc-switch-tui/releases/latest).

## Build from source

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

## Homebrew

Install or upgrade the stable package from the shared [zydo tap](https://github.com/zydo/homebrew-tap).

```sh
brew install zydo/tap/cc-switch-tui
brew upgrade zydo/tap/cc-switch-tui
```

Upstream `cc-switch-cli` remains a different package installing `cc-switch`.
Homebrew-managed installations update through Homebrew, not the self-updater.

## Script installers

macOS / Linux:

```sh
curl -fsSL https://github.com/zydo/cc-switch-tui/releases/latest/download/install.sh | bash
```

Windows PowerShell:

```powershell
irm https://github.com/zydo/cc-switch-tui/releases/latest/download/install.ps1 | iex
```

The scripts verify the selected archive against `checksums.txt` before replacing a
binary. `CC_SWITCH_TUI_INSTALL_DIR` changes the destination; explicit replacement
uses `CC_SWITCH_TUI_FORCE=1`. The Unix script also accepts `CC_SWITCH_TUI_LINUX_LIBC=glibc`.
For a pinned version, download the script and run `bash install.sh vX.Y.Z` or
`pwsh -File install.ps1 -Version vX.Y.Z`. Initial downloads trust HTTPS; a checksum
alone does not authenticate a compromised release server. The built-in updater
additionally verifies minisign package signatures.

Tag publication requires the Rust checks, package builds, installer acceptance
and signing gates to pass. CI checks both architectures in the universal macOS package
with `lipo` and tests the installer on Intel. A native Apple Silicon test in an
isolated VM is an optional, separate check.
Ordinary main/PR checks and manual rehearsals run without publishing a release.
See [release setup](FORK.md).
