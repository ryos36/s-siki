# s-siki / chiba-lisp — 状況メモ

最終更新: 2026-06-03

セッションをまたいで再開できるよう、現状と todo を記録する生きたドキュメント。

## これは何

Rust で作る Common Lisp 風の small lisp。S式ライブラリ＋ lisp 本体の 2 crate 構成。

## アーキテクチャ

```
s-siki/
├── chiba-s-siki/   S式ライブラリ (lib crate, import 名 chiba_s_siki)
│   └── src/
│       ├── ast.rs      Sexp 型（Nil/Symbol/Keyword/Int/Float/Str/List/Dotted）
│       ├── reader.rs   文字列 → Sexp（chumsky パーサ）
│       ├── printer.rs  Sexp → 文字列（CL 風）
│       └── lib.rs      公開 API read/print ＋ エラーの S式化
├── chiba-lisp/     lisp 本体 (bin, 実行ファイル名 cbcl)。chiba-s-siki に path 依存。今は REPL
│   └── src/main.rs
├── lexpr-viewer/   ライブラリ選定の比較プロトタイプ（参考保存）
├── winnow-viewer/  同上
└── _DELETE/        不要物（git 管理外）
```

- 採用ライブラリ: **chumsky 0.13**。決め手は「エラーの expected 集合を自動収集」できる点で、構造化 S式エラーに向くため。lexpr は `#` リーダーがハードコードで Scheme 拒否ができず脱落。winnow は軽いが expected が手動注釈のみ。
- crate のつなぎ: 未公開ローカルなので path 依存（`chiba-s-siki = { path = "../chiba-s-siki" }`）。

## 達成済み

- **reader**: `:keyword`、`nil`≡`()`≡偽、シンボル / 数値(int・float) / 文字列(エスケープ) / リスト / dotted pair、`;` 行コメント。
- **数値基数**: `0x` `0b`（C 風）と `#x`（CL 風）。値は `Int` 格納・出力は 10 進。
- **Scheme 固有構文の拒否**: `#t` `#f` `#nil` `#b` `#o` `#(` `#\` → パースエラー。
- **printer**: CL 風出力。read→print→read の往復一致を確認。
- **エラーも S式**: `(error :span (開始 終了) :found "文字" :expected ("候補" ...))`。EOF は `:found nil`。複数は `(errors ...)`。
- **REPL**: `cbcl`。プロンプト `cbcl> `、`(quit)` / EOF で終了。
- **テスト**: chiba-s-siki に `cargo test` で 22 件（OK 系・NG 系=Scheme 拒否・往復・エラー構造）。

## やるべきこと（優先順位・要相談）

1. **eval（評価器）＝本丸**。`(+ 1 2)`→`3`、特殊形式（quote / if / define / lambda / let …）、環境、組み込み関数。`Sexp` に関数・組み込みのバリアント追加が要る。これを入れて初めて「lisp」になる。
2. **CL `#` 基数の続き**: `#b` `#o`、一般形 `#nr`（例 `#16rFF`）。reader に分岐追加。テストの「`#b`/`#o` は拒否」を「受理」へ反転する。
3. **エラーの可読性**: `:expected` の二重クォート除去、`:line :col` 化、分かりやすい文言。
4. **ツール**: ファイル実行（`.lisp` を読む）、REPL 改善（履歴・複数行入力）。
5. **配布**: 公開すれば path 依存 → version 依存に切替可能。今は不要。

## 懸念・注意

- `:expected` が `"'x'"` と二重クォートで出る（chumsky の `RichPattern` 表示のまま）。意味は正しいが読みにくい。
- chumsky のエラー文言が素っ気ない／英語。
- `#b` `#o` `#nr` 未対応。テストが現状「拒否」を期待しているので、実装時にテスト更新が必要。
- `(errors ...)`（複数エラーまとめ）の経路は未テスト。
- eval 未実装。まだ「lisp」ではなく reader/printer ＋ REPL の段階。
- workspace 化していない（独立 crate ＋ path 依存）。crate が増えたら検討。
- `target/` と `_DELETE/` は `.gitignore` 済み。画像類は保全のため commit に含む。
