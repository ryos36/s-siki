# コンディション種別 一覧（7種類）

エラーは `(種別 原因の値)` という2要素リストで表され、REPL には `;; エラー: (:種別 原因)` の形で
表示される（読み方は [11-conditions.md](../manual/11-conditions.md)）。種別は次の7つしかなく、
それぞれに説明文は付かない。

| 種別（キーワード） | 出現数* | 主な原因 |
|---|---|---|
| `:PROGRAM-ERROR` | 37 | 引数の個数違い、未知キーワード引数、ラムダリストの誤り、`setq` の奇数個、`&aux` 等の未対応キーワード、非シンボルの束縛名 |
| `:CONTROL-ERROR` | 6 | 死んだ block/tagbody/catch への `return-from`/`go`/`throw`、未定義タグ、再帰深度 2000 超過 |
| `:UNDEFINED-FUNCTION` | 4 | 未定義関数の呼び出し、関数値でないものへの適用 |
| `:TYPE-ERROR` | 4 | 数値でない引数の算術演算、cons でないものへの `car`/`cdr`、dotted list を proper list として辿ったとき |
| `:ARITHMETIC-ERROR` | 3 | fixnum のオーバーフロー（`+` `-` `*`） |
| `:DIVISION-BY-ZERO` | 2 | 0除算 |
| `:UNBOUND-VARIABLE` | 1 | 未束縛の変数参照 |

\* `chiba-lisp-core/src/eval.rs` と `chiba-lisp/src/*.rs` にある `signal_error` 呼び出し全57箇所の集計（コードを検索した実測値であり仕様上の保証ではない）。

## handler-case / handler-bind の型一致

CLOS のクラス階層が無いため、型指定子の一致は名前の文字列比較のみで行う。
`ERROR` `CONDITION` `T` の3つは万能一致としてハードコードされており、それ以外は
コンディションの種別名と型指定子の名前が一致するかだけを見る。

無いもの: `restart-case` `invoke-restart` `signal` `error` 関数、コンディションオブジェクト（種別と原因の
2要素リストのみ）。
