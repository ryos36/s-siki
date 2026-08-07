# 8. 制御構造

`cond` `when` `unless` `dolist` `dotimes` `do` `loop` は**どれも無い**。この章では代わりに
使える形式を扱う（それらを自作する方法は [10. マクロ](10-macros.md) と
[12. この制約の中での書き方集](12-recipes.md) で扱う）。

## if / progn

```
cbcl> (if (< 1 2) "yes" "no")
"yes"
cbcl> (progn (+ 1 2) (+ 3 4))
7
```

`if` の else 節は省略でき、省略すると `nil`。`progn` は複数の式を順に評価し最後の値を返す。

## block + return-from

```
cbcl> (block nil (return-from nil 1) 2)
1
cbcl> (block nil 1 2 3)
3
```

`block` は名前付きの脱出口を作り、`return-from` でそこへ直接戻る。`block` を抜けた**後**に
クロージャ越しに `return-from` を呼ぶと `CONTROL-ERROR` になる（動的な有効性しか無い）。

## tagbody + go による反復

cbcl に `dolist` や `loop` は無い。反復は `tagbody` と `go`、または後述の再帰で書く。

```
cbcl> (let ((n 0)) (tagbody top (setq n (+ n 1)) (if (< n 5) (go top))) n)
5
```

改行して整形すると次のようになる（`cbcl>` の対話例としてではなく、コードとして示す）。

```lisp
(let ((n 0))
  (tagbody
    top
    (setq n (+ n 1))
    (if (< n 5) (go top)))
  n)
```

分解すると:

- `(let ((n 0)) ...)` — カウンタ変数を用意する
- `tagbody` の中の `top` はジャンプ先の**タグ**（評価されない、ただの目印）
- `(setq n (+ n 1))` を実行するたびに `n` が増える
- `(if (< n 5) (go top))` — `n` がまだ 5 未満なら `top` へ戻る。`go` はタグへ無条件にジャンプする
- `tagbody` 自体は常に `nil` を返すので、最後の `n` を別に書いて値として取り出している

`tagbody` を抜けた後の `go`、存在しないタグへの `go` は `CONTROL-ERROR` になる。

## catch + throw

```
cbcl> (catch 'tag 42)
42
cbcl> (catch 'tag (throw 'tag 7) 99)
7
```

`throw` は対応する `catch` まで一気に脱出する（`99` は実行されない）。タグはシンボルを `quote`
したもので比較する。死んだ `catch` への `throw` は `CONTROL-ERROR`。

## unwind-protect

```
cbcl> (setq flag 0)
0
cbcl> (unwind-protect 42 (setq flag 1))
42
cbcl> flag
1
```

保護対象の式が非局所脱出（`return-from`/`throw`/`go`）で抜けた場合でも、cleanup 側は必ず実行
される。

## 再帰の上限

`eval` の再帰は深さ 2000 で打ち切られ、`CONTROL-ERROR` になる。

## この章で扱った形式のうち cbcl に無いもの

`cond` `when` `unless` `and` `or` `dolist` `dotimes` `do` `loop` `case`。
