# Antigravity API プロバイダー

[ドキュメント](../../README.ja.md#ドキュメント) · [プロジェクトのトップ](../../README.ja.md)

[English](../antigravity-providers.md) · [简体中文](../zh-CN/antigravity-providers.md) · 日本語

このガイドでは Antigravity CLI の API プロバイダー設定を説明します。Google のネイティブサブスクリプションアカウントと Gemini／Claude モデルのクォータは[アカウント管理](accounts.md#antigravity-official-accounts)をご覧ください。


Antigravity はローカルプロキシ経由で管理対象の Codex と xAI サブスクリプションも利用できます。[アカウント管理](accounts.md)を参照してください。Chat リクエスト、ツール呼び出し、ストリーミング応答を変換します。Responses または Anthropic API だけを提供するプロバイダーも、同じようにプロキシ経由で使います（カードに **Needs Proxy** と表示）。この接続に対するプロバイダー許可は未確認です。[サブスクリプション互換性](subscription-compatibility.md)を参照してください。

## プロバイダーを選ぶ

Antigravity アプリで DeepSeek、Zhipu GLM、Zhipu GLM en（Z.ai）、Kimi、Qwen、または Custom を選んで追加します。ベンダープリセットは共有のプロバイダー定義を再利用します。API キーを入力し、そのアカウントで利用可能なモデルを選びます。Qwen のプリセットは国際エンドポイントを使用します。必要に応じてコンソールに表示されるリージョン／ワークスペースの URL に変更してください。

| 上流の形式 | agy の接続方式 | プロキシの要件 |
| --- | --- | --- |
| OpenAI Chat Completions（`openai`） | ネイティブ OpenAI ゲートウェイ | オリジンのみ、または `/v1` で終わるベース URL は直接接続可能。それ以外は Proxy が必要 |
| Anthropic Messages（`anthropic`） | ネイティブ OpenAI ゲートウェイを CC-Switch TUI が変換 | 常に Proxy が必要 |
| Gemini API（`genai`） | ネイティブ Gemini ゲートウェイ | 直接接続またはプロキシでの透過転送 |

完全な `/chat/completions` や `/messages` のリクエスト URL ではなく、**API ベース URL** を入力してください。OpenAI はベース URL に相対パスを追加し、Anthropic は `/v1/messages` を使用します（末尾の既存の `/v1` は維持）。GLM の `/api/coding/paas/v4` などに余分な `/v1` を追加しません。

ルーティングが必要なプロバイダーには **Needs Proxy** が表示されます。テンプレート選択・フィールド編集・新規カード保存では有効化の確認は出ません。プロバイダーを明示的に選択したときに、必要に応じて Proxy の有効化を確認します。ラベル、案内、エラーは保存された英語／簡体字中国語設定に従います。

## CLI の例

```bash
cc-switch-tui --app agy provider add --template deepseek --name DeepSeek --id deepseek --api-key "$DEEPSEEK_API_KEY"
cc-switch-tui --app agy provider switch deepseek
agy
```

その他のベンダーテンプレートは `glm`、`glm-en`、`kimi`、`qwen` です。GLM のプリセットは既存の Anthropic エンドポイント設定を再利用するため、Proxy が必要です。

```bash
cc-switch-tui --app agy provider add --name "Custom Messages" --id custom-messages --base-url https://api.example.com/anthropic --api-key "$PROVIDER_API_KEY" --model your-model --api-format anthropic
cc-switch-tui --app agy provider switch custom-messages
cc-switch-tui --app agy proxy enable
agy
```

カスタム OpenAI 互換プロバイダーでは `--api-format openai` と Chat Completions API のベース URL を指定します。モデルの取得にはそのプロバイダーの認証情報と上流 API を使い、Google のネイティブアカウントは使用しません。モデル一覧 API がないサービスでは、モデル ID を手動で入力できます。

## ルーティングの動作と制限

- Anthropic ルートはシステム指示、テキスト／画像、関数ツール、ツール結果、JSON 応答、ストリーミングのテキスト／ツール呼び出し差分を変換します。上流にはローカルプロキシ用の認証情報ではなく、プロバイダーの API キーを送信します。
- OpenAI と Anthropic の候補は agy のネイティブ Chat 形式を共有し、同じフェイルオーバーキューで使用できます。Gemini 形式は別の通信形式です。Google 公式アカウントとカスタム CA 設定はプロキシのフェイルオーバー対象外です。
- 要求されたモデルが候補のモデル一覧にあれば維持し、なければ候補の既定モデルを使用します。フェイルオーバー有効化前に各候補のモデルと既定値を設定してください。
- agy の起動前にモデルを設定し、ライブ設定の変更後はネイティブクライアントを再起動してください。ゲートウェイ有効時は Google のネイティブサブスクリプションのクォータを照会できません。管理対象 Codex/xAI プロバイダーでは紐づくアカウントのクォータを照会できます。ネイティブセッションの Usage はクォータとは別です。
- 管理対象 Proxy は macOS/Linux に対応します。Windows では前景の `proxy serve --takeover agy` を使えます。[プロキシ管理](proxy.md)を参照してください。
- エンドポイントは追加時の形式を保ちます。Responses 専用のエンドポイントはプロキシ経由で使い、Chat Completions の URL として agy に書き込むことはありません。ベンダー名から形式を推測したり、任意の API を互換のコーディングモデルに変換したりする機能ではありません。サービス固有の思考パラメーター、モデルの提供状況、ツール対応は上流に依存します。

## 互換性の検証

実際の agy と DeepSeek で、直接 OpenAI、プロキシ経由 OpenAI、プロキシ経由 Anthropic の会話とツール実行を検証しました。隔離テストは形式変換、分割ストリーム、認証情報の分離、フェイルオーバーを対象にしています。GLM、Kimi、Qwen の設定は公式 API 文書に基づきますが、これらのサービスの実アカウントでの検証は未実施です。

公式資料：[DeepSeek Anthropic 互換](https://api-docs.deepseek.com/guides/anthropic_api)、[GLM コーディング用エンドポイント](https://docs.z.ai/devpack/quick-start)、[Kimi のプロトコル互換性](https://platform.moonshot.ai/docs/api)、[Qwen OpenAI 互換](https://www.alibabacloud.com/help/en/model-studio/compatibility-of-openai-with-dashscope)。

## API 残高の照会

DeepSeek API プロバイダーは Claude Code／Codex と同じ **Balance** 照会を使い、Google サブスクリプションのクォータとは別です。新規 API プロバイダーの Usage Query は、有効化するまで無効です。プロバイダー編集で **Usage Query** を開き、**Balance** を選んで有効化・保存し、プロバイダー行で `r` を押します。そのカードに保存された API キーで DeepSeek の残高 API を照会します。他のサービスには対応する残高／プラン照会またはカスタムスクリプトが必要です。OpenAI／Anthropic の推論 API 互換性だけではクォータ API は提供されません。

```bash
cc-switch-tui --app agy provider usage-query set deepseek --template balance --enabled
cc-switch-tui --app agy provider quota deepseek
```
