# AI サブスクリプションを使えるサードパーティー製コーディングエージェントは？

[ドキュメント](../../README.ja.md#ドキュメント) · [プロジェクトのトップ](../../README.ja.md)

[English](../subscription-compatibility.md) · [简体中文](../zh-CN/subscription-compatibility.md) · 日本語

調査日：2026 年 12 月 14 日。

4 種類のサブスクリプションについて、9 つのコーディングエージェントでの対応状況、利用条件、未確認の組み合わせをまとめています。

## 1. 対応表

列はサブスクリプション、行はエージェントです。比較のため、提供元自身のクライアントも含めています。認証情報を直接使う方法と、提供元が認めた接続を対象にしています。

- 🟢 提供元が明示的に対応。リンク先の条件に従って接続します。
- 🟡 クライアント側は対応。提供元の許可は十分に確認できていません。
- ⚪ 明示的な許可は未確認です。
- 🔴 サブスクリプション認証情報の直接利用は制限されています。
- ⏹ 個人向けサブスクリプションの接続は終了しています。

| Agent | Claude 個人サブスクリプション | OpenAI ChatGPT / Codex | Google AI Pro / Ultra | The X Subscription と継続中の旧 Grok プラン |
|---|---|---|---|---|
| Claude Code | [🟢 ネイティブ](https://code.claude.com/docs/en/legal-and-compliance) | ⚪ 未確認 | [🔴 直接連携は制限](https://antigravity.google/terms) | ⚪ 未確認 |
| Codex CLI | [🔴 直接連携は制限](https://code.claude.com/docs/en/legal-and-compliance) | [🟢 ネイティブ](https://learn.chatgpt.com/codex/auth.md) | [🔴 直接連携は制限](https://antigravity.google/terms) | ⚪ 未確認 |
| Antigravity CLI | [🔴 直接連携は制限](https://code.claude.com/docs/en/legal-and-compliance) | ⚪ 未確認 | [🟢 ネイティブ](https://antigravity.google/docs/install?tab=cli) | ⚪ 未確認 |
| Grok Build | [🔴 直接連携は制限](https://code.claude.com/docs/en/legal-and-compliance) | ⚪ 未確認 | [🔴 直接連携は制限](https://antigravity.google/terms) | [🟢 ネイティブ](https://grok.com/news/grok-build-cli) |
| OpenCode | [🔴 直接 OAuth は制限¹](https://code.claude.com/docs/en/legal-and-compliance) | [🟢 掲載 OSS 連携](https://learn.chatgpt.com/docs/sign-in-with-chatgpt) | [🔴 直接連携は制限](https://antigravity.google/terms) | [🟢 提供元が明記](https://grok.com/news/grok-opencode) |
| Hermes Agent | [🔴 直接 OAuth は制限¹](https://code.claude.com/docs/en/legal-and-compliance) | [🟢 プラン枠利用アプリ](https://learn.chatgpt.com/docs/sign-in-with-chatgpt) | [🔴 直接連携は制限](https://antigravity.google/terms) | [🟢 提供元が明記](https://grok.com/news/grok-hermes) |
| OpenClaw | [🔴 直接 OAuth は制限¹](https://code.claude.com/docs/en/legal-and-compliance) | [🟢 掲載 OSS 連携](https://learn.chatgpt.com/docs/sign-in-with-chatgpt) | [🔴 直接連携は制限](https://antigravity.google/terms) | [🟢 提供元が明記](https://grok.com/news/grok-openclaw) |
| Pi | [🔴 直接連携は制限](https://code.claude.com/docs/en/legal-and-compliance) | [🟢 掲載 OSS 連携](https://learn.chatgpt.com/docs/sign-in-with-chatgpt) | [🔴 直接連携は制限](https://antigravity.google/terms) | [🟡 クライアント文書のみ](https://docs.pi.dev/latest/subscriptions#supergrok-or-x-premium) |
| Gemini CLI | [🔴 直接連携は制限](https://code.claude.com/docs/en/legal-and-compliance) | ⚪ 未確認 | [⏹ 個人向けサービス終了](https://developers.google.com/gemini-code-assist/docs/deprecations/code-assist-individuals) | ⚪ 未確認 |

¹ OpenCode、Hermes Agent、OpenClaw には公式 Claude Code を呼び出す方法もあります。以下で説明します。

## 2. 確認しておきたい接続条件

### Claude

ログイン済みの公式 Claude Code、Agent SDK、`claude -p` はサブスクリプション枠を使用できます。以前発表された SDK の課金変更は一時停止されています。[課金の説明](https://support.claude.com/en/articles/15036540-use-the-claude-agent-sdk-with-your-claude-plan)

Anthropic は、第三者による独自の Claude.ai ログイン提供、認証情報の収集・中継、その情報によるモデルへのリクエストを制限しています。ユーザーは未改変の公式 Claude Code にログインできます。第三者がホストする場合は認証方法を残し、ユーザーが認証情報を用意し、Anthropic がユーザーへ直接課金する必要があります。[規約](https://code.claude.com/docs/en/legal-and-compliance)

| クライアント | 公式 Claude Code の呼び出し方 |
|---|---|
| OpenCode | `Claude Agent` がローカルの Claude Code を呼び出します。[文書](https://opencode.ai/docs/claude-agent) |
| Hermes Agent | 実験的な DirectSDK プラグインが公式 Claude Code を呼び出します。任意のローカル中継や `upstream_url` 設定は別途確認が必要です。[文書](https://hermes-agent.nousresearch.com/marketplace/claude-subscription-directsdk) |
| OpenClaw | `claude-cli` ランタイムがローカルの Claude Code を呼び出します。保存済みトークンを使う方式は別に確認します。[文書](https://docs.openclaw.ai/gateway/cli-backends) |

これらはクライアント側の文書で確認した実装です。各実装に対する Anthropic の個別承認は未確認です。

### OpenAI

OpenAI の公式ディレクトリでは、Hermes Agent は ChatGPT プラン枠を使うアプリ、OpenCode・OpenClaw・Pi はオープンソース連携に分類されています。[公式ディレクトリ](https://learn.chatgpt.com/docs/sign-in-with-chatgpt)

SIWC（Sign in with ChatGPT）の主な条件は次のとおりです。

- アプリ自身の識別情報と対応する認可手順を使い、トークンはユーザーがローカルで管理する。
- そのユーザーのために利用し、共有・転売やアカウント切り替えによる制限回避をしない。
- 他のツールや無関係なリクエスト向けの汎用 API にしない。接続するアプリを増やしても総利用枠は増えない。

対象プランと Business の管理者承認については、[規約](https://openai.com/policies/sign-in-with-chatgpt-terms/)と[接続ガイド](https://developers.openai.com/siwc/token-sharing-open-source)を参照してください。

### Google

Gemini CLI の無料個人枠と Google AI Pro／Ultra の接続は、2026 年 6 月 18 日に終了しました。企業向け Code Assist と API 利用は別です。[終了のお知らせ](https://developers.google.com/gemini-code-assist/docs/deprecations/code-assist-individuals)

Antigravity は、対応するインターフェースから未改変の公式 `agy` に作業を依頼することを認めています。認証情報を取り出して他のエージェントに使わせることや、別のエージェントが処理全体を制御して `agy` をモデル API としてだけ使うことは禁止されています。[規約第 6 条](https://antigravity.google/terms)、[FAQ](https://antigravity.google/docs/faq#can-i-use-third-party-software-such-as-claude-code-openclaw-or-opencode-with-my-antigravity-account)

### Grok

Grok Build は一つの製品ブランドです。このツールの Grok Build の行はターミナル（`grok`、設定は `~/.grok`）です。デスクトップアプリは旧 Cursor で、いまは同じブランドと同じサブスクリプションに属します。このツールが管理するのはターミナルです。[Cursor is now Grok Build](https://grok.com/news/cursor-is-now-grok-build)。[ターミナルの説明](https://docs.grok.com/build/overview)。

新規のセルフサーブ顧客が購入するのは [The X Subscription](https://docs.grok.com/x-subscription/overview) です。Grok、Grok Build、X が一つの請求にまとまります。月額は Free $0、Plus $8、Premium $30、Super $100、Ultra $200 です。年額は[料金ページ](https://docs.grok.com/x-subscription/pricing)にあります。Grok と Grok Build は、Grok モデル向けの週間込み枠を共有します。Grok Bot は Premium、Super、Ultra に含まれ、同じ枠から消費します。Grok Build 内の Claude、GPT、その他のサードパーティーモデルは、最初のリクエストからプリペイド残高で API 定価課金です。このツールの Grok Sign On カードが提供するのは、そのアカウントの Grok モデルです。サードパーティーモデルは Grok Build 自身のモデル選択に残ります。

2026 年 10 月 12 日の発表はまだ Cursor と書いています。現行のサブスクリプション文書は Grok Build と書いています。このページは現行の名称に従います。[発表](https://grok.com/news/x-subscription)。

継続中の SuperGrok、Grok Build（以前 Cursor として販売されていたプラン）、X Premium は、購読者が切り替えるまで続きます。切り替えは任意です。チェックアウト後は取り消せません。サインインだけではプランは変わりません。[切り替える必要があるか](https://docs.grok.com/x-subscription/do-i-have-to-switch)。

Grok は [OpenCode](https://grok.com/news/grok-opencode)、[Hermes Agent](https://grok.com/news/grok-hermes)、[OpenClaw](https://grok.com/news/grok-openclaw) でのサブスクリプション接続を明記しています。これらのページは引き続き SuperGrok と X Premium と書いています。

Pi の文書には SuperGrok／X Premium ログインの説明がありますが、同等の Grok 側の許可は今回見つかりませんでした。[Pi の説明](https://docs.pi.dev/latest/subscriptions#supergrok-or-x-premium)

対象プランは接続方法によって異なります。当初の Grok Build の発表では SuperGrok と X Premium Plus が挙げられています。Claude Code、Codex CLI、Antigravity CLI、Gemini CLI から Grok OAuth プロキシを使う許可は未確認です。[Grok Build の発表](https://grok.com/news/grok-build-cli)
