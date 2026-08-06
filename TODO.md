# s-siki / chiba-lisp — 状況メモ

最終更新: 2026-08-07

セッションをまたいで再開できるよう、進捗・todo・懸念を記録する生きたドキュメント。
概要・構成・コマンド・設計ルールは [CLAUDE.md](CLAUDE.md) を参照（重複を避けるためここには書かない）。

## 達成済み

- **reader**: `:keyword`、`nil`≡`()`≡偽、シンボル / 数値(int・float) / 文字列(エスケープ) / リスト / dotted pair、`;` 行コメント。
- **数値基数**: `0x`/`0b`/`0o`（C 風）と `#x`/`#b`/`#o`/`#nr`（Common Lisp 風、例 `#16rFF`）。値は `Int` 格納・出力は 10 進。
- **Scheme 固有構文の拒否**: `#t` `#f` `#nil` はパースエラーになる。`#(`（ベクタ）`#\`（文字）は ANSI Common Lisp の標準構文なので受理する。
- **printer**: Common Lisp 風出力。read の後に print し、その結果を再び read する往復一致を確認。
- **エラーも S式**: `(:error :span (開始 終了) :found "文字" :expected ("候補" ...))`。EOF は `:found nil`。複数はタグなしで `((:error ...) (:error ...) ...)`。
- **REPL**: `cbcl`。プロンプト `cbcl> `、`(quit)` / EOF で終了。read → bridge → eval → print。
- **eval（評価器）**: `chiba-lisp-core`（値・ヒープ・GC・シンボル・パッケージ・環境・制御の型）＋ `chiba-lisp`（特殊形式・組み込み関数・橋渡し）の2層構成。arena + シャドースタックによる GC 根管理（mark 段階まで。sweep は未実装）。特殊形式 `quote` `if` `progn` `setq` `function` `let` `let*` `block` `return-from` `tagbody` `go` `catch` `throw` `unwind-protect` と、演算子位置の `(lambda ...)` 即時呼び出しに対応。非局所脱出は `Vm::exits` で動的な有効性を判定する（block/tagbody を抜けた後にクロージャ越しに参照すると control-error）。`defun` で名前付き関数（再帰も可）、`defmacro` でマクロを定義できる（引数を評価せず展開結果を呼び出し元の環境で評価し直す）。組み込み: `+ - * / < > <= >= =`、`car cdr cons list eq not null atom consp symbolp funcall`。`(defun fact (n) (if (< n 2) 1 (* n (fact (- n 1)))))` → `(fact 10)` が `3628800`、`(defmacro my-unless (test then) (list 'if test nil then))` のようなマクロも書ける。
- **逆引用符**: chiba-s-siki の `Sexp::Backquote`/`Comma`/`CommaAt` を bridge.rs で `cons`/`append`/`quote` の呼び出し列に展開し、評価器で使えるようにした。`` `(if ,test nil ,then) `` のように defmacro の本体を書ける。`,@` の展開には組み込み関数 `append`（2引数版のみ）を追加した。ネストしたバッククォート（二重の `` ` ``）は深さの区別が未実装のためエラーにする。
- **テスト**: `cargo test --workspace` で 177 件（chiba-s-siki 50・chiba-lisp-core 67・chiba-lisp 60）。`cargo test --workspace --features chiba-lisp-core/gc-stress` でも全件確認。
- **配布**: chiba-s-siki を crates.io に公開済み（v0.3.0）。https://crates.io/crates/chiba-s-siki

## やるべきこと（優先順位・要相談）

1. **関数の局所束縛とラムダリスト全体**: `flet` `labels` `macrolet` `symbol-macrolet`、`&optional` `&rest` `&key`。ここまでで PAIP の25個の特殊形式が揃う。
2. **多値**: `multiple-value-call` `multiple-value-prog1`、`progv` `locally` `the` `eval-when` `load-time-value`。
3. **GC の sweep**: 今は mark のみで何も解放しない。
4. **コンディションシステム**: `handler-bind` `handler-case` `restart-case` など。今のエラーは `(:kind detail)` 相当の軽量な値のみ。
5. **エラーの可読性**: reader の `:expected` の二重クォート除去、`:line :col` 化、分かりやすい文言。
6. **ツール**: ファイル実行（`.lisp` を読む。`chiba_s_siki::read_all` は既にある）、REPL 改善（履歴・複数行入力）。

## 懸念・注意

- ネストしたバッククォート（`` ``x``` のような二重の逆引用符）は、内側の `,`/`,@` がどちらのバッククォートに属するかを深さで区別する必要があり未対応（エラーになる）。
- `:expected` が `"'x'"` と二重クォートで出る（chumsky の `RichPattern` 表示のまま）。意味は正しいが読みにくい。
- chumsky のエラー文言が素っ気ない／英語。
- 複数エラー（タグなしリスト）の経路は未テスト。
- GC は mark のみ（sweep 未実装）なので、実際にはメモリが解放されない。
- `(lambda ...)` を演算子位置に直接書いたときの評価と `defun`/`defmacro` は、本来どちらもマクロ展開（`(lambda ...) ≡ (function (lambda ...))`、`defun`/`defmacro` 自身もマクロ）だが、`chiba-lisp-core::eval` に暫定的な特別扱いとして直書きしてある。`defmacro` は使えるようになったので、いずれ LAMBDA/DEFUN/DEFMACRO をこの機構で書き直して直書きを消せる（今回はやっていない。派生作業として備忘に留める）。
- `target/` と `_DELETE/` は `.gitignore` 済み。画像類は保全のため commit に含む。
