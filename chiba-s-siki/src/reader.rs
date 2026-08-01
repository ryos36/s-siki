//! reader: 文字列を [`Sexp`] に変換する。
//!
//! 方針:
//! - Common Lisp 風。`:keyword` に対応。
//! - Scheme 固有の `#`（`#t` `#f` `#nil` 等）は **受け付けない**（Common Lisp に存在しないため）。
//!   `#` 全体を禁じるのではなく、許す `#` を明示的に列挙する方針。
//! - Common Lisp の基数記法 `#x`（16進）`#b`（2進）`#o`（8進）`#nr`（n 進、例 `#16rFF`）に対応する。
//! - `nil` ≡ `()` ≡ 偽（厳密 Common Lisp セマンティクス）。どちらも [`Sexp::Nil`] に統一する。
//! - 数値は 10 進に加え `0x`/`0b`/`0o`（C 風）と `#x`/`#b`/`#o`/`#nr`（Common Lisp 風）に対応。いずれも [`Sexp::Int`] に格納する。

use chumsky::prelude::*;

use crate::ast::Sexp;

/// シンボル構成文字。`#` `:` `(` `)` `"` `;` 空白は含めない。
/// `.` は含める（`:0.1` のようなバージョン番号keyword等のため）。
/// 単独の `.`（dotted pair の区切り）とは `symbol` 側で区別する。
fn is_sym_char(c: char) -> bool {
    c.is_alphanumeric() || "+-*/=<>!?_&%$@~^.".contains(c)
}

/// 文字列を 1 つの S式として読むパーサ。末尾まで消費する。
pub fn parser<'a>() -> impl Parser<'a, &'a str, Sexp, extra::Err<Rich<'a, char>>> {
    // 空白と `;` 行コメントを読み飛ばす padding。
    let pad = choice((
        any().filter(|c: &char| c.is_whitespace()).ignored(),
        just(';')
            .then(none_of("\n").repeated().to_slice())
            .ignored(),
    ))
    .repeated()
    .ignored();

    recursive(|value| {
        // --- 基数リテラル: 0x（16進）/ 0b（2進）/ 0o（8進） ---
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
        let oct = just('-')
            .or_not()
            .then_ignore(just("0o"))
            .then(text::digits(8).at_least(1).to_slice())
            .map(|(sign, digits): (Option<char>, &str)| {
                let v = i64::from_str_radix(digits, 8).unwrap();
                Sexp::Int(if sign.is_some() { -v } else { v })
            });

        // Common Lisp の `#` 基数記法: #x（16進）/ #b（2進）/ #o（8進）。
        // #X #B #O も可。符号は接頭辞の後（例: #x-FF）。
        let cl_hex = just('#')
            .ignore_then(one_of("xX"))
            .ignore_then(one_of("+-").or_not())
            .then(text::digits(16).at_least(1).to_slice())
            .map(|(sign, digits): (Option<char>, &str)| {
                let v = i64::from_str_radix(digits, 16).unwrap();
                Sexp::Int(if sign == Some('-') { -v } else { v })
            });
        let cl_bin = just('#')
            .ignore_then(one_of("bB"))
            .ignore_then(one_of("+-").or_not())
            .then(text::digits(2).at_least(1).to_slice())
            .map(|(sign, digits): (Option<char>, &str)| {
                let v = i64::from_str_radix(digits, 2).unwrap();
                Sexp::Int(if sign == Some('-') { -v } else { v })
            });
        let cl_oct = just('#')
            .ignore_then(one_of("oO"))
            .ignore_then(one_of("+-").or_not())
            .then(text::digits(8).at_least(1).to_slice())
            .map(|(sign, digits): (Option<char>, &str)| {
                let v = i64::from_str_radix(digits, 8).unwrap();
                Sexp::Int(if sign == Some('-') { -v } else { v })
            });

        // Common Lisp の #nr（n 進）。n は 10 進で 2〜36 の基数、r/R の後に符号・桁が続く
        // （例: #16rFF、#2r1010、#3r-21）。
        let cl_radix_n = just('#')
            .ignore_then(text::digits(10).at_least(1).to_slice())
            .then_ignore(one_of("rR"))
            .then(one_of("+-").or_not())
            .then(
                any()
                    .filter(|c: &char| c.is_alphanumeric())
                    .repeated()
                    .at_least(1)
                    .to_slice(),
            )
            .try_map(
                |((radix_str, sign), digits): ((&str, Option<char>), &str), span| {
                    let radix: u32 = radix_str.parse().unwrap();
                    if !(2..=36).contains(&radix) {
                        return Err(Rich::custom(span, format!("#nr の基数は 2〜36: {radix}")));
                    }
                    let v = i64::from_str_radix(digits, radix).map_err(|_| {
                        Rich::custom(span, format!("#{radix}r の桁として不正: {digits:?}"))
                    })?;
                    Ok(Sexp::Int(if sign == Some('-') { -v } else { v }))
                },
            );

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
        // 単独の "." は dotted pair の区切りなので symbol としては受理しない
        // (list 側の tail パーサに処理を譲る)。
        let symbol = any()
            .filter(|c: &char| is_sym_char(*c))
            .repeated()
            .at_least(1)
            .to_slice()
            .try_map(|s: &str, span| {
                if s == "." {
                    Err(Rich::custom(span, "単独の . は symbol ではない"))
                } else if s == "nil" {
                    Ok(Sexp::Nil)
                } else {
                    Ok(Sexp::Symbol(s.to_string()))
                }
            });

        // 数値を先に試す（数字始まりは数値として読む）。
        // 基数リテラル(0x/0b/0o/#x/#b/#o/#nr)は 10 進 number より前に置く。
        let atom = choice((
            cl_radix_n, hex, bin, oct, cl_hex, cl_bin, cl_oct, number, string, keyword, symbol,
        ));

        // --- リスト（dotted pair 対応、`()` は nil） ---
        let items = value.clone().repeated().collect::<Vec<_>>();
        let tail = just('.').padded_by(pad).ignore_then(value.clone());
        let list = items
            .then(tail.or_not())
            .delimited_by(just('(').padded_by(pad), just(')').padded_by(pad))
            .map(|(items, tail): (Vec<Sexp>, Option<Sexp>)| match tail {
                Some(t) => Sexp::Dotted(items, Box::new(t)),
                None if items.is_empty() => Sexp::Nil,
                None => Sexp::List(items),
            });

        choice((list, atom)).padded_by(pad)
    })
    .then_ignore(end())
}

#[cfg(test)]
mod tests {
    use crate::ast::Sexp;
    use chumsky::Parser;

    /// パースして Sexp を取り出す（失敗なら panic）。
    fn parse(s: &str) -> Sexp {
        super::parser()
            .parse(s)
            .into_result()
            .expect("should parse")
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
    // -3.14 は円周率の近似ではなく単なる任意の浮動小数のテスト値。
    #[allow(clippy::approx_constant)]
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
        assert_eq!(
            parse(r#""a\nb\"c\\d""#),
            Sexp::Str("a\nb\"c\\d".to_string())
        );
    }

    #[test]
    fn radix_c_style() {
        assert_eq!(parse("0xFF"), Sexp::Int(255));
        assert_eq!(parse("0b1010"), Sexp::Int(10));
        assert_eq!(parse("0o17"), Sexp::Int(15));
        assert_eq!(parse("-0x10"), Sexp::Int(-16));
        assert_eq!(parse("-0o17"), Sexp::Int(-15));
    }

    #[test]
    fn radix_cl_style() {
        assert_eq!(parse("#xFF"), Sexp::Int(255));
        assert_eq!(parse("#X1f"), Sexp::Int(31));
        assert_eq!(parse("#x-10"), Sexp::Int(-16));
        assert_eq!(parse("#b1010"), Sexp::Int(10));
        assert_eq!(parse("#B1010"), Sexp::Int(10));
        assert_eq!(parse("#b-101"), Sexp::Int(-5));
        assert_eq!(parse("#o17"), Sexp::Int(15));
        assert_eq!(parse("#O17"), Sexp::Int(15));
        assert_eq!(parse("#o-17"), Sexp::Int(-15));
    }

    #[test]
    fn radix_n_style() {
        assert_eq!(parse("#16rFF"), Sexp::Int(255));
        assert_eq!(parse("#2r1010"), Sexp::Int(10));
        assert_eq!(parse("#3r-21"), Sexp::Int(-7));
        assert_eq!(parse("#36rZ"), Sexp::Int(35));
        assert!(is_err("#1r0")); // 基数は 2〜36
        assert!(is_err("#37r0")); // 基数は 2〜36
        assert!(is_err("#2r2")); // 2進に不正な桁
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
    fn keyword_with_dot() {
        // vsm-linker の .param/.stparam が `(:version :0.1)` のように
        // ドットを含む keyword をバージョン番号として使う。
        assert_eq!(
            parse("(:version :0.1)"),
            Sexp::List(vec![
                Sexp::Keyword("version".to_string()),
                Sexp::Keyword("0.1".to_string()),
            ])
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
    fn symbols_with_dot() {
        // Common Lisp では . はシンボル構成文字。単独の "." だけが
        // consing dot として特別扱いされる。
        assert_eq!(parse("a.b"), sym("a.b"));
        assert_eq!(parse("a."), sym("a."));
        assert_eq!(parse(".a."), sym(".a."));
    }

    #[test]
    fn lone_dot_is_not_a_symbol() {
        // 単独の "." は consing dot 用の予約トークンで、list の外では
        // 意味を持たずエラーになる。
        assert!(is_err("."));
    }

    #[test]
    fn dot_needs_both_side_space_for_consing() {
        // consing dot として機能するのは "." が独立したトークンの場合のみ。
        // 片側にでも空白がなければシンボルの一部として飲み込まれる。
        assert_eq!(parse("(a.b)"), Sexp::List(vec![sym("a.b")]));
        assert_eq!(parse("(a .b)"), Sexp::List(vec![sym("a"), sym(".b")]));
        assert_eq!(parse("(a. b)"), Sexp::List(vec![sym("a."), sym("b")]));
    }

    #[test]
    fn colon_prefixed_symbol_is_keyword() {
        assert_eq!(parse(":a"), Sexp::Keyword("a".to_string()));
        assert_eq!(
            parse("(:a :b)"),
            Sexp::List(vec![
                Sexp::Keyword("a".to_string()),
                Sexp::Keyword("b".to_string())
            ])
        );
    }

    #[test]
    fn lone_colon_is_error() {
        assert!(is_err(":"));
        assert!(is_err("(:)"));
    }

    #[test]
    fn colon_not_at_symbol_start_is_rejected_at_top_level() {
        // : はシンボル構成文字に含まれないため、シンボル途中に現れると
        // そこでトークンが終わり、続く : が余ってエラーになる
        // (Common Lisp のパッケージ修飾子 package:symbol は未対応)。
        assert!(is_err("a:b"));
        assert!(is_err("a:"));
        assert!(is_err("a::b"));
        assert!(is_err("::a"));
    }

    #[test]
    fn colon_inside_list_silently_splits_into_two_atoms() {
        // 既知の問題: list の中では区切りが無くても symbol と keyword に
        // 分解されてしまう。Common Lisp のパッケージ修飾子構文としては
        // 扱われず、意図しない2要素になる。
        assert_eq!(
            parse("(a:b)"),
            Sexp::List(vec![sym("a"), Sexp::Keyword("b".to_string())])
        );
    }

    #[test]
    fn lone_hash_is_error() {
        assert!(is_err("#"));
        assert!(is_err("(#)"));
    }

    #[test]
    fn hash_not_a_valid_radix_prefix_is_rejected_at_top_level() {
        assert!(is_err("a#b"));
        assert!(is_err("a#x1"));
    }

    #[test]
    fn hash_inside_list_silently_splits_into_two_atoms() {
        // 既知の問題: Common Lisp では # はトークン先頭以外では通常の
        // シンボル構成文字だが、本実装は # を一切シンボル文字に含めない
        // ため、list の中で symbol と 基数リテラル に分解されてしまう。
        // 本来は Symbol("a#x1") になるべき。
        assert_eq!(parse("(a#x1)"), Sexp::List(vec![sym("a"), Sexp::Int(1)]));
    }

    #[test]
    fn line_comments_ignored() {
        assert_eq!(parse("; comment\n42"), Sexp::Int(42));
        assert_eq!(
            parse("(1 ; x\n 2)"),
            Sexp::List(vec![Sexp::Int(1), Sexp::Int(2)])
        );
    }

    // ---- NG 系: Scheme 固有構文はエラーになること ----

    #[test]
    fn rejects_scheme_booleans() {
        assert!(is_err("#t"));
        assert!(is_err("#f"));
        assert!(is_err("#nil"));
    }

    #[test]
    fn rejects_scheme_reader_macros() {
        // ベクタ、文字は Scheme 固有で本実装は未対応につき拒否。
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
