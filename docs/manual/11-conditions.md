# 11. エラーの扱い

## エラー表示の読み方

```
cbcl> (car 5)
;; エラー: (:TYPE-ERROR 5)
cbcl> undefined-name
;; エラー: (:UNBOUND-VARIABLE UNDEFINED-NAME)
cbcl> (undefined-fn)
;; エラー: (:UNDEFINED-FUNCTION UNDEFINED-FN)
cbcl> (/ 1 0)
;; エラー: (:DIVISION-BY-ZERO 0)
```

`;; エラー: (種別 原因)` の形。種別はキーワードで、原因は問題の値。**説明文も行番号も出ない**。
種別は次の7つしかない（[docs/reference/conditions.md](../reference/conditions.md)）:
`:PROGRAM-ERROR` `:CONTROL-ERROR` `:UNDEFINED-FUNCTION` `:TYPE-ERROR` `:ARITHMETIC-ERROR`
`:DIVISION-BY-ZERO` `:UNBOUND-VARIABLE`。

## handler-case

保護したい式と、種別ごとの受け皿を並べて書く。

```
cbcl> (handler-case (car 5) (type-error (c) 99))
99
cbcl> (handler-case (undefined-fn) (error (c) 'caught))
CAUGHT
cbcl> (handler-case (+ 1 2) (error (c) 99))
3
```

何もエラーが起きなければ、保護対象の式の値がそのまま返る（3番目の例）。`error` は
「何にでも一致する」特別な型指定子（`condition` `t` も同様）。節に一致する型が無ければ、
エラーはそのまま伝播する。

```
cbcl> (handler-case (car 5) (unbound-variable (c) 'nope))
;; エラー: (:TYPE-ERROR 5)
```

## handler-bind

```
cbcl> (block esc
        (handler-bind ((error #'(lambda (c) (return-from esc 'handled))))
          (car 5)))
HANDLED
```

`handler-bind` のハンドラは`#'(lambda (c) ...)` のように**評価が必要な形**で書く必要がある
（`handler-case` の節と違い、そのままでは呼び出せる関数値にならない）。ハンドラの中で
`return-from`/`throw` のような非局所脱出をしない限り、ハンドラが素通りするとエラーは
そのまま伝播する。

## 型の一致は名前比較だけ

CLOS のクラス階層が無いため、`type-error` は「コンディションの種別が `TYPE-ERROR` という名前と
一致するか」だけで判定している。`error`/`condition`/`t` の3つだけは万能一致になる特別扱い。

## この章で扱った形式のうち cbcl に無いもの

`restart-case` `invoke-restart`、`signal`/`error` 関数、コンディションオブジェクト
（実体は種別と原因の2要素リストのみ）。
