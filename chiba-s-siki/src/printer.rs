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
        Sexp::Qualified {
            package,
            name,
            internal,
        } => {
            let sep = if *internal { "::" } else { ":" };
            format!("{package}{sep}{name}")
        }
        Sexp::Uninterned(name) => format!("#:{name}"),
        Sexp::Int(n) => n.to_string(),
        // `{:?}` は f64 を必ず小数点つき（例: 1.0）で出すので往復が安定する。
        Sexp::Float(f) => format!("{f:?}"),
        Sexp::Str(v) => quote_string(v),
        Sexp::Char(c) => format!("#\\{}", char_name(*c)),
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
        Sexp::Vector(items) => {
            let parts: Vec<String> = items.iter().map(to_string).collect();
            format!("#({})", parts.join(" "))
        }
        Sexp::Backquote(x) => format!("`{}", to_string(x)),
        Sexp::Comma(x) => format!(",{}", to_string(x)),
        Sexp::CommaAt(x) => format!(",@{}", to_string(x)),
    }
}

/// `#\` の後に置く文字表記。名前を持つ文字は名前で、それ以外はそのまま。
///
/// 空白は名前（`Space`）を持つが、名前ではなく文字そのものを書く（`#\ `）。
/// CLHS 22.1.3.2 Printing Characters は、graphic な標準文字は名前を持っていても
/// `#\` の後に文字そのものを書き、graphic でない文字に標準の名前があれば
/// その名前を書く、と定めている。空白は graphic な標準文字である
/// （SBCL 2.4.7 も `#\ ` と印字する）。
fn char_name(c: char) -> String {
    match c {
        '\n' => "Newline".to_string(),
        '\t' => "Tab".to_string(),
        '\r' => "Return".to_string(),
        '\u{8}' => "Backspace".to_string(),
        '\u{c}' => "Page".to_string(),
        '\u{7f}' => "Rubout".to_string(),
        // CLHS 13.1.7 Character Names に名前が無い文字（13.1.7 が挙げるのは Newline、
        // Space と、半標準の Rubout、Page、Tab、Backspace、Return、Linefeed だけ）。
        // SBCL 2.4.7 の印字（#\Nul）に合わせる
        // （CLAUDE.md の「CLHS が処理系ごとに違ってよいとしている箇所は SBCL に
        // 合わせる」）。
        '\0' => "Nul".to_string(),
        c => c.to_string(),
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

    #[test]
    fn space_prints_as_itself_and_reads_back() {
        // CLHS 22.1.3.2 Printing Characters: graphic な標準文字は、名前を持っていても
        // #\ の後に文字そのものを書く。
        assert_eq!(to_string(&Sexp::Char(' ')), "#\\ ");
        assert_eq!(crate::read("#\\ ").unwrap(), Sexp::Char(' '));
        // graphic でない文字は名前で書く。
        assert_eq!(to_string(&Sexp::Char('\n')), "#\\Newline");
        assert_eq!(to_string(&Sexp::Char('\t')), "#\\Tab");
    }

    #[test]
    fn nul_prints_as_nul_and_reads_back() {
        // SBCL 2.4.7 と同じく #\Nul と印字し、#\Nul と #\Null の両方を読む。
        assert_eq!(to_string(&Sexp::Char('\0')), "#\\Nul");
        assert_eq!(crate::read("#\\Nul").unwrap(), Sexp::Char('\0'));
        assert_eq!(crate::read("#\\Null").unwrap(), Sexp::Char('\0'));
    }

    #[test]
    fn rubout_prints_as_rubout_and_delete_and_del_read_back() {
        // SBCL 2.4.7 と同じく #\Rubout と印字し、#\Rubout、#\Delete、#\Del のどれも読む
        // （大文字・小文字は区別しない）。
        assert_eq!(to_string(&Sexp::Char('\u{7f}')), "#\\Rubout");
        for src in ["#\\Rubout", "#\\Delete", "#\\Del", "#\\del"] {
            assert_eq!(crate::read(src).unwrap(), Sexp::Char('\u{7f}'), "{src}");
        }
    }
}
