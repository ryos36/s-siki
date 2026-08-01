# 備忘

- CLAUDE.md の reader.rs モジュール一覧・Sexp バリアント一覧・数値基数の節が、第2段階のリーダ拡張で古くなっている（`Qualified`/`Uninterned`/`Char`/`Vector`/`Backquote`/`Comma`/`CommaAt`・`config.rs` 未掲載、`0x`/`0b`/`0o` は既定で無効になった等）。
- CLAUDE.md 注意点の「chiba-s-siki のテストは #b/#o を拒否と期待している」は既に古い（#b/#o は既に受理済み）。
- TODO.md の「やるべきこと 3. chiba-lisp のlib化」は完了済み（第0段階で対応）。「懸念・注意」の「workspace 化していない」も解消済み。テスト件数（34件）も増えている。
- TODO.md 全体を、eval 実装（第3段階まで）が一区切りついた時点でまとめて棚卸しするのが良さそう。
