# s-siki / chiba-lisp

Rust で作る Common Lisp 風の small lisp。cargo workspace で 3 つの crate に分かれている。

- **`chiba-s-siki`** … S式を読み書きするライブラリ（構文だけを扱い、意味づけはしない）
- **`chiba-lisp-core`** … Lisp 評価器の土台（値・ヒープ・GC・シンボル・環境と、S式から値への変換）。特殊形式と組み込み関数は持たず、使う側が登録する。公開 API は整備中
- **`chiba-lisp`** … 上の2つを組み合わせた lisp 本体。実行ファイル名は **`cbcl`**

```
chiba-lisp (bin: cbcl)
  ├─ chiba-lisp-core   評価器の土台（公開 API は整備中）
  │    └─ chiba-s-siki  S式と評価器の値の相互変換に使う
  └─ chiba-s-siki       S式リーダ / プリンタ
```

## cbcl とは

Common Lisp の評価規則・特殊形式・マクロ・コンディションを学習・実験するための、小さな処理系。
特殊形式 25 個と組み込み関数 22 個だけを持ち、`print` のような画面出力の関数は無い
（値の表示は REPL とファイル実行が自動的に行う）。できることとできないことの範囲は
[説明書の第1章](docs/manual/01-what-is-cbcl.md) で最初に述べている。

## 使い方説明書

[docs/manual/](docs/manual/README.md) に一般向けの使い方説明書がある。組み込み関数・特殊形式・
リーダ記法・エラー種別の一覧は [docs/reference/](docs/reference/) にまとめてある。

## ビルド・テスト・実行

```sh
# テスト
cargo test --workspace
cargo test --workspace --features chiba-lisp-core/gc-stress  # 全安全点で強制GCを行う版

# REPL 起動（プロンプト cbcl>、終了は (quit) か Ctrl-D）
cargo run -p chiba-lisp

# ファイル実行
cargo run -p chiba-lisp -- ファイルパス
```

`cargo install chiba-lisp` で `cbcl` を導入できる（crates.io に公開済み）。

## crate 一覧

| crate | crates.io | 内容 |
|---|---|---|
| [`chiba-s-siki`](chiba-s-siki/) | https://crates.io/crates/chiba-s-siki | S式のリーダ・プリンタ |
| [`chiba-lisp-core`](chiba-lisp-core/) | https://crates.io/crates/chiba-lisp-core | 評価器の土台（公開 API は整備中） |
| [`chiba-lisp`](chiba-lisp/) | https://crates.io/crates/chiba-lisp | lisp 本体（`cbcl`） |

## ライセンス

MIT。[LICENSE](LICENSE) を参照。
