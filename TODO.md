# s-siki / chiba-lisp — 状況メモ

最終更新: 2026-12-01

セッションをまたいで再開できるよう、進捗・todo・懸念を記録する生きたドキュメント。
概要・構成・コマンド・設計ルールは [CLAUDE.md](CLAUDE.md) を参照（重複を避けるためここには書かない）。

## 達成済み

- **reader**: `:keyword`、`nil`≡`()`≡偽、シンボル / 数値(int・float) / 文字列(エスケープ) / リスト / dotted pair、`;` 行コメント。
- **数値基数**: `0x`/`0b`/`0o`（C 風）と `#x`/`#b`/`#o`/`#nr`（Common Lisp 風、例 `#16rFF`）。値は `Int` 格納・出力は 10 進。
- **Scheme 固有構文の拒否**: `#t` `#f` `#nil` はパースエラーになる。`#(`（ベクタ）`#\`（文字）は ANSI Common Lisp の標準構文なので受理する。
- **printer**: Common Lisp 風出力。read の後に print し、その結果を再び read する往復一致を確認。
- **エラーも S式**: `(:error :span (開始 終了) :line 行 :col 列 :found "文字" :expected ("候補" ...))`。`:line`/`:col` は1始まり。EOF は `:found nil`。複数はタグなしで `((:error ...) (:error ...) ...)`。`:expected` の各候補は chumsky の `RichPattern` 表示が持つ単引用符を剥がしてあるので、printer の二重引用符と合わさって二重クォートにはならない。
- **REPL**: `cbcl`。プロンプト `cbcl> `、`(quit)` / EOF で終了。read → bridge → eval → print。閉じていない括弧などで1行に収まらない入力は、閉じるまで次の行を読み足す（reader のエラーが `:found nil` のときだけ）。
- **ファイル実行**: `cbcl ファイルパス` でファイル中の全フォームを順に評価する（`read_all` を使う）。
- **eval（評価器）**: `chiba-lisp-core`（値・ヒープ・GC・シンボル・パッケージ・環境・制御の型）＋ `chiba-lisp`（特殊形式・組み込み関数・橋渡し）の2層構成。PAIP の25個の特殊形式が揃った: `quote` `function` `setq` `if` `block` `return-from` `tagbody` `go` `catch` `throw` `let` `let*` `symbol-macrolet` `flet` `labels` `macrolet` `multiple-value-call` `multiple-value-prog1` `progn` `progv` `unwind-protect` `locally` `the` `load-time-value` `eval-when`。加えて `defun`/`defmacro`（再帰・マクロ展開）、`handler-bind`/`handler-case`（コンディション処理。`restart-case` は未対応）、演算子位置の `(lambda ...)` 即時呼び出しに対応。
  - ラムダリストは `&optional`（デフォルト値・supplied-p）/`&rest`/`&key`（未知キーワード拒否）まで対応。`&aux`・明示的キーワード指定 `((:kw var) ...)` は未対応。
  - `flet`/`labels`/`macrolet` はレキシカルな関数の名前空間（`Env.functions`）を使う。`symbol-macrolet` は変数と同じ環境チェーンを1段ずつ揃って辿るので、内側の `let` が外側のシンボルマクロを正しく隠す。`symbol-macrolet` の名前への `setq` は setf の仕組みが無いため未対応。
  - `handler-bind`/`handler-case` は ANSI では特殊形式ではなくマクロだが、defmacro で書ける prelude 機構がまだ無いので、`defun`/`defmacro` と同じく特殊形式と同じ形で chiba-lisp から注入している（`chiba-lisp/src/operators.rs`）。型の一致判定は CLOS の階層が無いため、`ERROR`/`CONDITION`/`T` を万能一致、それ以外はコンディションの `:kind` と型指定子の名前が一致するかだけで見る簡易版。
  - 非局所脱出は `Vm::exits` で動的な有効性を判定する（block/tagbody を抜けた後にクロージャ越しに参照すると control-error）。special_op は立っているが実体が未登録の特殊形式を書くと、panic ではなく PROGRAM-ERROR がシグナルされる。
  - 逆引用符: chiba-s-siki の `Sexp::Backquote`/`Comma`/`CommaAt` を bridge.rs で `cons`/`append`/`quote` の呼び出し列に展開する。`,@` の展開には組み込み関数 `append`（2引数版のみ）を使う。ネストしたバッククォート（二重の `` ` ``）は深さの区別が未実装のためエラーにする。
  - 組み込み: `+ - * / < > <= >= =`、`car cdr cons list append values eq not null atom consp symbolp funcall`。
- **GC**: mark-sweep。cons・object・env の3アリーナは mark 済みでない `Live` セルを sweep で解放し、再利用リストに積む。symbol は intern 済みなら常に生存扱いという簡略化があるため sweep の対象外（gensym した uninterned シンボルだけが理論上の対象だが見送っている）。`gc-stress` フィーチャで全安全点に全 GC を強制できる。
- **テスト**: `cargo test --workspace` で 272 件（doc テストを除く。chiba-s-siki 52・chiba-lisp-core 98・chiba-lisp 122。chiba-lisp の内訳は単体 101、説明書検証用 `tests/manual_examples.rs` 10、逆引用符の挙動の記録 `tests/backquote_behavior.rs` 7、演算子のシンボルの一致 `tests/operator_symbol_match.rs` 4）。`cargo test --workspace --features chiba-lisp-core/gc-stress` でも全件確認。
- **crate 間の関係の見直し**（2026-12-01、ブランチ `refactor/crate-boundary`。経緯は [docs/design/crate-boundary-refactor.md](docs/design/crate-boundary-refactor.md)）: chiba-lisp-core が chiba-s-siki に依存し、`Sexp` と `Value` の相互変換（`src/sexp.rs`。`Value` から `Sexp` は今はアトムだけ）を持つ。`defun`/`defmacro`/`handler-bind`/`handler-case` は chiba-lisp が COMMON-LISP のシンボルで注入する（`src/operators.rs`）。値の表記の規則は chiba-s-siki の `print` に一本化し、`#\Space`、`#:FOO`、`COMMON-LISP::ZZZ` のように表示する（`NIL` は除く）。
- **配布**: chiba-s-siki を crates.io に公開済み（v0.3.0）。https://crates.io/crates/chiba-s-siki。今回 reader エラーに `:line`/`:col` を追加したがバージョンは未更新（公開判断は別途）。

## やるべきこと（優先順位・要相談）

1. **コンディションシステムの残り**: `restart-case`/`invoke-restart`。今は `handler-bind`/`handler-case` のみ。
2. **CLOS 相当の型階層**: 今のコンディション型一致は名前比較のみ（`ERROR`/`CONDITION`/`T` が万能一致）。構造化されたコンディション型・クラス階層は無い。
3. **prelude 機構**: `defun`/`defmacro`/`handler-bind`/`handler-case` は本来マクロで書けるものだが、defmacro で定義した prelude を起動時に読み込む仕組みがまだ無く、特殊形式と同じ形で chiba-lisp から注入している（`chiba-lisp/src/operators.rs`）。
4. **GC**: symbol アリーナの sweep（今は intern 済みなら常時生存）。
5. **REPL 履歴**: 上矢印での入力履歴呼び出しなど（複数行入力は対応済み）。
6. **エラー文言**: chumsky のエラー文言が素っ気ない／英語のまま。

## 先送りしたもの（2026-12-01 の crate 間の関係の見直し）

経緯は [docs/design/crate-boundary-refactor.md](docs/design/crate-boundary-refactor.md) を参照。

- **大文字・小文字の扱い**: `readtable-case`、`*print-case*`、既定のモード、`nil` の綴りは、すべて SBCL にならう方針。実装は先送り。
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
- **匿名のアプリを「想定」と明記する**: chiba-s-siki の `src/config.rs`・`src/reader.rs`、`CLAUDE.md`、`docs/manual/15-embedding.md` の「設定ファイルなどを読む用途」という記述を、実在する利用者がいるように読めない書き方（「〜という用途を想定している」）に直す。CLAUDE.md の規則にも理由を加える（実在する利用者がいると読めると、仕様を変えるときに確認先を探すことになる。想定だと分かっていれば、想定し直すだけで済む）。

## 懸念・注意

- ネストしたバッククォート（`` ``x``` のような二重の逆引用符）は、内側の `,`/`,@` がどちらのバッククォートに属するかを深さで区別する必要があり未対応（エラーになる）。
- `&aux`・`&key` の明示的キーワード指定 `((:kw var) ...)` は未対応（エラーになる）。
- `symbol-macrolet` の名前への `setq` は setf の仕組みが無いため未対応（PROGRAM-ERROR）。
- `handler-bind` は ANSI の「ハンドラ実行中は自分自身より内側のハンドラを無効にする」という取り決めまでは実装していない。同じ型のコンディションをハンドラの中で signal し直すと自分自身に再度一致しうる。
- コンディション型の一致判定は名前比較のみ（CLOS の型階層は無い）。
- 複数エラー（タグなしリスト）の経路は未テスト。
- `Sexp` のまま `car`/`mapcar`/`getf` などで操作する関数は、chiba-s-siki・chiba-lisp-core・chiba-lisp のどれにも無い。`Sexp` を扱う外部の利用者は各自で実装することになる。置き場所は未定。
- `target/` と `_DELETE/` は `.gitignore` 済み。画像類は保全のため commit に含む。
