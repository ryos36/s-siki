# s-siki / chiba-lisp — 状況メモ

最終更新: 2026-07-31

セッションをまたいで再開できるよう、進捗・todo・懸念を記録する生きたドキュメント。
概要・構成・コマンド・設計ルールは [CLAUDE.md](CLAUDE.md) を参照（重複を避けるためここには書かない）。

## 達成済み

- **reader**: `:keyword`、`nil`≡`()`≡偽、シンボル / 数値(int・float) / 文字列(エスケープ) / リスト / dotted pair、`;` 行コメント。
- **数値基数**: `0x`/`0b`/`0o`（C 風）と `#x`/`#b`/`#o`/`#nr`（Common Lisp 風、例 `#16rFF`）。値は `Int` 格納・出力は 10 進。
- **Scheme 固有構文の拒否**: `#t` `#f` `#nil` はパースエラーになる。`#(`（ベクタ）`#\`（文字）は ANSI Common Lisp の標準構文なので受理する。
- **printer**: Common Lisp 風出力。read の後に print し、その結果を再び read する往復一致を確認。
- **エラーも S式**: `(:error :span (開始 終了) :found "文字" :expected ("候補" ...))`。EOF は `:found nil`。複数はタグなしで `((:error ...) (:error ...) ...)`。
- **REPL**: `cbcl`。プロンプト `cbcl> `、`(quit)` / EOF で終了。
- **テスト**: `cargo test --workspace` で 102 件（chiba-s-siki 50・chiba-lisp-core 47・chiba-lisp 5）。
- **配布**: chiba-s-siki を crates.io に公開済み（v0.3.0）。https://crates.io/crates/chiba-s-siki

## やるべきこと（優先順位・要相談）

1. **eval（評価器）**。`(+ 1 2)` を `3` に評価する、特殊形式（quote / if / define / lambda / let …）、環境、組み込み関数。`Sexp` に関数・組み込みのバリアント追加が要る。これを入れて初めて「lisp」になる。最優先。
2. **エラーの可読性**: `:expected` の二重クォート除去、`:line :col` 化、分かりやすい文言。
3. **ツール**: ファイル実行（`.lisp` を読む）、REPL 改善（履歴・複数行入力）。
4. **chiba-lisp のlib化**: 今は bin 専用（`src/main.rs` のみ）。eval・環境などを `src/lib.rs` に公開APIとして出せば、他プロジェクトから lisp インタプリタとして組み込める。いずれ、今は不要。

## 懸念・注意

- `:expected` が `"'x'"` と二重クォートで出る（chumsky の `RichPattern` 表示のまま）。意味は正しいが読みにくい。
- chumsky のエラー文言が素っ気ない／英語。
- 複数エラー（タグなしリスト）の経路は未テスト。
- eval 未実装。まだ「lisp」ではなく reader/printer ＋ REPL の段階。
- workspace 化していない（独立 crate ＋ path 依存）。crate が増えたら検討。
- `target/` と `_DELETE/` は `.gitignore` 済み。画像類は保全のため commit に含む。
