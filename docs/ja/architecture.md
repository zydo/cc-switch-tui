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

<a id="providers-sign-ins-and-apps"></a>

## プロバイダー、サインイン、アプリ

プロバイダーはモデルを利用するための手段で、使えるすべてのアプリで共有されます。すべてのアプリで共有する部分と、アプリごとの設定の 2 つで構成されます。

**共有する部分：認証情報とエンドポイント。**認証情報は次のどちらかです。

- **サインイン（Sign On）。**サブスクリプションのアカウントです。アプリ自身のログイン（Claude Code、Codex、Grok Build、Antigravity CLI、Gemini CLI）か、cc-switch-tui にサインインしたアカウント（ChatGPT、xAI、GitHub Copilot）です。サインインした各アカウントはそれぞれ独立したプロバイダーで、API キーのプロバイダーがアドレスを表示する位置にアカウント（メールアドレス）を表示します。カードはサインインに合わせて "Claude Code Sign On"、"Codex Sign On"、"Grok Sign On"、"Antigravity CLI Sign On"、"Gemini CLI Sign On"、"GitHub Copilot Sign On" と名付けられます。
- **API キー**と 1〜4 個のエンドポイント（ワイヤーフォーマットごとに 1 つ：OpenAI Chat Completions、OpenAI Responses、Anthropic Messages、Gemini）。

各アプリのフォームにはプロバイダーのすべてのエンドポイントが表示され、1 つを編集するとすべてのアプリに反映されます。

**アプリごと：バインディング。**プロバイダーをアプリに追加すると、そのアプリの設定（モデルとモデルマッピング、コンテキストと圧縮のウィンドウ、推論などのエージェントのオプション）でバインドされます。設定はアプリのデフォルト値で埋められ、編集できます。バインディングには、アプリが使うエンドポイント（自動、または「詳細」で選んだもの）も記録されます。

**プロバイダーが使えるアプリ。**アプリごとに、プロバイダーの結果は次の 3 つのいずれかです（`src-tauri/src/domain/resolve.rs`）。

- **直接**：アプリがプロバイダーのエンドポイントのいずれかを自分で使え、認証情報にプロキシが不要です。
- **ローカルプロキシ経由**：プロキシがアプリのフォーマットをエンドポイントのフォーマットに変換する（`src-tauri/src/proxy/hub/`）か、サブスクリプションのトークンを付けます。
- **使用不可**：その認証情報はこのアプリで使えないか、合うエンドポイントがありません。

1 つのアプリで追加したプロバイダーは、使えるすべてのアプリに提供されます。サインインすると、サブスクリプションが使えるすべてのアプリに、アカウントごとにカードが追加されます。どのサブスクリプションがどのアプリで使えるかは [サードパーティのコーディングエージェントで AI サブスクリプションを使えるか](subscription-compatibility.md) に従います。「Direct use of subscription credentials restricted」または「Personal subscription access ended」の組み合わせ以外はすべて使えます。現在は次のとおりです。

| サインイン | アプリ |
|---|---|
| Claude Code のログイン | Claude Code |
| ChatGPT（Codex） | Codex（自身のログイン、または別のアカウントでのサインイン）、Claude Code、Grok Build、Antigravity CLI、OpenCode、Hermes、OpenClaw、Pi |
| xAI（Grok） | Grok Build（自身のログイン。ほかのアカウントはプロキシ経由）、Claude Code、Codex、Antigravity CLI、OpenCode、Hermes、OpenClaw、Pi |
| Antigravity CLI のログイン | Antigravity CLI |
| GitHub Copilot | Claude Code |

ここでの xAI（Grok）と Grok Build は、`~/.grok` にあるターミナルを指します。Grok Build のデスクトップアプリは旧 Cursor で、このツールの管理対象外です。

Gemini CLI はまだほかのサブスクリプションを使いません。

**複数のアカウント。**ChatGPT と xAI は cc-switch-tui に何個でもアカウントを保存でき、各アカウントは使えるすべてのアプリで独立したカードになります。GitHub Copilot のカードでは、アカウントを 1 つ選びます。アプリ自身のログインはそのアプリの "Sign On" カードです。Codex では、別の ChatGPT アカウントはそのアカウントで Codex にサインインするカードです（`auth.json` に書き込みます）。Grok Build では、別の xAI アカウントはプロキシ経由で使います。Antigravity CLI は複数の Google アカウントを保存し、サインインのカードの中で切り替えます。Claude Code と Gemini CLI は、サインインしている 1 つのアカウントを表示します。

**プロキシが引き継がないアプリ。**OpenCode、Hermes、OpenClaw、Pi は自身の設定ファイルからプロバイダーを読みます。これらのアプリのサブスクリプションのカードには、ローカルプロキシ上のアドレス `http://127.0.0.1:<ポート>/p/<アプリ>/<カード ID>/v1` とプレースホルダーのキーが書かれ、プロキシはそのアドレスにカードのサブスクリプションで応答します。このアドレスはカード用ワーカーのポート（既定 15826）です。これらのアプリのいずれかの設定にサブスクリプションのカードが書かれている間、プロキシデーモンは `127.0.0.1` のこのポートでカードのアドレスに応答するワーカーを動かし、なくなると停止します。どのアプリも引き継ぎません。cc-switch-tui は起動時（TUI または `provider` コマンド）、サブスクリプションのサインイン時、ほかの場所でサインインした後のアプリ切り替え時、カードをアプリの設定に追加したときにこれを開始し、最後のカードが設定から外されたか削除されたとき、またはカードが非表示になった後の次の同じ時点で停止します。以前のバージョンがメインポート（15821）で書いたカードの項目も、同じ時点でこのアドレスに書き換えます。カードのアドレスはこのマシンからの接続にだけ応答します。デーモンのない Windows では、これらのアプリでサブスクリプションを使う間 `cc-switch-tui proxy serve --listen-port 15826` を実行してください。

<a id="format-conversion-and-dialects"></a>

## フォーマット変換とダイアレクト

ローカルプロキシは 4 つのワイヤーフォーマットを扱います：Anthropic Messages、OpenAI Chat Completions、OpenAI Responses、Gemini。すべてのリクエストは同じ固定の経路をたどるため、ルーティングは変換器を探すのではなく経路を計算します：

```
クライアントのダイアレクト → クライアントのフォーマット → IR → 上流のフォーマット → 上流のダイアレクト
Claude Code               → Anthropic                → IR → OpenAI Chat       → DeepSeek
Codex                     → Responses                →      Responses         → xAI      （同じフォーマット：IR を経由しない）
```

- **1 つの中間表現。** IR（`src-tauri/src/proxy/hub/`）は [Open Responses](https://www.openresponses.org/specification) をモデルにしており、標準にフィールドがない内容は型付きのベンダー拡張で表します。ワイヤーフォーマットごとにコーデックが 1 つあり、IR へのデコードと IR からのエンコードを、完全な応答とストリームの両方について行います。クライアントと上流のフォーマットが同じなら IR を経由せず、ダイアレクトも同じならリクエストはそのまま転送されます。
- **ダイアレクト。** ダイアレクトは、ベンダーが標準フォーマット以外に何を受け付けるかを表します：推論の有効化と推論の強さの指定方法、以前の推論内容を送り返すかどうか、プロンプトキャッシュのマーカー、ホスト型ツールの種類、拒否されるフィールド、ストリームでしか応答しないかどうか（`src-tauri/src/domain/dialect.rs`）。エンコーダーはエンコード中にこれらの能力を参照するため、ベンダーに必要な情報が判明する前に失われることはありません。既知のダイアレクトは OpenAI、Codex ログインが使う ChatGPT バックエンド、xAI、GitHub Copilot、DeepSeek、Kimi、GLM、Qwen、MiniMax、MiMo、StepFun、OpenRouter、SiliconFlow、OpenCode Zen、Bedrock です。それ以外は Standard で、フォーマット自体が定義する内容だけを送ります。
- **ダイアレクトの決まり方。** 各エンドポイントが自分のダイアレクトを保存します。ベンダーのプリセットが設定し、プリセットから作られていないエンドポイントはホストから推定します。モデル名からは推測しません。`cc-switch-tui provider dialect <id> [dialect|auto]`、または TUI のプロバイダー一覧の `D` で変更できます（[プロバイダープールとダイアレクト](cli.md#provider-pool-and-dialects)を参照）。
- **推論内容はプロバイダーに結び付く。** 不透明な推論内容（署名付きの thinking、暗号化された reasoning 項目）は生成したプロバイダーに結び付けられ、そのプロバイダーにだけ送り返されます。フェイルオーバーや切り替えの際に、あるベンダーの推論内容が別のベンダーに送られることはありません。
- **使用量。** トークン使用量はアプリごとではなくワイヤーフォーマットごとに読み取り、すべてのクォータ照会は同じ形の結果を返します。

ハブが守るルールと、それを確認するテスト（`src-tauri/tests/ir_cases.rs`、`src-tauri/tests/route_matrix.rs`）は [IR hub 受け入れ一覧](../maintenance/ir-hub-acceptance.md)（英語）にあります。

<a id="the-v0-1-4-redesign"></a>

## v0.1.4 のアーキテクチャ刷新

v0.1.4 では、プロバイダーの保存方法とプロキシの変換方法を作り直しました。v0.1.3 との違い：

| 項目 | v0.1.3 まで | v0.1.4 から |
|---|---|---|
| 保存 | アプリごとにプロバイダーのレコードがあり、同じキーを 3 つのアプリで使うと 3 つのプロバイダーになり、別々に編集する必要があった | 1 つの共有プール（データベーススキーマ v28：`pool_providers`、`pool_endpoints`、`app_bindings`）。プロバイダーは 1 回の編集で済み、使えるすべてのアプリに表示される |
| API キーのプロバイダー | アプリのエントリごとに Base URL とプロトコルが 1 つ | 1 つの認証情報に 1〜4 個のエンドポイント（ワイヤーフォーマットごとに 1 つ、それぞれダイアレクト付き）。アプリ固有の設定（モデル、モデルマッピング、ウィンドウ、推論）はそのアプリのバインディングに保存 |
| フォーマット変換 | フォーマットの組ごとの変換器と、ベンダーごとの特別処理 | Open Responses をモデルにした 1 つの IR ハブ、フォーマットごとに 1 つのコーデック、ベンダーの挙動は宣言されたダイアレクトで表す |
| ベンダーの挙動 | 一部をモデル名から推測 | プリセットまたはエンドポイントのホストから決まり、エンドポイントごとに変更可能 |
| サブスクリプション | アプリごとに OAuth エントリが 1 つあり、その中でアカウントを選ぶ | サインイン済みアカウントごとに Sign On カードが 1 枚あり、利用できる各アプリでそのアカウントを表示 |
| OpenCode、Hermes、OpenClaw、Pi | サブスクリプションは使えない | サブスクリプションカードはローカルのカードアドレスを使い、デーモンが `127.0.0.1:15826` で動かすワーカーが応答 |

**v0.1.3 からのアップグレード。** v0.1.4 は初回起動時に `~/.cc-switch-tui/backups/`（または `$CC_SWITCH_TUI_CONFIG_DIR/backups/`）にデータベースをバックアップします。スキーマ v28 への移行で旧プロバイダーのレコードは削除されます。起動時に各アプリの現在の設定に残っているプロバイダーからプールを再構築し、Sign On カードをサインイン済みのアカウントに対応付けます。旧データベースにだけ保存していたプロバイダーは再登録してください。内容を確認するには、別の設定ディレクトリにアップグレード前の `.db` バックアップのコピーを置き、v0.1.3 などの互換性のある旧バージョンで開いてください。現行版に旧 SQL ダンプをインポートしても旧レコードは削除されます。

**インポートしなくなったもの。** 上流 cc-switch の `ccswitch://` ディープリンクと SQL バックアップ、および旧 v1 形式の `config.json` はインポートされません。`ccswitch-tui://` リンクと本プロジェクト独自のエクスポートを使ってください。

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
  - ディレクトリは `CLAUDE_CONFIG_DIR`、CC-Switch TUI 設定の `claudeConfigDir`、`~/.claude` の順です。
  - MCP ファイルは `claudeConfigDir` が設定されているとき、そのディレクトリの隣の `<ディレクトリ名>.json` です。未設定なら `~/.claude.json` です。`CLAUDE_CONFIG_DIR` は MCP ファイルを移動しません。
- Codex：`~/.codex/auth.json`（認証状態）、`~/.codex/config.toml`（プロバイダー・共通設定・MCP）、`~/.codex/AGENTS.md`（プロンプト）
  - ディレクトリは CC-Switch TUI 設定の `codexConfigDir`、既存ディレクトリを指す `$CODEX_HOME`、それ以外は `$HOME/.codex` の順です。
- Gemini：`~/.gemini/.env`（プロバイダーの環境変数）、`~/.gemini/settings.json`（設定・MCP）、`~/.gemini/GEMINI.md`（プロンプト）
  - ディレクトリは CC-Switch TUI 設定の `geminiConfigDir`、次に `~/.gemini` です。
- Grok Build：`~/.grok/config.toml`（モデルプロファイル、デフォルトモデル、MCP）
  - ディレクトリは CC-Switch TUI 設定の `grokConfigDir`、次に `~/.grok` です。
- Antigravity：`~/.gemini/config/`（MCP、プロンプト、スキル）、`~/.gemini/antigravity-cli/`（ネイティブセッションと設定）。ネイティブ認証情報は Antigravity の OS キーチェーンまたは専用のファイル保存モードに残り、管理アカウントのコピーは CC-Switch TUI の専用ディレクトリに保存されます。これらのパスはホームディレクトリの `~/.gemini` を使い、Gemini の `geminiConfigDir` には従いません。
- OpenCode：`~/.config/opencode/opencode.json`（プロバイダー・MCP・実行時設定）、`~/.config/opencode/AGENTS.md`（プロンプト）
  - ディレクトリは CC-Switch TUI 設定の `opencodeConfigDir`、次に `~/.config/opencode` です。
- Hermes：`<Hermes home>/config.yaml`（プロバイダー・MCP・メモリ設定）、`AGENTS.md`（プロンプト）、`skills/`、`memories/`。ディレクトリは、CC-Switch TUI 設定内の `hermesConfigDir`、空でない `HERMES_HOME`、プラットフォームのデフォルト（macOS/Linux では `~/.hermes`、Windows では `%LOCALAPPDATA%\hermes`）の順に優先します。Hermes と同じ `HERMES_HOME` をエクスポートした環境から CC-Switch TUI を起動してください。
- OpenClaw：`~/.openclaw/openclaw.json`（プロバイダー・環境変数・ツール・エージェントのデフォルト設定）、`~/.openclaw/AGENTS.md`（プロンプト）
  - ディレクトリは CC-Switch TUI 設定の `openclawConfigDir`、次に `~/.openclaw` です。
- Pi：`~/.pi/agent/models.json`（追加型のプロバイダー設定）、`~/.pi/agent/settings.json`（デフォルト設定とセッションの場所。読み取りのみ）、`~/.pi/agent/AGENTS.md`、`SYSTEM.md`、`APPEND_SYSTEM.md`、`prompts/`、`skills/`、`sessions/`
  - エージェントのディレクトリは CC-Switch TUI 設定の `piConfigDir`、`PI_CODING_AGENT_DIR`、`~/.pi/agent` の順です。
  - セッションのディレクトリは `PI_CODING_AGENT_SESSION_DIR` が設定されていればそれを使い、なければ Pi 自身の設定の `sessionDir` です。
