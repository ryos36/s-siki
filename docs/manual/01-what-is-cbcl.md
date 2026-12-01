# 1. cbcl とは何か

`cbcl` は、Common Lisp の評価規則・特殊形式・マクロ・コンディション処理を学習・実験するための、
小さな lisp 処理系。**Common Lisp の部分集合ですらない**。持っているのは次のものだけである。

- 特殊形式 25個 + 特殊形式と同じ形で扱う `defun`/`defmacro`/`handler-bind`/`handler-case` + 演算子の位置の `lambda`（[docs/reference/special-forms.md](../reference/special-forms.md)）
- 組み込み関数 22個（`+ - * / < > <= >= =` と `car cdr cons list append values eq not null atom consp symbolp funcall`。[docs/reference/builtins.md](../reference/builtins.md)）

それが全部である。`print` のように画面に何かを表示する関数、`cond`/`when`/`loop` のような
制御構造、`length`/`mapcar` のようなリスト操作関数は 1 つも無い。無いものの全体は
[13. できないことの一覧](13-limitations.md) にまとめてある。

## 想定読者

プログラミング経験はあるが Lisp は初めてという読者を想定している。Common Lisp を既に知っている
場合は、各章の「この章で扱った形式のうち cbcl に無いもの」の節だけ拾い読みすれば足りる。

## 何のために使えるか

- Lisp の評価規則（S式・特殊形式・レキシカルスコープ・マクロ展開・コンディション）を、
  実装ごと小さく保ったまま動かして確かめること
- 「無い制御構造やリスト操作を、マクロと再帰で自分で作る」という Lisp の学習で核になる作業
  （[12. この制約の中での書き方集](12-recipes.md) で扱う）

## 何には使えないか

実用のスクリプトを書くことには向かない。ファイル入出力・文字列操作・実用的な数値型（bignum・比）
が無く、画面に値を表示する手段も REPL とファイル実行の自動表示だけである。

## Common Lisp との関係

構文（リーダ）は ANSI Common Lisp 準拠を目指しており、`:keyword` や `nil` ≡ `()` ≡ 偽といった
慣習も踏襲している。しかし評価器が実装しているのは PAIP（*Paradigms of AI Programming*）が
挙げる 25 個の特殊形式の骨格までで、CLOS の型階層や `restart-case` のような上位の仕組みは無い。
