# s-siki / chiba-lisp

Rust で作る Common Lisp 風の small lisp。S式ライブラリ＋評価器中核＋ lisp 本体の 3 crate 構成。

**やるべきこと・決めること・懸念は [TODO.md](TODO.md) に集約**（セッション再開時はまず TODO.md を読む）。
この CLAUDE.md は変わりにくい概要・コマンド・設計ルールを置く。

## 構成

cargo workspace（ルートに virtual manifest の `Cargo.toml`）。`lexpr-viewer/` `winnow-viewer/` は比較用プロトタイプのため workspace から除外している。

- `chiba-s-siki/` … S式ライブラリ（lib crate, import 名 `chiba_s_siki`）。**構文だけ**を担当し、意味づけ（シンボルのインターン等）はしない
  - `src/ast.rs` … `Sexp` 型（`#[non_exhaustive]`。Nil/Symbol/Keyword/Qualified/Uninterned/Int/Float/Str/Char/List/Dotted/Vector/Backquote/Comma/CommaAt）
  - `src/reader.rs` … 文字列を Sexp に変換（chumsky 0.13 でリスト・文字列等の構造を、トークン蓄積+解釈でシンボル・数値等を読む）
  - `src/config.rs` … `ReaderConfig`/`ReadtableCase` と `PrinterConfig`/`PrintCase`（既定は ANSI 準拠。`tools()` は `ansi()` と 3 点（大文字・小文字、C 風基数、ベクタ・文字・逆引用符）だけが違う設定で、恒久的に残す。0.2.0 との違いは `tools()` の rustdoc に書いてある）
  - `src/printer.rs` … Sexp を文字列に変換（Common Lisp 風）
  - `src/lib.rs` … 公開 API `read`/`read_with`/`read_all`/`print`/`print_with` ＋ エラーの S式化
- `chiba-lisp-core/` … 評価器のランタイム中核（lib crate, import 名 `chiba_lisp_core`）。言語仕様（特殊形式・組み込み関数）は持たない。外から使える API として公開する方針（2026-12-02 に決定。整備は TODO.md の「chiba-lisp-core の公開 API の整備」。crate の Cargo.toml・README と説明書の第 15 章は、まだ「内部用」と書いている）
  - `src/value.rs` `src/cons.rs` `src/object.rs` `src/symbol.rs` `src/package.rs` `src/env.rs` `src/function.rs` `src/values.rs` `src/control.rs` … 値・ヒープ・シンボル・パッケージ・環境・関数・多値・非局所脱出の型
  - `src/sexp.rs` … chiba-s-siki の `Sexp` と `Value` の相互変換（`Value` から `Sexp` は今はアトムだけ）。chiba-lisp-core は chiba-s-siki に依存する
  - `src/gc/` … GC。値は arena（添字参照）に置き、根はシャドースタック（`RootStack`）で明示管理。安全点は Alloc と EvalStep の2種類のみ。mark-sweep（cons・object・env の3アリーナ）。`gc-stress` フィーチャで全安全点に全 GC + 検証を強制できる
  - `src/eval.rs` … eval/apply の骨格。`vm.specials`（`SpecialTable`）を通じて chiba-lisp が特殊形式を注入する
  - `src/boot.rs` … `COMMON-LISP`/`KEYWORD`/`COMMON-LISP-USER` の3パッケージと `NIL`/`T`/25個の特殊形式シンボルを揃えた `Vm` を作る
- `chiba-lisp/` … lisp 本体（lib + bin、実行ファイル名 `cbcl`）。特殊形式の実装・組み込み関数・S式との橋渡しを持つ
  - `src/bridge.rs` … 逆引用符の展開。展開する関数を chiba-lisp-core の `Sexp` から `Value` への変換に渡す
  - `src/special.rs` … ANSI の 25 個の特殊形式の実装
  - `src/operators.rs` … ANSI ではマクロだが特殊形式と同じ形で注入する演算子（defun/defmacro/handler-bind/handler-case）。`runtime.rs` が COMMON-LISP のシンボルで登録する
  - `src/numeric.rs` `src/builtins.rs` … 組み込み関数
  - `src/printer.rs` … `Value` を文字列に変換（リストはここでたどり、アトムの表記は `NIL` も含めて chiba-s-siki の `print` に任せる。`Sexp` にできない値の `#<FUNCTION ...>` と `#<UNBOUND>` はここで出す）
  - `src/runtime.rs` … `chiba_lisp_core::boot::make_vm` に特殊形式・組み込み関数を配線した `Vm` を作る
  - `src/lib.rs` … REPL 本体（`repl`）。`src/main.rs` は標準入出力に繋ぐだけ
- `lexpr-viewer/` `winnow-viewer/` … ライブラリ選定の比較プロトタイプ（参考保存。本体ではない）

名前: パッケージ `chiba-lisp` / 実行ファイル `cbcl` / ライブラリ import 名 `chiba_s_siki` / `chiba_lisp_core`。

## ドキュメント（`docs/`）

- `docs/design/` … 設計方針と、その経緯の記録
  - `sexp-value-interface.md` … chiba-lisp-core と chiba-s-siki の相互 I/F、各 crate の立ち位置
  - `crate-boundary-refactor.md` … crate 間の関係を見直した経緯（2026-12-01）。リファクタリング前の形、合意した事項とその理由、選ばなかった案、先送りしたもの
- `docs/internal/adr/` … 個別の判断の記録（ADR）
- `docs/internal/core-public-api-review.md` … chiba-lisp-core を公開 API として使ったときの評価（試し実装による。2026-12-02）
- `docs/manual/` … `cbcl` の使い方説明書
- `docs/reference/` … 特殊形式・組み込み関数・コンディション・reader 構文の一覧

## ビルド・テスト・実行

- テスト: ルートで `cargo test --workspace`
- REPL 起動: ルートで `cargo run -p chiba-lisp` を実行するとプロンプト `cbcl> ` が出る。`(quit)` か Ctrl-D で終了
- 公開 API: `chiba_s_siki::read(&str) -> Result<Sexp, Sexp>` / `print(&Sexp) -> String` / `print_with(&Sexp, PrinterConfig) -> String`
- 文書の出力例の照合: `cargo build -p chiba-lisp` の後、`python3 tools/doccheck.py . target/debug/cbcl <出力 JSON>` で、`docs/manual/` と `chiba-lisp/README.md` の `cbcl>` の例を実行し、載っている出力と比べる。コードを変える前後の出力は `python3 tools/compare.py <前> <後>` で比べる。どちらも cargo test に含まれず CI では動かない（TODO.md の「文書の出力例を自動で照合する仕組み」の出発点）。出力 JSON はリポジトリに入れない
- 他の Common Lisp 処理系との比較: SBCL は Roswell 経由で使える（`ros run -e '(print (read-from-string ":0.1"))' -q`、2026-12-01 時点で SBCL 2.4.7）。CLISP（`clisp`）も入っている。大文字・小文字などは SBCL にならう方針なので、挙動を決めるときは SBCL で確かめる

## 仕様・設計（編集時に守ること）

- パーサは **chumsky 0.13**（決め手は失敗位置の expected 集合を自動収集できること）。
- Common Lisp 風: `:keyword`、`nil` ≡ `()` ≡ 偽、`t` は普通のシンボル。NIL かどうかは、大文字・小文字の変換をした後の名前が `NIL` かで決める（エスケープの有無は問わない。2026-12-02 に決定。SBCL 2.4.7 と同じ）。`tools()`（`:preserve`）では `nil` は NIL ではない。
- 数値基数: `#x`/`#b`/`#o`/`#nr`（Common Lisp 風、例 `#16rFF`）。`0x`/`0b`/`0o`（C 風）は既定の `ReaderConfig::ansi()` では無効（`c_radix: false`）で、`ReaderConfig::tools()` を使ったときだけ有効になる。値は `Int` 格納・**出力は 10 進**。
- **Scheme 固有構文は拒否**: `#t` `#f` `#nil` はパースエラー。`#(`（ベクタ）と `#\`（文字）は Scheme 固有ではなく ANSI Common Lisp の標準構文（CLHS 2.4.8.3 Sharpsign Left-Parenthesis と 2.4.8.1 Sharpsign Backslash）なので、既定（`ReaderConfig::ansi`）では受理する。
- **エラーも S式**: `read` の Err は `(:error :kind 種類 :span (開始 終了) :line 行 :col 列 ...)`。キーワードの名前は大文字で組み立てる（`Sexp::Keyword("ERROR")` など。既定の `read` で読んだものと同じ形になり、印字すると `(:ERROR :KIND ...)`。2026-12-02 に決定）。ここの説明は、読むときに大文字になる小文字の表記で書く。種類は `:kind` で明示し、項目の値から推し量らない（2026-12-02 に決定）。`:end-of-input`（入力が途中で尽きた。`:expected` を持つ）、`:unexpected-char`（`:found "文字" :expected ("候補" ...)` を持つ）、`:invalid`（読んだ後の検査の誤り。`:reason :種類 :text "対象"` を持つ。`:reason` は文言ではなく keyword で、文言は表示する側が作る。`:text` は誤りの対象の文字列（2026-12-01 に決定）で、何が対象かは `:reason` ごとに決め、説明書の第 14 章の表に書く。例: 未知の文字名 `#\Spce` は名前の `Spce`、`#x-8000000000000001` は整数そのものとして書かれたとおりの文字列）。`:line`/`:col` は1始まりで `:span` の開始位置から算出。複数はタグなしで `((:error ...) (:error ...) ...)`。
- **printer はシンボルを読み直せる形で書く**: `print` は `PrinterConfig::ansi()` で、名前を大文字で書き、そのままでは同じシンボルに読み戻せない名前（小文字・空白・数に見える名前など）を `|...|` で囲む。`print_with` に `PrinterConfig`（読み直すときの `ReaderConfig` と `PrintCase`）を渡して変えられる。どの名前を囲むか、大文字・小文字の書き方は SBCL 2.4.7 に合わせ、その結果を `chiba-s-siki/src/printer.rs` のテストの期待値にしている。cbcl は既定の設定に固定（Lisp から変える仕組みは TODO.md）。
- crate 間は path と version の両方を指定して依存する（3 crate とも crates.io に公開済み）。
- **CLHS が処理系ごとに違ってよいとしている箇所は SBCL に合わせる**（2026-12-01 に決定）: 未規定（unspecified）、未定義（undefined）、処理系依存（implementation-dependent）、処理系定義（implementation-defined）、半標準（semi-standard。CLHS 13.1.7 の文字名など）といった、CLHS が処理系に委ねている箇所のうち、reader の読み方と printer の書き方は SBCL の挙動に合わせる。合わせたときや確かめたときは、処理系と版を記録する（例: SBCL 2.4.7）。
  - 対象外: 処理系の内部に由来するもの（エラーメッセージの文面、内部の名前、浮動小数の内部表現の数など）。浮動小数の表現は倍精度 1 つで、指数の記号 `e` `s` `f` `d` `l` のどれも倍精度として読む（2026-12-02 に決定。CLHS の型 SHORT-FLOAT ほかのページは、表現が 4 つより少なくてよく、1 つなら 1 つの値が 4 つの型すべてに属するとしている）。そのため SBCL 2.4.7 が単精度の範囲外としてエラーにする `1e39` を、cbcl は読める。cbcl が意図して SBCL と違えると決めた箇所（決めたら、その箇所と理由をここに列挙する。2026-12-01 時点では無い）。
  - 大文字・小文字の既定（`readtable-case` と `*print-case*`）は、SBCL と同じ `:upcase`（標準の既定）にする。区別するモードは設定で選べるようにする（実装は TODO.md）。
- **crate で公開するソースと文書には、CLHS の英文を引用しない**（2026-12-01 に決定）: CLHS を根拠にするときは、節番号、節の題名、その節が定めている内容の日本語での説明を書く。説明は「CLHS X に従う」ではなく、何が規定されているかを具体的に書き、本文を読んで確かめてから書く。
  - 理由: HyperSpec の利用条件（LispWorks の `Front/Help.htm#Legal`）は、一部の複製・改変・派生物の作成を認めておらず、短い引用については何も書いていない。crate のソースに 1 文を引用してよいかを確かめていない。crates.io に公開した版からは、あとで引用を取り除けない。内容を日本語で具体的に書けば、コードとの食い違いは見えるので、引用しなくても根拠を示す目的は果たせる。
  - 対象: crate のパッケージに入るファイル。`cargo package --list -p <crate>` で確かめられる。2026-12-01 時点では、各 crate の `src/`、`README.md`、`Cargo.toml`、`LICENSE` と、chiba-lisp の `tests/`。ルートの `docs/`、CLAUDE.md、TODO.md は入らないので対象外。ただし、これらも GitHub の公開リポジトリで読めるので、外部から読めない文書という意味ではない。
  - 節番号だけを根拠に書かない理由: 節番号だけを見て本文と逆の期待値を書いた誤りが出たため（docs/design/crate-boundary-refactor.md の「訂正」）。
- **特定のアプリを前提にしない**: 設計の理由やコメント・文書に、特定の利用側アプリの名前を書かない。「こういう使い方をするアプリがあるかもしれない」という想定は理由にしてよいが、名前を出さず用途だけで書き、想定であることを明記する（「〜という用途を想定している」）。実在する利用者がいるように読めると、仕様を変えるときに確認先を探すことになる。想定だと分かっていれば、想定し直すだけで済む。実際の理由（互換性など）があるときは、想定ではなくその理由を書く。

## 注意点

- printer は `()` を `NIL` に、基数を 10 進に正規化する（往復は値で一致、表記は変わる）。
- `:expected` の各候補は chumsky の `RichPattern` 表示が持つ単引用符を剥がしてあるので、printer の二重引用符と合わさって `"'x'"` のような二重クォートにはならない。

## コード規約

- `if`/`for`/`while` の本体は必ず `{ }` で囲む（1 行で書かない）。
- `rm -rf` 禁止。不要物は `_DELETE/`（git 管理外）へ移す。
- CL という略語は、Common Lisp と OpenCL のどちらを指すか曖昧になるので使わない。
- `target/` と `_DELETE/` は `.gitignore` 済み。ルートの画像類は保全のため commit に含める。
