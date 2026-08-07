# 組み込み関数 一覧（22個）

正本は `chiba-lisp/src/runtime.rs` の `boot()` にある `install_builtin` 呼び出し。
これがすべてで、他に組み込み関数は無い。無いものの一覧は [13-limitations.md](../manual/13-limitations.md) を参照。

## 数値（`chiba-lisp/src/numeric.rs`）

| 名前 | 引数 | 挙動 |
|---|---|---|
| `+` | 可変長（0個可） | 0個で `0`。fixnum のオーバーフローは `ARITHMETIC-ERROR`（bignum が無い）。float が混ざると float に昇格 |
| `-` | 可変長（1個以上） | 0個は `PROGRAM-ERROR`、1個なら符号反転 |
| `*` | 可変長（0個可） | 0個で `1`。オーバーフローは `ARITHMETIC-ERROR` |
| `/` | 可変長（1個以上） | 0個は `PROGRAM-ERROR`、1個なら逆数。0除算は `DIVISION-BY-ZERO`。**割り切れないときは比（ratio）ではなく float になる**（`(/ 1 2)` → `0.5`） |
| `<` `>` `<=` `>=` `=` | 可変長（1個以上） | 連鎖比較（`(< 1 2 3)` は `1<2` かつ `2<3` を意味し `T`）。内部で f64 に変換して比較する |

数値以外を渡すと `TYPE-ERROR` になる。

## cons・述語・その他（`chiba-lisp/src/builtins.rs`）

| 名前 | 引数 | 挙動 |
|---|---|---|
| `CAR` | 1個 | `(car nil)` は `nil`。cons でも nil でもなければ `TYPE-ERROR` |
| `CDR` | 1個 | 同上 |
| `CONS` | ちょうど2個 | |
| `LIST` | 可変長 | |
| `APPEND` | **ちょうど2個** | 可変長 append は未実装。逆引用符の `,@` 展開はこの2引数版を使う |
| `VALUES` | 可変長 | 引数をそのまま多値にする |
| `EQ` | 2個 | 同一性比較 |
| `NOT` | 1個 | nil のときだけ `T` |
| `NULL` | 1個 | `NOT` と同じ実装 |
| `ATOM` | 1個 | |
| `CONSP` | 1個 | |
| `SYMBOLP` | 1個 | |
| `FUNCALL` | 1個以上 | 0個は `PROGRAM-ERROR`。**`APPLY` は無い**ので可変長引数を1回で渡すことはできない |

いずれも COMMON-LISP パッケージに intern・export されており、COMMON-LISP-USER から継承で見える。
