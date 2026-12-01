# s-siki / chiba-lisp — 状況メモ

最終更新: 2026-12-01

セッションをまたいで再開できるよう、進捗・todo・懸念を記録する生きたドキュメント。
概要・構成・コマンド・設計ルールは [CLAUDE.md](CLAUDE.md) を参照（重複を避けるためここには書かない）。

## 達成済み

- **reader・printer・エラーの S式**（chiba-s-siki）: 仕様は CLAUDE.md の「仕様・設計」に書いてある。read の後に print し、その結果を再び read する往復一致を確認している。
- **REPL**: `cbcl`。プロンプト `cbcl> `、`(quit)` / EOF で終了。read → `Sexp` から `Value` への変換 → eval → print。閉じていない括弧などで1行に収まらない入力は、閉じるまで次の行を読み足す（reader のエラーが `:found nil` のときだけ）。
- **ファイル実行**: `cbcl ファイルパス` でファイル中の全フォームを順に評価する（`read_all` を使う）。
- **eval（評価器）**: `chiba-lisp-core`（値・ヒープ・GC・シンボル・パッケージ・環境・制御の型）＋ `chiba-lisp`（特殊形式・組み込み関数・橋渡し）の2層構成。PAIP の25個の特殊形式が揃った: `quote` `function` `setq` `if` `block` `return-from` `tagbody` `go` `catch` `throw` `let` `let*` `symbol-macrolet` `flet` `labels` `macrolet` `multiple-value-call` `multiple-value-prog1` `progn` `progv` `unwind-protect` `locally` `the` `load-time-value` `eval-when`。加えて `defun`/`defmacro`（再帰・マクロ展開）、`handler-bind`/`handler-case`（コンディション処理。`restart-case` は未対応）、演算子位置の `(lambda ...)` 即時呼び出しに対応。
  - ラムダリストは `&optional`（デフォルト値・supplied-p）/`&rest`/`&key`（未知キーワード拒否）まで対応。
  - `flet`/`labels`/`macrolet` はレキシカルな関数の名前空間（`Env.functions`）を使う。`symbol-macrolet` は変数と同じ環境チェーンを1段ずつ揃って辿るので、内側の `let` が外側のシンボルマクロを正しく隠す。
  - `handler-bind`/`handler-case` は ANSI では特殊形式ではなくマクロだが、defmacro で書ける prelude 機構がまだ無いので、`defun`/`defmacro` と同じく特殊形式と同じ形で chiba-lisp から注入している（`chiba-lisp/src/operators.rs`）。
  - 非局所脱出は `Vm::exits` で動的な有効性を判定する（block/tagbody を抜けた後にクロージャ越しに参照すると control-error）。special_op は立っているが実体が未登録の特殊形式を書くと、panic ではなく PROGRAM-ERROR がシグナルされる。
  - 逆引用符: chiba-s-siki の `Sexp::Backquote`/`Comma`/`CommaAt` を bridge.rs で `cons`/`append`/`quote` の呼び出し列に展開する。`,@` の展開には組み込み関数 `append`（2引数版のみ）を使う。
  - 組み込み: `+ - * / < > <= >= =`、`car cdr cons list append values eq not null atom consp symbolp funcall`。
- **GC**: mark-sweep。cons・object・env の3アリーナは mark 済みでない `Live` セルを sweep で解放し、再利用リストに積む。symbol は intern 済みなら常に生存扱いという簡略化があるため sweep の対象外（gensym した uninterned シンボルだけが理論上の対象だが見送っている）。`gc-stress` フィーチャで全安全点に全 GC を強制できる。
- **テスト**: `cargo test --workspace` で 274 件（doc テストを除く。chiba-s-siki 54・chiba-lisp-core 98・chiba-lisp 122。chiba-lisp の内訳は単体 101、説明書検証用 `tests/manual_examples.rs` 10、逆引用符の挙動の記録 `tests/backquote_behavior.rs` 7、演算子のシンボルの一致 `tests/operator_symbol_match.rs` 4）。`cargo test --workspace --features chiba-lisp-core/gc-stress` でも全件確認。
- **crate 間の関係の見直し**（2026-12-01、main に取り込み済み。経緯は [docs/design/crate-boundary-refactor.md](docs/design/crate-boundary-refactor.md)）: chiba-lisp-core が chiba-s-siki に依存し、`Sexp` と `Value` の相互変換（`src/sexp.rs`。`Value` から `Sexp` は今はアトムだけ）を持つ。`defun`/`defmacro`/`handler-bind`/`handler-case` は chiba-lisp が COMMON-LISP のシンボルで注入する（`src/operators.rs`）。値の表記の規則は chiba-s-siki の `print` に一本化し、`#:FOO`、`COMMON-LISP::ZZZ` のように表示する（`NIL` は除く）。空白文字は CLHS 22.1.3.2 どおり `#\ `、NUL 文字は SBCL と同じ `#\Nul` と表示する。
- **reader の設定と方針の整理**（2026-12-01）: `ReaderConfig::tools()` を「`ansi()` と 3 点だけが違う設定、恒久的に残す」と定義し直し、0.2.0 との違いを rustdoc に書いた。CLHS が処理系に委ねる箇所の reader・printer は SBCL に合わせる方針と、大文字・小文字の既定（`:upcase`）を決めた（CLAUDE.md の「仕様・設計」）。
- **配布**: 3 crate を crates.io に公開済み（2026-08-07）。chiba-s-siki 0.4.0、chiba-lisp-core 0.0.1、chiba-lisp 0.1.0。git タグ `chiba-s-siki-v0.4.0`、`chiba-lisp-core-v0.0.1`、`chiba-lisp-v0.1.0`。

## やるべきこと（優先順位）

2026-12-01 に、依存関係と影響の大きさから並べた順序（agent の提案。着手前に確認する）。
各項目の詳しい内容は「先送りしたもの」「懸念・注意」の該当項目を見る。

### A. すぐ行うこと（作業の土台・小さな修正）

1. **main を push する**: 2026-12-01 のコミット（crate 間の関係の見直し、表示の修正、`tools()` の定義し直し、方針の記録など）は main にあるが、まだ push していない（2026-12-01 の終わりの時点で origin/main より 17 コミット先）。push はユーザが判断する。
2. **REPL が行末の `#\ ` を読めない問題を直す**: 入力の行の前後の空白を取り除く処理（`chiba-lisp/src/lib.rs` の `buffer.trim()`）が、空白文字のリテラルの空白まで取り除いている（「懸念・注意」の既知の制限）。空白文字を `#\ ` と表示するようにしたので、表示した結果を REPL にそのまま入力し直せないことになる。

### B. 次に取り組む機能（後の項目の土台になる順）

3. **prelude 機構**: Lisp で書いた定義を起動時に読み込む仕組み。これができると、`defun`/`defmacro`/`handler-bind`/`handler-case` をマクロとして書き直せる（CLHS 3.1.2.1.2.2 が求めるマクロ定義も用意できる）。`when`/`unless`/`cond` などの標準マクロも足せる。`(:lambda ...)` の判定の問題もここで解消できる。
   - 着手前に決めること: 逆引用符の展開の置き場所、`,` による置き換えの仕組み（「先送りしたもの」のマクロ関連）。prelude でマクロを定義する macro を書くなら、ネストした逆引用符（「懸念・注意」）も必要になりうる。
4. **大文字・小文字の扱いとシンボルのエスケープ表示**（SBCL にならう）: `readtable-case`、`*print-case*`、`nil` の綴り、`|foo|` の表示をまとめて行う。REPL の出力が変わるので、次の公開の前に行う。
5. **コンディションシステムの残り**: `restart-case`/`invoke-restart`。prelude ができていればマクロとして書ける部分がある。
6. **次の公開（版を上げる）**: 3 crate とも上げる。chiba-s-siki（空白文字と NUL 文字の印字が変わった、`#\Nul` を読む、`tools()` の説明）、chiba-lisp-core（API が変わった）、chiba-lisp（出力が変わった）。4 で出力がさらに変わるなら、4 の後にまとめて上げる。公開の前に chiba-lisp-core の位置づけ（内部用のままか、土台か）を決める。

### C. その後（互いに独立。必要になった順に）

7. **`*package*`（現在のパッケージ）**: `in-package` などを入れるとき。`Sexp` と `Value` の変換の見直しを伴う。
8. **共有と循環の扱い**: `Value` から `Sexp` への cons の変換、`*print-circle*` 相当、循環したリストを表示すると止まらない問題。
9. **CLOS 相当の型階層**: 今のコンディション型の一致判定は名前比較のみ（`ERROR`/`CONDITION`/`T` が万能一致、それ以外はコンディションの `:kind` と型指定子の名前が一致するかだけを見る）。
10. **言語機能の不足分**: `&aux`・`&key` の明示的キーワード指定、`setf`（`symbol-macrolet` の名前への `setq` もこれで解消）、`handler-bind` のハンドラ実行中の取り決め、ネストした逆引用符。
11. **`Sexp` を操作する関数の置き場所**: `car`/`mapcar`/`getf` などを `Sexp` に対して使う関数。
12. **文書の出力例を自動で照合する仕組み**: 2026-12-01 はスクラッチパッドに置いたその場限りのスクリプト（`cbcl>` の例を取り出して REPL で実行し、載っている出力と比べるもの）で照合した。スクラッチパッドは消えるので、作り直すことになる。
13. **GC**: symbol アリーナの sweep（今は intern 済みなら常時生存）。
14. **REPL 履歴**: 上矢印での入力履歴呼び出しなど（複数行入力は対応済み）。
15. **エラー文言**: chumsky のエラー文言が素っ気ない／英語のまま。
16. **複数エラー（タグなしリスト）の経路のテスト**。

## 先送りしたもの（2026-12-01 の crate 間の関係の見直し）

経緯は [docs/design/crate-boundary-refactor.md](docs/design/crate-boundary-refactor.md) を参照。

- **大文字・小文字の扱い**: `readtable-case`、`*print-case*`、`nil` の綴りは、すべて SBCL にならう方針。既定は SBCL と同じ `:upcase`（2026-12-01 に決定。CLAUDE.md の「仕様・設計」）。区別するモードは設定で選べるようにする。実装は先送り。
  - 関連する現状: chiba-s-siki は `(car nil)` を `(CAR nil)` と印字する（reader は大文字に変換するが、`Sexp::Nil` の綴りは `nil` に固定）。cbcl は `NIL` を chiba-lisp 側で出している。
  - 設定を入れるときは、「`readtable-case` と `*print-case*` が `:upcase`」という前提で書いた printer のテストの期待値を見直す。
- **シンボルのエスケープ表示**: `|...|` と `\` によるエスケープを、chiba-s-siki の `print` も cbcl も出さない。`|foo|` と読んだシンボルが `foo` と表示され、読み直すと `FOO` になる（CLHS 22.1.3.3 との食い違い）。`print` に大文字・小文字の設定を渡す必要があるので、大文字・小文字の扱いと一緒に行う。
- **マクロ関連**:
  - 逆引用符の展開の置き場所（今は chiba-lisp の `src/bridge.rs`）
  - `,` による逆引用符の展開（評価を含む）と、template への置き換え（評価を含まない）を、1 つの仕組みにするか別にするか
  - prelude 機構（「やるべきこと」の 3）
  - `defun` などを特殊形式として実装するときは、同じ内容のマクロ定義も用意する（CLHS 3.1.2.1.2.2）
- **chiba-lisp-core の位置づけ**: 内部用（0.0.x）のままにするか、外部から使う土台として公開するか。crate の境目の整理の後に決める。
- **`Value` から `Sexp` への cons の変換**: 今はアトムだけで、cons はエラー。共有構造（同じ cons を複数の場所から参照するもの）の扱いが未決。`Sexp` は木なので共有を表せず、複製すると 2 の n 乗の大きさになりうる。`*print-circle*`（印字の設定）とは別の問題で、`Sexp` に共有を表す型が無い限り解消しない。
- **`*print-circle*` 相当**: 共有と循環を `#n=`/`#n#` で表示する。SBCL にならう方針で先送り。
- **循環したリストの表示**: 表示すると止まらない。
- **`*package*`（現在のパッケージ）が無い**: `Value` から `Sexp` への変換は、シンボルを修飾するかどうかを `COMMON-LISP-USER` から見えるかで決めている。`*package*` を入れるときに、この変換と、`Sexp` から `Value` への変換（無印のシンボルの intern 先）を見直す。
- **演算子の位置の `lambda` の判定**: 名前だけを比べているので、`(:lambda ...)` も `lambda` として動く。
- **文書の出力例の照合**: `chiba-lisp/README.md` と、`docs/manual/` のうち `tests/manual_examples.rs` が検証していない例を、自動で照合する仕組みが無い。
- **版**: chiba-lisp-core（API が変わる）と chiba-lisp（出力が変わる）は、次の公開時に版を上げる。

## 懸念・注意

運用上の懸念（2026-12-01）:

- **作業がローカルにしか無い**: 2026-12-01 のコミットは main に取り込んだが push していない。ディスクの故障などで失われうる（「やるべきこと」の 1）。
- **公開済みの版と、リポジトリの出力が違う**: crates.io の chiba-lisp 0.1.0 の説明書・README は、表示の変更（`#:FOO`、`COMMON-LISP::ZZZ` など）の前の出力のまま。chiba-s-siki 0.4.0 の `print` は空白文字を `#\Space`、NUL 文字を `#\Null` と出す。次の公開までは、公開版とリポジトリで表示が違う。
- **CLHS の節番号だけを根拠にした記述**: 空白文字の印字では、CLHS の節番号だけを見て期待値を決め、本文と逆のことをテストに書いていた（docs/design/crate-boundary-refactor.md の「訂正」）。コードとテストのコメントには、CLHS の節番号を挙げた箇所が 23 か所ある。本文と照合していない箇所が他にもありうる。今後、CLHS を根拠に期待値を決めるときは本文を引き、SBCL でも確かめる。
- **TODO.md の「達成済み」の節**: 「TODO.md には TODO だけを書く」という規則と合っていない。置き場所（README、docs/ など）を決めて移すかどうかは未決。
- **やるべきことの優先順位は agent の提案**: 2026-12-01 に依存関係から並べたもので、確認を受けていない。

既知の制限:

- REPL は入力の行の前後の空白を取り除いてから読むので、行の最後が `#\ `（空白文字）の入力は `#\` で途切れたと見なされ、次の行を待ってしまう（`(list #\  1)` のようにリストの中なら読める）。
- ネストしたバッククォート（`` ``x``` のような二重の逆引用符）は、内側の `,`/`,@` がどちらのバッククォートに属するかを深さで区別する必要があり未対応（エラーになる）。
- `&aux`・`&key` の明示的キーワード指定 `((:kw var) ...)` は未対応（エラーになる）。
- `symbol-macrolet` の名前への `setq` は setf の仕組みが無いため未対応（PROGRAM-ERROR）。
- `handler-bind` は ANSI の「ハンドラ実行中は自分自身より内側のハンドラを無効にする」という取り決めまでは実装していない。同じ型のコンディションをハンドラの中で signal し直すと自分自身に再度一致しうる。
- 複数エラー（タグなしリスト）の経路は未テスト。
- `Sexp` のまま `car`/`mapcar`/`getf` などで操作する関数は、chiba-s-siki・chiba-lisp-core・chiba-lisp のどれにも無い。`Sexp` を扱う外部の利用者は各自で実装することになる。置き場所は未定。
