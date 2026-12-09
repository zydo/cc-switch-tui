# アーキテクチャと保存先

[ドキュメント](../../README.ja.md#ドキュメント) · [プロジェクトのトップ](../../README.ja.md)

[English](../architecture.md) · [简体中文](../zh-CN/architecture.md) · 日本語

<a id="core-design"></a>

## 基本設計

- **SQLite による状態管理**：主要データはデフォルトで `~/.cc-switch-tui/cc-switch-tui.db` に保存されます（`CC_SWITCH_TUI_CONFIG_DIR` を設定した場合は `$CC_SWITCH_TUI_CONFIG_DIR/` 配下）。従来の `config.json` は、旧形式のインポートと移行のためにのみ保持されます
- **スキルの SSOT**：スキルのソースファイルはデフォルトで `~/.cc-switch-tui/skills/` に保存されます（`CC_SWITCH_TUI_CONFIG_DIR` を設定した場合は `$CC_SWITCH_TUI_CONFIG_DIR/skills/`）。インストール状態とアプリごとの有効化状態はデータベースで管理します
- **プロバイダープール**：プロバイダーはデータベースに 1 つだけ保存されます（`pool_providers`、`pool_endpoints`）。認証情報、ワイヤーフォーマットごとのエンドポイントとそのダイアレクトを持ちます。`app_bindings` はプロバイダーをアプリに追加し、そのアプリ独自の設定を保持します。各アプリのライブ設定はプールとバインディングから生成されるため（`src-tauri/src/pool/`）、複数のアプリで共有するプロバイダーは 1 回の編集で済みます
- **変換ハブ**：ローカルプロキシは、1 つの中間表現を介してワイヤーフォーマット間を変換します（`src-tauri/src/proxy/hub/`）。エンドポイントのダイアレクトは、ベンダーが標準フォーマット以外に何を受け付けるかを示します
- **安全な実設定ファイルへの同期（デフォルト）**：まだ初期化されていないアプリの実設定ファイルへの書き込みをスキップします（`~/.claude`、`~/.codex`、`~/.gemini`、`~/.grok`、`~/.config/opencode`、`~/.hermes`、`~/.openclaw` が意図せず作成されるのを防ぎます）
- **アトミックな書き込み**：一時ファイルを作成してから名前を変更する方式で、ファイルの破損を防ぎます
- **共有サービス**：CLI と TUI のワークフローは `src-tauri/src/services/` のビジネスロジックを共有します
- **書き込みの調整**：プロセス内ロックとファイルロックで、状態と実設定ファイルの更新を調整します

<a id="configuration-files"></a>

## 設定ファイル

**CC-Switch TUI の保存先**（デフォルト：`~/.cc-switch-tui`、変更用環境変数：`CC_SWITCH_TUI_CONFIG_DIR`）：

- `~/.cc-switch-tui/cc-switch-tui.db` — プロバイダー、MCP、プロンプト、アプリの状態を保存するメインデータベース
- `~/.cc-switch-tui/settings.json` — 設定
- `~/.cc-switch-tui/skills/` — インストール済みスキルのソース（SSOT）
- `~/.cc-switch-tui/backups/` — 自動ローテーションされるバックアップ（10 件保持）
- `~/.cc-switch-tui/config.json` — 互換性とインポート処理のために保持される従来の JSON

`CC_SWITCH_TUI_CONFIG_DIR` を設定すると、そのディレクトリを設定のルートとして使用します。`~/.cc-switch-tui` にある既存データは自動的には移行されません。

**各アプリの実設定ファイル：**

- Claude：`~/.claude/settings.json`（プロバイダー・共通設定）、`~/.claude.json`（MCP）、`~/.claude/CLAUDE.md`（プロンプト）
- Codex：`~/.codex/auth.json`（認証状態）、`~/.codex/config.toml`（プロバイダー・共通設定・MCP）、`~/.codex/AGENTS.md`（プロンプト）
  - Codex の設定ディレクトリは、CC-Switch TUI で手動指定したパスを優先します。指定がなければ、Codex の `$CODEX_HOME` が既存のディレクトリを指している場合はその場所を使用し、それ以外は `$HOME/.codex` を使用します。
- Gemini：`~/.gemini/.env`（プロバイダーの環境変数）、`~/.gemini/settings.json`（設定・MCP）、`~/.gemini/GEMINI.md`（プロンプト）
- Grok Build：`~/.grok/config.toml`（モデルプロファイル、デフォルトモデル、MCP）
- Antigravity：`~/.gemini/config/`（MCP、プロンプト、スキル）、`~/.gemini/antigravity-cli/`（ネイティブセッションと設定）。ネイティブ認証情報は Antigravity の OS キーチェーンまたは専用のファイル保存モードに残り、管理アカウントのコピーは CC-Switch TUI の専用ディレクトリに保存されます。
- OpenCode：`~/.config/opencode/opencode.json`（プロバイダー・MCP・実行時設定）、`~/.config/opencode/AGENTS.md`（プロンプト）
- Hermes：`<Hermes home>/config.yaml`（プロバイダー・MCP・メモリ設定）、`AGENTS.md`（プロンプト）、`skills/`、`memories/`。ディレクトリは、CC-Switch TUI 設定内の `hermesConfigDir`、空でない `HERMES_HOME`、プラットフォームのデフォルト（macOS/Linux では `~/.hermes`、Windows では `%LOCALAPPDATA%\hermes`）の順に優先します。Hermes と同じ `HERMES_HOME` をエクスポートした環境から CC-Switch TUI を起動してください。
- OpenClaw：`~/.openclaw/openclaw.json`（プロバイダー・環境変数・ツール・エージェントのデフォルト設定）、`~/.openclaw/AGENTS.md`（プロンプト）
- Pi：`~/.pi/agent/models.json`（追加型のプロバイダー設定）、`~/.pi/agent/settings.json`（デフォルト設定とセッションの場所。読み取りのみ）、`~/.pi/agent/AGENTS.md`、`SYSTEM.md`、`APPEND_SYSTEM.md`、`prompts/`、`skills/`、`sessions/`
