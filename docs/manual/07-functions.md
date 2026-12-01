# 7. 関数

## defun と再帰

```
cbcl> (defun square (x) (* x x))
SQUARE
cbcl> (square 5)
25
cbcl> (defun fact (n) (if (< n 2) 1 (* n (fact (- n 1)))))
FACT
cbcl> (fact 5)
120
```

`defun` は定義した関数名のシンボル自身を返す（表示される `SQUARE` はそれ）。

引数の個数が合わないと `PROGRAM-ERROR` になる。

```
cbcl> (defun f (a b) (+ a b))
F
cbcl> (f 1)
;; エラー: (:PROGRAM-ERROR #<FUNCTION F>)
```

## lambda

演算子位置に直接書いて即座に呼び出せる。

```
cbcl> ((lambda (x y) (if (< x y) x y)) 3 7)
3
```

**値として渡すには `#'(lambda ...)` が必要。** 裸の `(lambda ...)` を値の位置（引数など）に
書くことはできない。

## function / #' / funcall

```
cbcl> (defun add1 (x) (+ x 1))
ADD1
cbcl> (funcall (function add1) 41)
42
cbcl> (funcall #'add1 41)
42
```

`#'f` は `(function f)` の省略記法。**`apply` は無い**ので、リストに入った可変長の引数を1回で
渡すことはできない。

## ラムダリスト

`&optional`（デフォルト値と supplied-p）・`&rest`・`&key` が使える。**この順序でしか書けない。**

```
cbcl> (defun f (a &optional (b 10 b-p)) (list a b b-p))
F
cbcl> (f 1)
(1 10 NIL)
cbcl> (f 1 2)
(1 2 T)
cbcl> (defun f (a &rest r) (list a r))
F
cbcl> (f 1 2 3)
(1 (2 3))
cbcl> (defun f (&key (x 1) (y 2)) (list x y))
F
cbcl> (f)
(1 2)
cbcl> (f :y 20)
(1 20)
cbcl> (f :y 20 :x 9)
(9 20)
```

`&key` に無いキーワードを渡すと `PROGRAM-ERROR` になる（未知キーワードは拒否される）。

## flet / labels

`flet` は並行束縛（束縛同士が互いに見えない）、`labels` は再帰・相互再帰ができる。

```
cbcl> (flet ((sq (x) (* x x))) (sq 5))
25
cbcl> (labels ((fact (n) (if (< n 2) 1 (* n (fact (- n 1)))))) (fact 5))
120
```

## この章で扱った形式のうち cbcl に無いもの

`apply`、`&aux`、`&key` の明示的なキーワード指定 `((:kw var) ...)`。
