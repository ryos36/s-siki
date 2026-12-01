# chiba-s-siki

*A Common Lisp–style S-expression reader/printer library for Rust. Parses `:keyword`, `nil ≡ ()`,
radix literals (`#x` `#b` `#o` `#nr`), vectors, characters, backquote, and reports parse errors as
structured S-expressions rather than exceptions. Documentation is in Japanese.*

Common Lisp 風の S式を読み書きするライブラリ。**構文だけ**を扱い、シンボルのインターンのような
意味づけはしない（用途側で行う）。パーサは chumsky 0.13 を使うが、公開 API には出さない。

## 使い方

```rust
use chiba_s_siki::{read, print};

let sexp = read("(1 2 3)").expect("read");
assert_eq!(print(&sexp), "(1 2 3)");
```

## エラーも S式

`read` は失敗しても panic せず、`Result<Sexp, Sexp>` としてエラーも S式で返す。

```rust
use chiba_s_siki::{read, print};

match read("#t") {
    Ok(sexp) => { let _ = sexp; }
    Err(err) => println!("{}", print(&err)),
    // (:ERROR :KIND :UNEXPECTED-CHAR :SPAN (1 2) :LINE 1 :COL 2 :FOUND "t" :EXPECTED (...))
}
```

キーワードの名前は大文字で組み立てる（`Sexp::Keyword("ERROR")` など）。既定の設定で読んだキーワードと
同じ形なので、`print` で印字して `read` で読み直すと同じ S式に戻る。以下の説明では、読むときに
大文字に変換される小文字の表記（`:kind` など）で書く。

エラーの種類は `:kind` で示し、種類ごとに持つ項目が違う。

- `:end-of-input`: 入力が途中で尽きた（閉じ括弧待ちなど）。`:expected` を持つ
- `:unexpected-char`: そこで許されない文字があった。`:found` と `:expected` を持つ
- `:invalid`: 構文としては読めたが、その後の検査で誤りと分かった（未知の文字名など）。
  誤りの種類を表す keyword の `:reason`（`:unknown-character-name` など）と、対象の文字列の
  `:text` を持つ（対象が無い誤りでは `:text` を省く）

`:line`/`:col` は1始まりで `:span` の開始位置から算出する。複数のエラーはタグなしのリスト
`((:ERROR ...) (:ERROR ...) ...)` になる。

## 設定を変える

既定の `read`/`read_with` は `ReaderConfig::ansi()`（ANSI Common Lisp 準拠寄り: シンボルを
大文字化、`#x`/`#b`/`#o` は Common Lisp 風のみ、ベクタ・文字・逆引用符を受理）を使う。
`ReaderConfig::tools()` は、`ansi()` と 3 点（大文字変換なし、C 風の `0x`/`0b`/`0o` を許す、
ベクタ・文字・逆引用符は無効）だけが違う設定。0.3.0 で既定を ANSI 準拠に変えたときに、0.2.0 の
読み方のうちこの 3 点を残すために作り、今後も残す。その他の部分は 0.3.0 以降の読み方なので、
0.2.0 と読み方が違う入力がある（`ReaderConfig::tools` の説明の「0.2.0 との違い」を参照）。

```rust
use chiba_s_siki::{read_with, ReaderConfig};

let _sexp = read_with("0xFF", ReaderConfig::tools()).expect("read");
```

ファイル中の複数フォームをまとめて読むには `read_all` を使う。

```rust
use chiba_s_siki::{read_all, ReaderConfig};

let forms = read_all("(+ 1 2) (+ 3 4)", ReaderConfig::ansi()).expect("read_all");
assert_eq!(forms.len(), 2);
```

## 印字の設定

`print` は `PrinterConfig::ansi()` を使い、印字した文字列を `read` で読み直すと同じ S式に戻るように
書く。シンボルの名前は大文字で書き（`Sexp::Nil` は `NIL`）、そのままでは同じシンボルに読み戻せない
名前（小文字を含む名前、数に見える名前、空白を含む名前など）は `|foo|` のように `|...|` で囲む。
どの名前を囲むか、大文字・小文字をどう書くかは SBCL 2.4.7 に合わせている。

`print_with` には、読み直すときの `ReaderConfig` と、大文字・小文字の書き方（`PrintCase`。Common Lisp の
`*print-case*` に当たる）を持つ `PrinterConfig` を渡す。`PrinterConfig::tools()` は
`ReaderConfig::tools()` で読み直す前提の設定で、名前は読んだとおりに出る。

```rust
use chiba_s_siki::{print, print_with, read, read_with, PrinterConfig, ReaderConfig};

assert_eq!(print(&read("(car nil |foo|)").unwrap()), "(CAR NIL |foo|)");

let sexp = read_with("(foo Bar)", ReaderConfig::tools()).unwrap();
assert_eq!(print_with(&sexp, PrinterConfig::tools()), "(foo Bar)");
```

## Common Lisp 風の構文

- `:keyword`、`nil` ≡ `()` ≡ 偽、`t` は普通のシンボル。NIL かどうかは大文字・小文字の変換をした後の
  名前で決める（`|NIL|` も NIL。`ReaderConfig::tools()` では `NIL` だけが NIL で、`nil` は別のシンボル）
- 数値基数: `#x`/`#b`/`#o`/`#nr`（Common Lisp 風）。出力は常に10進
- `#(...)`（ベクタ）、`#\a`（文字）、`` ` `` `,` `,@`（逆引用符）— いずれも ANSI Common Lisp の
  標準構文
- `#t` `#f` `#nil` は Scheme 固有の構文として意図的に拒否する

構文の詳細な一覧は、`chiba-lisp` の説明書内
[docs/reference/reader-syntax.md](https://github.com/ryos36/s-siki/blob/main/docs/reference/reader-syntax.md)
にある（このライブラリ自体は Common Lisp 特有の意味づけを持たないが、実例は `chiba-lisp` 側の
説明書に集約している）。

## ライセンス

MIT
