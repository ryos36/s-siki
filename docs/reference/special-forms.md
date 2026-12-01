# 特殊形式・特殊形式と同じ形で扱う演算子 一覧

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

## 特殊形式ではないが、特殊形式と同じ形で扱う演算子 4 個

ANSI では `defun`/`defmacro`/`handler-bind`/`handler-case` はマクロとして定義できるものだが、
マクロ展開の土台となる prelude 機構がまだ無いため、特殊形式と同じ形（未評価の引数フォームと
環境を受け取る）で実装している。実装は `chiba-lisp/src/operators.rs` にあり、`runtime.rs` が
`COMMON-LISP` のシンボルとして登録する。そのため、演算子の位置に同じ名前の keyword などを
書いても、これらの形式にはならない（`UNDEFINED-FUNCTION`）。

| 名前 | 実装 | 備考 |
|---|---|---|
| `DEFUN` | `operators::defun` | 名前のシンボル自身を返す |
| `DEFMACRO` | `operators::defmacro` | シンボルセルに `is_macro` を立てる |
| `HANDLER-BIND` | `operators::handler_bind` | ハンドラ節は `#'(lambda (c) ...)` のように評価が必要な形で書く |
| `HANDLER-CASE` | `operators::handler_case` | 内部で `block`/`return-from` に展開する |

## 演算子の位置の `lambda`

`((lambda (x) ...) 1)` のような、演算子の位置の `(lambda ...)`（lambda form）は評価の規則
（CLHS 3.1.2.1.2.4 Lambda Forms が、関数名の位置に lambda 式を置いたフォームを lambda form とし、
その評価は lambda 式のレキシカルクロージャを与えた引数で funcall するのと同じ、と定めている）なので、`chiba-lisp-core/src/eval.rs` の `eval_cons` が直接扱う。値として渡すには
`#'(lambda ...)` か `(function (lambda ...))` が要る。

## ラムダリストのキーワード

`&optional` → `&rest` → `&key` の**この順序でしか書けない**（`chiba-lisp-core/src/eval.rs` の
`parse_lambda_list`）。`&` で始まるシンボルはすべてラムダリストキーワードとして検出されるため、
上記 3 つ以外（`&aux` `&allow-other-keys` `&body` `&environment` `&whole`）を書くと `PROGRAM-ERROR` になる。
