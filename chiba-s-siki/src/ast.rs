//! chiba-lisp の抽象構文木。
//!
//! reader が文字列から組み立て、printer が文字列へ戻す。
//! 今は eval を持たないので、評価に関わるバリアント（関数など）はまだ無い。

/// S式 1 ノード。
#[derive(Clone, Debug, PartialEq)]
pub enum Sexp {
    /// `nil` と `()` の両方。Common Lisp では同一物で、偽でもある。
    Nil,
    /// シンボル（`foo` `t` `+` `car` など）。
    Symbol(String),
    /// キーワード。`:foo` の `foo` 部分を保持。
    Keyword(String),
    Int(i64),
    Float(f64),
    Str(String),
    /// proper list `(a b c)`。
    List(Vec<Sexp>),
    /// dotted list `(a b . c)`。要素列と末尾。
    Dotted(Vec<Sexp>, Box<Sexp>),
}
