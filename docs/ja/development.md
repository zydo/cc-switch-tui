# 開発とコントリビューション

[ドキュメント](../../README.ja.md#ドキュメント) · [プロジェクトのトップ](../../README.ja.md)

[English](../development.md) · [简体中文](../zh-CN/development.md) · 日本語

このガイドは `main` ブランチに対応しています。最新の公開版に含まれる機能は[リリースノート](https://github.com/zydo/cc-switch-tui/releases/latest)をご確認ください。

<a id="requirements"></a>

## 必要なもの

- **Rust**：1.91.1 以降（[rustup](https://rustup.rs/)）
- **Cargo**：Rust に同梱

<a id="commands"></a>

## コマンド

以下のコマンドはリポジトリのルートで実行します。ビルド、フォーマットの確認、静的解析はホストで実行できます。

```bash
(cd src-tauri && cargo build --release)
(cd src-tauri && cargo fmt --check)
(cd src-tauri && cargo clippy)
```

**アプリの実行とテストには Docker サンドボックスを使ってください。** `provider list` だけでも、起動時に実際の設定を取り込んだり、プロキシ設定を復元したりすることがあります。テストもホームディレクトリに書き込むことがあります。サンドボックスは専用のホームを使い、Git が追跡するファイルだけをコピーします。新しいソースファイルは `git add -N <path>` で追加してください。

```bash
scripts/sandbox.sh -- cargo run
scripts/sandbox.sh -- cargo run -- provider list
scripts/sandbox.sh
```

<a id="library-only-builds"></a>

## ライブラリのみのビルド

ライブラリとして組み込む場合は、CLI/TUI の依存関係を除外できます。

```toml
cc-switch-tui = { git = "https://github.com/zydo/cc-switch-tui.git", default-features = false }
```

`cli` フィーチャーはデフォルトで有効になっており、`cc-switch-tui` バイナリのビルドに必要です。

<a id="code-structure"></a>

## コード構成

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

<a id="contributing"></a>

## コントリビューション

この独立管理のフォークへのコントリビューションを歓迎します。対話型 TUI とスクリプト向け CLI の両方を対象にしています。

新たな独自の貢献を提出することで、その貢献を [MITNC-1.0](../../LICENSE) の下で許諾することに同意したものとします。許諾する権利があることを確認してください。上流や第三者の著作物は出典を明記し、元の表示を残してください。MIT のファイルを編集した場合、新しいライセンスは独自に追加した部分にのみ適用されます。

**PR を提出する前に：**

- フォーマットチェックに合格すること：`cargo fmt --check`
- 静的解析に合格すること：`cargo clippy`
- テストに合格すること：`scripts/sandbox.sh`
- まず Issue を作成して議論してください

## GitHub ワークフロー

`CI` は main への push、プルリクエスト、手動実行でコードとツールを検証します。Markdown、`docs/`、`assets/` だけの変更では検証を省略します。その push では実行が起動せず、そのプルリクエストでも `Required CI` は報告されます。`Release validation` はベンチマーク、署名なしパッケージ、インストーラーを検証する独立した手動ワークフローです。`Release` はバージョンタグの push のみで起動し、署名・公開・Homebrew 更新を行います。前者 2 つの検証ワークフローからリリースが公開されることはありません。
