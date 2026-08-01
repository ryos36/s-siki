//! chiba-lisp の抽象構文木。
//!
//! reader が文字列から組み立て、printer が文字列へ戻す。
//! 今は eval を持たないので、評価に関わるバリアント（関数など）はまだ無い。

/// S式 1 ノード。
///
/// 今後もバリアントを追加する見込みがあるため `#[non_exhaustive]` を付けている。
/// このライブラリ外で `match` する場合は `_` 腕が必要になる。
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub enum Sexp {
    /// `nil` と `()` の両方。Common Lisp では同一物で、偽でもある。
    Nil,
    /// シンボル（`foo` `t` `+` `car` など）。
    Symbol(String),
    /// キーワード。`:foo` の `foo` 部分を保持。
    Keyword(String),
    /// パッケージ修飾されたシンボル。`package:name`（外部）と
    /// `package::name`（内部）を区別する。
    Qualified {
        package: String,
        name: String,
        internal: bool,
    },
    /// `#:foo` — uninterned シンボル。
    Uninterned(String),
    Int(i64),
    Float(f64),
    Str(String),
    /// `#\a` `#\Space` など。
    Char(char),
    /// proper list `(a b c)`。
    List(Vec<Sexp>),
    /// dotted list `(a b . c)`。要素列と末尾。
    Dotted(Vec<Sexp>, Box<Sexp>),
    /// `#(1 2 3)` — simple-vector。
    Vector(Vec<Sexp>),
    /// `` `x `` — 逆引用符。展開結果は ANSI で実装依存なので構文のまま保持する
    /// （展開は chiba-lisp 側の役目）。
    Backquote(Box<Sexp>),
    /// `,x`
    Comma(Box<Sexp>),
    /// `,@x`
    CommaAt(Box<Sexp>),
}
