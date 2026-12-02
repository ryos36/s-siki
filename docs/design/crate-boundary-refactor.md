# crate 間の関係を正すリファクタリング（経緯の記録）

作成: 2026-12-01

2026-12-01 に行った、3 つの crate（chiba-s-siki、chiba-lisp-core、chiba-lisp）の関係の見直しについて、発端、分かった事実、合意した事項、選ばなかった案、先送りしたものを記録する。

`Sexp` と `Value` の境目の今の形（リファクタリング後）は [sexp-value-interface.md](sexp-value-interface.md) に、先送りしたものの一覧は [TODO.md](../../TODO.md) に置く。

## 発端

`Sexp` を Common Lisp のデータのように操作する関数（`car`、`mapcar` など）を、chiba-lisp-core が持っていると考えて確認したところ、次のことが分かった。

- chiba-lisp-core は chiba-s-siki に依存しておらず、`Sexp` を一切扱っていない。
- 2 つの crate をつないでいるのは、chiba-lisp の `src/bridge.rs` にある `Sexp` から `Value` への一方向の変換だけである。

「chiba-lisp-core を chiba-s-siki に依存させない」という判断は、していない。ADR にもコミットメッセージにも記録が無く、実装を進めた結果としてそうなっていた。

## 分かった事実

crate の関係は 3 つあり、それぞれに崩れがあった。

1. **chiba-lisp-core と chiba-s-siki**: 内部形式（`Value`）と外部表現（`Sexp`）の対応が、内部形式を定義している crate の外にある。変換は一方向だけ。
2. **表記の規則**: chiba-s-siki の `print` と chiba-lisp の `src/printer.rs` が、値の表記の規則を別々に実装している。文字（`#\Space` と `#\ `）、uninterned シンボル（`#:FOO` と `FOO`）、パッケージ修飾では結果が違う。
3. **chiba-lisp-core と chiba-lisp**: 「chiba-lisp-core は言語仕様を持たない」（`985aa60`）と記録されているのに、`defun`、`defmacro`、`handler-bind`、`handler-case` が chiba-lisp-core の `src/eval.rs` に、名前の比較で直接書かれている。

3 について調べた結果は次のとおり。

- 4 つの関数は、特殊形式を注入する受け取り口（`SpecialFn`: vm、未評価の引数フォーム、環境を受け取る）と同じ形をしている。
- 4 つが使っている chiba-lisp-core の機能（ハンドラの積み上げ、非局所脱出の登録、クロージャの生成など）は、すべて `pub` である。
- 注入できなかった理由は、注入の表（`SpecialTable`）が ANSI の 25 個の特殊形式の enum（`SpecialOp`）を添字にした閉じた配列で、それ以外の名前を登録できないことだけだった。

### リファクタリング前の各 crate

| crate | 公開版（2026-12-01 時点） | 持っているもの | 依存先 |
|---|---|---|---|
| chiba-s-siki | 0.4.0 | 文字列と `Sexp` の相互変換（`read`/`read_all`/`print`）、reader の設定 | chumsky 0.13 |
| chiba-lisp-core | 0.0.1（内部用と宣言） | 内部形式の `Value`、ヒープ、GC、シンボル、パッケージ、環境、`eval`/`apply` の骨格 | なし |
| chiba-lisp | 0.1.0 | 特殊形式、組み込み関数、`Sexp` から `Value` への変換（`src/bridge.rs`）、`Value` の printer（`src/printer.rs`）、REPL `cbcl` | chiba-s-siki、chiba-lisp-core（chiba-s-siki を通じて chumsky も入る） |

依存先は各 crate の `Cargo.toml` の `[dependencies]` に書かれたもの（間接的な依存は括弧内に注記）。chiba-lisp-core を chiba-s-siki に依存させると、chiba-lisp-core にも chumsky が間接的に入る。

### リファクタリング前の、REPL で式を 1 つ評価するときの流れ

```
文字列 → [chiba-s-siki: read] → Sexp
       → [chiba-lisp: bridge.rs] → Value
       → [chiba-lisp-core: eval] → Value
       → [chiba-lisp: printer.rs] → 文字列
```

### リファクタリング前の設計判断の記録

ADR は無く、コミットメッセージと crate の説明にだけ記録がある。

- GC が守るべき約束事を chiba-lisp-core の中だけに閉じ込め、単体で検証できるようにする（`0704ab6`）
- 特殊形式の実体は chiba-lisp が起動時に注入する。chiba-lisp-core は言語仕様を持たない（`985aa60`）
- chiba-lisp-core は内部用であり、外部からの直接利用は想定しない（`Cargo.toml`、README、説明書の第 15 章）

## 合意した事項

1. chiba-lisp-core が chiba-s-siki に依存し、`Sexp` と `Value` の相互変換を持つ。
   - 理由: 内部形式と外部表現の対応は、内部形式を定義している側が持つ。
2. 読み戻せない値（関数オブジェクトなど）は、`Value` から `Sexp` への変換でエラーにする。`Sexp` の型は変えない。
   - 理由: chiba-s-siki の「文字列と `Sexp` を相互に変換できる」という性質を保つ。
3. `Value` から `Sexp` への変換は、今回はアトムだけとする。cons はエラーにする。
   - 理由: 共有構造の扱いが決まっていない（下の「選ばなかった案」）。今回この変換を使うのは表示だけで、表示はリストを chiba-lisp 側でたどるので、cons の変換を使う側がいない。
4. 表記の規則を chiba-s-siki の `print` に任せる。リストをたどるのは chiba-lisp 側で、アトムの表記だけを任せる。
   - 理由: リストの中に読み戻せない値が入りうるので、値全体を先に `Sexp` にする形にはできない。
   - REPL の出力が変わることと、公開済みの chiba-lisp の版を上げることは許容する。
5. `nil` は一本化から外し、cbcl は今までどおり `NIL` と表示する。
6. `defun`、`defmacro`、`handler-bind`、`handler-case` を chiba-lisp に移す。注入の表を、シンボルを鍵にした登録もできるように広げる。
   - 演算子の位置の `lambda`（`((lambda (x) x) 1)`）は評価の規則（CLHS 3.1.2.1.2.4）なので、chiba-lisp-core に残す。
7. 大文字・小文字の扱い（`readtable-case`、`*print-case*`、既定のモード、`nil` の綴り、シンボルのエスケープ表示）は、すべて SBCL にならう。実装は先送りする。
   - 追記（同日）: 既定は SBCL と同じ `:upcase` と決めた。あわせて、CLHS が処理系ごとに違ってよいとしている箇所の reader と printer は SBCL に合わせる、という方針を作った（CLAUDE.md の「仕様・設計」）。
8. 出力の変更と crate の関係の変更は、別のコミットにする。
   - 理由: 出力が変わった原因を後から分けられるようにする。

## 表示の期待値の前提

表示のテストの期待値は、実装の出力から写さず、CLHS 22.1.3（文字は 22.1.3.2、シンボルは 22.1.3.3 と 22.1.3.3.1）から決める。

シンボルの印字は `readtable-case` と `*print-case*` の組み合わせで結果が変わるが、cbcl にはまだどちらの設定も無い（reader は大文字に変換し、printer は名前のまま出す）。期待値は、次の状態に相当するものとして決める。

- `readtable-case` が `:upcase`
- `*print-case*` が `:upcase`
- `*print-escape*` と `*print-gensym*` が真
- `*package*` が `COMMON-LISP-USER`

例外: シンボルの `|...|` と `\` によるエスケープは出さない（先送り）。`|foo|` と読んだシンボルは `foo` と表示され、読み直すと `FOO` になる。この出力は今回の前後で変わらない。正しく出すには `print` に大文字・小文字の設定を渡す必要があるので、大文字・小文字の設計と一緒に扱う。

大文字・小文字の設定を入れるときは、この前提で書いたテストの期待値を見直す。

## 選ばなかった案

- **`Sexp` に読み戻せない値の型を足す**: printer は完全に一本化できるが、`Sexp` が文字列と相互に変換できるという性質が崩れる。`Sexp` は `#[non_exhaustive]` なので利用側のビルドは通るが、利用側は新しい型への対応漏れに気づけない。
- **`(CAR nil)` という表示を受け入れる**: chiba-s-siki の `print` は `Sexp::Nil` を `nil` と出し、シンボルは名前のまま（大文字）出す。`nil` も一本化すると、cbcl の表示が `(CAR nil)` の形になる。Common Lisp のどの印字の設定とも違う形なので採らなかった。
- **chiba-s-siki の `print` を `NIL` に変える**: 大文字に変換しない設定で読んだときも `NIL` になる。大文字・小文字の設計と一緒に決める。
- **共有構造を複製して変換する**: `Sexp` は木なので、同じ cons を複数の場所から参照する構造を表せない。複製すると、共有が n 段重なったときに結果が 2 の n 乗の大きさになる。循環の検出では防げない。また、これは `*print-circle*`（印字の設定）とは別の問題で、`Sexp` に共有を表す型が無い限り解消しない。
- **4 つの形式を移すには、マクロを注入する新しい仕組みが要る**: 当初の見立てだったが、誤りだった。既存の受け取り口のまま移せる。
- **シンボルのエスケープ表示を今回直す**: chiba-s-siki の `print` は設定を受け取らないので、大文字に変換しない設定で読んだ小文字のシンボルにも `|...|` が付いてしまう。

## 今回の範囲外

一覧と詳細は TODO.md の「先送りしたもの」に置いた（2026-12-02 に、その節は TODO.md の各項目に移した）。

- 大文字・小文字の扱いと、シンボルのエスケープ表示
- マクロ関連（逆引用符の展開の置き場所、`,` による置き換えの仕組み、prelude 機構）
  - 追記（2026-12-02）: 逆引用符は、読むのは chiba-s-siki、展開は chiba-lisp（`src/bridge.rs`）と決めた。今の実装のまま。`,` による置き換えの仕組みの問い（`,` による展開と template への置き換えを 1 つの仕組みにするか）は、chiba の要求から出てきたものではないので扱わない
- chiba-lisp-core の位置づけ（内部用のままか、外部から使う土台か）。今回の境目の整理の後に決める
  - 追記（2026-12-02）: 内部用のままと決めた。2026-08 の「内部用として 0.0.x で公開し、外部からの直接利用は想定しない」という決定を変える理由が、今回のリファクタリングで出ていないため
  - 追記（2026-12-02、上の追記の後）: 方針を変え、外から使える API として公開することにした。その API として成り立っているかを試し実装で評価した結果は [docs/internal/core-public-api-review.md](../internal/core-public-api-review.md)。整備は TODO.md の「chiba-lisp-core の公開 API の整備」
- `Value` から `Sexp` への cons の変換と、共有構造の扱い
- `*print-circle*` 相当と、循環したリストの表示
- `*package*`（現在のパッケージ）
- `Sexp` のまま `car`、`mapcar` などで操作する関数の置き場所

## 利用側のアプリの扱い

このときに、特定の利用側アプリの名前を設計の理由に書かないという規則を決めた。規則の本文は CLAUDE.md の「特定のアプリを前提にしない」にある。

## 実施結果（2026-12-01）

ブランチ `refactor/crate-boundary` に次のコミットを積み、main に取り込んだ（fast-forward）。

1. `docs: 特定の利用側アプリの名前を外し、chumsky 選定の経緯を ADR にする`
2. `docs: crate 間の関係を見直した経緯を記録し、先送りしたものを TODO にする`
3. `refactor: Sexp と Value の相互変換を chiba-lisp-core に移す`（出力は変わらない）
4. `test: 演算子の位置の keyword・uninterned シンボルで defun などが動く今の挙動を記録する`
5. `refactor: defun・defmacro・handler-bind・handler-case を chiba-lisp から注入する`（`(:defun ...)` などが `UNDEFINED-FUNCTION` になる。それ以外の出力は変わらない）
6. `feat(printer): アトムの表記の規則を chiba-s-siki の print に任せる`（出力が変わる）
7. `docs: リファクタリングの結果を設計文書と TODO に反映する`

確認の方法:

- コードを変えたコミット（3〜6）ごとに `cargo test --workspace`、`--features chiba-lisp-core/gc-stress`、`cargo clippy`、`cargo fmt --check` が通ることを確かめた（文書だけのコミット 1・2・7 では実行していない）。
- 説明書と `chiba-lisp/README.md` の `cbcl>` の例 113 個を、コードを変える前に実行して基準とし、各コミットの後の出力と比べた。3・5 のコミットの後は基準と完全に一致した。6 のコミットの後に違ったのは、第 4 章の `#\Space` と `'#:foo` の 2 例だけで、どちらも予定していた変化だった（`#\Space` の期待値は誤りだった。下の「訂正」）。
- 基準を取った時点で、説明書の記載と実際の出力が食い違っていた例が 3 つあった（今回の変更とは関係なく、このときは直していない。2026-12-01 の後続のコミットで直した）。
  - 第 4 章の `#(1 2 3)`: 説明書は `Vector([...])` と省略して書いている（実際は Rust の内部表現 `Vector([Int(1), Int(2), Int(3)])` が出る）
  - 第 7 章の `(f 1)`: 説明書は `(:PROGRAM-ERROR ...)` と省略して書いている
  - 第 14 章の `#t`: `:expected` の最後の候補が、説明書では `"\"`、実際の出力では `"\\"`（説明書の誤り）

## 訂正: 空白文字の印字（2026-12-01）

コミット 6 では、空白文字の印字の期待値を「CLHS 22.1.3.2 により `#\Space`」と決めたが、誤りだった。CLHS 22.1.3.2 は、graphic な標準文字は名前を持っていても `#\` の後に文字そのものを書く、としている。空白は graphic な標準文字なので、正しい印字は `#\ ` である。SBCL 2.4.7 も `#\ ` と印字する（CLISP 2.49.93 は `#\Space`）。

- 原因: 期待値を決めるときに、節の番号だけを見て本文を確かめなかった。テストのコメントにも節の番号しか書いていなかったので、誤読がテストで検出されなかった。
- 対応: chiba-s-siki の `print` を `#\ ` と出すように直し、テストのコメントに CLHS の本文を引いた（引用は、HyperSpec の利用条件を確かめていないので、後に節の題名と規定の内容の日本語の説明に置き換えた）。説明書の第 4 章も直した。変更前の cbcl の出力（`#\ `）が正しかったので、cbcl の空白の表示はコミット 6 の前と同じに戻る。
- 他の期待値の確認: 同じ手順で決めた uninterned シンボル（`#:FOO`）、パッケージ修飾（`OTHER:BAR`、`OTHER::BAZ`。接頭辞は略称ではなく正式な名前）、keyword、`COMMON-LISP-USER` から見えるシンボルは、SBCL 2.4.7 と CLISP 2.49.93 で確かめ、一致した。

