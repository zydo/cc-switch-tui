# プロジェクトの背景

[ドキュメント](../../README.ja.md#ドキュメント) · [プロジェクトのトップ](../../README.ja.md)

[English](../project-background.md) · [简体中文](../zh-CN/project-background.md) · 日本語

**CC-Switch TUI** は [CC-Switch CLI](https://github.com/SaladDay/cc-switch-cli) の **v5.11.4**（`9a2bdf5a`）から分岐した独立管理のフォークです。CC-Switch CLI 自体は、元の [CC-Switch](https://github.com/farion1231/cc-switch) デスクトップ版から派生しています。本プロジェクトは、どちらの上流プロジェクトの公式リリースでもありません。

<a id="why-the-name-changed-from-cli-to-tui"></a>

## CLI から TUI に名前を変更した理由

上流には、すでに全画面の対話型 TUI とスクリプトで使える CLI サブコマンドの両方があります。**今回の改名は TUI の新規実装や再実装を意味せず、CLI を削除するものでもありません。** 両方のインターフェースを上流から継承し、引き続き提供します。

`cc-switch-tui` という名前の主な目的は、独立した管理・配布のためにリポジトリ、実行コマンド、パッケージ、設定の名前を分け、上流との名前の衝突を避けることです。上流に TUI がないという意味ではありません。

<a id="independent-installation-and-state"></a>

## インストールと独自データの分離

コマンドは `cc-switch-tui`、独自データの既定の保存先は `~/.cc-switch-tui/` です。変更用の環境変数は `CC_SWITCH_TUI_CONFIG_DIR` のみです。`~/.cc-switch` の自動読み込み・移行や、旧変数 `CC_SWITCH_CONFIG_DIR` へのフォールバックは行いません。daemon の実行リソース、既定のプロキシポート（15821–15824）、既定のリモート同期ルート（`cc-switch-tui-sync`）も分離されています。

**両方の版が同じアシスタントの実設定ファイルを書き換える可能性があります。同じアシスタントに対して、同時に切り替えやプロキシ接管を行わないでください。** 明示的なインポートにもデータ形式の互換性が必要です。保存先の分離は自動移行を意味しません。

ビルド済みバイナリ、インストーラー、Homebrew を利用できます。[リリース](https://github.com/zydo/cc-switch-tui/releases/latest) · [フォークの管理手順](../FORK.md)

これらのガイドは `main` ブランチに対応しています。公開版に含まれる機能はリリースノートをご確認ください。

**変更履歴：** [CC-Switch TUI の変更](../../CHANGELOG.md) · [上流の履歴](https://github.com/SaladDay/cc-switch-cli/blob/v5.11.4/CHANGELOG.md)

<a id="upstream-references"></a>

## 上流の参考資料

- [固定された v5.11.4 の起点](https://github.com/zydo/cc-switch-tui/tree/upstream-base/v5.11.4)
- [元の上流の変更履歴](https://github.com/SaladDay/cc-switch-cli/blob/v5.11.4/CHANGELOG.md)
- [引き継いだ技術資料](../maintenance/README.md)
- [過去の TUI ユーザビリティ計画](../tui-usability-roadmap.md)
- [過去の TUI パフォーマンス調査](../tui-blocking-performance-risks.md)

過去の上流リリースノートとコピーされた変更履歴は、本プロジェクトの main ブランチには保持していません。
固定のアーカイブブランチに元の記録と著作者情報を保存しています。
技術資料が自動的に本プロジェクトの計画になるわけではありません。過去の計画を採用する前に、現在のソースとプロジェクト指示を確認してください。
