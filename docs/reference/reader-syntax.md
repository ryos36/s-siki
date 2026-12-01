# リーダ記法 一覧

`chiba-s-siki` の `ReaderConfig::ansi()`（既定）が受理する記法。`read` が返すのはあくまで S式であり、
評価できるかどうかは別の話（`#(...)` はここでは読めるが評価できない。[04-notation.md](../manual/04-notation.md) 参照）。

| 記法 | 意味 |
|---|---|
| `foo` | シンボル。既定で大文字化される（`readtable-case` の既定は `:upcase`） |
| `\|foo bar\|` | シンボル名のエスケープ（空白・大文字小文字をそのまま保つ） |
| `\a` | 1文字だけのエスケープ |
| `:foo` | キーワード |
| `#:foo` | 非インターンシンボル |
| `pkg:name` | パッケージ修飾（external）。存在するパッケージは `COMMON-LISP`（別名 `CL`）・`KEYWORD`・`COMMON-LISP-USER`（別名 `CL-USER`）の3つだけ |
| `pkg::name` | パッケージ修飾（internal） |
| `nil` / `NIL` / `\|NIL\|` / `()` | すべて同じ値（偽）。NIL かどうかは大文字・小文字の変換をした後の名前で決まる |
| `42` / `-7` | 整数 |
| `0.75` / `5.` / `.5` | 浮動小数（`5.` は整数を10進で明示する記法として整数 `5` になる） |
| `1.5e3` / `1d2` / `2f1` / `1.5s0` / `1L2` | 指数つきの浮動小数。指数の記号 `e` `s` `f` `d` `l`（大文字も可）は、どれも倍精度として読む |
| `#xFF` `#b1010` `#o17` | Common Lisp 風の基数（16進・2進・8進） |
| `#16rFF` | `#`基数`r`digits 形式。基数は2〜36 |
| `0xFF` `0b1010` `0o17` | C風の基数。**既定では無効**（`ReaderConfig::ansi()` は `c_radix: false`）。`ReaderConfig::tools()` を使ったときだけ有効で、そちらでは無効になる項目もある。符号は接頭辞の前（`-0xFF`）だけで、`0x-5` は数ではなくシンボル |
| `"a\nb\"c"` | 文字列（`\\` `\"` `\n` `\t` `\r` をエスケープ） |
| `#\a` | 文字 |
| `#\Space` `#\Newline` `#\Linefeed` `#\Tab` `#\Return` `#\Backspace` `#\Page` `#\Rubout` `#\Delete` `#\Del` `#\Nul` `#\Null` | 文字名（大小文字は無視） |
| `(1 2 3)` | リスト |
| `(a . b)` | dotted pair |
| `#(1 2 3)` | ベクタ。**読めるが評価できない**（cbcl の評価器は `Sexp::Vector` を `Value` に変換しない） |
| `'x` | `(QUOTE x)` |
| `#'x` | `(FUNCTION x)` |
| `` `x `` | Backquote |
| `,x` | Comma（Backquote の中でのみ意味を持つ） |
| `,@x` | CommaAt（同上。展開には組み込み `APPEND` の2引数版を使うため、リストの要素位置でのみ使える） |
| `; ...` | 行コメント |
| `#\| ... \|#` | ブロックコメント（入れ子可） |

## 拒否される記法

`#t` `#f` `#nil` は Scheme 固有の構文として意図的にパースエラーになる。

## 未対応（エラーになる）

- 入れ子の逆引用符（`` ``x `` のような二重のバッククォート）
- `,`/`,@` をバッククォートの外で使うこと

## エラーの形

`read` が失敗すると、例外ではなく S式が返る:

```
(:ERROR :KIND :END-OF-INPUT    :SPAN (開始 終了) :LINE 行 :COL 列 :EXPECTED ("候補" ...))
(:ERROR :KIND :UNEXPECTED-CHAR :SPAN (開始 終了) :LINE 行 :COL 列 :FOUND "文字" :EXPECTED ("候補" ...))
(:ERROR :KIND :INVALID         :SPAN (開始 終了) :LINE 行 :COL 列 :REASON :種類 :TEXT "対象")
```

- キーワードの名前は大文字。以下では、読むときに大文字に変換される小文字の表記（`:kind` など）で書く

- `:kind` はエラーの種類。`:end-of-input` は入力が途中で尽きた（閉じ括弧待ちなど）、`:unexpected-char` は許されない文字があった、`:invalid` は読んだ後の検査で誤りと分かった
- `:line`/`:col` は1始まり、`:span` の開始位置から算出
- `:reason` は誤りの種類の keyword（一覧は [14. 構文エラーの読み方](../manual/14-reader-errors.md)）。`:text` は対象の文字列で、対象が無い誤りでは省く
- 複数のエラーはタグなしのリスト `((:ERROR ...) (:ERROR ...) ...)` になる
- `:expected` の各候補は chumsky の内部表示（英語のまま）
