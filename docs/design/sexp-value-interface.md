# chiba-lisp-core と chiba-s-siki の相互 I/F

作成: 2026-12-01

この文書は 2 つの部分からなる。

- **現状（事実）**: 2026-12-01 時点（リファクタリングの前）の事実の整理。
- **合意した方針**: 2026-12-01 に合意した内容。

範囲は `Sexp` と `Value` の境目に限る。chiba シリーズ全体の構成に関わる事柄は TODO.md に置く。

## 現状（事実）

### 各 crate の役割

| crate | 公開版 | 持っているもの | 依存先 |
|---|---|---|---|
| chiba-s-siki | 0.4.0 | 文字列と `Sexp` の相互変換（`read`/`read_all`/`print`）、reader の設定 | chumsky 0.13 |
| chiba-lisp-core | 0.0.1（内部用と宣言） | 内部形式の `Value`、ヒープ、GC、シンボル、パッケージ、環境、`eval`/`apply` の骨格 | なし |
| chiba-lisp | 0.1.0 | 特殊形式、組み込み関数、`Sexp` から `Value` への変換（`src/bridge.rs`）、`Value` の printer（`src/printer.rs`）、REPL `cbcl` | chiba-s-siki、chiba-lisp-core（chiba-s-siki を通じて chumsky も入る） |

依存先は各 crate の `Cargo.toml` の `[dependencies]` に書かれたもの（間接的な依存は括弧内に注記）。chiba-lisp-core を chiba-s-siki に依存させると、chiba-lisp-core にも chumsky が間接的に入る。

### REPL で式を 1 つ評価するときの流れ

```
文字列 → [chiba-s-siki: read] → Sexp
       → [chiba-lisp: bridge.rs] → Value
       → [chiba-lisp-core: eval] → Value
       → [chiba-lisp: printer.rs] → 文字列
```

### Sexp と Value の境目の今の形

直すかどうかは、この節では扱わない（「合意した方針」を参照）。

1. **`Sexp` と `Value` の対応は chiba-lisp-core の外側にある**: chiba-lisp-core の内部形式（`Value`）と外部表現（`Sexp`）の対応は chiba-lisp が持つ。chiba-lisp-core 単独では、`Sexp` から値を作ることも、値を `Sexp` にすることもできない。
2. **変換は一方向だけ**: `Sexp` から `Value` はあるが、`Value` から `Sexp` は無い。
3. **printer は 2 つある**: chiba-s-siki の `print` と chiba-lisp の `printer.rs` が、同じ表記の規則を別々に実装している。

### 設計判断の記録

ADR は無く、コミットメッセージと crate の説明にだけ記録がある。

- GC が守るべき約束事を chiba-lisp-core の中だけに閉じ込め、単体で検証できるようにする（`0704ab6`）
- 特殊形式の実体は chiba-lisp が起動時に注入する。chiba-lisp-core は言語仕様を持たない（`985aa60`）
- chiba-lisp-core は内部用であり、外部からの直接利用は想定しない（`Cargo.toml`、README、説明書の第 15 章）

chiba-lisp-core を chiba-s-siki に依存させない、という判断はしていない。今の構成は、実装を進めた結果としてそうなっている。

## 合意した方針（2026-12-01）

経緯、理由、選ばなかった案は [crate-boundary-refactor.md](crate-boundary-refactor.md) に記録した。

1. chiba-lisp-core が chiba-s-siki に依存する。
2. `Sexp` と `Value` の相互変換は chiba-lisp-core が持つ。
   - `Sexp` から `Value`: `bridge.rs` から移す
   - `Value` から `Sexp`: 新設する。今回はアトムだけで、cons はエラーにする
3. 読み戻せない値（関数オブジェクトなど）は、`Value` から `Sexp` への変換でエラーにする。`Sexp` の型は変えない。
4. 値の表記の規則は chiba-s-siki の `print` に任せる。リストをたどるのは chiba-lisp 側で行う。`nil` は対象から外し、cbcl は `NIL` と表示する。
5. 逆引用符の展開は、今回は chiba-lisp に残す（置き場所は未決。TODO.md を参照）。

### 方針を適用した後の各 crate の立ち位置

- **chiba-s-siki**: 文字列と S 式（`Sexp`）を相互に変換するライブラリ。構文だけを扱い、単独で使える。
- **chiba-lisp-core**: 評価器の土台。内部形式の `Value`、ヒープ、GC、パッケージを持ち、`Sexp` と `Value` の相互変換を提供する。言語仕様（特殊形式・組み込み関数）は持たない。
- **chiba-lisp**: 言語仕様（特殊形式・組み込み関数・逆引用符の展開）を chiba-lisp-core に加え、REPL `cbcl` を提供する Lisp 処理系の本体。

### 未決のこと

TODO.md の「先送りしたもの」を参照。
