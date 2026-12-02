# chiba-lisp-core

*A foundation for Lisp evaluators in Rust: values, heap, GC, symbols and packages, the skeleton of
eval/apply, and conversion from chiba-s-siki S-expressions to values (the reverse direction handles
atoms only for now). It has no special forms or builtin functions of its own; the user of this
crate registers them. [`chiba-lisp`](https://crates.io/crates/chiba-lisp) (`cbcl`) is built on top
of it. **The public API is still being shaped and may change without notice while the version is
0.0.x.** Documentation is in Japanese.*

Lisp 評価器の土台となる crate。値・ヒープ・GC・シンボルとパッケージ・環境・多値・非局所脱出、
eval/apply の骨格と、chiba-s-siki の `Sexp` から `Value` への変換（逆向きは、今はアトムだけ）を持つ。
特殊形式と組み込み関数は持たず、使う側が登録する（特殊形式の実体は `Vm::specials`（`SpecialTable`）を
通じて注入する）。[`chiba-lisp`](https://crates.io/crates/chiba-lisp)（実行ファイル `cbcl`）は、
この上に作られている。

**公開 API は整備中で、0.0.x の間は予告なく変更する。**

## 構成

- `value.rs` `cons.rs` `object.rs` `symbol.rs` `package.rs` `env.rs` `function.rs` `values.rs`
  `control.rs` — 値・ヒープ・シンボル・パッケージ・環境・関数・多値・非局所脱出の型
- `sexp.rs` — chiba-s-siki の `Sexp` と `Value` の相互変換。`Sexp` から `Value` は intern と
  cons・文字列の確保を行い、逆引用符の展開は呼び出し側から関数として受け取る。`Value` から
  `Sexp` は今はアトムだけ（cons、関数オブジェクトはエラー）
- `gc/` — mark-sweep GC。値は arena（添字参照）に置き、GC ルートはシャドースタック（`RootStack`）
  に明示的に登録する。安全点は Alloc と EvalStep の2種類のみ
- `eval.rs` — eval/apply の骨格
- `boot.rs` — `COMMON-LISP`/`KEYWORD`/`COMMON-LISP-USER` の3パッケージと、25個の特殊形式
  シンボルを揃えた `Vm` を作る

## GC の不変条件について

`Vm` を直接操作するコードは、GC の安全点（Alloc / EvalStep）の前に、生存させたい値を
GC ルートとして `vm.roots`（シャドースタック）に登録しておく必要がある。この規約を破ると、GC が生存中の値を
回収してしまう可能性がある。`gc-stress` フィーチャを有効にすると、全安全点で強制 GC と
検証を行い、この規約違反（GC ルートの登録漏れ）を検出できる。

```sh
cargo test --features gc-stress
```

## より詳しく知りたい場合

`chiba-lisp` の説明書（[docs/manual/](https://github.com/ryos36/s-siki/blob/main/docs/manual/README.md)）
の第15章に、この crate の位置づけについての補足がある。

## ライセンス

MIT
