# chiba-lisp-core

*Internal evaluator runtime for [`chiba-lisp`](https://crates.io/crates/chiba-lisp) (values,
heap, GC, symbols, packages, environments). **Not intended for direct external use** — it has no
language semantics of its own (special forms and builtin functions live in `chiba-lisp`) and its
public API may change without notice. Documentation is in Japanese.*

**これは [`chiba-lisp`](https://crates.io/crates/chiba-lisp)（実行ファイル `cbcl`）の内部実装であり、
外部から直接利用することは想定していない。公開 API は予告なく変更する。**

言語仕様（特殊形式・組み込み関数・マクロ）は持たない。持っているのは、値・ヒープ・GC・
シンボル・パッケージ・環境・多値・非局所脱出、といった評価器の土台と、chiba-s-siki の `Sexp`
との相互変換である。特殊形式の実体は `chiba-lisp` 側が `Vm::specials`（`SpecialTable`）を通じて
注入する。

## 構成

- `value.rs` `cons.rs` `object.rs` `symbol.rs` `package.rs` `env.rs` `function.rs` `values.rs`
  `control.rs` — 値・ヒープ・シンボル・パッケージ・環境・関数・多値・非局所脱出の型
- `sexp.rs` — chiba-s-siki の `Sexp` と `Value` の相互変換。`Sexp` から `Value` は intern と
  cons・文字列の確保を行い、逆引用符の展開は呼び出し側から関数として受け取る。`Value` から
  `Sexp` は今はアトムだけ（cons、関数オブジェクトはエラー）
- `gc/` — mark-sweep GC。値は arena（添字参照）に置き、根はシャドースタック（`RootStack`）で
  明示管理する。安全点は Alloc と EvalStep の2種類のみ
- `eval.rs` — eval/apply の骨格
- `boot.rs` — `COMMON-LISP`/`KEYWORD`/`COMMON-LISP-USER` の3パッケージと、25個の特殊形式
  シンボルを揃えた `Vm` を作る

## GC の不変条件について

`Vm` を直接操作するコードは、GC の安全点（Alloc / EvalStep）の前に、生存させたい値を
`vm.roots`（シャドースタック）へ積んでおく必要がある。この規約を破ると、GC が生存中の値を
回収してしまう可能性がある。`gc-stress` フィーチャを有効にすると、全安全点で強制 GC と
検証を行い、この規約違反（根の登録漏れ）を検出できる。

```sh
cargo test --features gc-stress
```

## より詳しく知りたい場合

`chiba-lisp` の説明書（[docs/manual/](https://github.com/ryos36/s-siki/blob/main/docs/manual/README.md)）
の第15章に、この crate の位置づけについての補足がある。

## ライセンス

MIT
