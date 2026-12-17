# プロキシ管理

[ドキュメント](../../README.ja.md#ドキュメント) · [プロジェクトのトップ](../../README.ja.md)

[English](../proxy.md) · [简体中文](../zh-CN/proxy.md) · 日本語

このガイドは `main` ブランチに対応しています。最新の公開版に含まれる機能は[リリースノート](https://github.com/zydo/cc-switch-tui/releases/latest)をご確認ください。

対応アプリについて、デーモンが管理するアプリごとのプロキシルートを確認・制御します。

**主な機能：** アプリ単位での有効化・無効化、アプリごとの待受ポート、デーモンが管理するワーカー、現在のルート確認、ダッシュボードのテレメトリ、トークン使用量の集計、デバッグ用のフォアグラウンド実行モード。

ローカルプロキシは、Claude Code、Codex、Gemini、Grok Build、Antigravity API プロバイダーの通信を CC-Switch TUI 経由にできます。OpenAI Responses API と Chat Completions のプロバイダーに対応し、Codex から Anthropic Messages 互換のプロバイダーを使うこともできます。また、対応する構成では DeepSeek、Kimi、Qwen、OpenRouter、xAI、Groq、Mistral などの主要な OpenAI 互換モデルに接続できます。

```bash
cc-switch-tui proxy show                              # Show proxy configuration, routes, and daemon worker status
cc-switch-tui proxy enable                            # Enable the Claude proxy route (default app)
cc-switch-tui --app codex proxy enable                # Enable the Codex proxy route
cc-switch-tui --app gemini proxy disable              # Disable the Gemini proxy route
cc-switch-tui --app grokbuild proxy disable           # Disable the Grok Build proxy route
cc-switch-tui --app claude proxy config --listen-port 15821
cc-switch-tui --app codex proxy config --listen-port 15822
cc-switch-tui proxy serve --takeover claude           # Foreground debug mode; refused while daemon-managed routes are active
```

**待ち受けアドレス。**プロキシは既定で `127.0.0.1` で待ち受けます。受け取ったすべてのリクエストに保存済みの API キーとサインイン済みのサブスクリプションを付け、クライアントにキーを求めないため、`proxy config --listen-address 0.0.0.0`（またはローカル以外のアドレス）にすると、このマシンに到達できるすべての端末がそれらを使えます。サブスクリプションカードのアドレス（`/p/…`）はどの場合もこのマシンにだけ応答します。

**Web ページとループ。**すべてのルートは Web ページからのリクエストを拒否します。`Origin` ヘッダー、または `Sec-Fetch-Site`、`Sec-Fetch-Mode`、`Sec-Fetch-Dest` のいずれかを含むリクエスト、あるいはこのマシンから送られ `Host` ヘッダーがローカル名以外を指すリクエスト（DNS リバインディング）には 403 を返すため、開いているブラウザのタブがキーを使うことはできません。エージェントはこれらのヘッダーを送りません。プロバイダーの URL がプロキシ自身の待ち受けアドレスを指している場合は、ループせずに 400 で拒否します。使用量スクリプトもプロキシのポートにはアクセスできません。

通常の CLI/TUI からのプロキシの有効化・無効化は、デーモンを通じて実行されます。最初のアプリのプロキシルートを有効にするとデーモンが自動起動し、有効な対応アプリ（Claude、Codex、Gemini、Grok Build、Antigravity）ごとに 1 つのワーカーを実行します。有効なプロキシルートがなくなると、自動的に終了します。

> **対応プラットフォーム：** デーモン管理のプロキシは Unix ドメインソケットを使うスーパーバイザーに依存しており、**macOS と Linux でのみ利用可能**です。Windows CLI には `daemon` サブコマンドが含まれず、`proxy enable` は `managed sessions are only supported on unix` を返します。Windows でローカルプロキシを動かすには、スーパーバイザーなしで中継を開始するフォアグラウンドモードを使用してください。
>
> ```bash
> cc-switch-tui proxy serve --takeover claude
> ```
>
> `proxy show` と `proxy config` はすべてのプラットフォームで利用できます。上流の Issue [#294](https://github.com/SaladDay/cc-switch-cli/issues/294) もご覧ください。

OAuth の設定は[アカウント管理と xAI ルーティング](accounts.md)、ポート競合への対処は[トラブルシューティング](troubleshooting.md)をご覧ください。

Antigravity は Google のネイティブサブスクリプションと、設定可能な API プロバイダーに対応します。共有プリセット、直接接続／Proxy の要件、検証状況は [Antigravity API プロバイダー](antigravity-providers.md)をご覧ください。DeepSeek は実サービスで検証済みです。他のベンダー設定は公式プロトコルに基づきますが、それぞれのアカウントでの検証が必要です。
