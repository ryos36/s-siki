# reader のパーサに chumsky を使う

最終更新: 2026-12-01

**決定済み**: chiba-s-siki の reader は chumsky（0.13）で書く。
決定は 2026-06-03 の初期スナップショット（`32117ed`）の時点で済んでいる。
この ADR は、当時の判断を後から記録したものである。

## 背景

S 式の reader に求めた要件は次のとおり。

- Common Lisp 風の構文（`:keyword`、`nil` と `()` を同一視、基数表記など）を読める
- Scheme 固有の構文（`#t` `#f` など）を拒否できる
- エラーも S 式で返し、失敗した位置で何が来るべきだったか（expected の候補）を含める

## 比較した候補

候補ごとに比較用のプロトタイプを作り、リポジトリに残してある（workspace からは除外）。

| 候補 | プロトタイプ | 採らなかった理由 |
|---|---|---|
| lexpr 0.2.7 | `lexpr-viewer/` | `#` の扱いがライブラリ側で決まっていて、Scheme 固有の構文を拒否できない |
| winnow 1.0.3 | `winnow-viewer/` | expected の候補を、パーサの各所に手で書き込む（`.context(StrContext::Label(..))`）しかない |
| chumsky 0.13 | （chiba-s-siki 本体） | 採用 |

## 決定

chumsky を使う。決め手は、解析に失敗した位置で expected の候補を自動で集められることである。
集めた候補は、`read` が返すエラーの `:expected` にそのまま使っている。

## 決定後の経緯

- 0.3.0（`94a344c`）で reader をトークン方式に組み替えた。今は chumsky でリスト・文字列などの構造を読み、シンボル・数値などはトークンを蓄積してから解釈している。
- chumsky は公開 API には出していない（chiba-s-siki の README）。chiba-s-siki に依存する crate には、ビルド時の依存としてだけ入る。

## 記録の出所と限界

- 採らなかった理由は、当時の作業記録（Claude Code の memory）にだけ残っていたものを書き写した。
  比較の評価軸や採点をまとめた文書は残っていない。
- winnow の理由は、`winnow-viewer/src/main.rs` が expected の候補をラベルとして手で付けていることで確かめられる。
- lexpr の理由は、`lexpr-viewer/` のコードからは確かめていない。
