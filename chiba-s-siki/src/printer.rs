//! printer: [`Sexp`] を文字列に変換する（Common Lisp 風）。
//!
//! reader と往復できることを目標にする:
//! - キーワードは `:foo`、`nil` は `nil`、dotted pair は `(a . b)`。
//! - 文字列はエスケープを復元（`\\` `\"` `\n` `\t` `\r`）。
//! - 浮動小数は必ず小数点を含む形で出し、読み戻しても Float になるようにする。

use crate::ast::Sexp;

/// S式を 1 行の文字列に整形する。
pub fn to_string(s: &Sexp) -> String {
    match s {
        Sexp::Nil => "nil".to_string(),
        Sexp::Symbol(name) => name.clone(),
        Sexp::Keyword(k) => format!(":{k}"),
        Sexp::Int(n) => n.to_string(),
        // `{:?}` は f64 を必ず小数点つき（例: 1.0）で出すので往復が安定する。
        Sexp::Float(f) => format!("{f:?}"),
        Sexp::Str(v) => quote_string(v),
        Sexp::List(items) => {
            let parts: Vec<String> = items.iter().map(to_string).collect();
            format!("({})", parts.join(" "))
        }
        Sexp::Dotted(items, tail) => {
            let mut parts: Vec<String> = items.iter().map(to_string).collect();
            parts.push(".".to_string());
            parts.push(to_string(tail));
            format!("({})", parts.join(" "))
        }
    }
}

/// 文字列を `"..."` で囲み、reader が解釈するエスケープを復元する。
fn quote_string(v: &str) -> String {
    let mut s = String::from("\"");
    for c in v.chars() {
        match c {
            '\\' => s.push_str("\\\\"),
            '"' => s.push_str("\\\""),
            '\n' => s.push_str("\\n"),
            '\t' => s.push_str("\\t"),
            '\r' => s.push_str("\\r"),
            _ => s.push(c),
        }
    }
    s.push('"');
    s
}

#[cfg(test)]
mod tests {
    use super::to_string;
    use crate::ast::Sexp;

    fn sym(s: &str) -> Sexp {
        Sexp::Symbol(s.to_string())
    }

    #[test]
    fn atoms() {
        assert_eq!(to_string(&Sexp::Int(42)), "42");
        assert_eq!(to_string(&Sexp::Int(-7)), "-7");
        assert_eq!(to_string(&Sexp::Float(0.75)), "0.75");
        assert_eq!(to_string(&sym("foo")), "foo");
        assert_eq!(to_string(&Sexp::Keyword("kw".to_string())), ":kw");
        assert_eq!(to_string(&Sexp::Nil), "nil");
    }

    #[test]
    fn float_keeps_decimal_point() {
        // 1.0 が 1 になると読み戻しで Int に化けるので、小数点を保つこと。
        assert_eq!(to_string(&Sexp::Float(1.0)), "1.0");
    }

    #[test]
    fn string_escapes_restored() {
        assert_eq!(
            to_string(&Sexp::Str("a\nb\"c\\d".to_string())),
            r#""a\nb\"c\\d""#
        );
    }

    #[test]
    fn lists_and_dotted() {
        assert_eq!(
            to_string(&Sexp::List(vec![Sexp::Int(1), Sexp::Int(2)])),
            "(1 2)"
        );
        assert_eq!(
            to_string(&Sexp::Dotted(vec![sym("a")], Box::new(sym("b")))),
            "(a . b)"
        );
    }
}
