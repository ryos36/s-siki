# chiba-lisp-core を公開 API として使ったときの評価

作成: 2026-12-02

## 目的と方法

- 今後、chiba-lisp-core は外から使える API として公開する方針になった（2026-12-02）。その API として成り立っているかを評価する。
- 方法: リポジトリの外にある、S 式を読んで変換し、書き出すアプリを試しに書き直した。このアプリは、`Sexp` を Common Lisp のデータのように扱う関数を自前で持っていた。書き直しでは、アプリの中のデータを `Value` にし、chiba-lisp-core の上で処理するようにした。
- 範囲: ゴールはコンパイルが通るところまで。動作とテストは確かめていない。chiba の 3 crate のソースは変えていない。
- 対象: 作業ツリー（commit 4d47228。chiba-s-siki 0.4.0 と chiba-lisp-core 0.0.1 に、公開していない変更を加えたもの）。

## 結論

今の形では、公開 API として成り立っていない。理由は次の 3 つ。

1. `Value` から `Sexp` への変換が cons を扱わない。そのため、変換だけでは書き出しまで済まない。
2. リストをたどる、シンボルの名前を見る、といった読み取りに、`Vm` の公開フィールド `heap` を直接使う必要がある。
3. GC の根の管理を、使う側がすべて自分で行う必要がある。根に積み忘れても、コンパイルでも通常の実行でも分からない。

一方、`sexp_to_value`、`Vm::cons`、`eval::list_from_vec`、`gc::RootGuard` は、そのまま使えた。

## 依頼された 3 つの問いへの答え

### 1. `Sexp` と `Value` の相互変換だけで、読み込みから書き出しまで済んだか

済まなかった。

- 読み込みの側（`Sexp` から `Value`）は、`sexp_to_value` で済んだ。
- 書き出しの側は、`value_to_sexp` が cons をエラーにする。そのため、cons をたどって `Sexp::List` と `Sexp::Dotted` を組み立てる関数を、使う側で書いた。共有構造は考えず、木として展開している。

### 2. 実際に使ったもの。GC の約束事にかかわる内部状態に、直接触れたか

使ったもの:

| 分類 | 使ったもの |
|---|---|
| Vm を作る | `boot::make_vm`（`Vm::new` はパッケージを作らないので、キーワードを intern できない） |
| 構築 | `Vm::intern_str`、`Vm::alloc_object`、`object::Object::Str`、`object::LispString`、`eval::list_from_vec` |
| 値 | `Value::NIL`、`Value::Fixnum`、`Value::Symbol`、`as_cons`、`as_symbol`、`as_object`、`is_nil`、`is_cons`、`package::PackageId::KEYWORD`、`CL_USER` |
| GC | `gc::RootGuard`（`new`、`protect`、`Vm` としての借用） |
| 変換 | `sexp::sexp_to_value`、`sexp::value_to_sexp`（アトムだけ） |
| 読み取り | `vm.heap.car`、`vm.heap.cdr`、`vm.heap.symbol(id).name`、`.package`、`vm.heap.object(id)` |

内部状態に直接触れたか:

- **`vm.heap` には触れた**（読み取りだけ）。割り当てをせずに `&Vm` で読める関数が、`Vm` に無いため。
- **`vm.roots` には直接触れずに済んだ**。`RootGuard` を通して使った。ただし、何を根に積むかを判断するのは、使う側のままである。
- 根を管理するため、要素を根に積みながら集め、最後にリストにする型を使う側で書いた（試し実装では `ListBuilder`）。この型と `RootGuard` を使った箇所は 28 か所になった。

### 3. car や cdr にあたる操作を、使う側で書く必要があったか

あった。

- core の `eval::car`、`eval::cdr`、`eval::list_to_vec` は、エラーを `Control`（コンディションの通知）で返す。通知のために cons を割り当てるので、`&mut Vm` が要る。
- 書き出しの側の処理は読み取りだけで、`&Vm` しか持たない。そのため、これらは使えなかった。
- `vm.heap.car` と `vm.heap.cdr` を使って、次の 3 つを書いた。
  - proper list を `Vec<Value>` にする関数
  - リストの先頭の要素がキーワードなら、その名前を返す関数
  - `Value` から `Sexp` への変換の中で、cons をたどる処理

## API としての整合性と妥当性

公開されているが、外から使うと GC の約束事を外れるもの:

- `Vm` のフィールドがすべて `pub` になっている（`heap`、`roots`、`gc`、`specials`、`exits`、`handlers` など）。
- `Heap::alloc_cons`、`Heap::alloc_string`、`Heap::alloc_object` は、GC の安全点を通らない。外から呼べるが、`Vm::cons` と `Vm::alloc_object` と同じ扱いにはならない。

型と名前の食い違い:

- **エラーの型**: `sexp` モジュールの変換は `String` を返し、`eval` のリスト操作は `Control` を返す。
- **`Value` の比較**: `Value` は `PartialEq` を実装していない（あるのは `is_eq` だけ）。そのため、`Value` を持つ構造体に `#[derive(PartialEq)]` を付けられない。
- **文字列を作る**: `Vm` に文字列を作る関数が無い。`Object::Str(LispString { chars })` を組み立てて `Vm::alloc_object` に渡した。`Heap::alloc_string` もあるが、安全点を通らない。
- **文字列を読む**: `Heap::string_chars` は、関数オブジェクトを渡すと panic する。試し実装では `Heap::object` を照合した。
- **シンボルの名前を比べる**: `eval::symbol_named` はパッケージを見ないので、`:foo` と `foo` を区別できない。キーワードかどうかを判定する関数が無い。
- **Vm を作る入口**: `Vm::new()` はパッケージを作らない。外から使う入口は `boot::make_vm()` だが、名前からは分かりにくい。
- **大文字・小文字**: `intern_str` は大文字・小文字を変換しない。reader の設定（readtable-case）と合わせるのは使う側の責任になる。既定の `read` で読んだ名前は大文字になるので、Rust の側で作る名前も大文字にする必要がある。試し実装では、読み書きとも `tools()` を使い、名前を小文字のままにした。
- **Rust の構造体に入れた `Value`**: 根に積まれている保証が無い。試し実装では、「元の木が根に積まれている間だけ有効」とコメントで約束した。

## 改善の余地（候補）

1. `Value` から `Sexp` への変換で、cons を扱う。共有構造の扱いを決める必要がある（TODO.md の「共有と循環の扱い」）。
2. 読み取りの関数を、`&Vm` で呼べる形で用意する。car、cdr、リストの展開、キーワードの名前、シンボルの名前、文字列の取り出し。エラーは `Control` ではなく、通常の `Result` で返す。
3. 構築の関数を用意する。文字列（安全点を通るもの）、キーワード、要素を根に積みながら集めてリストにする型。
4. 公開の範囲を整理する。`Vm` のフィールドを非公開にして関数を通すようにし、安全点を通らない `Heap` の割り当てを外から呼べないようにする。
5. `Value` に `PartialEq`（`eq` の意味）を持たせるかを決める。
6. 外から使う入口（`make_vm`）の名前と説明を見直す。
7. 根の規約の誤りを使う側が検出できるように、使う側の crate で `gc-stress` フィーチャを有効にする方法を説明に書く。

chiba の 3 crate のバグは見つからなかった。

## よかったところ

- **`sexp_to_value`**: 中で根を管理しているので、使う側は何もしなくてよい。シンボルの intern、キーワード、文字列の確保もここで済む。
- **`Vm::cons` と `eval::list_from_vec`**: 引数を自分で根に積む。組み立て済みの要素の並びからリストを作る処理は、使う側が根を気にせずに書ける。
- **`RootGuard`**: スコープを抜けると根が外れるので、`?` で途中で抜けても根が残らない。`Vm` として借用できるので、`&mut Vm` を受け取る関数にそのまま渡せる。
- **`Value`**: `Copy` で小さい。`as_cons`、`as_symbol`、`as_object`、`is_nil` で照合しやすい。
- **`PackageId::KEYWORD` と `PackageId::CL_USER`**: 定数として使える。

## 使う側の手間と、`Sexp` を操作する関数の置き場所

- 書き直す前のアプリは `Sexp` を直接扱っていて、`Vm` も GC も無かった。`Value` に移すと、ほぼすべての関数に `Vm` の引数が増え、組み立てのたびに根を管理する必要が出た。
- このアプリは評価をしないので、`Value` にしたことで得たものは無かった。評価をしない用途（S 式を読んで変換し、書き出すだけ）には、`Sexp` を直接扱う関数のほうが合っている。
- TODO.md の「`Sexp` を操作する関数の置き場所」を決める材料として、次の分け方が候補になる。
  - `Sexp` を操作する関数（car、getf、名前と値の組の分解など）: chiba-s-siki。GC が無く、評価をしない利用者もそのまま使える。
  - `Value` の読み取りと構築の関数（改善の余地の 2 と 3）: chiba-lisp-core。

## 試し実装で使う側に書いたもの

- 構築: キーワード、シンボル（`COMMON-LISP-USER`）、文字列、整数、リスト、要素を根に積みながら集めてリストにする型
- 読み取り: キーワードの名前、シンボルの名前（キーワードと NIL を除く）、整数、文字列、proper list の展開、先頭のキーワードの名前、名前と値の組の分解と検索
- 変換: cons を含む `Value` を `Sexp` にする関数、エラーの文言のための表示、読み書き（`read_with` と `print_with` を `tools()` で呼ぶ）
