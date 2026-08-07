# 9. 多値

REPL もファイル実行も、値の表示は**常に主値1つだけ**（[3. 値の表示のしくみ](03-how-output-works.md)）。
複数の値を確認するには、それらを1つの値にまとめる必要がある。

## values

```
cbcl> (values 1 2 3)
1
```

`values` は引数をそのまま多値として返すが、表示されるのは最初の値だけ。

## multiple-value-call

多値をすべて引数として束ね、関数を呼ぶ。

```
cbcl> (multiple-value-call #'+ (values 1 2) (values 3 4))
10
cbcl> (multiple-value-call #'list (values 1 2) 3)
(1 2 3)
```

`#'list` に束ねて渡すと、確認したかった多値がリストとして1つの値になり、REPL で見える。

## multiple-value-prog1

複数の式を評価しつつ、最初の式の多値を最終結果として保存する。

```
cbcl> (multiple-value-call #'list (multiple-value-prog1 (values 1 2) 999))
(1 2)
```

`999` は評価されるが、その値は捨てられ、最初の `(values 1 2)` の多値が残る。

## この章で扱った形式のうち cbcl に無いもの

`multiple-value-bind` `nth-value`。
