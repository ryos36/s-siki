# chiba-lisp-core と chiba-s-siki の相互 I/F

作成: 2026-12-01

`Sexp` と `Value` の境目の今の形と、各 crate の立ち位置を置く。
2026-12-01 のリファクタリングの経緯、合意した事項とその理由、リファクタリング前の形は
[crate-boundary-refactor.md](crate-boundary-refactor.md) に記録した。

範囲は `Sexp` と `Value` の境目に限る。chiba シリーズ全体の構成に関わる事柄は TODO.md に置く。

## 現状

2026-12-01 のリファクタリング（[crate-boundary-refactor.md](crate-boundary-refactor.md)）の後の形。

### 各 crate の立ち位置

- **chiba-s-siki**: 文字列と S 式（`Sexp`）を相互に変換するライブラリ。構文だけを扱い、単独で使える。
- **chiba-lisp-core**: 評価器の土台。内部形式の `Value`、ヒープ、GC、パッケージを持ち、`Sexp` と `Value` の相互変換を提供する。言語仕様（特殊形式・組み込み関数）は持たない。外から使える API として公開する方針（2026-12-02 に決定）。今の形はその API として成り立っていない（[docs/internal/core-public-api-review.md](../internal/core-public-api-review.md)）。整備は TODO.md の「chiba-lisp-core の公開 API の整備」。
- **chiba-lisp**: 言語仕様（特殊形式・組み込み関数・逆引用符の展開）を chiba-lisp-core に加え、REPL `cbcl` を提供する Lisp 処理系の本体。

### 各 crate の役割

| crate | 持っているもの | 依存先 |
|---|---|---|
| chiba-s-siki | 文字列と `Sexp` の相互変換（`read`/`read_with`/`read_all`/`print`/`print_with`）、reader と printer の設定 | chumsky 0.13 |
| chiba-lisp-core | 内部形式の `Value`、ヒープ、GC、シンボル、パッケージ、環境、`eval`/`apply` の骨格、`Sexp` と `Value` の相互変換（`src/sexp.rs`） | chiba-s-siki（chumsky も間接的に入る） |
| chiba-lisp | 特殊形式、特殊形式と同じ形で注入する演算子（`src/operators.rs`: defun/defmacro/handler-bind/handler-case）、組み込み関数、逆引用符の展開（`src/bridge.rs`）、`Value` の printer（`src/printer.rs`）、REPL `cbcl` | chiba-s-siki、chiba-lisp-core |

### REPL で式を 1 つ評価するときの流れ

```
文字列 → [chiba-s-siki: read] → Sexp
       → [chiba-lisp-core: sexp_to_value_with（逆引用符は chiba-lisp の展開関数を呼ぶ）] → Value
       → [chiba-lisp-core: eval（特殊形式と演算子は chiba-lisp が注入）] → Value
       → [chiba-lisp: printer.rs（リストをたどる）
          + chiba-lisp-core: value_to_sexp + chiba-s-siki: print（アトム）] → 文字列
```

### Sexp と Value の境目

1. `Sexp` と `Value` の対応は chiba-lisp-core が持つ（`chiba_lisp_core::sexp`）。
2. `Sexp` から `Value` はすべての型（ベクタを除く）を扱う。逆引用符の展開は、言語の側（chiba-lisp）から関数として受け取る。
3. `Value` から `Sexp` は、今はアトムだけ。cons、関数オブジェクト、`Marker` はエラー。シンボルは `COMMON-LISP-USER` から見た形にする（`*package*` が無いため固定）。
4. 値の表記の規則は chiba-s-siki の `print` に一本化した。`NIL` も `print` が書く（2026-12-02 から）。例外は `Sexp` にできない値（`#<FUNCTION ...>`、`#<UNBOUND>`）で、chiba-lisp の printer.rs が出す。関数の名前は `print` で書く。

先送りしたもの（cons の変換、大文字・小文字、エスケープ表示、`*package*` など）は TODO.md の各項目（「`*package*`」「共有と循環の扱い」など）を参照。大文字・小文字とエスケープ表示は 2026-12-02 に行った（docs/internal/adr/0003-symbol-case-and-escape.md）。
