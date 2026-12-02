# 13. できないことの一覧

第1章で述べた範囲宣言の完全版。ここに挙がっていないものは無い、と考えてよい。

## 出力・入力

画面に値を出す関数（`print` `princ` `format` `write`）、ファイル入出力、`read` 相当の組み込みは
一切無い。値を見る手段は REPL とファイル実行の自動表示だけ（[3. 値の表示のしくみ](03-how-output-works.md)）。

## 関数

組み込みは22個だけ（[docs/reference/builtins.md](../reference/builtins.md)）。特に無いもの:
`apply` `length` `mapcar` `reverse` `nth` `assoc` `member` `eql` `equal` `1+` `1-` `zerop`、
文字列・文字を操作する関数全般。

## マクロ・特殊形式

`setf` `cond` `when` `unless` `and` `or` `dolist` `dotimes` `do` `loop` `case`
`multiple-value-bind` `nth-value` `defvar` `defparameter` `defconstant` `restart-case`
`invoke-restart`。`&aux`、`&key` の明示的なキーワード指定 `((:kw var) ...)`。

## 型

bignum（整数は64ビット固定でオーバーフローは `ARITHMETIC-ERROR`。64 ビットに収まらない整数を書くと reader のエラー `:integer-too-large`）、単精度などの倍精度以外の浮動小数（表現は倍精度 1 つで、どの指数の記号でも倍精度として読む。そのため SBCL が単精度の範囲外としてエラーにする `1e39` も読める。倍精度に収まらない浮動小数を書くと reader のエラー `:float-too-large`）、比（ratio。`/` は割り切れないと
float になる）、複素数、配列・ベクタ（`#(...)` はリーダが読めるだけで評価器は対応していない）、
ハッシュ表、構造体、CLOS（クラス階層一般）。

## 機能

入れ子の逆引用符、`symbol-macrolet` で導入した名前への `setq`、`*package*`、`defpackage`
`in-package`、`load`、`eval` 関数、REPL の入力履歴（上矢印）、大文字・小文字の扱いを変える手段（`*print-case*`、`readtable-case`。読むときは大文字に変換し、表示は大文字に固定）。

## GC

シンボルの領域は sweep されない（intern 済みのシンボルは常に生存扱いという簡略化のため。
gensym した非インターンシンボルだけが理論上の対象だが未対応）。

## コンディション型の一致

CLOS の型階層は無く、名前の文字列一致のみ（[11. エラーの扱い](11-conditions.md)）。
