# chiba-lisp (cbcl)

*A small Common Lisp–like interpreter in Rust, for learning the evaluation rules of Lisp — 25
special forms and 22 builtin functions, nothing more. Binary name: `cbcl`. Documentation is in
Japanese.*

Rust で書かれた、Common Lisp 風の小さな lisp 処理系。評価規則・特殊形式・マクロ・コンディション
処理を学習・実験するためのもので、実用のスクリプト向けではない。実行ファイル名は **`cbcl`**。

## できることの範囲

- 特殊形式 25個（`if` `let` `tagbody`/`go` `block`/`return-from` `catch`/`throw`
  `unwind-protect` など）
- `defun`/`defmacro` によるマクロと、`handler-bind`/`handler-case` によるコンディション処理
- 組み込み関数は **22個だけ**（`+ - * / < > <= >= =` と
  `car cdr cons list append values eq not null atom consp symbolp funcall`）

**画面に値を出す関数（`print`/`format`）は無い。** 値を見る手段は REPL とファイル実行の
自動表示だけである。詳しい範囲は [説明書の第1章](https://github.com/ryos36/s-siki/blob/main/docs/manual/01-what-is-cbcl.md)
を参照。

## インストール

```sh
cargo install chiba-lisp
```

crate 名は `chiba-lisp` だが、入る実行ファイル名は `cbcl` である。

## 使ってみる

```text
$ cbcl
chiba-lisp (cbcl) — Common Lisp 風 small lisp。終了は (quit)。
cbcl> (defun fact (n) (if (< n 2) 1 (* n (fact (- n 1)))))
FACT
cbcl> (fact 5)
120
cbcl> (quit)
```

ファイルも実行できる。

```sh
cbcl example.lisp
```

## できないことの要約

| 分類 | 無いもの |
|---|---|
| 出力・入力 | `print` `format`、ファイル入出力 |
| 制御構造 | `cond` `when` `unless` `dolist` `loop`（`tagbody`+`go` と再帰で代替する） |
| 関数 | `apply` `length` `mapcar` など（22個の組み込み以外は無い） |
| 型 | bignum、比（ratio）、配列、ハッシュ表、CLOS |

完全な一覧は [説明書の第13章](https://github.com/ryos36/s-siki/blob/main/docs/manual/13-limitations.md)。

## 説明書

使い方の全体は [docs/manual/](https://github.com/ryos36/s-siki/blob/main/docs/manual/README.md)、
組み込み関数・特殊形式・リーダ記法・エラー種別の一覧は
[docs/reference/](https://github.com/ryos36/s-siki/tree/main/docs/reference) にある。

Rust から `repl`/`run_file` を組み込む方法は
[説明書の第15章](https://github.com/ryos36/s-siki/blob/main/docs/manual/15-embedding.md)。

## 関連 crate

- [`chiba-s-siki`](https://crates.io/crates/chiba-s-siki) — S式のリーダ・プリンタ
- [`chiba-lisp-core`](https://crates.io/crates/chiba-lisp-core) — 評価器の土台。chiba-lisp はこの上に作られている（公開 API は整備中）

## ライセンス

MIT
