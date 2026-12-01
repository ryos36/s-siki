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
  - 非局所脱出は `Vm::exits` で動的な有効性を判定する（block/tagbody を抜けた後にクロージャ越しに参照すると control-error）。special_op は立っているが実体が未登録の特殊形式を書くと、panic ではなく PROGRAM-ERROR がシグナルされる。
  - 逆引用符: chiba-s-siki の `Sexp::Backquote`/`Comma`/`CommaAt` を bridge.rs で `cons`/`append`/`quote` の呼び出し列に展開する。`,@` の展開には組み込み関数 `append`（2引数版のみ）を使う。
  - 組み込み: `+ - * / < > <= >= =`、`car cdr cons list append values eq not null atom consp symbolp funcall`。
- **GC**: mark-sweep。cons・object・env の3アリーナは mark 済みでない `Live` セルを sweep で解放し、再利用リストに積む。symbol は intern 済みなら常に生存扱いという簡略化があるため sweep の対象外（gensym した uninterned シンボルだけが理論上の対象だが見送っている）。`gc-stress` フィーチャで全安全点に全 GC を強制できる。
- **テスト**: `cargo test --workspace` で 276 件（doc テストを除く。chiba-s-siki 54・chiba-lisp-core 98・chiba-lisp 124。chiba-lisp の内訳は単体 103、説明書検証用 `tests/manual_examples.rs` 10、逆引用符の挙動の記録 `tests/backquote_behavior.rs` 7、演算子のシンボルの一致 `tests/operator_symbol_match.rs` 4）。`cargo test --workspace --features chiba-lisp-core/gc-stress` でも全件確認。
- **crate 間の関係の見直し**（2026-12-01、main に取り込み済み。経緯は [docs/design/crate-boundary-refactor.md](docs/design/crate-boundary-refactor.md)）: chiba-lisp-core が chiba-s-siki に依存し、`Sexp` と `Value` の相互変換（`src/sexp.rs`。`Value` から `Sexp` は今はアトムだけ）を持つ。`defun`/`defmacro`/`handler-bind`/`handler-case` は chiba-lisp が COMMON-LISP のシンボルで注入する（`src/operators.rs`）。値の表記の規則は chiba-s-siki の `print` に一本化し、`#:FOO`、`COMMON-LISP::ZZZ` のように表示する（`NIL` は除く）。空白文字は CLHS 22.1.3.2 どおり `#\ `、NUL 文字は SBCL と同じ `#\Nul` と表示する。
- **reader の設定と方針の整理**（2026-12-01）: `ReaderConfig::tools()` を「`ansi()` と 3 点だけが違う設定、恒久的に残す」と定義し直し、0.2.0 との違いを rustdoc に書いた。CLHS が処理系に委ねる箇所の reader・printer は SBCL に合わせる方針と、大文字・小文字の既定（`:upcase`）を決めた（CLAUDE.md の「仕様・設計」）。
- **配布**: 3 crate を crates.io に公開済み（2026-08-07）。chiba-s-siki 0.4.0、chiba-lisp-core 0.0.1、chiba-lisp 0.1.0。git タグ `chiba-s-siki-v0.4.0`、`chiba-lisp-core-v0.0.1`、`chiba-lisp-v0.1.0`。

## やるべきこと（優先順位）

2026-12-01 に、依存関係と影響の大きさから並べた順序（agent の提案。着手前に確認する）。
各項目の詳しい内容は「先送りしたもの」「懸念・注意」の該当項目を見る。
着手の前に決める必要があることは、作業とは分けて「決めること」の節に置く。
項目の番号は他の箇所から参照するので、項目を除いても振り直さない（欠番にする）。Markdown の番号付きリストは番号を振り直して表示するので、使わずに番号を書いた箇条書きにしている（「決めること」の節も同じ）。新しい項目は、置く節にかかわらず、使っていない最大の番号の次を付ける。

着手する順序（2026-12-01 時点）:

- 17（push）→ 18（文字名 `Delete` の確認）→ 1（2026-12-08 以降）
- 「決めること」の 2 → 3 → 「決めること」の 1 → 4 → 5 → 「決めること」の 3 → 6
- その後は C の節の項目を、必要になった順に

### A. すぐ行うこと（作業の土台・小さな修正）

- **1. ローカルのブランチ `refactor/crate-boundary` を削除する（2026-12-08 ごろ）**: コミットはすべて main に入っている（`git merge-base --is-ancestor refactor/crate-boundary main` が成功する）。2026-12-01 に、1 週間ほど残してから削除すると決めた。削除は `git branch -d refactor/crate-boundary`（main に入っていないコミットがあれば拒否される）。
- **17. main を push する**: 2026-12-01 の時点で、origin/main より進んでいる（CLHS の節番号の照合、TODO.md の番号の書き方の変更と、この記録。`git status -sb` で確かめられる）。push するかどうかはユーザが決める。
- **18. 文字名 `Delete` の扱いを SBCL で確かめる**: reader は `#\Delete` を `#\Rubout` と同じ文字（U+007F）として読み、説明書の第 4 章にも使える名前として載っている。`Delete` は CLHS 13.1.7 Character Names の名前（Newline、Space と、半標準の Rubout、Page、Tab、Backspace、Return、Linefeed）に無い。13.1.7 に無い名前は処理系に委ねられているので、CLAUDE.md の方針により SBCL 2.4.7 が `#\Delete` を読むかを確かめ、読まなければ扱いを決める。

### B. 次に取り組む機能（取り組む順）

- **3. 大文字・小文字の扱いとシンボルのエスケープ表示**（SBCL にならう）: `readtable-case`、`*print-case*`、`nil` の綴り、`|foo|` の表示をまとめて行う。REPL の出力が変わるので、次の公開の前、prelude 機構より先に行う。
   - chiba-s-siki の `print` に大文字・小文字の設定を渡す必要があるので、chiba-s-siki の公開 API が変わる。着手の前に「決めること」の 2 を決める。
- **4. prelude 機構**: Lisp で書いた定義を起動時に読み込む仕組み。これができると、`defun`/`defmacro`/`handler-bind`/`handler-case` をマクロとして書き直せる（CLHS 3.1.2.1.2.2 が求めるマクロ定義も用意できる）。`when`/`unless`/`cond` などの標準マクロも足せる。`(:lambda ...)` の判定の問題もここで解消できる。
   - 着手の前に「決めること」の 1 を決める。prelude でマクロを定義するマクロを書くなら、ネストした逆引用符（項目 10）も必要になりうる。
- **5. コンディションシステムの残り**: `restart-case`/`invoke-restart`。prelude 機構（項目 4）の後に行う。prelude ができていればマクロとして書ける部分がある。
- **6. 次の公開（版を上げる）**: 3 で出力がさらに変わるなら、3 の後にまとめて上げる。公開の前に「決めること」の 3 を決める。
   - chiba-s-siki: 0.5.0。`print` の出力が変わった（空白文字と NUL 文字）。0.4.0 にしたときと同じ基準（出力が変わる変更を含むなら 2 番目の数字を上げる。`d6e9052`）を当てる。あわせて `#\Nul` を読む、`tools()` の説明を書き直した。
   - chiba-lisp-core: 0.0.2。API が変わった（`sexp` モジュール、`SpecialTable` のシンボルでの登録など）。
   - chiba-lisp: 0.2.0。出力と評価の挙動が変わった（「懸念・注意」の公開済みの版との違い）。
   - 依存の追従: chiba-lisp-core → chiba-s-siki を `"0.4"` から `"0.5"` に、chiba-lisp → chiba-s-siki を `"0.4"` から `"0.5"` に、chiba-lisp → chiba-lisp-core を `"=0.0.1"` から `"=0.0.2"` に。

### C. その後（必要になった順に。項目の間の関係は次のとおり）

- 7 と 8 は、どちらも `value_to_sexp`（`chiba-lisp-core/src/sexp.rs`）を変える。続けて行うか、まとめて行う。
- 11 は、8 の cons の変換を使う側になりうる。cons の変換の意味づけ（共有構造の扱い）は「使う側が現れてから決める」として先送りしたので、11 を 8 より先に行う。
- 10 のうちネストした逆引用符は、4（prelude）で必要になりうる。
- 9、12〜16 は、他の項目と関係しない。

- **7. `*package*`（現在のパッケージ）**: `in-package` などを入れるとき。`Sexp` と `Value` の変換の見直しを伴う。
- **8. 共有と循環の扱い**: `Value` から `Sexp` への cons の変換、`*print-circle*` 相当、循環したリストを表示すると止まらない問題。
- **9. CLOS 相当の型階層**: 今のコンディション型の一致判定は名前比較のみ（`ERROR`/`CONDITION`/`T` が万能一致、それ以外はコンディションの `:kind` と型指定子の名前が一致するかだけを見る）。
- **10. 言語機能の不足分**: `&aux`・`&key` の明示的キーワード指定、`setf`（`symbol-macrolet` の名前への `setq` もこれで解消）、`handler-bind` のハンドラ実行中の取り決め、ネストした逆引用符。
- **11. `Sexp` を操作する関数の置き場所**: `car`/`mapcar`/`getf` などを `Sexp` に対して使う関数。
- **12. 文書の出力例を自動で照合する仕組み**: 出発点として `tools/doccheck.py`（`cbcl>` の例を取り出して REPL で実行し、載っている出力と比べる）と `tools/compare.py`（2 回分の結果を比べる）がある。2026-12-01 の照合に使ったもの。どちらも Python で、cargo test に含まれず CI では動かないので、手で実行しないと照合されない。最終的には cargo test の中で動き、CI で毎回確かめられる形にする。
- **13. GC**: symbol アリーナの sweep（今は intern 済みなら常時生存）。
- **14. REPL 履歴**: 上矢印での入力履歴呼び出しなど（複数行入力は対応済み）。
- **15. エラー文言**: chumsky のエラー文言が素っ気ない／英語のまま。
- **16. 複数エラー（タグなしリスト）の経路のテスト**。

## 決めること

作業に着手する前に決める必要があること。決めるのはユーザ。

- **1. 逆引用符の扱い**（項目 4 の前）: 逆引用符の展開の置き場所（今は chiba-lisp の `src/bridge.rs`）と、`,` による逆引用符の展開（評価を含む）と template への置き換え（評価を含まない）を 1 つの仕組みにするか別にするか。
- **2. `print` に設定を渡す API の形**（項目 3 の前）: chiba-s-siki に `print_with` のような関数を足すか、既存の `print` を変えるか。版は、どちらにしても次の公開で 0.5.0 になる（項目 6）ので、版ではなく API の形として決める。
- **3. chiba-lisp-core の位置づけ**（項目 6 の前）: 内部用（0.0.x）のままにするか、外部から使う土台として公開するか。

## 先送りしたもの（2026-12-01 の crate 間の関係の見直し）

経緯は [docs/design/crate-boundary-refactor.md](docs/design/crate-boundary-refactor.md) を参照。

- **大文字・小文字の扱い**: `readtable-case`、`*print-case*`、`nil` の綴りは、すべて SBCL にならう方針。既定は SBCL と同じ `:upcase`（2026-12-01 に決定。CLAUDE.md の「仕様・設計」）。区別するモードは設定で選べるようにする。実装は先送り。
  - 関連する現状: chiba-s-siki は `(car nil)` を `(CAR nil)` と印字する（reader は大文字に変換するが、`Sexp::Nil` の綴りは `nil` に固定）。cbcl は `NIL` を chiba-lisp 側で出している。
  - 設定を入れるときは、「`readtable-case` と `*print-case*` が `:upcase`」という前提で書いた printer のテストの期待値を見直す。
- **シンボルのエスケープ表示**: `|...|` と `\` によるエスケープを、chiba-s-siki の `print` も cbcl も出さない。`|foo|` と読んだシンボルが `foo` と表示され、読み直すと `FOO` になる（CLHS 22.1.3.3 との食い違い）。`print` に大文字・小文字の設定を渡す必要があるので、大文字・小文字の扱いと一緒に行う。
- **マクロ関連**:
  - 逆引用符の扱い（「決めること」の 1）
  - prelude 機構（「やるべきこと」の 4）
  - `defun` などを特殊形式として実装するときは、同じ内容のマクロ定義も用意する（CLHS 3.1.2.1.2.2）
- **chiba-lisp-core の位置づけ**: 「決めること」の 3。
- **`Value` から `Sexp` への cons の変換**: 今はアトムだけで、cons はエラー。共有構造（同じ cons を複数の場所から参照するもの）の扱いが未決。`Sexp` は木なので共有を表せず、複製すると 2 の n 乗の大きさになりうる。`*print-circle*`（印字の設定）とは別の問題で、`Sexp` に共有を表す型が無い限り解消しない。
- **`*print-circle*` 相当**: 共有と循環を `#n=`/`#n#` で表示する。SBCL にならう方針で先送り。
- **循環したリストの表示**: 表示すると止まらない。
- **`*package*`（現在のパッケージ）が無い**: `Value` から `Sexp` への変換は、シンボルを修飾するかどうかを `COMMON-LISP-USER` から見えるかで決めている。`*package*` を入れるときに、この変換と、`Sexp` から `Value` への変換（無印のシンボルの intern 先）を見直す。
- **演算子の位置の `lambda` の判定**: 名前だけを比べているので、`(:lambda ...)` も `lambda` として動く。

## 懸念・注意

運用上の懸念（2026-12-01）:

- **TODO.md の「達成済み」の節**: 「TODO.md には TODO だけを書く」という規則と合っていない。置き場所（README、docs/ など）を決めて移すかどうかは未決。
- **CLHS の本文を引用しない、という取り決めの置き場所**: 2026-12-01 に、コメントと文書には CLHS の英文を引用せず、節番号・節の題名・規定の内容の日本語の説明を書くと決めた。理由は、HyperSpec の利用条件（LispWorks の `Front/Help.htm#Legal`。一部の複製・改変・派生物を認めておらず、短い引用には触れていない）を確かめておらず、公開した版からは引用を取り除けないため。この取り決めは今 TODO.md にしか書いていない。CLAUDE.md の「仕様・設計」に移すかどうかは未決。
- **2026-12-01 の CLHS の照合で読んだ本文の範囲**: 本文は、ページを取得するエージェントが返した要約と短い抜粋で読んだ（利用条件の扱いから、ページ全体の原文は返らなかった）。コメントに書いた規定の内容は、この要約と抜粋に基づいている。原文の全体で読み直してはいない。

注意:

- **公開済みの版とリポジトリの最新の違い**: 公開済みの各版の中では、説明書と挙動は一致している。食い違うのは、crates.io の説明を読んだ人がリポジトリの最新を使う場合（またはその逆）。次の公開を急ぐ理由にはならない。違いは次のとおり。
  - chiba-lisp 0.1.0 との違い: uninterned シンボルを `#:FOO` と表示する。パッケージ修飾を付けて表示する（`COMMON-LISP::ZZZ`）。NUL 文字を `#\Nul` と表示する（0.1.0 は名前を付けずに文字そのものを出す）。`defun`、`defmacro`、`handler-bind`、`handler-case` の 4 つを keyword（`(:defun ...)`）や uninterned シンボル（`(#:defun ...)`）で書くと、どれも `UNDEFINED-FUNCTION` になる（0.1.0 は名前だけを比べるので動く）。
  - 3 crate の公開済みの版に共通: ソースのコメントと CLAUDE.md で、`#\` の構文の根拠を CLHS 2.4.8.5 としている（正しくは 2.4.8.1。2.4.8.5 は `#:` の節）。リポジトリの最新では直した。挙動には関係しない。
  - chiba-s-siki 0.4.0 との違い: 空白文字を `#\ ` と印字する（0.4.0 は `#\Space`）。NUL 文字を `#\Nul` と印字する（0.4.0 は `#\Null`）。`#\Nul` を読める（`#\Null` も引き続き読めるので、読む側の互換性は保たれている）。

既知の制限:

- ネストしたバッククォート（`` ``x``` のような二重の逆引用符）は、内側の `,`/`,@` がどちらのバッククォートに属するかを深さで区別する必要があり未対応（エラーになる）。
- `&aux`・`&key` の明示的キーワード指定 `((:kw var) ...)` は未対応（エラーになる）。
- `symbol-macrolet` の名前への `setq` は setf の仕組みが無いため未対応（PROGRAM-ERROR）。
- `handler-bind` は ANSI の「ハンドラ実行中は自分自身より内側のハンドラを無効にする」という取り決めまでは実装していない。同じ型のコンディションをハンドラの中で signal し直すと自分自身に再度一致しうる。
- 複数エラー（タグなしリスト）の経路は未テスト。
- `Sexp` のまま `car`/`mapcar`/`getf` などで操作する関数は、chiba-s-siki・chiba-lisp-core・chiba-lisp のどれにも無い。`Sexp` を扱う外部の利用者は各自で実装することになる。置き場所は未定。
