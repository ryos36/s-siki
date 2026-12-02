# 15. Rust から使う

## chiba-s-siki（S式のリーダ・プリンタ）

```rust
use chiba_s_siki::{read, print};

let sexp = read("(1 2 3)").expect("read");
assert_eq!(print(&sexp), "(1 2 3)");
```

`read` は失敗しても panic せず、エラーも S式で返す（`Result<Sexp, Sexp>`）。

```rust
match read("#t") {
    Ok(sexp) => { /* ... */ }
    Err(err) => println!("{}", print(&err)), // (:ERROR :KIND :UNEXPECTED-CHAR ... :FOUND "t" ...)
}
```

大文字・小文字を変換しない、C 風の基数（`0x` など）を受け付けるといった読み方が要る場合は、
`read_with` と `ReaderConfig::tools()` を使う（`ansi()` との違いと、0.2.0 との違いは
`ReaderConfig::tools` の説明を参照）。ファイル中の複数フォームをまとめて読むには `read_all` を使う。印字の設定（読み直すときの `ReaderConfig` と、大文字・小文字の書き方）を変えるには、`print_with` に `PrinterConfig` を渡す。

```rust
use chiba_s_siki::{read_with, read_all, ReaderConfig};

let cfg = ReaderConfig::tools(); // 大文字変換なし、C風基数リテラルを許す
let sexp = read_with("0xFF", cfg).expect("read");

let forms = read_all("(+ 1 2) (+ 3 4)", ReaderConfig::ansi()).expect("read_all");
assert_eq!(forms.len(), 2);
```

## chiba-lisp（REPL とファイル実行を自分のプログラムに組み込む）

```rust
use chiba_lisp::{repl, run_file};
use std::io::{self, Cursor};

// 文字列を入力・出力として REPL を動かす（テストや埋め込みに向く）
let mut out = Vec::new();
repl(Cursor::new("(+ 1 2)\n"), &mut out).unwrap();

// ファイルを実行する
let mut out = Vec::new();
run_file("example.lisp", &mut out).unwrap();
```

`repl`/`run_file` は入出力を `BufRead`/`Write` として受け取るので、標準入出力だけでなく
任意のバッファに繋げる。`chiba-lisp` の `main.rs` はこれを標準入出力に繋いでいるだけの薄い層。

## chiba-lisp-core（評価器の土台）

Lisp 評価器の土台（値・ヒープ・GC・シンボルとパッケージ・環境、eval/apply の骨格、S式から値への変換。
逆向きは、今はアトムだけ）。特殊形式と組み込み関数は持たず、使う側が登録する。chiba-lisp はこの上に
作られている。**公開 API は整備中で、0.0.x の間は予告なく変更する。**
`Vm` を直接操作するコードは、GC ルートの登録規約（安全点の前に、生かしておく値を `vm.roots` に
登録する）を自分で守る必要があり、破ると GC が生存中の値を回収してしまう。詳しくは
`chiba-lisp-core` の crate ドキュメントを参照。
