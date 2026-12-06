<div align="center">

## CC-Switch TUI

[![CI](https://img.shields.io/github/actions/workflow/status/zydo/cc-switch-tui/ci.yml?branch=main&label=CI&logo=githubactions&logoColor=white&style=for-the-badge&labelColor=1f2328)](https://github.com/zydo/cc-switch-tui/actions/workflows/ci.yml)
[![Version](https://img.shields.io/github/v/release/zydo/cc-switch-tui?label=Version&logo=github&logoColor=white&color=2563eb&style=for-the-badge&labelColor=1f2328)](https://github.com/zydo/cc-switch-tui/releases/latest)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-8b5cf6?style=for-the-badge&labelColor=1f2328)](docs/ja/installation.md)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-e57324?logo=rust&logoColor=white&style=for-the-badge&labelColor=1f2328)](https://www.rust-lang.org/)
[![License](https://img.shields.io/github/license/zydo/cc-switch-tui?label=License&logo=opensourceinitiative&logoColor=white&color=16a34a&style=for-the-badge&labelColor=1f2328)](LICENSE)

[English](README.md) | [简体中文](README.zh-CN.md) | 日本語

</div>

<h3 align="center">対話型 TUI またはスクリプトで利用できる CLI から、複数のコーディングエージェントを管理できます。</h3>

<p align="center"><strong>現在サポートしているエージェント</strong></p>

<table align="center">
  <tr>
    <td align="center" width="160">
      <a href="assets/agents/claude-code-light.png#gh-light-mode-only"><img src="assets/agents/claude-code-light.png" alt="Claude Code" width="48" height="48"></a>
      <a href="assets/agents/claude-code-dark.png#gh-dark-mode-only"><img src="assets/agents/claude-code-dark.png" alt="Claude Code" width="48" height="48"></a>
      <br><strong>Claude Code</strong>
    </td>
    <td align="center" width="160">
      <a href="assets/agents/codex-light.png#gh-light-mode-only"><img src="assets/agents/codex-light.png" alt="Codex" width="48" height="48"></a>
      <a href="assets/agents/codex-dark.png#gh-dark-mode-only"><img src="assets/agents/codex-dark.png" alt="Codex" width="48" height="48"></a>
      <br><strong>Codex</strong>
    </td>
    <td align="center" width="160">
      <img src="assets/agents/antigravity.svg" alt="Antigravity" width="48" height="48">
      <br><strong>Antigravity</strong>
    </td>
  </tr>
  <tr>
    <td align="center" width="160">
      <a href="assets/agents/grok-light.png#gh-light-mode-only"><img src="assets/agents/grok-light.png" alt="Grok Build" width="48" height="48"></a>
      <a href="assets/agents/grok-dark.png#gh-dark-mode-only"><img src="assets/agents/grok-dark.png" alt="Grok Build" width="48" height="48"></a>
      <br><strong>Grok Build</strong>
    </td>
    <td align="center" width="160">
      <a href="assets/agents/opencode-light.svg#gh-light-mode-only"><img src="assets/agents/opencode-light.svg" alt="OpenCode" width="38" height="48"></a>
      <a href="assets/agents/opencode-dark.svg#gh-dark-mode-only"><img src="assets/agents/opencode-dark.svg" alt="OpenCode" width="38" height="48"></a>
      <br><strong>OpenCode</strong>
    </td>
    <td align="center" width="160">
      <a href="assets/agents/hermes-light.svg#gh-light-mode-only"><img src="assets/agents/hermes-light.svg" alt="Hermes" height="48"></a>
      <a href="assets/agents/hermes-dark.svg#gh-dark-mode-only"><img src="assets/agents/hermes-dark.svg" alt="Hermes" height="48"></a>
      <br><strong>Hermes</strong>
    </td>
  </tr>
  <tr>
    <td align="center" width="160">
      <img src="assets/agents/openclaw.svg" alt="OpenClaw" width="48" height="48">
      <br><strong>OpenClaw</strong>
    </td>
    <td align="center" width="160">
      <a href="assets/agents/pi-light.svg#gh-light-mode-only"><img src="assets/agents/pi-light.svg" alt="Pi" width="48" height="48"></a>
      <a href="assets/agents/pi-dark.svg#gh-dark-mode-only"><img src="assets/agents/pi-dark.svg" alt="Pi" width="48" height="48"></a>
      <br><strong>Pi</strong>
    </td>
    <td align="center" width="160">
      <a href="assets/agents/gemini.svg#gh-light-mode-only"><img src="assets/agents/gemini.svg" alt="Gemini CLI" width="48" height="48"></a>
      <a href="assets/agents/gemini.svg#gh-dark-mode-only"><img src="assets/agents/gemini.svg" alt="Gemini CLI" width="48" height="48"></a>
      <br><strong>Gemini CLI</strong>
    </td>
  </tr>
</table>

Antigravity の公式アカウント・モデル・クォータ：[設定ガイド](docs/ja/accounts.md#antigravity-official-accounts)。


CC-Switch TUI は、**プロバイダーの切り替え、アカウント管理、MCP サーバー、プロンプト、スキル、セッション履歴、ローカルプロキシ制御**を一つのターミナルインターフェース（CLI と TUI）にまとめます。
本プロジェクトは [CC-Switch CLI](https://github.com/SaladDay/cc-switch-cli) の独立したフォークで、
その上流は [CC-Switch](https://github.com/farion1231/cc-switch) です。
名前、設定の分離、リリースについては[プロジェクトの背景](docs/ja/project-background.md)をご覧ください。

<p align="center">
<img src="assets/screenshots/home-en.png" alt="ホーム" width="100%"/>
</p>

## リリース

macOS、Linux、Windows 向けのビルド済みパッケージを提供しています。
[最新のリリースノートとダウンロード](https://github.com/zydo/cc-switch-tui/releases/latest)をご覧ください。

## インストール

**[Homebrew](https://github.com/zydo/homebrew-tap)（macOS / Linux）**

```sh
brew install zydo/tap/cc-switch-tui
```

**macOS / Linux インストーラー**

```sh
curl -fsSL https://github.com/zydo/cc-switch-tui/releases/latest/download/install.sh | bash
```

**Windows PowerShell**

```powershell
irm https://github.com/zydo/cc-switch-tui/releases/latest/download/install.ps1 | iex
```

ソースからのビルド、更新、バージョン指定、検証方法は[インストールガイド](docs/ja/installation.md)をご覧ください。

## クイックスタート

対話型 TUI を起動します。

```sh
cc-switch-tui
```

エージェントを選び、プロバイダー、アカウント、プロンプト、スキル、設定を管理できます。
`?` でコンテキストヘルプを表示します。スクリプトや個別のコマンドについては[コマンドラインガイド](docs/ja/cli.md)をご覧ください。

## 機能

- **プロバイダーとアカウント** — API プロバイダーの切り替えと OAuth ログインの管理。
  [プロバイダーのコマンド](docs/ja/cli.md#provider-management) · [アカウント管理](docs/ja/accounts.md)
- **MCP、プロンプト、スキル** — エージェントのツールと再利用できる指示の管理。
  [コマンドと対応アプリ](docs/ja/cli.md#mcp-server-management)
- **セッションと使用状況** — 会話履歴の閲覧とトークン・費用統計の確認。
  [セッションガイド](docs/ja/cli.md#session-history--usage-statistics)
- **ローカルプロキシ** — アプリごとのルート管理と、対応する API 形式間の中継。
  [プロキシガイド](docs/ja/proxy.md)
- **設定と同期** — 設定のバックアップ、インポート、エクスポート、WebDAV 同期。
  [設定ガイド](docs/ja/configuration.md)

## ドキュメント

- [インストール](docs/ja/installation.md)
- [コマンドラインガイド](docs/ja/cli.md)
- [アカウント管理と xAI ルーティング](docs/ja/accounts.md)
- [Antigravity API プロバイダー](docs/ja/antigravity-providers.md)
- [AI サブスクリプションを使えるサードパーティー製コーディングエージェントは？](docs/ja/subscription-compatibility.md)
- [プロキシ管理](docs/ja/proxy.md)
- [設定、バックアップ、同期](docs/ja/configuration.md)
- [トラブルシューティングと FAQ](docs/ja/troubleshooting.md)
- [アーキテクチャと保存先](docs/ja/architecture.md)
- [開発とコントリビューション](docs/ja/development.md)
- [保守とリリース設定（英語）](docs/FORK.md)
- [変更履歴（英語）](CHANGELOG.md)

## ライセンス

[MIT ライセンス](LICENSE)の下で公開されています。

著作権 © 2025 Jason Young、© 2025 saladday、© 2026 zydo。

[サードパーティの表示（英語）](THIRD_PARTY_NOTICES.md)
