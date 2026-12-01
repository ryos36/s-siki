# 14. 構文エラーの読み方

読めない入力があると、reader は例外ではなく **S式**を返す。

```
cbcl> #t
(:error :kind :unexpected-char :span (1 2) :line 1 :col 2 :found "t" :expected ("|" "digit" "x" "X" "b" "B" "o" "O" "'" ":" "(" "\\"))
```

エラーの種類は `:kind` で示す。種類は 3 つあり、種類ごとに持つ項目が違う。

| `:kind` | 意味 | 持つ項目 |
|---|---|---|
| `:end-of-input` | 入力が途中で尽きた（閉じ括弧を待っているなど） | `:expected` |
| `:unexpected-char` | そこで許されない文字があった | `:found` `:expected` |
| `:invalid` | 構文としては読めたが、その後の検査で誤りと分かった | `:reason` `:text` |

どの種類も共通に持つ項目:

| 項目 | 意味 |
|---|---|
| `:span` | 問題箇所の文字オフセット（開始 終了） |
| `:line` `:col` | 1始まりの行・列。`:span` の開始位置から算出 |

種類ごとの項目:

| 項目 | 意味 |
|---|---|
| `:found` | 実際に見つかった文字 |
| `:expected` | そこで許される候補の一覧。chumsky の内部表示のままで英語 |
| `:reason` | 検査で見つかった誤りの種類を表す keyword（下の表） |
| `:text` | 誤りの対象の文字列。対象が無い誤り（`:lone-dot`、`:dotted-without-car`）では省く |

`:expected` の候補は文字列として印字されるので、バックスラッシュ 1 文字の候補は、文字列の中の
エスケープを付けて `"\\"` と表示される（上の例の最後の候補）。

## `:end-of-input` は「入力の途中で尽きた」の意味

閉じ括弧を待っている状態など、続きの入力があれば読めたかもしれない場合のエラー。
REPL の複数行入力（[2. 導入と起動](02-install-and-run.md)）はこれを判定に使っている
（エラーが `:end-of-input` の 1 件だけのときに次の行を読み足す。それ以外はその場で表示される）。

## `:invalid` の `:reason`

```
cbcl> #\Del
(:error :kind :invalid :span (0 5) :line 1 :col 1 :reason :unknown-character-name :text "Del")
```

`:reason` は文言ではなく keyword で返す。エラーの S式はプログラムが読むデータなので、
文言は表示する側が作る。

| `:reason` | 誤り | `:text` |
|---|---|---|
| `:unknown-character-name` | `#\` に続く名前が、知っている文字名でない | 名前 |
| `:invalid-radix` | `#nr` の基数が 2〜36 でない | 基数 |
| `:invalid-digit` | `#nr` の桁に、その基数で使えない文字がある | 桁（符号を含む） |
| `:integer-too-large` | 整数の値が、整数の表現（64 ビット）に収まらない（cbcl に多倍長整数は無い） | 10 進の整数と `tools()` の `0x` `0b` `0o` はトークン全体。`#x` `#b` `#o` `#nr` は桁（符号を含む） |
| `:disabled-syntax` | `ReaderConfig` で無効にした構文（ベクタ・文字・逆引用符） | `#(` `#\` `` ` `` `,` `,@` |
| `:lone-dot` | dotted pair の位置ではない単独の `.` | なし |
| `:dots-only` | 2 個以上のドットだけから成るトークン | トークン |
| `:invalid-colons` | パッケージ修飾子の `:` が離れて現れる、または 3 個以上続く | トークン |
| `:empty-package-name` | パッケージ名が空の `::`（`::foo`） | トークン |
| `:empty-keyword` | `:` だけのキーワード | トークン |
| `:missing-symbol-name` | パッケージ修飾子の後にシンボル名が無い（`foo:`） | トークン |
| `:dotted-without-car` | car の無い dotted pair（`(. b)`） | なし |

## 複数のエラー

1回の `read` で複数の誤りが見つかると、タグの無いリストで返る:

```
((:error ...) (:error ...) ...)
```

閉じていない形の中に検査の誤りがあると、検査の誤りは出ずに `:end-of-input` だけになることがある
（`(#\Del` など）。閉じた後に読み直すと、検査の誤りが出る。

## この章で扱った形式のうち cbcl に無いもの

`:expected` の候補を日本語に訳す仕組みは無い（英語のまま）。`:reason` から文言を作る仕組みも無い。
