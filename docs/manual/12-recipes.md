# 12. この制約の中での書き方集

`length`/`mapcar` のような基本的なリスト操作すら組み込みには無い。ここでは「無いものを
自分で書く」実例を並べる。すべて実際に評価して結果を確認したものだけを載せている。

## 長さを数える（length が無い）

```
cbcl> (defun my-length (lst) (if (null lst) 0 (+ 1 (my-length (cdr lst)))))
MY-LENGTH
cbcl> (my-length (list 1 2 3 4))
4
cbcl> (my-length nil)
0
```

## リストの写像（mapcar が無い）

```
cbcl> (defun my-mapcar (f lst)
        (if (null lst) nil (cons (funcall f (car lst)) (my-mapcar f (cdr lst)))))
MY-MAPCAR
cbcl> (my-mapcar #'(lambda (x) (* x x)) (list 1 2 3))
(1 4 9)
```

関数を値として渡すには `#'(lambda ...)` が要る（[7. 関数](07-functions.md)）。

## リストの畳み込み（reduce が無い）

```
cbcl> (defun my-reduce (f lst acc)
        (if (null lst) acc (my-reduce f (cdr lst) (funcall f acc (car lst)))))
MY-REDUCE
cbcl> (my-reduce #'+ (list 1 2 3 4) 0)
10
```

## 逆順（reverse が無い）

末尾再帰にして `labels` で書く。

```
cbcl> (defun my-reverse (lst)
        (labels ((rev (lst acc)
                   (if (null lst) acc (rev (cdr lst) (cons (car lst) acc)))))
          (rev lst nil)))
MY-REVERSE
cbcl> (my-reverse (list 1 2 3))
(3 2 1)
```

## when / unless / cond のマクロ定義

自作の手順は [10. マクロ](10-macros.md) で扱った。ここでは結果だけ再掲する。

```lisp
(defmacro my-when (test &rest body) `(if ,test (progn ,@body)))
(defmacro my-unless (test &rest body) `(if ,test nil (progn ,@body)))
(defmacro my-cond (&rest clauses)
  (if (null clauses)
      nil
      (list 'if (car (car clauses))
            (cons 'progn (cdr (car clauses)))
            (cons 'my-cond (cdr clauses)))))
```

## 3引数以上の append（組み込みは2引数版のみ）

```
cbcl> (defun my-append (&rest lists)
        (labels ((go2 (ls)
                   (if (null ls)
                       nil
                       (if (null (cdr ls))
                           (car ls)
                           (append (car ls) (go2 (cdr ls)))))))
          (go2 lists)))
MY-APPEND
cbcl> (my-append (list 1 2) (list 3 4) (list 5))
(1 2 3 4 5)
```

組み込みの `APPEND` はちょうど2引数しか受け付けないので、3つ以上を継ぐには自分で畳み込む
必要がある。

## カウンタつき反復（2つの書き方）

`tagbody`+`go`（[8. 制御構造](08-control.md)）と、再帰の2通りで同じことができる。

```
cbcl> (let ((n 0)) (tagbody top (setq n (+ n 1)) (if (< n 5) (go top))) n)
5
cbcl> (labels ((count-up (n) (if (< n 5) (count-up (+ n 1)) n))) (count-up 0))
5
```

`dotimes`/`loop` が無い代わりに、この2つのどちらかで書くことになる。
