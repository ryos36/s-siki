//! reader: 文字列を [`Sexp`] に変換する。
//!
//! 方針:
//! - Common Lisp 風。`:keyword` に対応。
//! - Scheme 固有の `#`（`#t` `#f` `#nil` 等）は **受け付けない**（Common Lisp に存在しないため）。
//!   `#` 全体を禁じるのではなく、許す `#` を明示的に列挙する方針。
//! - Common Lisp の基数記法 `#x`（16進）は受理する。`#b` `#o` `#nr` 等は今後追加予定。
//! - `nil` ≡ `()` ≡ 偽（厳密 Common Lisp セマンティクス）。どちらも [`Sexp::Nil`] に統一する。
//! - 数値は 10 進に加え `0x`/`0b`（C 風）と `#x`（Common Lisp 風）に対応。いずれも [`Sexp::Int`] に格納する。

use chumsky::prelude::*;

use crate::ast::Sexp;

/// シンボル構成文字。`.` `#` `:` `(` `)` `"` `;` 空白は含めない。
fn is_sym_char(c: char) -> bool {
    c.is_alphanumeric() || "+-*/=<>!?_&%$@~^".contains(c)
}

/// 文字列を 1 つの S式として読むパーサ。末尾まで消費する。
pub fn parser<'a>() -> impl Parser<'a, &'a str, Sexp, extra::Err<Rich<'a, char>>> {
    // 空白と `;` 行コメントを読み飛ばす padding。
    let pad = choice((
        any().filter(|c: &char| c.is_whitespace()).ignored(),
        just(';').then(none_of("\n").repeated().to_slice()).ignored(),
    ))
    .repeated()
    .ignored();

    recursive(|value| {
        // --- 基数リテラル: 0x（16進）/ 0b（2進） ---
        // 10 進より先に試す。先頭の `-` 符号も許す（例: -0xFF）。
        // 値はいずれも Sexp::Int に格納する（出力時は 10 進になる）。
        let hex = just('-')
            .or_not()
            .then_ignore(just("0x"))
            .then(text::digits(16).at_least(1).to_slice())
            .map(|(sign, digits): (Option<char>, &str)| {
                let v = i64::from_str_radix(digits, 16).unwrap();
                Sexp::Int(if sign.is_some() { -v } else { v })
            });
        let bin = just('-')
            .or_not()
            .then_ignore(just("0b"))
            .then(text::digits(2).at_least(1).to_slice())
            .map(|(sign, digits): (Option<char>, &str)| {
                let v = i64::from_str_radix(digits, 2).unwrap();
                Sexp::Int(if sign.is_some() { -v } else { v })
            });

        // Common Lisp の #x（16進）。#X も可。符号は接頭辞の後（例: #x-FF）。
        // Common Lisp 流の `#` 基数記法。今は #x のみ。#b #o #nr は今後追加予定。
        let cl_hex = just('#')
            .ignore_then(one_of("xX"))
            .ignore_then(one_of("+-").or_not())
            .then(text::digits(16).at_least(1).to_slice())
            .map(|(sign, digits): (Option<char>, &str)| {
                let v = i64::from_str_radix(digits, 16).unwrap();
                Sexp::Int(if sign == Some('-') { -v } else { v })
            });

        // --- 数値: 整数 / 浮動小数（10 進） ---
        let frac = just('.').then(text::digits(10).to_slice());
        let exp = one_of("eE")
            .then(one_of("+-").or_not())
            .then(text::digits(10).to_slice());
        let number = just('-')
            .or_not()
            .then(text::int(10))
            .then(frac.or_not())
            .then(exp.or_not())
            .to_slice()
            .map(|s: &str| {
                if s.contains('.') || s.contains('e') || s.contains('E') {
                    Sexp::Float(s.parse().unwrap())
                } else {
                    Sexp::Int(s.parse().unwrap())
                }
            });

        // --- 文字列 ---
        let escape = just('\\').ignore_then(choice((
            just('\\'),
            just('"'),
            just('n').to('\n'),
            just('t').to('\t'),
            just('r').to('\r'),
        )));
        let string = none_of("\\\"")
            .or(escape)
            .repeated()
            .collect::<String>()
            .delimited_by(just('"'), just('"'))
            .map(Sexp::Str);

        // --- キーワード :foo ---
        let keyword = just(':')
            .ignore_then(
                any()
                    .filter(|c: &char| is_sym_char(*c))
                    .repeated()
                    .at_least(1)
                    .to_slice(),
            )
            .map(|s: &str| Sexp::Keyword(s.to_string()));

        // --- シンボル（nil だけ特別扱い） ---
        let symbol = any()
            .filter(|c: &char| is_sym_char(*c))
            .repeated()
            .at_least(1)
            .to_slice()
            .map(|s: &str| {
                if s == "nil" {
                    Sexp::Nil
                } else {
                    Sexp::Symbol(s.to_string())
                }
            });

        // 数値を先に試す（数字始まりは数値として読む）。
        // 基数リテラル(0x/0b/#x)は 10 進 number より前に置く。
        let atom = choice((hex, bin, cl_hex, number, string, keyword, symbol));

        // --- リスト（dotted pair 対応、`()` は nil） ---
        let items = value.clone().repeated().collect::<Vec<_>>();
        let tail = just('.').padded_by(pad.clone()).ignore_then(value.clone());
        let list = items
            .then(tail.or_not())
            .delimited_by(
                just('(').padded_by(pad.clone()),
                just(')').padded_by(pad.clone()),
            )
            .map(|(items, tail): (Vec<Sexp>, Option<Sexp>)| match tail {
                Some(t) => Sexp::Dotted(items, Box::new(t)),
                None if items.is_empty() => Sexp::Nil,
                None => Sexp::List(items),
            });

        choice((list, atom)).padded_by(pad.clone())
    })
    .then_ignore(end())
}

#[cfg(test)]
mod tests {
    use crate::ast::Sexp;
    use chumsky::Parser;

    /// パースして Sexp を取り出す（失敗なら panic）。
    fn parse(s: &str) -> Sexp {
        super::parser().parse(s).into_result().expect("should parse")
    }

    /// パースが失敗するか。
    fn is_err(s: &str) -> bool {
        super::parser().parse(s).into_result().is_err()
    }

    fn sym(s: &str) -> Sexp {
        Sexp::Symbol(s.to_string())
    }

    // ---- OK 系: 正しく読めること ----

    #[test]
    fn atoms() {
        assert_eq!(parse("42"), Sexp::Int(42));
        assert_eq!(parse("-7"), Sexp::Int(-7));
        assert_eq!(parse("0.75"), Sexp::Float(0.75));
        assert_eq!(parse("-3.14"), Sexp::Float(-3.14));
        assert_eq!(parse("foo"), sym("foo"));
        assert_eq!(parse("t"), sym("t")); // t は普通のシンボル
        assert_eq!(parse(":kw"), Sexp::Keyword("kw".to_string()));
        assert_eq!(parse(r#""ab""#), Sexp::Str("ab".to_string()));
    }

    #[test]
    fn nil_and_empty_list_are_same() {
        assert_eq!(parse("nil"), Sexp::Nil);
        assert_eq!(parse("()"), Sexp::Nil);
    }

    #[test]
    fn string_escapes() {
        assert_eq!(parse(r#""a\nb\"c\\d""#), Sexp::Str("a\nb\"c\\d".to_string()));
    }

    #[test]
    fn radix_c_style() {
        assert_eq!(parse("0xFF"), Sexp::Int(255));
        assert_eq!(parse("0b1010"), Sexp::Int(10));
        assert_eq!(parse("-0x10"), Sexp::Int(-16));
    }

    #[test]
    fn radix_cl_style() {
        assert_eq!(parse("#xFF"), Sexp::Int(255));
        assert_eq!(parse("#X1f"), Sexp::Int(31));
        assert_eq!(parse("#x-10"), Sexp::Int(-16));
    }

    #[test]
    fn lists() {
        assert_eq!(
            parse("(1 2 3)"),
            Sexp::List(vec![Sexp::Int(1), Sexp::Int(2), Sexp::Int(3)])
        );
        assert_eq!(
            parse("(a (b c))"),
            Sexp::List(vec![sym("a"), Sexp::List(vec![sym("b"), sym("c")])])
        );
    }

    #[test]
    fn dotted_pairs() {
        assert_eq!(
            parse("(a . b)"),
            Sexp::Dotted(vec![sym("a")], Box::new(sym("b")))
        );
        assert_eq!(
            parse("(a b . c)"),
            Sexp::Dotted(vec![sym("a"), sym("b")], Box::new(sym("c")))
        );
    }

    #[test]
    fn line_comments_ignored() {
        assert_eq!(parse("; comment\n42"), Sexp::Int(42));
        assert_eq!(parse("(1 ; x\n 2)"), Sexp::List(vec![Sexp::Int(1), Sexp::Int(2)]));
    }

    // ---- NG 系: Scheme 固有構文はエラーになること ----

    #[test]
    fn rejects_scheme_booleans() {
        assert!(is_err("#t"));
        assert!(is_err("#f"));
        assert!(is_err("#nil"));
    }

    #[test]
    fn rejects_scheme_radix_and_reader_macros() {
        // #b #o（Common Lisp では使うが本実装は未対応）、ベクタ、文字は今は拒否。
        assert!(is_err("#b1010"));
        assert!(is_err("#o17"));
        assert!(is_err("#(1 2 3)"));
        assert!(is_err("#\\a"));
    }

    #[test]
    fn rejects_scheme_inside_list() {
        // リストの内側に Scheme 構文があってもエラーになること。
        assert!(is_err("(a #t b)"));
        assert!(is_err("(1 #(2) 3)"));
    }

    #[test]
    fn rejects_malformed() {
        assert!(is_err("(unclosed"));
        assert!(is_err(")"));
        assert!(is_err("#xZZ")); // 不正な16進
    }
}
