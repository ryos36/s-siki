# 10. マクロ

マクロは「コードを受け取ってコードを返す関数」。`defmacro` で定義すると、呼び出しは
展開後のコードに置き換わってから評価される。cbcl に無い `when`/`unless`/`cond` を、この章では
実際に自分で定義する。

## defmacro の基本

```
cbcl> (defmacro my-unless (test then) (list 'if test nil then))
MY-UNLESS
cbcl> (my-unless nil 42)
42
cbcl> (my-unless t 42)
NIL
```

`(list 'if test nil then)` は、`test` と `then`（呼び出し側が書いた**コードそのもの**）を使って
`(if ...)` という形のコードを組み立てている。`'if` はクォートしないと `IF` という値そのものを
探しに行ってしまう。

## 逆引用符での書き換え

上と同じマクロを逆引用符で書くと読みやすい。

```
cbcl> (defmacro my-unless (test then) `(if ,test nil ,then))
MY-UNLESS
```

`` `(if ,test nil ,then) `` は「`if`・`nil` はそのまま、`,test`/`,then` の部分だけ評価して
差し込む」という意味。結果は `(list 'if test nil then)` と同じコードになる。

## ,@ によるスプライス

```
cbcl> (defmacro wrap-list (xs) `(list ,@xs 99))
WRAP-LIST
cbcl> (wrap-list (1 2 3))
(1 2 3 99)
```

`,@xs` は `xs` の中身をリストの要素として展開に埋め込む（`,` が1つの値を差し込むのに対し、
`,@` はリストを継ぎ足す）。

## &rest と組み合わせた可変長マクロ

```
cbcl> (defmacro my-progn (&rest body) `(progn ,@body))
MY-PROGN
cbcl> (my-progn (+ 1 2) (+ 3 4))
7
```

## macrolet

局所的なマクロを定義する。

```
cbcl> (macrolet ((double (x) `(* 2 ,x))) (double 21))
42
```

## 山場: when / unless / cond を自分で定義する

`&rest` + `,@` の組み合わせがあれば、`when`/`unless` は `if` の言い換えとして書ける。

```
cbcl> (defmacro my-when (test &rest body) `(if ,test (progn ,@body)))
MY-WHEN
cbcl> (my-when t (+ 1 2) (+ 3 4))
7
cbcl> (my-when nil (+ 1 2))
NIL
cbcl> (defmacro my-unless (test &rest body) `(if ,test nil (progn ,@body)))
MY-UNLESS
cbcl> (my-unless nil (+ 1 2) (+ 3 4))
7
cbcl> (my-unless t (+ 1 2))
NIL
```

`cond` は節を1つずつ剥がしながら自分自身を呼び出す、再帰するマクロとして書ける。

```
cbcl> (defmacro my-cond (&rest clauses)
        (if (null clauses)
            nil
            (list 'if (car (car clauses))
                  (cons 'progn (cdr (car clauses)))
                  (cons 'my-cond (cdr clauses)))))
MY-COND
cbcl> (my-cond (nil 1) (t 2))
2
cbcl> (my-cond ((< 1 2) 'less) (t 'other))
LESS
cbcl> (my-cond (nil 1))
NIL
```

マクロ展開は `my-cond` の呼び出しが完全に消えるまで繰り返される。`(my-cond (nil 1) (t 2))` は
`(if nil (progn 1) (my-cond (t 2)))` に展開され、その `(my-cond (t 2))` がさらに
`(if t (progn 2) (my-cond))` に展開され……というように、`clauses` が空になるまで続く。

## 注意

- 入れ子の逆引用符（`` ``x `` のような二重のバッククォート）は未対応でエラーになる。
- `go` `the` `block` のような特殊形式の名前を `flet`/`labels` で局所関数名として使っても、
  呼び出しは特殊形式として扱われてしまい、局所定義には届かない（特殊形式かどうかの判定が
  レキシカルな関数束縛より先に行われるため）。

## この章で扱った形式のうち cbcl に無いもの

`defmacro` はあるが、`cond` `when` `unless` そのものは組み込みには無い（この章で自作した）。
