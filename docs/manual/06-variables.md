# 6. 変数

## setq

トップレベルで使うと大域変数を作る。

```
cbcl> (setq x 10)
10
cbcl> (+ x 1)
11
```

`Vm` は REPL の呼び出し全体で1つなので、`setq` した値は次の行にも引き継がれる。未束縛の変数を
参照すると `UNBOUND-VARIABLE` になる。

## let / let*

```
cbcl> (let ((x 5)) (* x x))
25
cbcl> (let* ((x 2) (y (* x 3))) y)
6
```

`let` は並行束縛（右辺で左の束縛を参照できない）、`let*` は逐次束縛（参照できる）。
`(let ((x)) x)` のように初期値を省略すると `nil` になる。

## progv — 動的束縛

```
cbcl> (progv (list 'pv) (list 42) pv)
42
cbcl> pv
;; エラー: (:UNBOUND-VARIABLE PV)
```

`progv` を抜けると束縛が復元される（束縛前に `pv` が未束縛だったので、抜けるとまた未束縛に戻る。
それ以前に `setq` 済みの変数であれば、その値に戻る）。

## symbol-macrolet

```
cbcl> (symbol-macrolet ((x 42)) x)
42
cbcl> (symbol-macrolet ((x 10)) (let ((x 5)) x))
5
```

`x` への参照が展開形に置き換わる。内側の `let` が同名の `symbol-macrolet` を正しく隠す。
**`symbol-macrolet` で導入した名前への `setq` は未対応**（`PROGRAM-ERROR` になる）。

## この章で扱った形式のうち cbcl に無いもの

`defvar` `defparameter` `defconstant` `setf`（`setq` はシンボルにしか使えない）。
