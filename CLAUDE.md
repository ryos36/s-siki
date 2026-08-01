# s-siki / chiba-lisp

Rust で作る Common Lisp 風の small lisp。S式ライブラリ＋ lisp 本体の 2 crate 構成。

**進捗・やるべきこと・懸念は [TODO.md](TODO.md) に集約**（セッション再開時はまず TODO.md を読む）。
この CLAUDE.md は変わりにくい概要・コマンド・設計ルールを置く。

## 構成

cargo workspace（ルートに virtual manifest の `Cargo.toml`）。`lexpr-viewer/` `winnow-viewer/` は比較用プロトタイプのため workspace から除外している。

- `chiba-s-siki/` … S式ライブラリ（lib crate, import 名 `chiba_s_siki`）
  - `src/ast.rs` … `Sexp` 型（Nil/Symbol/Keyword/Int/Float/Str/List/Dotted）
  - `src/reader.rs` … 文字列を Sexp に変換（chumsky 0.13 のパーサ）
  - `src/printer.rs` … Sexp を文字列に変換（Common Lisp 風）
  - `src/lib.rs` … 公開 API `read`/`print` ＋ エラーの S式化
- `chiba-lisp/` … lisp 本体（bin、実行ファイル名 `cbcl`）。`chiba-s-siki` に path 依存。今は REPL
- `lexpr-viewer/` `winnow-viewer/` … ライブラリ選定の比較プロトタイプ（参考保存。本体ではない）

名前: パッケージ `chiba-lisp` / 実行ファイル `cbcl` / ライブラリ import 名 `chiba_s_siki`。

## ビルド・テスト・実行

- テスト: ルートで `cargo test --workspace`
- REPL 起動: ルートで `cargo run -p chiba-lisp` を実行するとプロンプト `cbcl> ` が出る。`(quit)` か Ctrl-D で終了
- 公開 API: `chiba_s_siki::read(&str) -> Result<Sexp, Sexp>` / `print(&Sexp) -> String`

## 仕様・設計（編集時に守ること）

- パーサは **chumsky 0.13**（決め手は失敗位置の expected 集合を自動収集できること）。
- Common Lisp 風: `:keyword`、`nil` ≡ `()` ≡ 偽、`t` は普通のシンボル。
- 数値基数: `0x`/`0b`/`0o`（C 風）と `#x`/`#b`/`#o`/`#nr`（Common Lisp 風、例 `#16rFF`）。値は `Int` 格納・**出力は 10 進**。
- **Scheme 固有構文は拒否**: `#t` `#f` `#nil` はパースエラー。`#(`（ベクタ）と `#\`（文字）は Scheme 固有ではなく ANSI Common Lisp の標準構文（CLHS 2.4.8.3 / 2.4.8.5）なので、既定（`ReaderConfig::ansi`）では受理する。
- **エラーも S式**: `read` の Err は `(:error :span (開始 終了) :found "文字" :expected ("候補" ...))`。EOF は `:found nil`、複数はタグなしで `((:error ...) (:error ...) ...)`。
- crate 間は path 依存（未公開のため）。公開すれば version 依存に切替可能。

## 注意点

- chiba-s-siki のテストは現在 `#b`/`#o` を「拒否」と期待している。Common Lisp の `#b`/`#o` を実装したら**該当テストを「受理」へ反転**する。
- printer は `()` を `nil` に、基数を 10 進に正規化する（往復は値で一致、表記は変わる）。
- `:expected` は chumsky の `RichPattern` 表示のままで `"'x'"` のように二重クォートになる。

## コード規約

- `if`/`for`/`while` の本体は必ず `{ }` で囲む（1 行で書かない）。
- `rm -rf` 禁止。不要物は `_DELETE/`（git 管理外）へ移す。
- このライブラリは OpenCL 風の何かにも使われる。そのため、CL という言葉は Common Lisp か OpenCL かどちらを指すか曖昧になるので使わない。
