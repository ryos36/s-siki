# シンボルの大文字・小文字と、エスケープした表示

最終更新: 2026-12-02

**決定済み**（2026-12-02）。chiba-s-siki 0.5.0 に入れる。

## 背景

- chiba-s-siki の printer は、シンボルの名前を読んだとおりに出し、`Sexp::Nil` を `nil` に固定していた。
  そのため、`(car nil)` を読んで印字すると `(CAR nil)` になった。また、`|foo|` と読んだシンボルは `foo` と出て、
  読み直すと `FOO` という別のシンボルになった。CLHS 22.1.3.3 Printing Symbols は、`*print-escape*` が真のとき、
  同じ readtable で読み直すと同じシンボルになるように、必要ならエスケープして書くと定めている。この規定と食い違っていた。
- cbcl は、`NIL` を chiba-lisp の側で特別扱いして出していた。
- 大文字・小文字の既定は SBCL と同じ `:upcase` にすると決めていた（CLAUDE.md）。

## 決定

1. **NIL かどうかは、大文字・小文字の変換をした後の名前で決める**。名前が `NIL` なら、エスケープの有無を問わず
   `Sexp::Nil` にする。`|NIL|` も NIL になる。readtable-case が `:downcase` と `:preserve` のときは、`nil` は NIL ではなく、
   名前が `nil` の別のシンボルになる。`ReaderConfig::tools()` は `:preserve` なので、`nil` はシンボルとして読み、
   `NIL` だけを NIL として読む。
2. **reader のエラーの S式は、キーワードの名前を大文字で組み立てる**（`Sexp::Keyword("ERROR")`、`:KIND`、
   `:END-OF-INPUT` など）。既定の `read` で読んだキーワードと同じ形になるので、`print` で印字して `read` で読み直すと、
   同じ S式に戻る。表示は `(:ERROR :KIND ...)` になる。
3. **printer の設定 `PrinterConfig` と `print_with` を足す**。`print` は `PrinterConfig::ansi()` で `print_with` を呼ぶ。
   `PrinterConfig` は、読み直すときの `ReaderConfig` と、大文字・小文字の書き方 `PrintCase`（`*print-case*` に当たる）を持つ。
   エスケープが要るかどうかは、読み直すときの設定（readtable-case、C 風の基数）で決まるため、`ReaderConfig` を持たせる。
4. **エスケープの判定と大文字・小文字の書き方は SBCL 2.4.7 に合わせる**。そのままでは読み戻せない名前を `|...|` で囲む。
   CLHS 2.3.1.1 の potential number に当たる名前（`1A2`、`1E`、`^1` など）も囲む。SBCL で確かめた結果を、
   `chiba-s-siki/src/printer.rs` のテストの期待値にしている。
5. **`Sexp::Symbol("NIL")` は、`Sexp::Nil` と同じシンボルとして `NIL` と書く**。利用者は `Sexp::Symbol("NIL")` を
   直接組み立てられる。Common Lisp では、`|NIL|` も `NIL` も同じオブジェクトである。したがって、どう書いても
   読み直すと `Sexp::Nil` になる。
6. **大文字・小文字の設定は、ライブラリの設定でだけ選べるようにする**。cbcl は既定（`:upcase`）に固定する。
   Lisp から `*print-case*` などを変える仕組みには、special 変数と setf に当たるものが要る。そのため、TODO.md の項目として残す。

## 理由

- 1: CLAUDE.md の「CLHS が処理系ごとに違ってよいとしている箇所は SBCL に合わせる」による。以前の判定は、大文字・小文字を
  無視して `nil` を比べ、エスケープがあると判定しなかった。この判定では、`|NIL|` が NIL にならず、`:downcase` で書いた
  `NIL` が NIL になっていた。どちらも SBCL と違っていた。
- 2: エラーの S式もデータとして読み直せる形にするためである。小文字の名前のままにすると、既定の printer は
  `(:|error| :|kind| ...)` と出す。表示だけを別の設定にする案は採らなかった。その案では、表示を読み直すと
  別の S式になるという食い違いが残る。
- 4: potential number に当たる名前の多くは、chiba-s-siki の reader でもシンボルとして読める。そのため、
  「読み直して戻るか」だけで判定すると、SBCL と表示が違う。

## 影響（互換性のない変更）

- `print` の出力: `NIL`、名前の大文字・小文字、`|...|` によるエスケープ。
- エラーの S式のキーワードの名前（Rust の側でエラーを照合している利用者に影響する）。
- `ReaderConfig::tools()` での `nil` の読み方。

## 残っている違い（SBCL 2.4.7 との違い）

- 名前が空のキーワード `:||` を、この reader は読めない（`:` と同じ `:empty-keyword` の誤りになる）。printer は `:||` と書く。
- reader は、大文字が 1 文字に決まらない文字（`ß` など）を、大文字の 1 文字目に変換する（`ß` は `S` になる）。
  そのため、`ß` を含む名前は、SBCL ではエスケープしないが、chiba-s-siki ではエスケープする。
