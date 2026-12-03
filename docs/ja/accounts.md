# アカウント管理と xAI ルーティング

[ドキュメント](../../README_JA.md#ドキュメント) · [プロジェクトのトップ](../../README_JA.md) · [English](../accounts.md)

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

<a id="xai--grok-oauth-routing"></a>

## xAI / Grok OAuth ルーティング

Claude Code と Codex の `xai-oauth` テンプレートにはローカルプロキシが必要です。Grok Build Official はネイティブログインを直接使うことも、プロキシ経由で管理ルートを使うこともできます。

### 既存のログインを再利用する

`grok login` でログイン済みの場合、明示的なアカウントの紐付けがないルートは、利用可能な管理対象 xAI アカウントがなければそのログインを再利用できます。取り込み前にトークンを正常に更新し、アカウントの本人性を検証します。明示的に紐付けたプロバイダーが別のネイティブアカウントへ自動的に切り替わることはありません。ネイティブ認証情報による修復は同一アカウントに限られます。別途 `cc-switch-tui auth xai login` でログインすることもできます。

ネイティブ認証情報の更新では `~/.grok/auth.json` が更新される場合がありますが、同時に変更されたログインは保持されます。プロバイダーの切り替えやルートの無効化で Grok からログアウトすることはありません。`cc-switch-tui auth xai logout` は管理側の xAI アカウントストアのみを消去し、Grok のネイティブログインは残します。後続のルートがそのログインを再び取り込む場合があります。

### ルートを設定する

```bash
cc-switch-tui --app claude provider add --name "xAI Grok" --id xai-claude --template xai-oauth
cc-switch-tui --app claude provider switch xai-claude
cc-switch-tui --app claude proxy enable

cc-switch-tui --app codex provider add --name "xAI Grok" --id xai-codex --template xai-oauth
cc-switch-tui --app codex provider switch xai-codex
cc-switch-tui --app codex proxy enable

cc-switch-tui --app claude provider quota xai-claude
cc-switch-tui --app codex provider quota xai-codex
```

Codex テンプレートは Grok のモデルカタログを公開し、ChatGPT ログインを必要としません。クォータ照会は紐付けたアカウントの週次ウィンドウを返し、5 時間ウィンドウを生成しません。管理対象アカウントがない場合、ネイティブの公式クォータ照会は Grok の認証ファイルを変更せずに読み取れます。

Grok Build Official も管理ルートを利用できます：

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

Grok Official のプロキシプロファイルはバックエンド検索を有効にし、MCP サーバーとユーザーの検索モデル設定を保持します。プロキシはツールの優先順位を強制しません。Grok が Tavily などの設定済みスキルを選ぶ場合もあります。

**Proxy Dashboard** はリクエストの活動を表示します。**Usage** は Responses API の JSON・ストリーミング応答を含む、上流の応答に記録されたトークン数を集計します。欠落した値は推定せず、キャッシュ済みトークンも重複計上しません。サブスクリプションの**クォータ**は別のアカウント単位の制限なので、これらの表示が同時に変化するとは限りません。

### 認証情報とトラブルシューティング

`proxy serve` 単独ではデバッグサーバーを起動するだけで、クライアント設定は変更しません。通常は `proxy enable` を使い、管理セッションがない場合は `proxy serve --takeover claude` / `--takeover codex` を明示的に指定できます。管理対象 OAuth トークンはクライアント設定と分離して非公開で保存されます（0600）。取り込んだネイティブログインは Grok の認証ファイルにも残ります。ワーカーはプロセス間ロックで更新を調整します。プロバイダーの URL や API 形式を編集しても、API リクエストは xAI の公式オリジンに固定されます。

バイナリ更新後は古い TUI セッションを再起動し、管理ルートを無効化してから再度有効化し、ワーカーに更新を読み込ませてください。HTTP 403 `personal-team-blocked:spending-limit` はアカウントの支出制限による拒否で、モデル生成の成功を示しません。再試行前にアカウントの制限とサブスクリプションのクォータを確認してください。

デーモンの制御と対応プラットフォームは[プロキシ管理](proxy.md)をご覧ください。
