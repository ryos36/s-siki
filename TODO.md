# s-siki / chiba-lisp — 状況メモ

最終更新: 2026-06-03

セッションをまたいで再開できるよう、進捗・todo・懸念を記録する生きたドキュメント。
概要・構成・コマンド・設計ルールは [CLAUDE.md](CLAUDE.md) を参照（重複を避けるためここには書かない）。

## 達成済み

- **reader**: `:keyword`、`nil`≡`()`≡偽、シンボル / 数値(int・float) / 文字列(エスケープ) / リスト / dotted pair、`;` 行コメント。
- **数値基数**: `0x` `0b`（C 風）と `#x`（Common Lisp 風）。値は `Int` 格納・出力は 10 進。※ C 風 `0o`（8進）は未実装＝中途半端。
- **Scheme 固有構文の拒否**: `#t` `#f` `#nil` `#b` `#o` `#(` `#\` はパースエラーになる。
- **printer**: Common Lisp 風出力。read の後に print し、その結果を再び read する往復一致を確認。
- **エラーも S式**: `(error :span (開始 終了) :found "文字" :expected ("候補" ...))`。EOF は `:found nil`。複数は `(errors ...)`。
- **REPL**: `cbcl`。プロンプト `cbcl> `、`(quit)` / EOF で終了。
- **テスト**: chiba-s-siki に `cargo test` で 22 件（OK 系・NG 系=Scheme 拒否・往復・エラー構造）。

## やるべきこと（優先順位・要相談）

1. **eval（評価器）**。`(+ 1 2)` を `3` に評価する、特殊形式（quote / if / define / lambda / let …）、環境、組み込み関数。`Sexp` に関数・組み込みのバリアント追加が要る。これを入れて初めて「lisp」になる。最優先。
2. **基数リテラルの続き**: C 風 `0o`（8進、未実装）と、Common Lisp 風 `#b` `#o` `#nr`（例 `#16rFF`）。reader に分岐追加（`0x`/`0b`/`#x` と同形）。⚠ Common Lisp の `#b`/`#o` を実装したらテストの「拒否」を「受理」へ反転する。
3. **エラーの可読性**: `:expected` の二重クォート除去、`:line :col` 化、分かりやすい文言。
4. **ツール**: ファイル実行（`.lisp` を読む）、REPL 改善（履歴・複数行入力）。
5. **配布**: 公開すれば path 依存から version 依存に切替可能。今は不要。

## 懸念・注意

- `:expected` が `"'x'"` と二重クォートで出る（chumsky の `RichPattern` 表示のまま）。意味は正しいが読みにくい。
- chumsky のエラー文言が素っ気ない／英語。
- 基数が中途半端: C 風は `0x`/`0b` のみで `0o`（8進）が抜け。Common Lisp 風は `#x` のみで `#b`/`#o`/`#nr` 未対応（これらは現状テストが「拒否」を期待している。実装時に反転が必要）。
- `(errors ...)`（複数エラーまとめ）の経路は未テスト。
- eval 未実装。まだ「lisp」ではなく reader/printer ＋ REPL の段階。
- workspace 化していない（独立 crate ＋ path 依存）。crate が増えたら検討。
- `target/` と `_DELETE/` は `.gitignore` 済み。画像類は保全のため commit に含む。
