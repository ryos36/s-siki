# 変更履歴（chiba-lisp-core）

この crate の、公開した版ごとの変更点。0.0.2 より前の版の変更点は、この一覧に無い。

## 0.0.2

### 互換性の無い変更

- chiba-s-siki 0.5 に依存するようになった。
- `defun`、`defmacro`、`handler-bind`、`handler-case` の実装を、この crate の `eval` から外した。言語の側（chiba-lisp）が、`SpecialTable` にシンボルを鍵にして登録する。
  - そのため、この 4 つは COMMON-LISP のシンボルと一致したときだけ動く。0.0.1 は名前だけを比べていたので、keyword（`(:defun ...)`）や uninterned シンボル（`(#:defun ...)`）で書いても動いていた。
- `SpecialTable::empty` は `const fn` ではなくなった。

### 追加

- `sexp` モジュール: chiba-s-siki の `Sexp` と `Value` の相互変換。
  - `sexp_to_value`、`sexp_to_value_with`: `Sexp` を `Value` にする。逆引用符の展開は、呼び出し側から関数（`BackquoteExpander`）として受け取る。
  - `value_to_sexp`: `Value` を `Sexp` にする。今はアトムだけを扱い、cons、関数オブジェクト、`Marker` はエラーにする。
- `SpecialTable::set_by_symbol` と `SpecialTable::get_by_symbol`: 特殊形式の表に、シンボルを鍵にして演算子を登録し、引く。

### その他

- ソースのコメントを、今のコードの説明に直した。
