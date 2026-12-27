# コマンドラインガイド

[ドキュメント](../../README.ja.md#ドキュメント) · [プロジェクトのトップ](../../README.ja.md)

[English](../cli.md) · [简体中文](../zh-CN/cli.md) · 日本語

このガイドは `main` ブランチに対応しています。最新の公開版に含まれる機能は[リリースノート](https://github.com/zydo/cc-switch-tui/releases/latest)をご確認ください。

<a id="getting-started"></a>

## はじめに

```bash
cc-switch-tui provider list              # List providers
cc-switch-tui provider switch <id>       # Switch provider
cc-switch-tui use <id>                   # Switch provider (shortcut)
cc-switch-tui provider export <id>       # Export a Claude provider to a standalone settings file
cc-switch-tui provider stream-check <id> # Check provider endpoint connectivity
cc-switch-tui start claude <id>          # Launch Claude with this provider without switching globally (macOS/Linux)
cc-switch-tui start codex <id>           # Launch Codex with this provider without switching globally (macOS/Linux)
cc-switch-tui start codex <id> --shared-sessions # Share persistent Codex history across providers (macOS/Linux)
cc-switch-tui start claude <id> --dry-run # Preview the launch without starting Claude (macOS/Linux)
cc-switch-tui auth list                  # List managed ChatGPT/Codex OAuth accounts
cc-switch-tui sessions list --all        # Review saved assistant sessions
cc-switch-tui sessions sync-usage --all  # Import local session token/cost usage
cc-switch-tui config webdav show         # Inspect WebDAV sync settings
cc-switch-tui env tools                  # Check local CLI tools
cc-switch-tui mcp sync                   # Sync MCP servers
cc-switch-tui proxy show                 # Inspect proxy routes and status

# Use the global `--app` flag to target specific applications:
cc-switch-tui --app claude provider list    # Manage Claude providers
cc-switch-tui mcp sync                     # Sync MCP configuration across all supported apps
cc-switch-tui --app gemini prompts list     # List Gemini prompts
cc-switch-tui --app hermes provider list    # Manage Hermes providers
cc-switch-tui --app openclaw provider list  # Manage OpenClaw providers
cc-switch-tui --app grokbuild provider list # Manage Grok Build providers
cc-switch-tui --app agy provider list       # Manage Antigravity official accounts
cc-switch-tui --app pi provider list        # Manage Pi providers

# Supported apps: `claude` (default), `codex`, `gemini`, `grokbuild`, `agy`, `opencode`, `hermes`, `openclaw`, `pi`
```

macOS/Linux で複数のターミナルに異なるプロバイダーを使いたい場合は、`cc-switch-tui start` を使用します。このコマンドが影響するのは、そのコマンドで起動した Claude または Codex のセッションだけです。`provider switch` と `use` は引き続きグローバルのプロバイダーを変更します。TUI では、Providers ページでプロバイダーを選択し、`o` を押すと同じ動作になります。

CLI の一時起動には、初期化済みで現在のスキーマ版の管理データベースと、直接接続に対応するプロバイダーが必要です。ルーティングが必要なプロバイダーは、起動時の復旧処理より前の読み取り専用チェックで拒否されます。初期化や移行が必要な場合は、先に管理ツールを通常起動してください。TUI の `o` メニューには、ルーティングが必要な場合に「プロキシを有効化し、グローバルに切り替えて起動する」と明示された選択肢もあります。この選択肢は隔離された一時起動ではありません。

macOS/Linux では、`start codex` に `--shared-sessions` を追加すると、設定された Codex ホームのセッション、アーカイブ済みセッション、SQLite 履歴インデックスを共有できます。各プロバイダーは、そのホームの `.cc-switch-tui-launches/` 配下にある専用の永続ディレクトリを使用します。Codex はこれらのディレクトリを経由するセッションパスを記録するため、ディレクトリは削除せずに残してください。異なるプロバイダーは同時に実行できますが、同じプロバイダーの共有起動は、先に起動したプロセスの実行中には拒否されます。Codex のスレッドごとの書き込みロックも共有されるため、別のプロバイダーから再開する前に、実行中のセッションを閉じてください。ログイン情報の変更はそのプロバイダーに保存されますが、起動時のみの設定は保存済みのプロバイダー設定に含まれません。ネイティブの `--model`、`resume`、`fork` 引数に対応しています。共有モードでは `--config`、`--profile`、`--oss` による上書きは利用できません。

共有起動では、グローバルの履歴設定を変更せずに、既存の統一された `custom` プロバイダー識別子を使用します。過去の公式プロバイダーのセッションも含めるには、既存の **Unified Codex session history** 設定と任意の移行機能を使用してください。プロバイダーをまたいで会話を継続できるかどうかは、暗号化された推論を含む過去の会話内容を接続先が受け付けるかどうかに依存します。直接接続に対応するプロバイダーでは、従来の隔離された一時起動を使用します。

各コマンドの使用例は以下を参照してください。

<a id="provider-management"></a>

## プロバイダー管理

**Claude Code**、**Codex**、**Antigravity**、**Gemini**、**Grok Build**、**OpenCode**、**Hermes**、**OpenClaw**、**Pi** の API 設定を管理します。このツールの Grok Build (xAI) はターミナルで、設定は `~/.grok/config.toml` です。デスクトップアプリは旧 Cursor で、別の画面です。Grok Build は同じ切り替えセマンティクスに従います。Grok Sign On カードは直接接続時にネイティブ xAI OAuth を使用し（[ログインの再利用とルートでの更新](accounts.md)を参照）、サードパーティープロバイダーは選択された `[model."<name>"]` プロファイルと `[models].default` だけを `~/.grok/config.toml` に書き込み、グローバル設定・他のカスタムモデル・`[mcp_servers]` を保持します。

Pi のプロバイダー管理は、Pi 本来の追加型の構成モデルに従い、`models.json.providers` の登録内容を基準にします。CC-Switch TUI は、Pi のログイン認証情報やグローバルのデフォルトプロバイダー・モデルを変更しません。
Pi の TUI は、他のアプリと同じテーブル、フォーム、ショートカットの操作体系を採用し、Presets、System Prompts、Prompt Templates をそれぞれ独立したページとして提供します。

**主な機能：** ワンクリックでの切り替え、Claude の設定を単独ファイルにエクスポート、複数エンドポイントへの対応、API キー管理、リモートのモデル検出、対応アプリでの速度テストやエンドポイントの接続確認など。

カスタムの Claude プロバイダーを追加するには、`env.ANTHROPIC_BASE_URL` と `env.ANTHROPIC_API_KEY` を含む自分だけが読める設定 JSON ファイルを `--config-file` で指定するか、`--base-url` と `--api-key` の両方を指定します。TUI から対話形式で追加することもできます。

```bash
cc-switch-tui provider list              # List all providers
cc-switch-tui provider current           # Show current provider
cc-switch-tui provider switch <id>       # Switch provider
cc-switch-tui use <id>                   # Switch provider (shortcut)
cc-switch-tui provider add --name "My Claude" --config-file ./claude-provider.json
cc-switch-tui provider edit <id>         # Edit existing provider
cc-switch-tui provider duplicate <id>    # Duplicate a provider
cc-switch-tui provider delete <id>       # Delete provider
cc-switch-tui provider export <id>       # Export to ./.claude/settings.local.json for Claude auto-load
cc-switch-tui provider speedtest <id>    # Test API latency
cc-switch-tui provider stream-check <id> # Check provider endpoint connectivity
cc-switch-tui provider fetch-models <id> # Fetch remote model list
cc-switch-tui provider export <id> --output ~/.claude/settings-demo.json # Custom settings file path
```

`stream-check` はエンドポイントへの到達性を確認します。HTTP 応答が返っても、API キーの有効性、モデルの提供状況、推論成功を保証しません。

<a id="provider-pool-and-dialects"></a>

### プロバイダープールとダイアレクト

すべてのプロバイダーは 1 つのプールに保存されます。あるアプリで追加したプロバイダーは、それを使えるすべてのアプリに表示されます。アプリがいずれかのエンドポイントのフォーマットに対応していれば直接、そうでなければローカルプロキシ経由で使います。各アプリのコピーはキーとエンドポイントを共有するため、どれか 1 つのアプリで編集すると他のアプリにも反映され、使用中のアプリのライブ設定も更新されます。1 つのアプリから削除しても他のアプリには残ります。

ベンダープリセット（DeepSeek、Zhipu GLM、Kimi、Qwen、MiniMax、MiMo、ModelScope、OpenCode Go、OpenRouter）は、そのベンダーが提供するすべてのエンドポイントを含むため、各アプリは自分のフォーマットで直接接続し、アプリごとのプリセット（モデル、推論設定）を使います。別のアプリで同じアドレスに同じキーを追加すると、新しく作らずにプール内の既存のプロバイダーを使います。同じアプリでは別のカードとして追加されます（別のモデル用など）。異なるキーは別のアカウントとして扱われ（`名前 (2)` などの名前）、切り替えやフェイルオーバーに使えます。サインイン済みの ChatGPT または xAI サブスクリプション（cc-switch-tui のサインイン、または Codex・Grok CLI 自身のログイン）は、それを使える他のアプリに自動で表示されます。本来のアプリでは自身の **Sign On** カードを使います。サブスクリプションは手動では追加しません。OpenAI や xAI を API キーで使う場合はカスタムプロバイダーを追加してください。一覧はサインイン状態に従います。アプリやサブスクリプションからサインアウトすると、その Sign On カードは再度サインインするまで非表示になります（起動時とアプリ切り替え時に確認）。

カスタムプロバイダーは入力したエンドポイントから始まります。ベンダーが別のフォーマットも提供している場合はエンドポイントを追加でき、プロキシ経由だったアプリは直接接続に切り替わります：

```bash
cc-switch-tui provider pool list                         # プール内の各プロバイダーと使用中のアプリ（✓ = 現在）
cc-switch-tui --app codex provider pool unbound          # Codex で使えるがまだ追加していないプロバイダー
cc-switch-tui --app codex provider pool bind <pool-id>   # Codex に追加（--switch ですぐに切り替え）
cc-switch-tui provider dialect <id>                      # 各エンドポイントのダイアレクトを表示
cc-switch-tui provider dialect <id> kimi                 # ダイアレクトを指定（`auto` でホストから推定）
cc-switch-tui provider add-endpoint <id> openai_chat https://api.example.com/v1  # 別のフォーマットのエンドポイントを追加
```

ダイアレクトは、OpenAI 互換または Anthropic 互換のベンダーが標準フォーマット以外に何を受け付けるかをプロキシに伝えます。推論の有効化方法、以前の推論内容を送り返す必要があるか、どのフィールドを拒否するかなどです。組み込みプリセットはダイアレクトを設定します。それ以外のプロバイダーはエンドポイントのホストから推定されます（例：`api.deepseek.com` は DeepSeek）。ゲートウェイが独自のホストでベンダーのモデルを提供している場合は、手動で指定してください。サブスクリプション（ChatGPT、xAI、GitHub Copilot）のダイアレクトはサインイン方法で決まります。

TUI のプロバイダー一覧では、`b` でプールからプロバイダーを追加し（このアプリから削除したもの）、`D` で選択中のプロバイダーのダイアレクトを指定し、`E` で別のフォーマットのエンドポイントを追加します。クォータと使用量は、サブスクリプションの使用枠、残高、コーディングプラン、使用量スクリプトのいずれが取得元でも、メインページと `provider quota` で確認できます。

TUI で Claude Code、Codex、Grok Build、Antigravity の API キープロバイダーを編集すると、このアプリが使うものだけでなく、すべてのエンドポイント（OpenAI Chat、OpenAI Responses、Anthropic、Gemini）が表示されます。編集内容はすべてのアプリの同じプロバイダーに反映されます。新しいプロバイダーには OpenAI Chat、OpenAI Responses、Anthropic のいずれか一つ以上が必要で（Antigravity は Gemini のみでも可）、プリセットはベンダーが提供するすべてのエンドポイントを入力します。**This app uses**には、アプリが接続するエンドポイントと、直接接続かローカルプロキシ経由か（プロキシ未起動の場合はその旨）が表示されます。**Advanced** の **Endpoint to use**は、**Auto**（直接接続できるエンドポイントを優先）か特定のエンドポイントを選べ、このアプリにのみ適用されます。アカウント選択ではサインイン済みアカウントがメールアドレスで表示され、未割り当てのカードには**Follow default**と実際のアカウントが表示されます。

プールはデータベースのバージョン 28 で導入されました。それ以前のバージョンからアップグレードすると、プールは空の状態から始まります。各アプリのライブ設定にあるプロバイダー（各アプリの現在のプロバイダーと、OpenCode、OpenClaw、Hermes、Pi に登録されたすべてのプロバイダー）は再度インポートされます。その他のプロバイダーは再度追加してください。

<a id="mcp-server-management"></a>

## MCP サーバー管理

Claude、Codex、Antigravity、Gemini、Grok Build、OpenCode、Hermes の Model Context Protocol サーバーをまとめて管理します。

**主な機能：** 一元管理、複数アプリへの対応、stdio/http/sse トランスポート、リモートサーバー認証用ヘッダー、自動同期、TOML/JSON 形式の実設定ファイルへの対応。

```bash
cc-switch-tui mcp list                   # List all MCP servers
cc-switch-tui mcp add                    # Add new MCP server (interactive)
cc-switch-tui mcp edit <id>              # Edit MCP server
cc-switch-tui mcp delete <id>            # Delete MCP server
cc-switch-tui mcp enable <id> --app claude   # Enable for specific app
cc-switch-tui mcp disable <id> --app claude  # Disable for specific app
cc-switch-tui mcp validate <command>     # Validate command in PATH
cc-switch-tui mcp sync                   # Sync across all supported apps
cc-switch-tui mcp import                # Import from all supported app configs
```

`mcp sync` と `mcp import` は対応する全アプリを対象にするため、この 2 つのコマンドでは `--app` を省略してください。同期は各サーバーのアプリ有効化設定に従い、未初期化のアプリをスキップします。

<a id="prompts-management"></a>

## プロンプト管理

AI コーディングアシスタントのシステムプロンプトのプリセットを管理します。

**対応アプリ：** Claude（`CLAUDE.md`）、Codex（`AGENTS.md`）、Antigravity（`AGENTS.md`）、Gemini（`GEMINI.md`）、Grok Build（`AGENTS.md`）、OpenCode（`AGENTS.md`）、Hermes（`AGENTS.md`）、OpenClaw（`AGENTS.md`）、Pi（`AGENTS.md`、ネイティブのシステムプロンプト、プロンプトテンプレート）。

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

<a id="skills-management"></a>

## スキル管理

コミュニティのスキルで、Claude Code/Codex/Antigravity/Gemini/Grok Build/OpenCode/Hermes/Pi の機能を管理・拡張します。

**主な機能：** 単一の管理元（SSOT）を持つスキルストア、アプリごとの有効化・無効化、アプリのディレクトリへの同期、手動での更新確認と更新、未管理スキルの検出・インポート、リポジトリ内のスキル検索、skills.sh マーケットプレイス検索。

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
cc-switch-tui skills import-from-apps <directory> # Import a directory listed by scan-unmanaged
cc-switch-tui skills repos list          # List skill repositories
cc-switch-tui skills repos add <repo>    # Add repo (owner/name[@branch] or GitHub URL)
cc-switch-tui skills repos remove <repo> # Remove repo (owner/name or GitHub URL)
cc-switch-tui skills repos enable <repo> # Enable repo without changing branch
cc-switch-tui skills repos disable <repo> # Disable repo without changing branch
```

<a id="usage-overview"></a>

## 使用状況の概要

TUI のホーム画面では、アプリ別・モデル別の過去 30 日間の使用状況を画面サイズに合わせて表示します。トークン使用量とコストの内訳、プロキシの状態、バックグラウンドでの更新に対応しています。

<a id="session-history--usage-statistics"></a>

## セッション履歴と使用統計

保存済みのアシスタントセッションの確認、コマンド 1 つでの再開、古い記録の削除、ローカルのセッションログからトークン使用量・コスト統計への取り込みを行えます。

**主な機能：** 全履歴のページ送り表示、アプリ横断のスキャン、メッセージのプレビュー、再開コマンドのコピー、安全な削除、JSON 出力、表示中のページのトークン使用量・コスト詳細、Claude、Codex、Gemini、Antigravity、OpenCode、Pi の使用量同期。Hermes のコストは、情報を取得できる場合に表示されます。

```bash
cc-switch-tui sessions list --all        # List saved sessions across supported apps
cc-switch-tui sessions show <id>         # Show session metadata and messages
cc-switch-tui sessions resume <id>       # Resume a saved session
cc-switch-tui sessions delete <id>       # Delete a saved session
cc-switch-tui sessions sync-usage --all  # Sync local logs into usage statistics
```

<a id="environment--local-tools"></a>

## 環境とローカルツール

環境設定の競合や、必要なローカル CLI のインストール状況を確認します。

```bash
cc-switch-tui env check                  # Check environment conflicts
cc-switch-tui env list                   # List relevant environment variables
cc-switch-tui env tools                  # Check Claude/Codex/Antigravity/Gemini/Grok/OpenCode/Hermes/OpenClaw/Pi CLIs
```

<a id="multi-language-support"></a>

## 多言語対応

CLI のヘルプ、案内、エラーと TUI は、保存された英語または簡体字中国語の設定に従います。外部ツールやサービスからのメッセージは、元の言語で表示される場合があります。

- デフォルトの言語：英語
- `Settings` メニューから言語を変更できます

<a id="utilities"></a>

## ユーティリティ

シェル補完、環境管理などのユーティリティを提供します。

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

# Self-update (use brew upgrade for Homebrew installations)
cc-switch-tui update                     # Update to latest release
cc-switch-tui update --version vX.Y.Z    # Update to a specific version
```

自動インストールと有効化は、現在 `bash` と `zsh` のみに対応しています。他のシェル向けには、`cc-switch-tui completions fish` のように補完スクリプトを直接生成できます。

### Antigravity

Antigravity は Google のネイティブサブスクリプションと、設定可能な API プロバイダーに対応します。共有プリセット、直接接続／Proxy の要件、検証状況は [Antigravity API プロバイダー](antigravity-providers.md)をご覧ください。DeepSeek は実サービスで検証済みです。他のベンダー設定は公式プロトコルに基づきますが、それぞれのアカウントでの検証が必要です。

Antigravity ではネイティブ `agy` CLI をインストールし、`auth agy login` でログインするか、`auth agy import-current` で既存のログインを明示的に取り込みます。アカウントの切り替え後はネイティブクライアントを再起動してください。公式クォータにはネイティブログインが必要で、**使用済み**割合を表示します。agy `/usage` は残りの割合を表示します。プロバイダー行で `r` を押すと更新できます。バックグラウンド照会でアカウントは切り替わりません。[アカウントとクォータ](accounts.md#antigravity-official-accounts)を参照してください。
