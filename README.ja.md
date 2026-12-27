<div align="center">

## CC-Switch TUI

[![CI](https://raw.githubusercontent.com/zydo/cc-switch-tui/main/assets/badges/ci.svg)](https://github.com/zydo/cc-switch-tui/actions/workflows/ci.yml)
[![Version](https://raw.githubusercontent.com/zydo/cc-switch-tui/main/assets/badges/version.svg)](https://github.com/zydo/cc-switch-tui/releases/latest)
[![Platform](https://raw.githubusercontent.com/zydo/cc-switch-tui/main/assets/badges/platform.svg)](docs/ja/installation.md)
[![Built with Rust](https://raw.githubusercontent.com/zydo/cc-switch-tui/main/assets/badges/rust.svg)](https://www.rust-lang.org/)
[![License](https://raw.githubusercontent.com/zydo/cc-switch-tui/main/assets/badges/license.svg)](LICENSE)

[English](README.md) | [简体中文](README.zh-CN.md) | 日本語

</div>

<h3 align="center">対話型 TUI またはスクリプトで利用できる CLI から、複数のコーディングエージェントを管理できます。</h3>

<p align="center"><strong>現在サポートしているエージェント</strong></p>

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
- **設定と同期** — 設定のバックアップ、インポート、エクスポート、WebDAV または S3 互換ストレージでの同期。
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

CC-Switch、CC-Switch CLI、およびこのフォークの `dc1c2c1f` までの変更には、v0.1.4 以前のリリースを含め、引き続き [MIT ライセンス](LICENSE) が適用されます。このコミットより後の新たな独自の貢献に限り、Anthropic を許諾対象から除外するソース公開型の [MITNC-1.0](LICENSE) を適用します。第三者の著作物には元のライセンスが適用されます。

[クローラー向けの設定](robots.txt)では、ClaudeBot による学習用データの収集のみを拒否し、検索とユーザーが依頼した閲覧は制限しません。この設定によってライセンスの除外範囲が狭まることはありません。

著作権 © 2025 Jason Young、© 2025 saladday、© 2026 zydo。

[サードパーティの表示（英語）](THIRD_PARTY_NOTICES.md)
