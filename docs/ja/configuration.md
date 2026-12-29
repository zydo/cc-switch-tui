# 設定、バックアップ、同期

[ドキュメント](../../README.ja.md#ドキュメント) · [プロジェクトのトップ](../../README.ja.md)

[English](../configuration.md) · [简体中文](../zh-CN/configuration.md) · 日本語

このガイドは `main` ブランチに対応しています。最新の公開版に含まれる機能は[リリースノート](https://github.com/zydo/cc-switch-tui/releases/latest)をご確認ください。

<a id="configuration-management"></a>

## 設定管理

設定のバックアップ、インポート、エクスポートを管理します。

**主な機能：** バックアップ名の指定、対話式のバックアップ選択、自動ローテーション（10 件保持）、インポート・エクスポート、共通設定スニペット、WebDAV および S3 互換ストレージでの同期。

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

cc-switch-tui config reset               # Reset to default configuration
```

同期先を 1 つ選びます。`config s3 set --help` でバケット、リージョン、認証情報、カスタムエンドポイントの指定方法を確認できます。以下のコマンドは必要なものだけを個別に実行してください。

**ダウンロード前にローカルのデータベースとスキルディレクトリをバックアップしてください。** `webdav download` と `s3 download` は確認を求めずにリモートのスナップショットを適用し、同期対象のデータベースレコードとローカルのスキルファイルを置き換えます。アップロードはローカルのスナップショットをリモートに書き込みます。

インポート、復元、ダウンロードの前に、ローカルプロキシを停止し、各アプリのプロキシによる引き継ぎを解除してください。復元が確定したという警告が出たら、再試行する前に警告に記載された手順を確認してください。データベースにはすでに復元したデータが保存されている場合があります。

**アップロードする前に、同じ同期プロファイルを使うすべての端末を更新してください。** 新しいバージョンではスナップショットごとにファイルを作成し、最後に `manifest.json` を書き込みます。このバージョンは固定ファイル名の旧スナップショットもダウンロードできます。旧バージョンでは新しいスナップショットを読み込めない場合があります。過去のアップロードや中断したアップロードのファイルはサーバーに残り、ストレージ使用量が増えることがあります。

```bash
# WebDAV sync
cc-switch-tui config webdav show
cc-switch-tui config webdav set --base-url <url> --username <user> --password <password> --enable
cc-switch-tui config webdav jianguoyun --username <user> --password <password>
cc-switch-tui config webdav check-connection
cc-switch-tui config webdav upload
cc-switch-tui config webdav download
cc-switch-tui config webdav migrate-v1-to-v2

# S3-compatible sync
cc-switch-tui config s3 show
cc-switch-tui config s3 set --help
cc-switch-tui config s3 check-connection
cc-switch-tui config s3 upload
cc-switch-tui config s3 download
```

状態モデルと設定ファイルの場所は[アーキテクチャと保存先](architecture.md)をご覧ください。
