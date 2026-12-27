# インストール

[ドキュメント](../../README.ja.md#ドキュメント) · [プロジェクトのトップ](../../README.ja.md)

[English](../installation.md) · [简体中文](../zh-CN/installation.md) · 日本語

このガイドは `main` ブランチに対応しています。最新の公開版に含まれる機能は[リリースノート](https://github.com/zydo/cc-switch-tui/releases/latest)をご確認ください。

リリースには macOS、Windows、Linux 用のビルド済みパッケージがあります。以下の Homebrew やインストーラー、または[リリースページ](https://github.com/zydo/cc-switch-tui/releases/latest)からインストールできます。

<a id="build-from-source"></a>

## ソースからビルド

**前提条件：**

- Rust 1.91.1 以降（[rustup でインストール](https://rustup.rs/)）

**ビルド：**

```bash
git clone https://github.com/zydo/cc-switch-tui.git
cd cc-switch-tui/src-tauri
cargo build --release

# Binary location: ./target/release/cc-switch-tui
```

**システムにインストール：**

```bash
# macOS/Linux
sudo cp target/release/cc-switch-tui /usr/local/bin/

# Windows
copy target\release\cc-switch-tui.exe C:\Windows\System32\
```

<a id="homebrew"></a>

## Homebrew

共有の [zydo tap](https://github.com/zydo/homebrew-tap) から安定版をインストール・更新できます。

```sh
brew install zydo/tap/cc-switch-tui
brew upgrade zydo/tap/cc-switch-tui
```

上流の `cc-switch-cli` は別のパッケージで、コマンドは `cc-switch` です。
Homebrew 管理のインストールは組み込みの自己更新ではなく Homebrew で更新してください。

<a id="script-installers"></a>

## スクリプトでインストール

macOS / Linux:

```sh
curl -fsSL https://github.com/zydo/cc-switch-tui/releases/latest/download/install.sh | bash
```

Windows PowerShell:

```powershell
irm https://github.com/zydo/cc-switch-tui/releases/latest/download/install.ps1 | iex
```

スクリプトは `checksums.txt` で SHA-256 を検証してからバイナリを置き換えます。
`CC_SWITCH_TUI_INSTALL_DIR` で保存先を変更し、`CC_SWITCH_TUI_FORCE=1` で明示的に上書きします。
Unix では `CC_SWITCH_TUI_LINUX_LIBC=glibc` も指定できます。固定版はスクリプトを保存し、
`bash install.sh vX.Y.Z` または `pwsh -File install.ps1 -Version vX.Y.Z` で指定します。
初回ダウンロードは HTTPS を信頼します。チェックサムだけでは侵害された配布元を認証できません。
組み込みの更新機能は minisign のパッケージ署名も検証します。

タグ公開には Rust の検証、パッケージビルド、インストーラーの検証、署名の成功が必要です。
CI は `lipo` で macOS ユニバーサルパッケージに両アーキテクチャが含まれることを確認し、Intel でインストーラーをテストします。
隔離された仮想マシンでの Apple Silicon ネイティブテストは、別途実施できる任意の検証です。通常の main/PR チェックと手動リハーサルは検証のみを実行します。
[公開手順](../FORK.md)を参照してください。
