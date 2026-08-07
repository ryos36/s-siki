# 特殊形式・直書きの特別扱い 一覧

cbcl（chiba-lisp）が評価できる「関数ではない構文」の完全な一覧。ここに無いものは特殊形式ではない
（`cond` や `when` のような制御構造は特殊形式ではなく、そもそも存在しない。[13-limitations.md](../manual/13-limitations.md) 参照）。

## 特殊形式 25 個

正本は `chiba-lisp-core/src/special_op.rs` の `SpecialOp`。実装は `chiba-lisp/src/special.rs`。

| 名前 | 説明書での解説 |
|---|---|
| `QUOTE` | [07-functions.md](../manual/07-functions.md) |
| `FUNCTION` | [07-functions.md](../manual/07-functions.md) |
| `SETQ` | [06-variables.md](../manual/06-variables.md) |
| `IF` | [08-control.md](../manual/08-control.md) |
| `BLOCK` | [08-control.md](../manual/08-control.md) |
| `RETURN-FROM` | [08-control.md](../manual/08-control.md) |
| `TAGBODY` | [08-control.md](../manual/08-control.md) |
| `GO` | [08-control.md](../manual/08-control.md) |
| `CATCH` | [08-control.md](../manual/08-control.md) |
| `THROW` | [08-control.md](../manual/08-control.md) |
| `LET` | [06-variables.md](../manual/06-variables.md) |
| `LET*` | [06-variables.md](../manual/06-variables.md) |
| `SYMBOL-MACROLET` | [06-variables.md](../manual/06-variables.md) |
| `FLET` | [07-functions.md](../manual/07-functions.md) |
| `LABELS` | [07-functions.md](../manual/07-functions.md) |
| `MACROLET` | [10-macros.md](../manual/10-macros.md) |
| `MULTIPLE-VALUE-CALL` | [09-multiple-values.md](../manual/09-multiple-values.md) |
| `MULTIPLE-VALUE-PROG1` | [09-multiple-values.md](../manual/09-multiple-values.md) |
| `PROGN` | [08-control.md](../manual/08-control.md) |
| `PROGV` | [06-variables.md](../manual/06-variables.md) |
| `UNWIND-PROTECT` | [08-control.md](../manual/08-control.md) |
| `LOCALLY` | [08-control.md](../manual/08-control.md) |
| `THE` | 型は読み捨てるだけで検査はしない |
| `LOAD-TIME-VALUE` | ソース上の出現ごとに1回だけ評価してキャッシュする |
| `EVAL-WHEN` | `:EXECUTE`（および legacy の `EVAL`）が含まれるときだけ body を実行する |

## 特殊形式ではないが直書きされている特別扱い 5 個

ANSI では `defun`/`defmacro`/`handler-bind`/`handler-case`/`lambda` はいずれもマクロとして
定義できるものだが、マクロ展開の土台となる prelude 機構がまだ無いため、
`chiba-lisp-core/src/eval.rs` の `eval_cons` にシンボル名の文字列比較で直書きされている。

| 名前 | 実装 | 備考 |
|---|---|---|
| `DEFUN` | `defun_bootstrap` | 名前のシンボル自身を返す |
| `DEFMACRO` | `defmacro_bootstrap` | シンボルセルに `is_macro` を立てる |
| `HANDLER-BIND` | `eval_handler_bind` | ハンドラ節は `#'(lambda (c) ...)` のように評価が必要な形で書く |
| `HANDLER-CASE` | `eval_handler_case` | 内部で `block`/`return-from` に展開する |
| `LAMBDA` | `eval_cons` 内で演算子位置の `(lambda ...)` を直接判定 | 値として渡すには `#'(lambda ...)` か `(function (lambda ...))` が要る |

## ラムダリストのキーワード

`&optional` → `&rest` → `&key` の**この順序でしか書けない**（`chiba-lisp-core/src/eval.rs` の
`parse_lambda_list`）。`&` で始まるシンボルはすべてラムダリストキーワードとして検出されるため、
上記 3 つ以外（`&aux` `&allow-other-keys` `&body` `&environment` `&whole`）を書くと `PROGRAM-ERROR` になる。
