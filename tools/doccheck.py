"""文書の cbcl> の例を取り出し、ファイルごとに 1 つの REPL で順に実行して、載っている出力と比べる。

対象: docs/manual/*.md と chiba-lisp/README.md のコードブロック中の `cbcl> ` で始まる例。
括弧が閉じていない例は、続く行を入力の続きとして扱う。

使い方: python3 tools/doccheck.py <リポジトリのルート> <cbcl のパス> <出力 JSON>
  例: cargo build -p chiba-lisp && python3 tools/doccheck.py . target/debug/cbcl out.json
出力: {ファイル: [{input, expected, actual}]}。標準出力に例の数と、食い違った例を出す。
出力 JSON はリポジトリに入れない（基準として残す場合も、作業用の場所に置く）。

位置づけ: TODO.md の「文書の出力例を自動で照合する仕組み」の出発点。
cargo test には含まれず、CI では動かない。手で実行したときだけ照合される。
"""
import glob, json, subprocess, sys

repo, cbcl, out_path = sys.argv[1:4]
files = sorted(glob.glob(f"{repo}/docs/manual/*.md")) + [f"{repo}/chiba-lisp/README.md"]
result = {}

def depth(src):
    """括弧の深さ（文字列・文字リテラル・コメントを大まかに除く）。"""
    d = 0
    i = 0
    in_str = False
    while i < len(src):
        c = src[i]
        if in_str:
            if c == "\\":
                i += 1
            elif c == '"':
                in_str = False
        elif c == '"':
            in_str = True
        elif c == "#" and src[i + 1:i + 2] == "\\":
            i += 2
        elif c == ";":
            while i < len(src) and src[i] != "\n":
                i += 1
        elif c == "(":
            d += 1
        elif c == ")":
            d -= 1
        i += 1
    return d
for f in files:
    examples = []
    in_block = False
    cur = None
    for line in open(f, encoding="utf-8").read().splitlines():
        if line.startswith("```"):
            if cur:
                examples.append(cur)
                cur = None
            in_block = not in_block
            continue
        if not in_block:
            continue
        if line.startswith("cbcl> "):
            if cur:
                examples.append(cur)
            cur = {"input": line[len("cbcl> "):], "expected": []}
        elif cur is not None and not cur["expected"] and depth(cur["input"]) > 0:
            cur["input"] += "\n" + line
        elif cur is not None:
            cur["expected"].append(line)
    if not examples:
        continue
    stdin = "".join(e["input"] + "\n" for e in examples)
    p = subprocess.run([cbcl], input=stdin, capture_output=True, text=True, timeout=60)
    text = p.stdout
    # 先頭のバナー行を除き、プロンプトで区切る
    parts = text.split("cbcl> ")[1:]
    # 入力 1 行ごとにプロンプトが 1 つ出る。複数行の入力は最後の行の後に出力が来る。
    k = 0
    for e in examples:
        k += e["input"].count("\n")
        chunk = parts[k].rstrip("\n") if k < len(parts) else ""
        e["actual"] = chunk.split("\n") if chunk != "" else []
        k += 1
    result[f[len(repo) + 1:]] = examples
json.dump(result, open(out_path, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
total = sum(len(v) for v in result.values())
mism = [(k, e) for k, v in result.items() for e in v if e["expected"] != e["actual"]]
print(f"例の数: {total}、説明書と食い違い: {len(mism)}")
for k, e in mism:
    print(f"--- {k}: cbcl> {e['input']}\n  載っている: {e['expected']}\n  実際:       {e['actual']}")
