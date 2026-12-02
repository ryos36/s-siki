# 変更履歴（chiba-lisp）

この crate（実行ファイル `cbcl`）の、公開した版ごとの変更点。0.2.0 より前の版の変更点は、この一覧に無い。

## 0.2.0

### 互換性の無い変更（表示と評価の挙動）

- **シンボルの表示**: 読み直すと同じシンボルに戻る形で表示する。小文字を含む名前などは `|foo|` のように `|...|` で囲む（0.1.0 は `foo`）。関数の名前も同じ（`#<FUNCTION |foo|>`）。
- **シンボルの表示（そのほか）**: uninterned シンボルを `#:FOO` と表示する。`COMMON-LISP-USER` から見えないシンボルには、パッケージ修飾を付けて表示する（`COMMON-LISP::ZZZ`）。
- **reader のエラー**: `(:ERROR :KIND ...)` と大文字で表示する（0.1.0 は `(:error ...)`）。エラーの種類を `:kind` で示し、種類ごとに持つ項目が違う（説明書の第 14 章）。
- **NIL の読み方**: `|NIL|` を NIL として読む。
- **文字の表示**: NUL 文字を `#\Nul` と表示する（0.1.0 は名前を付けずに文字そのものを出す）。
- **数の読み方**: 64 ビットに収まらない整数は reader のエラー `:integer-too-large` に、倍精度に収まらない浮動小数は `:float-too-large` にする。指数の記号 `s`、`f`、`d`、`l` を、`e` と同じく倍精度として読む。
- **`defun`、`defmacro`、`handler-bind`、`handler-case`**: COMMON-LISP のシンボルと一致したときだけ動く。keyword（`(:defun ...)`）や uninterned シンボル（`(#:defun ...)`）で書くと、どれも `UNDEFINED-FUNCTION` になる（0.1.0 は名前だけを比べていたので動いた）。

### Rust から使うときの変更

- chiba-s-siki 0.5 と chiba-lisp-core 0.0.2 に依存するようになった。
- `operators` モジュールを足した（`defun`、`defmacro`、`handler_bind`、`handler_case` の実装。`runtime::boot` が登録する）。
- `bridge::sexp_to_value` は、逆引用符を展開する関数を chiba-lisp-core の `sexp_to_value_with` に渡す形になった（関数の型は変わらない）。
