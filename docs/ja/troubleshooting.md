# トラブルシューティングと FAQ

[ドキュメント](../../README.ja.md#ドキュメント) · [プロジェクトのトップ](../../README.ja.md)

[English](../troubleshooting.md) · [简体中文](../zh-CN/troubleshooting.md) · 日本語

このガイドは `main` ブランチに対応しています。最新の公開版に含まれる機能は[リリースノート](https://github.com/zydo/cc-switch-tui/releases/latest)をご確認ください。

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
     # Find and delete the line with the environment variable
     nano ~/.zshrc
     # Or use your preferred text editor: vim, code, etc.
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
# See which process owns the port. Replace 15822 with your proxy port.
lsof -nP -iTCP:15822 -sTCP:LISTEN

# List cc-switch-tui processes and identify the daemon / proxy worker.
ps -axo pid,ppid,stat,command | grep '[c]c-switch'

# If the daemon is reachable, stop it cleanly first.
cc-switch-tui daemon stop

# If the daemon is not reachable but the port is still occupied, terminate the matching PIDs.
kill <worker-pid> <daemon-pid>

# If they still do not exit, force terminate them.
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

CC-Switch TUI は現在、9 つの AI コーディングアシスタントに対応しています。

- **Claude Code**（`--app claude`、デフォルト）
- **Codex**（`--app codex`）
- **Antigravity** (`--app agy`)
- **Gemini**（`--app gemini`）
- **Grok Build**（`--app grokbuild`）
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

### Antigravity

Antigravity ではネイティブ `agy` CLI をインストールし、`auth agy login` でログインするか、`auth agy import-current` で既存のログインを明示的に取り込みます。アカウントの切り替え後はネイティブクライアントを再起動してください。公式クォータにはネイティブログインが必要で、**使用済み**割合を表示します。agy `/usage` は残りの割合を表示します。プロバイダー行で `r` を押すと更新できます。バックグラウンド照会でアカウントは切り替わりません。[アカウントとクォータ](accounts.md#antigravity-official-accounts)を参照してください。
