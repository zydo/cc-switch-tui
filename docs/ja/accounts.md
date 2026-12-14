# アカウント管理と xAI ルーティング

[ドキュメント](../../README.ja.md#ドキュメント) · [プロジェクトのトップ](../../README.ja.md)

[English](../accounts.md) · [简体中文](../zh-CN/accounts.md) · 日本語

このガイドは `main` ブランチに対応しています。最新の公開版に含まれる機能は[リリースノート](https://github.com/zydo/cc-switch-tui/releases/latest)をご確認ください。

<a id="managed-accounts"></a>

## アカウント管理

ChatGPT/Codex の OAuth アカウントをローカルで管理し、複数のプロバイダープロファイルで再利用できます。ローカルプロキシを通じて、Codex の OAuth アカウントを Claude Code のプロバイダーとして使うこともできます。

**主な機能：** デバイスフローによるログイン、アカウント一覧、デフォルトアカウントの選択、アカウント削除、長期有効なトークンを各プロバイダーにコピーせずに行えるアカウントの紐付け。

```bash
cc-switch-tui auth status                # Show ChatGPT/Codex account status
cc-switch-tui auth login                 # Sign in with ChatGPT/Codex OAuth
cc-switch-tui auth login --account-id <id> # Reauthenticate an existing account, preserving bindings
cc-switch-tui auth list                  # List signed-in accounts
cc-switch-tui auth default <account-id>  # Set the default account
cc-switch-tui auth remove <account-id>   # Remove an account
cc-switch-tui auth logout                # Remove all ChatGPT/Codex auth data
```

プロバイダー指定のない `auth` サブコマンドは ChatGPT/Codex アカウントを管理します（後方互換）。同じ操作はプロバイダーごとにも対称的に用意されています：

```bash
cc-switch-tui auth codex login           # Same as `auth login` (alias: auth openai ...)
cc-switch-tui auth xai login             # Sign in to xAI (Grok) with the device flow
cc-switch-tui auth xai status
cc-switch-tui auth xai logout            # Remove managed xAI auth data
```

同じ ChatGPT ワークスペースのメンバーにも、それぞれ独立したローカルアカウント ID が割り当てられます。旧バージョンで保存された管理対象アカウントは再認証が必要です。`cc-switch-tui auth list` で ID を確認し、`cc-switch-tui auth login --account-id <id>` を実行するか、TUI のアカウントメニューで **Reauthenticate（再認証）** を選択してください。既存のプロバイダーの紐付けを維持するには、元のユーザーとして同じワークスペースにサインインしてください。

<a id="cross-subscription-routing"></a>

## Grok Build や Antigravity で別のサブスクリプションを使う

サブスクリプションのカードは手動で追加しません。サインインすると自動的に表示されます。サインインした各アカウントはそれぞれ独立したカードで、サインインに合わせて名付けられ（**Codex Sign On**、**Grok Sign On**）、ほかのカードが URL を表示する位置にアカウントを表示します。ChatGPT にサインインすると（`cc-switch-tui auth codex login`、または Codex CLI の `codex login`）、Claude Code、Grok Build、Antigravity、OpenCode、Hermes、OpenClaw、Pi にアカウントごとの **Codex Sign On** カードが表示されます。xAI にサインインすると（`cc-switch-tui auth xai login`、または `grok login`）、Claude Code、Codex、Antigravity、OpenCode、Hermes、OpenClaw、Pi にアカウントごとの **Grok Sign On** カードが表示されます。サブスクリプション本来のアプリは自分でサインインします。その **Sign On** カードがアプリ自身のログインです（Codex では Codex Sign On、Grok Build では Grok Sign On）。ほかのアカウントもそこでカードになります。Codex ではそのアカウントで Codex にサインインし、Grok Build ではプロキシ経由で使います。Claude Code と Antigravity のサインインはそれぞれのアプリ専用です。cc-switch-tui にアカウントがまだ保存されていない間は、アプリ自身のログインが既定のアカウントに従う 1 枚のカードとして提供されます。プロキシ経由のカードには **Needs Proxy** が表示され、選択時にプロキシの有効化を確認します。OpenCode、Hermes、OpenClaw、Pi のサブスクリプションのカードにはローカルプロキシ上のアドレスが書かれます。これらのアプリのいずれかの設定にそのカードが書かれている間、プロキシデーモンが専用のワーカー（ポート 15826）でそのアドレスに応答します（[アーキテクチャ](architecture.md#providers-sign-ins-and-apps)）。OpenAI や xAI のモデルを API の従量課金で使う場合は、そのキーでカスタムプロバイダーを追加してください。

```bash
cc-switch-tui auth codex login
cc-switch-tui --app grokbuild provider list   # Codex カードを表示
cc-switch-tui --app agy provider list         # Codex Sign On カード、xAI にサインイン後は Grok Sign On も表示
```

`grok` または `agy` の起動前に、保存したプロバイダーを選択し、そのアプリのプロキシを有効にしてください。トークンは管理アカウントに保存され、クライアント設定にはプレースホルダーだけを書き込みます。アカウントを明示していない Codex ルートは、管理アカウントのデフォルトを使い、管理アカウントがなければ既存の `codex login` を使います。使用枠の照会はそのアカウントに対応します。このルートを選択している間、Grok Build と Antigravity はそのアカウントで見える GPT モデル（Sol、Terra、Luna、Astra など）を個別の選択肢として表示し、アプリ自身のモデルは隠します。Grok Build はさらに、各モデルの最大ウィンドウを超えない範囲で `/context-window` の選択肢を提供します（最大ウィンドウが 500K 以上のモデルは 256K と 500K、最大ウィンドウが 1M に達するモデルは 1M も選択可。より小さいモデルは単一のウィンドウのままです）。アカウントのカタログがまだ無いときは、保存されたテンプレートは GPT-6.2 Sol と 1M コンテキストのままで、カタログが利用できると各モデル自身の最大ウィンドウが既定になります。xAI は Grok 4.7 と 500K です。編集して保存しても、選択中プロファイルのモデル設定は維持されます。Claude Code の Codex テンプレートでは Fable を Astra、Opus/Sonnet を Sol、Haiku を Luna に割り当てます。ローカルルーティングが必要と表示されるすべてのプロバイダーも同じ規則です。選択すると選択内容だけが記録され、そのアプリのプロキシを有効にすると反映されます。既定の管理アカウントの変更やアカウントの削除は、有効中のルートを書き換えません。公開されるモデルとリクエストを新しいアカウントに合わせるには、ルートを再度有効にするかプロキシデーモンを再起動してください。

本ツール経由で ChatGPT/Codex または xAI/Grok のサブスクリプションをルーティングするためのプロバイダー許可は未確認です。[サブスクリプション互換性](subscription-compatibility.md)を参照してください。


<a id="xai--grok-oauth-routing"></a>

## xAI / Grok OAuth ルーティング

`cc-switch-tui auth xai login` と `grok login` が引き続きサインインのコマンドです。アカウントは The X Subscription 上にあることも、継続中の SuperGrok、Grok Build、X Premium 上にあることもあります。このツールはアカウントが報告する利用枠を読み、プランはそのままにします。ここでの Grok Build はターミナル（`grok`、`~/.grok`）です。デスクトップアプリは別の Grok Build の画面です。[サブスクリプション互換性](subscription-compatibility.md)を参照してください。

Claude Code と Codex の Grok Sign On カードにはローカルプロキシが必要です。Grok Build の Grok Sign On はネイティブログインを直接使うことも、プロキシ経由で管理ルートを使うこともできます。

### 既存のログインを再利用する

`grok login` でログイン済みの場合、明示的なアカウントの紐付けがないルートは、利用可能な管理対象 xAI アカウントがなければそのログインを再利用できます。取り込み前にトークンを正常に更新し、アカウントの本人性を検証します。明示的に紐付けたプロバイダーが別のネイティブアカウントへ自動的に切り替わることはありません。ネイティブ認証情報による修復は同一アカウントに限られます。別途 `cc-switch-tui auth xai login` でログインすることもできます。

ネイティブ認証情報の更新では `~/.grok/auth.json` が更新される場合がありますが、同時に変更されたログインは保持されます。プロバイダーの切り替えやルートの無効化で Grok からログアウトすることはありません。`cc-switch-tui auth xai logout` は管理側の xAI アカウントストアのみを消去し、Grok のネイティブログインは残します。後続のルートがそのログインを再び取り込む場合があります。

### ルートを設定する

```bash
cc-switch-tui --app claude provider list            # Grok Sign On カードの ID を確認
cc-switch-tui --app claude provider switch <id>
cc-switch-tui --app claude proxy enable
cc-switch-tui --app claude provider quota <id>
```

Codex でも `--app codex` で同様に使えます。Codex のカードは Grok のモデルカタログを公開し、ChatGPT ログインを必要としません。クォータ照会は紐付けたアカウントの週次ウィンドウを返し、5 時間ウィンドウを生成しません。管理対象アカウントがない場合、ネイティブの公式クォータ照会は Grok の認証ファイルを変更せずに読み取れます。

Grok Build の Grok Sign On も管理ルートを利用できます：

```bash
cc-switch-tui --app grokbuild provider switch grokbuild-official
cc-switch-tui --app grokbuild proxy enable
grok -p "Reply with exactly GROK-OK; do not use tools."
cc-switch-tui --app grokbuild proxy disable
```

このルートを無効にすると、実行時専用の非公開モデルプロファイルが削除され、ネイティブ設定に戻ります。Grok Build が以前の設定をキャッシュしている場合は再起動してください。

### TUI での選択とプロキシ要件

ルーティングが必要なプロバイダーには **Needs Proxy** バッジが表示されます。テンプレートの選択やプロバイダーの保存・編集・複製ではルーティングの確認画面は開きません。ルーティングが必要なプロバイダーの追加・複製はレコードの保存のみで、有効化しません。明示的に選択・起動した時点で、必要に応じてルーティングを確認します。有効なプロバイダーの編集では、ルートが利用可能なら設定の同期を継続します。CLI コマンドもルーティングの案内を出す場合があります。ルートの有効化には `proxy enable` を使います。

### 検索と使用量

Grok Sign On のプロキシプロファイルはバックエンド検索を有効にし、MCP サーバーとユーザーの検索モデル設定を保持します。プロキシはツールの優先順位を強制しません。Grok が Tavily などの設定済みスキルを選ぶ場合もあります。

**Proxy Dashboard** はリクエストの活動を表示します。**Usage** は Responses API の JSON・ストリーミング応答を含む、上流の応答に記録されたトークン数を集計します。欠落した値は推定せず、キャッシュ済みトークンも重複計上しません。サブスクリプションの**クォータ**は別のアカウント単位の制限なので、これらの表示が同時に変化するとは限りません。

### 認証情報とトラブルシューティング

`proxy serve` 単独ではデバッグサーバーを起動するだけで、クライアント設定は変更しません。通常は `proxy enable` を使い、管理セッションがない場合は `proxy serve --takeover claude` / `--takeover codex` を明示的に指定できます。管理対象 OAuth トークンはクライアント設定と分離して非公開で保存されます（0600）。取り込んだネイティブログインは Grok の認証ファイルにも残ります。ワーカーはプロセス間ロックで更新を調整します。プロバイダーの URL や API 形式を編集しても、API リクエストは xAI の公式オリジンに固定されます。

バイナリ更新後は古い TUI セッションを再起動し、管理ルートを無効化してから再度有効化し、ワーカーに更新を読み込ませてください。HTTP 403 `personal-team-blocked:spending-limit` はアカウントの支出制限による拒否で、モデル生成の成功を示しません。再試行前にアカウントの制限とサブスクリプションのクォータを確認してください。

デーモンの制御と対応プラットフォームは[プロキシ管理](proxy.md)をご覧ください。

<a id="antigravity-official-accounts"></a>

## Antigravity の公式アカウント

Antigravity は Google のネイティブサブスクリプションと、設定可能な API プロバイダーに対応します。共有プリセット、直接接続／Proxy の要件、検証状況は [Antigravity API プロバイダー](antigravity-providers.md)をご覧ください。DeepSeek は実サービスで検証済みです。他のベンダー設定は公式プロトコルに基づきますが、それぞれのアカウントでの検証が必要です。

`--app agy` で Antigravity を選択します（別名: `antigravity`、`antigravity-cli`）。Google サブスクリプションのログインには、インストール済みの `agy` CLI のブラウザ認証を使用します。新規ログインの前に CLI をインストールしてください。

```bash
cc-switch-tui auth agy status
cc-switch-tui auth agy login
cc-switch-tui auth agy import-current
cc-switch-tui auth agy list
cc-switch-tui auth agy switch <account-id>
cc-switch-tui auth agy remove <account-id>
cc-switch-tui --app agy
```

既存のネイティブログインは明示的にインポートした場合のみ保存されます。管理アカウントを削除してもネイティブクライアントからはログアウトしません。TUI のアカウント画面では `i` で現在のログインをインポートし、ログイン中は `p` でブラウザのコールバック URL を入力します。

Antigravity のMCP、プロンプト、スキルは `~/.gemini/config/` を使用し、Gemini CLI の `.env` と OAuth 認証情報とは分離されています。管理アカウントは CC-Switch TUI の専用設定ディレクトリに保存されます。

プロバイダーを保存・改名しても Google のネイティブアカウントは切り替わりません。アカウントの紐付けを適用するには、プロバイダーを明示的に有効化してください。切り替え後は既存の Antigravity CLI／デスクトップセッションを再起動します。

中断された有効化は専用の復旧記録を保持します。自動復旧でネイティブ認証情報を上書きすることはありません。アカウントと確定済み設定が一致しない場合、エラーに `auth agy list`、`auth agy switch <account-id>`、`auth agy import-current` による明示的な復旧手順を表示します。アカウントコマンドはアプリのデータベース起動処理に依存しません。その後、目的のプロバイダーを再度有効化してください。

Antigravity の履歴は TUI のセッション画面と既存のセッションコマンドから利用できます。

```bash
cc-switch-tui --app agy sessions list
cc-switch-tui --app agy sessions sync-usage
cc-switch-tui --app agy provider fetch-models agy-official
cc-switch-tui --app agy provider quota agy-official
```

ネイティブのサブスクリプションモデル一覧は `agy models` で取得します。現在のネイティブアカウントの一覧を読み取るだけで、アカウントの切り替えやモデルの選択は行いません。

使用量はネイティブセッションログから取り込みます。デスクトップ／ACP セッションは閲覧でき、削除と CLI 再開は対応する CLI セッションのみ利用できます。上流管理ツール専用の profile ディレクトリは自動スキャンしません。

Antigravity CLI Sign On カードは、使用量スクリプトを設定せずにクォータを照会できます。ネイティブの `agy --print /usage --output-format json` を使い、Gemini と Claude/GPT の共有グループごとに 5 時間・週次の制限を分けて表示します（Gemini Argon の独立した枠が返された場合も別表示）。CLI と TUI は使用済み割合とリセット時刻を表示し、満額でリセット予定のない枠にはカウントダウンを表示しません。明示的なアカウントの紐付けを維持し、非アクティブなアカウントには最後のキャッシュを使い、ネイティブログインを切り替えません。API ゲートウェイの有効時は公式クォータをライブ照会しません。[公式モデルクォータの説明](https://antigravity.google/docs/cli/commands/usage)も参照してください。
