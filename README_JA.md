<div align="center">

## CC-Switch TUI

**対話型 TUI またはスクリプトで利用できる CLI から、Claude Code、Codex、Gemini、Grok Build、OpenCode、Hermes、OpenClaw、Pi を一元管理できます。**

[![バージョン](https://img.shields.io/badge/version-0.1.0-blue.svg)](CHANGELOG.md)
[![対応プラットフォーム](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey.svg)](https://github.com/zydo/cc-switch-tui)
[![Rust 製](https://img.shields.io/badge/built%20with-Rust-orange.svg)](https://www.rust-lang.org/)
[![ライセンス](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)

[English](README.md) | [中文](README_ZH.md) | 日本語

</div>

---

## 📖 このプロジェクトについて

**CC-Switch TUI** は [CC-Switch CLI](https://github.com/SaladDay/cc-switch-cli) の **v5.11.4**（`9a2bdf5a`）から分岐した独立管理のフォークです。CC-Switch CLI 自体は、元の [CC-Switch](https://github.com/farion1231/cc-switch) デスクトップ版から派生しています。本プロジェクトは、どちらの上流プロジェクトの公式リリースでもありません。

### CLI から TUI に名前を変更した理由

上流には、すでに全画面の対話型 TUI とスクリプトで使える CLI サブコマンドの両方があります。**今回の改名は TUI の新規実装や再実装を意味せず、CLI を削除するものでもありません。** 両方のインターフェースを上流から継承し、引き続き提供します。

`cc-switch-tui` という名前の主な目的は、独立した管理・配布のためにリポジトリ、実行コマンド、パッケージ、設定の名前を分け、上流との名前の衝突を避けることです。上流に TUI がないという意味ではありません。

### インストールと独自データの分離

コマンドは `cc-switch-tui`、独自データの既定の保存先は `~/.cc-switch-tui/` です。変更用の環境変数は `CC_SWITCH_TUI_CONFIG_DIR` のみです。`~/.cc-switch` の自動読み込み・移行や、旧変数 `CC_SWITCH_CONFIG_DIR` へのフォールバックは行いません。daemon の実行リソース、既定のプロキシポート（15821–15824）、既定のリモート同期ルート（`cc-switch-tui-sync`）も分離されています。

**両方の版が同じアシスタントの実設定ファイルを書き換える可能性があります。同じアシスタントに対して、同時に切り替えやプロキシ接管を行わないでください。** 明示的なインポートにもデータ形式の互換性が必要です。保存先の分離は自動移行を意味しません。

**公開状況:** バージョン **0.1.0** は未公開です。バージョンタグや GitHub Release はまだ作成していません。独立した CI、タグによる公開と Homebrew tap を準備中です。初回公開まではソースまたは HEAD formula を利用してください。[フォークの管理手順](docs/FORK.md)を参照してください。

**変更履歴：** [CC-Switch TUI の変更](CHANGELOG.md) · [上流の履歴](https://github.com/SaladDay/cc-switch-cli/blob/v5.11.4/CHANGELOG.md)

---

## 📸 スクリーンショット

以下は上流から継承したスクリーンショットで、既存の機能を示しています。一部の表示には元のプロジェクト名が残っています。

<div align="center">
  <h3>ホーム</h3>
  <img src="assets/screenshots/home-en.png" alt="ホーム" width="70%"/>
</div>

<br/>

<table>
  <tr>
    <th>切り替え</th>
    <th>設定</th>
  </tr>
  <tr>
    <td><img src="assets/screenshots/switch-en.png" alt="切り替え" width="100%"/></td>
    <td><img src="assets/screenshots/settings-en.png" alt="設定" width="100%"/></td>
  </tr>
</table>

## 🚀 クイックスタート

**TUI モード（推奨）**

```bash
cc-switch-tui
```

全画面のインターフェースで、プロバイダーの切り替え、アカウント管理、セッションの確認、プロキシの状態確認を行えます。

**コマンドラインモード**

```bash
cc-switch-tui provider list              # プロバイダーを一覧表示
cc-switch-tui provider switch <id>       # プロバイダーを切り替え
cc-switch-tui use <id>                   # プロバイダーを切り替え（ショートカット）
cc-switch-tui provider export <id>       # Claude プロバイダーを単独の設定ファイルにエクスポート
cc-switch-tui provider stream-check <id> # プロバイダーのストリームの正常性を確認
cc-switch-tui start claude <id>          # グローバル設定を切り替えずに、このプロバイダーで Claude を起動
cc-switch-tui start codex <id>           # グローバル設定を切り替えずに、このプロバイダーで Codex を起動
cc-switch-tui start codex <id> --shared-sessions # プロバイダー間で永続的な Codex 履歴を共有
cc-switch-tui start claude <id> --dry-run # Claude を起動せずに起動内容をプレビュー
cc-switch-tui auth list                  # 管理中の ChatGPT/Codex OAuth アカウントを一覧表示
cc-switch-tui sessions list --all        # 保存済みのアシスタントセッションを確認
cc-switch-tui sessions sync-usage --all  # ローカルセッションのトークン使用量・コストを取り込み
cc-switch-tui config webdav show         # WebDAV 同期設定を確認
cc-switch-tui env tools                  # ローカルの CLI ツールを確認
cc-switch-tui mcp sync                   # MCP サーバーを同期
cc-switch-tui proxy show                 # プロキシのルートと状態を確認

# グローバルの `--app` フラグで対象アプリを指定：
cc-switch-tui --app claude provider list    # Claude のプロバイダーを管理
cc-switch-tui --app codex mcp sync          # Codex の MCP サーバーを同期
cc-switch-tui --app gemini prompts list     # Gemini のプロンプトを一覧表示
cc-switch-tui --app hermes provider list    # Hermes のプロバイダーを管理
cc-switch-tui --app openclaw provider list  # OpenClaw のプロバイダーを管理
cc-switch-tui --app grokbuild provider list # Grok Build のプロバイダーを管理
cc-switch-tui --app pi provider list        # Pi のプロバイダーを管理

# 対応アプリ：`claude`（デフォルト）、`codex`、`gemini`、`opencode`、`hermes`、`openclaw`、`pi`
```

複数のターミナルで異なるプロバイダーを使いたい場合は、`cc-switch-tui start` を使用します。このコマンドが影響するのは、そのコマンドで起動した Claude または Codex のセッションだけです。`provider switch` と `use` は引き続きグローバルのプロバイダーを変更します。TUI では、Providers ページでプロバイダーを選択し、`o` を押すと同じ動作になります。

macOS/Linux では、`start codex` に `--shared-sessions` を追加すると、設定された Codex ホームのセッション、アーカイブ済みセッション、SQLite 履歴インデックスを共有できます。各プロバイダーは、そのホームの `.cc-switch-tui-launches/` 配下にある専用の永続ディレクトリを使用します。Codex はこれらのディレクトリを経由するセッションパスを記録するため、ディレクトリは削除せずに残してください。異なるプロバイダーは同時に実行できますが、同じプロバイダーの共有起動は、先に起動したプロセスの実行中には拒否されます。Codex のスレッドごとの書き込みロックも共有されるため、別のプロバイダーから再開する前に、実行中のセッションを閉じてください。ログイン情報の変更はそのプロバイダーに保存されますが、起動時のみの設定は保存済みのプロバイダー設定に含まれません。ネイティブの `--model`、`resume`、`fork` 引数に対応しています。共有モードでは `--config`、`--profile`、`--oss` による上書きは利用できません。

共有起動では、グローバルの履歴設定を変更せずに、既存の統一された `custom` プロバイダー識別子を使用します。過去の公式プロバイダーのセッションも含めるには、既存の **Unified Codex session history** 設定と任意の移行機能を使用してください。プロバイダーをまたいで会話を継続できるかどうかは、暗号化された推論を含む過去の会話内容を接続先が受け付けるかどうかに依存します。デフォルトの一時起動と TUI の `o` ショートカットの動作は変わりません。

コマンドの一覧は「機能」セクションをご覧ください。

---

## 📥 インストール

現在のバージョン **0.1.0** は未公開です。バージョンタグ、単独バイナリ、GitHub Release は作成しません。それまではソースからビルドしてください。初回公開まではソースまたは HEAD formula を利用してください。スクリプトの URL は初回公開後に利用できます。

### ソースからビルド

**前提条件：**

- Rust 1.91.1 以降（[rustup でインストール](https://rustup.rs/)）

**ビルド：**

```bash
git clone https://github.com/zydo/cc-switch-tui.git
cd cc-switch-tui/src-tauri
cargo build --release

# バイナリの場所：./target/release/cc-switch-tui
```

**システムにインストール：**

```bash
# macOS/Linux
sudo cp target/release/cc-switch-tui /usr/local/bin/

# Windows
copy target\release\cc-switch-tui.exe C:\Windows\System32\
```

### Homebrew

公式の管理元は [zydo/homebrew-tap](https://github.com/zydo/homebrew-tap) です。初回リリース前は開発版をビルドできます。

```sh
brew install --HEAD zydo/tap/cc-switch-tui
```

リリース公開後に安定版 formula が生成されたら、次のコマンドを使います。

```sh
brew install zydo/tap/cc-switch-tui
brew upgrade zydo/tap/cc-switch-tui
```

上流の `cc-switch-cli` は別のパッケージで、コマンドは `cc-switch` です。
Homebrew 管理のインストールは組み込みの自己更新ではなく Homebrew で更新してください。

### スクリプトでインストール（初回リリース公開後）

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
`bash install.sh v0.1.0` または `pwsh -File install.ps1 -Version v0.1.0` で指定します。
初回ダウンロードは HTTPS を信頼します。チェックサムだけでは侵害された配布元を認証できません。
組み込みの更新機能は minisign のパッケージ署名も検証します。

タグ公開には、各対象プラットフォームの隔離 CI で実インストール、バージョン・補完の実行、
破損した更新の拒否がすべて成功する必要があります。main/PR/手動 CI はタグや Release を作成しません。
[公開手順](docs/FORK.md)を参照してください。

---

## ✨ 機能

### 🔌 プロバイダー管理

**Claude Code**、**Codex**、**Gemini**、**Grok Build**、**OpenCode**、**Hermes**、**OpenClaw**、**Pi** の API 設定を管理します。Grok Build (xAI) は同じ切り替えセマンティクスに従います。Grok Official エントリーは `grok login` によるネイティブな xAI OAuth をそのまま維持し、サードパーティープロバイダーは選択された `[model."<name>"]` プロファイルと `[models].default` だけを `~/.grok/config.toml` に書き込み、グローバル設定・他のカスタムモデル・`[mcp_servers]` を保持します。

Pi のプロバイダー管理は、Pi 本来の追加型の構成モデルに従い、`models.json.providers` の登録内容を基準にします。CC-Switch TUI は、Pi のログイン認証情報やグローバルのデフォルトプロバイダー・モデルを変更しません。
Pi の TUI は、他のアプリと同じテーブル、フォーム、ショートカットの操作体系を採用し、Presets、System Prompts、Prompt Templates をそれぞれ独立したページとして提供します。

**主な機能：** ワンクリックでの切り替え、Claude の設定を単独ファイルにエクスポート、複数エンドポイントへの対応、API キー管理、リモートのモデル検出、対応アプリでの速度テストやストリームの正常性確認など。

```bash
cc-switch-tui provider list              # すべてのプロバイダーを一覧表示
cc-switch-tui provider current           # 現在のプロバイダーを表示
cc-switch-tui provider switch <id>       # プロバイダーを切り替え
cc-switch-tui use <id>                   # プロバイダーを切り替え（ショートカット）
cc-switch-tui provider add               # プロバイダーを追加
cc-switch-tui provider edit <id>         # 既存のプロバイダーを編集
cc-switch-tui provider duplicate <id>    # プロバイダーを複製
cc-switch-tui provider delete <id>       # プロバイダーを削除
cc-switch-tui provider export <id>       # Claude が自動読み込みする ./.claude/settings.local.json にエクスポート
cc-switch-tui provider speedtest <id>    # API のレイテンシを測定
cc-switch-tui provider stream-check <id> # ストリームの正常性を確認
cc-switch-tui provider fetch-models <id> # リモートのモデル一覧を取得
cc-switch-tui provider export <id> --output ~/.claude/settings-demo.json # 設定ファイルの出力先を指定
```

### 🔐 アカウント管理

ChatGPT/Codex の OAuth アカウントをローカルで管理し、複数のプロバイダープロファイルで再利用できます。ローカルプロキシを通じて、Codex の OAuth アカウントを Claude Code のプロバイダーとして使うこともできます。

**主な機能：** デバイスフローによるログイン、アカウント一覧、デフォルトアカウントの選択、アカウント削除、長期有効なトークンを各プロバイダーにコピーせずに行えるアカウントの紐付け。

```bash
cc-switch-tui auth status                # 管理中のアカウントの状態を表示
cc-switch-tui auth login                 # ChatGPT/Codex OAuth でログイン
cc-switch-tui auth login --account-id <id> # 既存のアカウントを再認証し、プロバイダーの紐付けを維持
cc-switch-tui auth list                  # ログイン済みアカウントを一覧表示
cc-switch-tui auth default <account-id>  # デフォルトアカウントを設定
cc-switch-tui auth remove <account-id>   # アカウントを削除
cc-switch-tui auth logout                # ChatGPT/Codex の認証データをすべて削除
```

プロバイダー指定のない `auth` サブコマンドは ChatGPT/Codex アカウントを管理します（後方互換）。同じ操作はプロバイダーごとにも対称的に用意されています：

```bash
cc-switch-tui auth codex login           # `auth login` と同じ（別名: auth openai ...）
cc-switch-tui auth xai login             # デバイスフローで xAI (Grok) にサインイン
cc-switch-tui auth xai status
cc-switch-tui auth xai logout            # xAI の認証データをすべて削除
```

同じ ChatGPT ワークスペースのメンバーにも、それぞれ独立したローカルアカウント ID が割り当てられます。旧バージョンで保存された管理対象アカウントは再認証が必要です。`cc-switch-tui auth list` で ID を確認し、`cc-switch-tui auth login --account-id <id>` を実行するか、TUI のアカウントメニューで **Reauthenticate（再認証）** を選択してください。既存のプロバイダーの紐付けを維持するには、元のユーザーとして同じワークスペースにサインインしてください。

### xAI / Grok OAuth ルーティング

管理対象の xAI アカウントを 1 つで Claude Code と Codex の両方に使い、実際の OAuth 認証情報をクライアントの設定に書き込まずに済ませられます：

```bash
cc-switch-tui auth xai login               # ブラウザでデバイス認証を完了
cc-switch-tui auth xai status

cc-switch-tui --app claude provider add --name "xAI Grok" --id xai-claude --template xai-oauth
cc-switch-tui --app claude provider switch xai-claude
cc-switch-tui --app claude proxy enable    # 管理 worker の起動と live 設定の引き取り

cc-switch-tui --app codex provider add --name "xAI Grok" --id xai-codex --template xai-oauth
cc-switch-tui --app codex provider switch xai-codex
cc-switch-tui --app codex proxy enable

cc-switch-tui --app claude provider quota xai-claude
cc-switch-tui --app codex provider quota xai-codex
```

両テンプレートの既定モデルは `grok-4.7` です。Codex テンプレートは Grok のモデルカタログを公開し、ChatGPT ログインを要求しません。クォータ照会は同じ紐付け済み管理アカウントを使い、週次ウィンドウのみを返し（5 時間ウィンドウは生成しない）、`grok login` の再実行も不要です。Grok Build Official もプロキシルート有効時はこの管理ログインを利用でき、ルート無効化時は live 専用の非公開モデルプロファイルを削除してネイティブのログイン状態に戻します（`~/.grok/auth.json` には触れません）。管理アカウントがない場合、ネイティブの公式クォータ照会は Grok 自身の認証ファイルを読み取り専用で参照できます。

```bash
cc-switch-tui --app grokbuild provider switch grokbuild-official
cc-switch-tui --app grokbuild proxy enable
grok -p "Reply with exactly GROK-OK; do not use tools."  # ルーティングされた既定プロファイルを使用
cc-switch-tui --app grokbuild proxy disable                # ネイティブ設定に戻す
```

単体の `proxy serve` はデバッグ用サーバーを起動するだけで、クライアントの設定は書き換え**ません**。通常は `proxy enable` を使い、管理セッションがない場合に限り `proxy serve --takeover claude` / `--takeover codex` を明示的に指定してください。実際の OAuth トークンは CC-Switch のアカウントストア（0600）にのみ保存され、各 worker はプロセス間ロック下で更新します。プロバイダーの URL や API フォーマットを編集しても、API リクエストは xAI の公式オリジンに固定されます。バイナリ更新後は古い TUI セッションを再起動し、管理ルートを一度無効化→有効化して既存 worker に新版本を読み込ませてください。

クォータを使い切ったアカウントは HTTP 403 `personal-team-blocked:spending-limit` を返します。これはリクエストが認証情報付きで xAI に到達した証拠であり、モデル生成の成功を示すものではありません。週次クォータのリセット後に再度クライアントから実行してください。

### 🛠️ MCP サーバー管理

Claude、Codex、Gemini、Grok Build、OpenCode、Hermes の Model Context Protocol サーバーをまとめて管理します。

**主な機能：** 一元管理、複数アプリへの対応、stdio/http/sse トランスポート、リモートサーバー認証用ヘッダー、自動同期、TOML/JSON 形式の実設定ファイルへの対応。

```bash
cc-switch-tui mcp list                   # すべての MCP サーバーを一覧表示
cc-switch-tui mcp add                    # MCP サーバーを追加（対話式）
cc-switch-tui mcp edit <id>              # MCP サーバーを編集
cc-switch-tui mcp delete <id>            # MCP サーバーを削除
cc-switch-tui mcp enable <id> --app claude   # 指定したアプリで有効化
cc-switch-tui mcp disable <id> --app claude  # 指定したアプリで無効化
cc-switch-tui mcp validate <command>     # PATH 内のコマンドを検証
cc-switch-tui mcp sync                   # 実設定ファイルに同期
cc-switch-tui mcp import --app claude    # 実設定ファイルからインポート
```

### 💬 プロンプト管理

AI コーディングアシスタントのシステムプロンプトのプリセットを管理します。

**対応アプリ：** Claude（`CLAUDE.md`）、Codex（`AGENTS.md`）、Gemini（`GEMINI.md`）、Grok Build（`AGENTS.md`）、OpenCode（`AGENTS.md`）、Hermes（`AGENTS.md`）、OpenClaw（`AGENTS.md`）、Pi（`AGENTS.md`、ネイティブのシステムプロンプト、プロンプトテンプレート）。

```bash
cc-switch-tui prompts list               # プロンプトのプリセットを一覧表示
cc-switch-tui prompts current            # 現在有効なプロンプトを表示
cc-switch-tui prompts activate <id>      # プロンプトを有効化
cc-switch-tui prompts deactivate         # 現在有効なプロンプトを無効化
cc-switch-tui prompts create [name]      # プリセットを作成（名前は任意で指定可能）
cc-switch-tui prompts rename <id> [name] # プリセットの名前を変更（名前省略時は対話式）
cc-switch-tui prompts edit <id>          # プリセットを編集
cc-switch-tui prompts show <id>          # 内容を全文表示
cc-switch-tui prompts delete <id>        # プロンプトを削除
cc-switch-tui --app pi prompts system edit append # APPEND_SYSTEM.md を編集
cc-switch-tui --app pi prompts templates list     # Pi のプロンプトテンプレートを一覧表示
```

### 🎯 スキル管理

コミュニティのスキルで、Claude Code/Codex/Gemini/OpenCode/Hermes/Pi の機能を管理・拡張します。

**主な機能：** 単一の管理元（SSOT）を持つスキルストア、アプリごとの有効化・無効化、アプリのディレクトリへの同期、手動での更新確認と更新、未管理スキルの検出・インポート、リポジトリ内のスキル検索、skills.sh マーケットプレイス検索。

```bash
cc-switch-tui skills list                # インストール済みスキルを一覧表示
cc-switch-tui skills discover <query>      # 利用可能なスキルを検索（別名：search）
cc-switch-tui skills market <query>      # skills.sh マーケットプレイスを検索
cc-switch-tui skills install <name>      # スキルをインストール
cc-switch-tui skills check-updates       # 更新の有無を手動で確認
cc-switch-tui skills update <name>       # リポジトリ由来のスキルを 1 件更新
cc-switch-tui skills update --all        # 検出された更新をすべて適用
cc-switch-tui skills uninstall <name>    # スキルをアンインストール
cc-switch-tui skills enable <name>       # 現在のアプリ（--app）で有効化
cc-switch-tui skills disable <name>      # 現在のアプリ（--app）で無効化
cc-switch-tui skills info <name>         # スキルの情報を表示
cc-switch-tui skills sync                # 有効なスキルをアプリのディレクトリに同期
cc-switch-tui skills sync-method [m]     # 同期方式を表示・設定（auto|symlink|copy）
cc-switch-tui skills scan-unmanaged      # アプリのディレクトリにある未管理スキルを検出
cc-switch-tui skills import-from-apps    # 未管理スキルを SSOT にインポート
cc-switch-tui skills repos list          # スキルリポジトリを一覧表示
cc-switch-tui skills repos add <repo>    # リポジトリを追加（owner/name[@branch] または GitHub URL）
cc-switch-tui skills repos remove <repo> # リポジトリを削除（owner/name または GitHub URL）
cc-switch-tui skills repos enable <repo> # ブランチを変えずにリポジトリを有効化
cc-switch-tui skills repos disable <repo> # ブランチを変えずにリポジトリを無効化
```

### 📊 使用状況の概要

TUI のホーム画面では、アプリ別・モデル別の過去 30 日間の使用状況を画面サイズに合わせて表示します。トークン使用量とコストの内訳、プロキシの状態、バックグラウンドでの更新に対応しています。

### 🕘 セッション履歴と使用統計

保存済みのアシスタントセッションの確認、コマンド 1 つでの再開、古い記録の削除、ローカルのセッションログからトークン使用量・コスト統計への取り込みを行えます。

**主な機能：** 全履歴のページ送り表示、アプリ横断のスキャン、メッセージのプレビュー、再開コマンドのコピー、安全な削除、JSON 出力、表示中のページのトークン使用量・コスト詳細、Claude、Codex、Gemini、OpenCode、Pi の使用量同期。Hermes のコストは、情報を取得できる場合に表示されます。

```bash
cc-switch-tui sessions list --all        # 対応アプリの保存済みセッションをまとめて一覧表示
cc-switch-tui sessions show <id>         # セッションのメタデータとメッセージを表示
cc-switch-tui sessions resume <id>       # 保存済みセッションを再開
cc-switch-tui sessions delete <id>       # 保存済みセッションを削除
cc-switch-tui sessions sync-usage --all  # ローカルログを使用統計に同期
```

### ⚙️ 設定管理

設定のバックアップ、インポート、エクスポートを管理します。

**主な機能：** バックアップ名の指定、対話式のバックアップ選択、自動ローテーション（10 件保持）、インポート・エクスポート、共通設定スニペット、WebDAV 同期。

```bash
cc-switch-tui config show                # 設定を表示
cc-switch-tui config path                # 設定ファイルのパスを表示
cc-switch-tui config validate            # 設定ファイルを検証

# 共通スニペット（プロバイダー間で共有する設定）
# 適用可能な場合は実設定の更新を試みる（`--apply` は互換性のためだけに残されているフラグ）
cc-switch-tui --app claude config common show
cc-switch-tui --app claude config common set --snippet '{"env":{"CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC":1},"includeCoAuthoredBy":false}'
cc-switch-tui --app claude config common clear

# バックアップ
cc-switch-tui config backup              # バックアップを作成（自動命名）
cc-switch-tui config backup --name my-backup  # 名前を指定してバックアップを作成

# 復元
cc-switch-tui config restore             # 対話式：バックアップ一覧から選択
cc-switch-tui config restore --backup <id>    # ID を指定してバックアップから復元
cc-switch-tui config restore --file <path>    # 外部ファイルから復元

# インポート・エクスポート
cc-switch-tui config export <path>       # 外部ファイルにエクスポート
cc-switch-tui config import <path>       # 外部ファイルからインポート

# WebDAV 同期
cc-switch-tui config webdav show
cc-switch-tui config webdav set --base-url <url> --username <user> --password <password> --enable
cc-switch-tui config webdav jianguoyun --username <user> --password <password>
cc-switch-tui config webdav check-connection
cc-switch-tui config webdav upload
cc-switch-tui config webdav download
cc-switch-tui config webdav migrate-v1-to-v2

cc-switch-tui config reset               # 設定を初期状態にリセット
```

### 🌉 プロキシ管理とモデル中継

対応アプリについて、デーモンが管理するアプリごとのプロキシルートを確認・制御します。

**主な機能：** アプリ単位での有効化・無効化、アプリごとの待受ポート、デーモンが管理するワーカー、現在のルート確認、ダッシュボードのテレメトリ、トークン使用量の集計、デバッグ用のフォアグラウンド実行モード。

ローカルプロキシは、Claude Code、Codex、Gemini の通信を CC-Switch TUI 経由にできます。OpenAI Responses API と Chat Completions のプロバイダーに対応し、Codex から Anthropic Messages 互換のプロバイダーを使うこともできます。また、対応する構成では DeepSeek、Kimi、Qwen、OpenRouter、xAI、Groq、Mistral などの主要な OpenAI 互換モデルに接続できます。

```bash
cc-switch-tui proxy show                              # プロキシ設定、ルート、デーモンのワーカー状態を表示
cc-switch-tui proxy enable                            # Claude のプロキシルートを有効化（デフォルトのアプリ）
cc-switch-tui --app codex proxy enable                # Codex のプロキシルートを有効化
cc-switch-tui --app gemini proxy disable              # Gemini のプロキシルートを無効化
cc-switch-tui --app claude proxy config --listen-port 15821
cc-switch-tui --app codex proxy config --listen-port 15822
cc-switch-tui proxy serve --takeover claude           # フォアグラウンドのデバッグモード（デーモン管理のルートが有効な間は実行不可）
```

通常の CLI/TUI からのプロキシの有効化・無効化は、デーモンを通じて実行されます。最初のアプリのプロキシルートを有効にするとデーモンが自動起動し、有効な対応アプリ（Claude、Codex、Gemini）ごとに 1 つのワーカーを実行します。有効なプロキシルートがなくなると、自動的に終了します。

> **対応プラットフォーム：** デーモン管理のプロキシは Unix ドメインソケットを使うスーパーバイザーに依存しており、**macOS と Linux でのみ利用可能**です。Windows では、`proxy enable` / `proxy disable` と `daemon` サブコマンドは利用できず、`managed sessions are only supported on unix` というエラーになります。Windows でローカルプロキシを動かすには、スーパーバイザーなしで中継を開始するフォアグラウンドモードを使用してください。
>
> ```bash
> cc-switch-tui proxy serve --takeover claude
> ```
>
> `proxy show` と `proxy config` はすべてのプラットフォームで利用できます。上流の Issue [#294](https://github.com/SaladDay/cc-switch-cli/issues/294) もご覧ください。

### 🧪 環境とローカルツール

環境設定の競合や、必要なローカル CLI のインストール状況を確認します。

```bash
cc-switch-tui env check                  # 環境設定の競合を確認
cc-switch-tui env list                   # 関連する環境変数を一覧表示
cc-switch-tui env tools                  # Claude/Codex/Gemini/OpenCode/Hermes/OpenClaw/Pi の CLI を確認
```

### 🌐 多言語対応

対話モードは英語と中国語に対応しており、言語設定は自動的に保存されます。

- デフォルトの言語：英語
- `⚙️ Settings` メニューから言語を変更できます

### 🔧 ユーティリティ

シェル補完、環境管理などのユーティリティを提供します。

```bash
# シェル補完
cc-switch-tui completions install --activate   # 推奨：bash/zsh 向けにインストールして有効化
cc-switch-tui completions install              # インストールのみ（rc ファイルは変更しない）
cc-switch-tui completions status               # 管理中の補完設定の状態を確認
cc-switch-tui completions uninstall            # 管理中の補完ファイルを削除
cc-switch-tui completions bash                 # 互換性のための補完スクリプト直接生成
cc-switch-tui completions fish                 # 管理対象外のシェルでも直接生成可能

# 環境管理
cc-switch-tui env check                  # 環境設定の競合を確認
cc-switch-tui env list                   # 環境変数を一覧表示

# 自己更新（本フォーク独自のリリース公開後に利用可能）
cc-switch-tui update                     # 最新リリースに更新
cc-switch-tui update --version vX.Y.Z    # 指定したバージョンに更新
```

自動インストールと有効化は、現在 `bash` と `zsh` のみに対応しています。他のシェル向けには、`cc-switch-tui completions fish` のように補完スクリプトを直接生成できます。

---

## 🏗️ アーキテクチャ

### 基本設計

- **SQLite による状態管理**：主要データはデフォルトで `~/.cc-switch-tui/cc-switch-tui.db` に保存されます（`CC_SWITCH_TUI_CONFIG_DIR` を設定した場合は `$CC_SWITCH_TUI_CONFIG_DIR/` 配下）。従来の `config.json` は、旧形式のインポートと移行のためにのみ保持されます
- **スキルの SSOT**：スキルのソースファイルはデフォルトで `~/.cc-switch-tui/skills/` に保存されます（`CC_SWITCH_TUI_CONFIG_DIR` を設定した場合は `$CC_SWITCH_TUI_CONFIG_DIR/skills/`）。インストール状態とアプリごとの有効化状態はデータベースで管理します
- **安全な実設定ファイルへの同期（デフォルト）**：まだ初期化されていないアプリの実設定ファイルへの書き込みをスキップします（`~/.claude`、`~/.codex`、`~/.gemini`、`~/.config/opencode`、`~/.hermes`、`~/.openclaw` が意図せず作成されるのを防ぎます）
- **アトミックな書き込み**：一時ファイルを作成してから名前を変更する方式で、ファイルの破損を防ぎます
- **サービス層の再利用**：元の GUI 版のサービス層を 100% 再利用しています
- **安全な並行処理**：スコープ付きガードを伴う RwLock を使用します

### 設定ファイル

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
- OpenCode：`~/.config/opencode/opencode.json`（プロバイダー・MCP・実行時設定）、`~/.config/opencode/AGENTS.md`（プロンプト）
- Hermes：`<Hermes home>/config.yaml`（プロバイダー・MCP・メモリ設定）、`AGENTS.md`（プロンプト）、`skills/`、`memories/`。ディレクトリは、CC-Switch TUI 設定内の `hermesConfigDir`、空でない `HERMES_HOME`、プラットフォームのデフォルト（macOS/Linux では `~/.hermes`、Windows では `%LOCALAPPDATA%\hermes`）の順に優先します。Hermes と同じ `HERMES_HOME` をエクスポートした環境から CC-Switch TUI を起動してください。
- OpenClaw：`~/.openclaw/openclaw.json`（プロバイダー・環境変数・ツール・エージェントのデフォルト設定）、`~/.openclaw/AGENTS.md`（プロンプト）
- Pi：`~/.pi/agent/models.json`（追加型のプロバイダー設定）、`~/.pi/agent/settings.json`（デフォルト設定とセッションの場所。読み取りのみ）、`~/.pi/agent/AGENTS.md`、`SYSTEM.md`、`APPEND_SYSTEM.md`、`prompts/`、`skills/`、`sessions/`

---

## ❓ よくある質問（FAQ）

<details>
<summary><b>プロバイダーを切り替えても設定が反映されないのはなぜですか？</b></summary>

<br>

まず、対象の CLI が少なくとも一度初期化されていること（設定ディレクトリが存在すること）を確認してください。未初期化のアプリでは、CC-Switch TUI が実設定ファイルへの同期をスキップし、警告を表示する場合があります。対象 CLI を一度実行する（例：`claude --help`、`codex --help`、`gemini --help`、`opencode --help`、`openclaw --help`）か、Hermes の場合は `~/.hermes` を作成してから、もう一度切り替えてください。

この問題は、多くの場合 **環境変数の競合**が原因です。システムの環境変数に API キー（`ANTHROPIC_API_KEY`、`OPENAI_API_KEY` など）が設定されていると、CC-Switch TUI の設定よりも優先されます。

**解決方法：**

1. 競合を確認します。

   ```bash
   cc-switch-tui env check --app claude
   ```

2. 関連する環境変数をすべて表示します。

   ```bash
   cc-switch-tui env list --app claude
   ```

3. 競合が見つかった場合は、手動で削除します。
   - **macOS/Linux**：シェルの設定ファイル（`~/.bashrc`、`~/.zshrc` など）を編集します。

     ```bash
     # 該当する環境変数の行を探して削除
     nano ~/.zshrc
     # vim、code など、好みのテキストエディターでも可
     ```

   - **Windows**：「システムのプロパティ」→「環境変数」を開き、競合する変数を削除します。

4. ターミナルを再起動して変更を反映します。

</details>

<details>
<summary><b>プロキシの起動時に <code>Address already in use</code> と表示されます。どうすればよいですか？</b></summary>

<br>

別のプロセスが、すでにそのプロキシポートで待ち受けていることを意味します。更新やデバッグの後に、古い `cc-switch-tui daemon` / `cc-switch-tui proxy serve` プロセスがバックグラウンドで動き続け、新しいプロセスがそれに接続できていない場合によく起こります。

まず `cc-switch-tui proxy show` で現在のプロキシポートを確認してください。例えば `configured 15822` と表示されます。

**macOS / Linux：**

```bash
# ポートを使用しているプロセスを確認。15822 は自分のプロキシポートに置き換える
lsof -nP -iTCP:15822 -sTCP:LISTEN

# cc-switch-tui のプロセスを一覧表示し、デーモンとプロキシワーカーを特定
ps -axo pid,ppid,stat,command | grep '[c]c-switch'

# デーモンに接続できる場合は、まず通常の方法で停止
cc-switch-tui daemon stop

# デーモンに接続できず、ポートが占有されたままの場合は、該当 PID を終了
kill <worker-pid> <daemon-pid>

# それでも終了しない場合は強制終了
kill -9 <worker-pid> <daemon-pid>
```

終了するのは、`cc-switch-tui daemon start` または `cc-switch-tui proxy serve` と明確に確認できたプロセスだけにしてください。近い番号のポートを使っているという理由で、無関係なアプリを終了しないでください。

**Windows：**

```powershell
netstat -ano | findstr :15822
taskkill /PID <pid> /F
```

その後、再起動します。

```bash
cc-switch-tui proxy show
cc-switch-tui
```

</details>

<details>
<summary><b>どのアプリに対応していますか？</b></summary>

<br>

CC-Switch TUI は現在、7 つの AI コーディングアシスタントに対応しています。

- **Claude Code**（`--app claude`、デフォルト）
- **Codex**（`--app codex`）
- **Gemini**（`--app gemini`）
- **OpenCode**（`--app opencode`）
- **Hermes**（`--app hermes`）
- **OpenClaw**（`--app openclaw`）
- **Pi**（`--app pi`）

グローバルの `--app` フラグで、管理するアプリを指定します。

```bash
cc-switch-tui --app codex provider list
```

</details>

<details>
<summary><b>バグ報告や機能リクエストはどこでできますか？</b></summary>

<br>

[GitHub Issues](https://github.com/zydo/cc-switch-tui/issues) に、以下の情報を添えて投稿してください。

- 問題または機能リクエストの詳しい説明
- 再現手順（バグの場合）
- システム情報（OS、バージョン）
- 関連するログやエラーメッセージ

</details>

---

## 🛠️ 開発

### 必要なもの

- **Rust**：1.91.1 以降（[rustup](https://rustup.rs/)）
- **Cargo**：Rust に同梱

### コマンド

```bash
cd src-tauri

cargo run                            # 開発モード
cargo run -- provider list           # 特定のコマンドを実行
cargo build --release                # リリースビルド

cargo fmt                            # コードを整形
cargo clippy                         # 静的解析
cargo test                           # テストを実行
```

### ライブラリのみのビルド

ライブラリとして組み込む場合は、CLI/TUI の依存関係を除外できます。

```toml
cc-switch-tui = { git = "https://github.com/zydo/cc-switch-tui.git", default-features = false }
```

`cli` フィーチャーはデフォルトで有効になっており、`cc-switch-tui` バイナリのビルドに必要です。

### コード構成

```text
src-tauri/src/
├── cli/
│   ├── commands/          # CLI サブコマンド（provider、mcp、prompts、skills、proxy、env など）
│   ├── tui/               # 対話型 TUI モード（ratatui）
│   ├── interactive/       # 対話モードのエントリーポイントと TTY 判定
│   └── ui/                # UI ユーティリティ（テーブル、色）
├── services/              # ビジネスロジック（provider、mcp、prompt、webdav など）
├── database/              # SQLite ストレージ、移行、バックアップ
├── main.rs                # CLI エントリーポイント
└── ...                    # アプリ固有の設定、プロキシ、エラー処理
```

## 🤝 コントリビューション

この独立管理のフォークへのコントリビューションを歓迎します。対話型 TUI とスクリプト向け CLI の両方を対象にしています。

**PR を提出する前に：**

- ✅ フォーマットチェックに合格すること：`cargo fmt --check`
- ✅ 静的解析に合格すること：`cargo clippy`
- ✅ テストに合格すること：`cargo test`
- 💡 まず Issue を作成して議論してください

---

## 📜 ライセンス

- MIT © 原作者：Jason Young
- 上流 CLI フォークのメンテナー：saladday
- CC-Switch TUI フォークへの貢献：zydo
