"""tools/doccheck.py の 2 回分の結果について、実際の出力（actual）を比べる。

コードを変える前に基準を取り、変えた後の結果と比べて、出力が変わった例を一覧にする。
使い方: python3 tools/compare.py <基準の JSON> <比較する JSON>

位置づけ: tools/doccheck.py と同じく、cargo test には含まれず、CI では動かない。
"""
import json, sys
a = json.load(open(sys.argv[1], encoding="utf-8"))
b = json.load(open(sys.argv[2], encoding="utf-8"))
n = 0
diff = 0
for f in a:
    for x, y in zip(a[f], b[f]):
        n += 1
        if x["actual"] != y["actual"]:
            diff += 1
            print(f"--- {f}: cbcl> {x['input']}\n  基準: {x['actual']}\n  今回: {y['actual']}")
print(f"比較した例: {n}、基準と違う出力: {diff}")
