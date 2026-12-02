#![doc = include_str!("../README.md")]

pub mod ast;
pub mod config;
pub mod printer;
// chumsky のパーサを公開 API に出さないため、reader は非公開にする。
mod reader;

use crate::ast::Sexp;
pub use crate::config::{PrintCase, PrinterConfig, ReaderConfig, ReadtableCase};
use crate::reader::ReadError;
use chumsky::Parser;
use chumsky::error::RichReason;

/// 文字列を 1 つの S式に読む（[`ReaderConfig::ansi`]）。
///
/// 成功すれば `Ok(Sexp)`、失敗すれば**エラーも S式**で返す。エラーの種類は
/// `:kind` で示し、種類ごとに持つ項目が違う:
/// ```text
/// (:ERROR :KIND :END-OF-INPUT    :SPAN (開始 終了) :LINE 行 :COL 列 :EXPECTED ("候補" ...))
/// (:ERROR :KIND :UNEXPECTED-CHAR :SPAN (開始 終了) :LINE 行 :COL 列 :FOUND "文字" :EXPECTED ("候補" ...))
/// (:ERROR :KIND :INVALID         :SPAN (開始 終了) :LINE 行 :COL 列 :REASON :種類 :TEXT "対象")
/// ```
/// キーワードの名前は大文字（`Sexp::Keyword("ERROR")` など）。既定の設定で読んだ
/// キーワードと同じ形なので、[`print`] で印字して [`read`] で読み直すと同じ S式に
/// 戻る。以下の説明では、読むときに大文字に変換される小文字の表記で書く。
/// - `:end-of-input`: 入力が途中で尽きた（閉じ括弧を待っているなど）。続きの入力があれば読めるかもしれない
/// - `:unexpected-char`: そこで許されない文字があった
/// - `:invalid`: 構文としては読めたが、その後の検査で誤りと分かった（未知の文字名など）。
///   `:reason` は誤りの種類を表す keyword（`:unknown-character-name` など）。`:text` は
///   誤りの対象の文字列で、対象が無い誤り（`:lone-dot`、`:dotted-without-car`）では省く
///
/// `:line`/`:col` は 1 始まり、`:span` の開始位置（文字単位）から数える。
/// 複数エラーはタグなしでそのまま並べたリスト `((:error ...) (:error ...) ...)` になる。
/// chumsky は公開シグネチャに出さない。
pub fn read(src: &str) -> Result<Sexp, Sexp> {
    read_with(src, ReaderConfig::ansi())
}

/// [`read`] の設定を指定できる版。
pub fn read_with(src: &str, cfg: ReaderConfig) -> Result<Sexp, Sexp> {
    reader::parser_with(cfg)
        .parse(src)
        .into_result()
        .map_err(|errs| errors_to_sexp(src, &errs))
}

/// 文字列に含まれる複数のフォームを順に読む（ファイル読み込み用）。
/// `read`/`read_with` は1フォームで入力の終端を要求するのに対し、
/// こちらは空白・コメントで区切られた複数フォームを読み進める。
pub fn read_all(src: &str, cfg: ReaderConfig) -> Result<Vec<Sexp>, Sexp> {
    reader::forms_parser_with(cfg)
        .parse(src)
        .into_result()
        .map_err(|errs| errors_to_sexp(src, &errs))
}

/// パースエラー列を S式にまとめる。1 件なら `(:error ...)`、複数ならタグなしで
/// `((:error ...) (:error ...) ...)`。
fn errors_to_sexp(src: &str, errs: &[ReadError<'_>]) -> Sexp {
    let mut forms: Vec<Sexp> = errs.iter().map(|e| error_to_sexp(src, e)).collect();
    if forms.len() == 1 {
        forms.pop().unwrap()
    } else {
        Sexp::List(forms)
    }
}

/// 1 件のパースエラーを構造化 S式にする。種類（`:kind`）は chumsky の
/// エラーの内容から決める: 期待した文字が無く入力が尽きた → `:end-of-input`、
/// 期待しない文字があった → `:unexpected-char`、reader の検査の誤り → `:invalid`。
fn error_to_sexp(src: &str, e: &ReadError<'_>) -> Sexp {
    let span = e.span();
    let (line, col) = line_col(src, span.start);
    // キーワードの名前は大文字にする。既定の設定（readtable-case :upcase）で
    // `(:error :kind ...)` と書いたものを読むと名前は大文字になるので、
    // 読んだものと同じ `Sexp` になり、既定の printer では `(:ERROR :KIND ...)`
    // と出る。ソースでは読みやすさのため小文字で書き、ここで変換する。
    let kw = |s: &str| Sexp::Keyword(s.to_uppercase());
    let expected = || -> Sexp {
        Sexp::List(
            e.expected()
                .map(|p| Sexp::Str(strip_redundant_quotes(p.to_string())))
                .collect(),
        )
    };

    let mut items = vec![kw("error"), kw("kind")];
    let mut rest = Vec::new();
    match e.reason() {
        RichReason::ExpectedFound { found: None, .. } => {
            items.push(kw("end-of-input"));
            rest.extend([kw("expected"), expected()]);
        }
        RichReason::ExpectedFound { found: Some(c), .. } => {
            items.push(kw("unexpected-char"));
            rest.extend([
                kw("found"),
                Sexp::Str(c.to_string()),
                kw("expected"),
                expected(),
            ]);
        }
        RichReason::Custom(invalid) => {
            items.push(kw("invalid"));
            rest.extend([kw("reason"), kw(invalid.reason.keyword())]);
            if let Some(text) = &invalid.text {
                rest.extend([kw("text"), Sexp::Str(text.clone())]);
            }
        }
    }
    items.extend([
        kw("span"),
        Sexp::List(vec![
            Sexp::Int(span.start as i64),
            Sexp::Int(span.end as i64),
        ]),
        kw("line"),
        Sexp::Int(line as i64),
        kw("col"),
        Sexp::Int(col as i64),
    ]);
    items.extend(rest);
    Sexp::List(items)
}

/// `pos`（`src` の先頭からの文字数オフセット）が何行目・何列目かを、
/// どちらも 1 始まりで返す。マルチバイト文字は 1 文字として数える。
fn line_col(src: &str, pos: usize) -> (usize, usize) {
    let mut line = 1;
    let mut col = 1;
    for (i, ch) in src.chars().enumerate() {
        if i >= pos {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

/// chumsky の `RichPattern` の表示は `'x'` のように単引用符で囲むことが
/// あり、そのまま `Sexp::Str` にすると printer がさらに二重引用符で
/// 囲むため `"'x'"` と二重クォートになる。単引用符で囲まれているだけの
/// 場合はここで剥がす（"digit" のような語はそのまま）。
fn strip_redundant_quotes(s: String) -> String {
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && bytes[0] == b'\'' && bytes[bytes.len() - 1] == b'\'' {
        s[1..s.len() - 1].to_string()
    } else {
        s
    }
}

/// S式を Common Lisp 風の文字列に整形する（[`PrinterConfig::ansi`]）。
///
/// シンボルは、[`read`] で読み直すと同じシンボルに戻るように書く。既定では
/// 名前を大文字で書き（`Sexp::Nil` は `NIL`）、小文字を含む名前などは `|foo|` の
/// ようにエスケープする。
pub fn print(sexp: &ast::Sexp) -> String {
    print_with(sexp, PrinterConfig::ansi())
}

/// [`print`] の設定を指定できる版。印字した文字列は `cfg.readtable` の設定で
/// [`read_with`] で読み直すと同じシンボルに戻る。
pub fn print_with(sexp: &ast::Sexp, cfg: PrinterConfig) -> String {
    printer::to_string_with(sexp, cfg)
}

#[cfg(test)]
mod tests {
    use crate::ast::Sexp;
    use crate::{PrinterConfig, ReaderConfig, print, print_with, read, read_all, read_with};

    /// read の後に print、その結果を再び read すると元の値に一致すること。
    fn roundtrip(s: &str) {
        let first = read(s).expect("1st parse");
        let printed = print(&first);
        let second = read(&printed).expect("2nd parse");
        assert_eq!(first, second, "往復不一致: {s:?} -> {printed:?}");
    }

    #[test]
    fn roundtrips() {
        for s in [
            "42",
            "#xFF",
            "-3.14",
            "FOO",
            ":KW",
            r#""a\nb\"c""#,
            "NIL",
            "()",
            "(1 2 (3 4) :K \"s\")",
            "(A . B)",
            "(A B . C)",
            "#\\a",
            "#\\Space",
            "#(1 2 3)",
            "`(A ,B ,@C)",
        ] {
            roundtrip(s);
        }
    }

    #[test]
    fn print_normalizes_to_decimal_and_nil() {
        // 基数は値に持たないので 10 進出力。() は NIL に正規化。
        assert_eq!(print(&read("#xFF").unwrap()), "255");
        assert_eq!(print(&read("()").unwrap()), "NIL");
        assert_eq!(print(&read("(car nil)").unwrap()), "(CAR NIL)");
    }

    #[test]
    fn print_with_tools_keeps_names_as_written() {
        // tools() は大文字・小文字を変換しないので、名前は読んだとおりに出る。
        let tools = |s: &str| {
            print_with(
                &read_with(s, ReaderConfig::tools()).unwrap(),
                PrinterConfig::tools(),
            )
        };
        assert_eq!(tools("(foo Bar :kw nil NIL)"), "(foo Bar :kw nil NIL)");
        // C 風の基数で数として読める名前はエスケープする。
        assert_eq!(tools("|0x10|"), "|0x10|");
        // 既定の設定では、同じ名前を読み直せるようにエスケープする。
        assert_eq!(
            print(&read_with("(foo Bar)", ReaderConfig::tools()).unwrap()),
            "(|foo| |Bar|)"
        );
    }

    #[test]
    fn tools_config_differs_from_ansi_in_three_points() {
        // tools() は ansi() と 3 点だけが違う: 大文字変換しない、C風基数リテラルを
        // 許す、ベクタ・文字・逆引用符を受け付けない。
        assert_eq!(
            read_with("foo", ReaderConfig::tools()),
            Ok(Sexp::Symbol("foo".to_string()))
        );
        assert_eq!(read_with("0xFF", ReaderConfig::tools()), Ok(Sexp::Int(255)));
        assert!(
            read_with("#(1 2 3)", ReaderConfig::tools()).is_err(),
            "tools ではベクタ無効"
        );
    }

    #[test]
    fn read_all_reads_multiple_forms() {
        let forms = read_all("1 2 (3 4)\n; comment\n5", ReaderConfig::ansi()).unwrap();
        assert_eq!(
            forms,
            vec![
                Sexp::Int(1),
                Sexp::Int(2),
                Sexp::List(vec![Sexp::Int(3), Sexp::Int(4)]),
                Sexp::Int(5),
            ]
        );
    }

    #[test]
    fn read_rejects_scheme() {
        // 公開 API 越しでも Scheme 固有構文（#t #f #nil）はエラー。
        assert!(read("#t").is_err());
        assert!(read("#f").is_err());
        assert!(read("#nil").is_err());
    }

    #[test]
    fn read_accepts_ansi_vector_and_char() {
        // #( と #\ は Scheme 固有ではなく ANSI Common Lisp の標準構文
        // （CLHS 2.4.8.3 Sharpsign Left-Parenthesis が #( をベクタの記法として、
        // 2.4.8.1 Sharpsign Backslash が #\ を文字の記法として定めている）なので、
        // 既定（ansi）では受理する。
        assert_eq!(
            read("#(1 2 3)"),
            Ok(Sexp::Vector(vec![Sexp::Int(1), Sexp::Int(2), Sexp::Int(3)]))
        );
        assert_eq!(read("#\\a"), Ok(Sexp::Char('a')));
    }

    // ---- エラーが構造化 S式であること ----

    /// エラーの S式のキーワード。名前は大文字（`error_to_sexp` と同じ）なので、
    /// テストでは小文字で書き、ここで大文字にする。
    fn kw(s: &str) -> Sexp {
        Sexp::Keyword(s.to_uppercase())
    }

    /// 1 件のエラー `(:error :k1 v1 :k2 v2 ...)` の、keyword `key` の値。無ければ None。
    fn get<'a>(err: &'a Sexp, key: &str) -> Option<&'a Sexp> {
        let Sexp::List(items) = err else {
            panic!("error は List であるべき: {err:?}")
        };
        assert_eq!(items[0], kw("error"), "1 件のエラーであるべき: {err:?}");
        items[1..]
            .chunks(2)
            .find(|pair| pair[0] == kw(key))
            .map(|pair| &pair[1])
    }

    /// エラーが持つ keyword の並び（値を除く）。
    fn keys(err: &Sexp) -> Vec<Sexp> {
        let Sexp::List(items) = err else {
            panic!("error は List であるべき: {err:?}")
        };
        items[1..].chunks(2).map(|pair| pair[0].clone()).collect()
    }

    /// 複数のエラー（タグなしのリスト）を 1 件ずつに分ける。
    fn errors(err: &Sexp) -> Vec<&Sexp> {
        match err {
            Sexp::List(items) if items.first() == Some(&kw("error")) => vec![err],
            Sexp::List(items) => items.iter().collect(),
            other => panic!("error は List であるべき: {other:?}"),
        }
    }

    #[test]
    fn unexpected_char_error_has_found_and_expected() {
        // #t はエラーになり、found は "t" になる
        // (span・line・col の厳密な位置はトークン化方式の実装詳細なので
        // ここでは見ない。1行目なので line は 1 だけ確認する)。
        let err = read("#t").unwrap_err();
        assert_eq!(
            keys(&err),
            ["kind", "span", "line", "col", "found", "expected"].map(kw)
        );
        assert_eq!(get(&err, "kind"), Some(&kw("unexpected-char")));
        assert!(matches!(get(&err, "span"), Some(Sexp::List(v)) if v.len() == 2));
        assert_eq!(get(&err, "line"), Some(&Sexp::Int(1)));
        assert!(matches!(get(&err, "col"), Some(Sexp::Int(n)) if *n >= 1));
        assert_eq!(get(&err, "found"), Some(&Sexp::Str("t".to_string())));
        assert!(matches!(get(&err, "expected"), Some(Sexp::List(v)) if !v.is_empty()));
    }

    #[test]
    fn end_of_input_error_has_expected_but_no_found() {
        // 末尾で閉じ括弧待ちのまま入力が尽きた。:found は持たない。
        let err = read("(unclosed").unwrap_err();
        assert_eq!(
            keys(&err),
            ["kind", "span", "line", "col", "expected"].map(kw)
        );
        assert_eq!(get(&err, "kind"), Some(&kw("end-of-input")));
    }

    #[test]
    fn invalid_error_has_reason_and_text() {
        // 読んだ後の検査の誤り。:found と :expected は持たない。
        for (src, reason, text) in [
            // 未知の文字名の例には、標準の文字名の綴り間違いを使う（Space → Spce）。
            ("#\\Spce", "unknown-character-name", Some("Spce")),
            ("#40r1", "invalid-radix", Some("40")),
            // :text は誤りの対象の文字列。:invalid-digit の対象は桁で、符号は含まない。
            ("#2r12", "invalid-digit", Some("12")),
            ("#2r-12", "invalid-digit", Some("12")),
            // 基数が u32 に収まらなくても panic せず、範囲外の基数と同じ誤りにする。
            ("#99999999999r1", "invalid-radix", Some("99999999999")),
            // 値が i64 に収まらなくても panic しない。:integer-too-large の対象は
            // 整数そのもので、接頭辞を含む書かれたとおりの文字列。
            (
                "#xFFFFFFFFFFFFFFFFFFFF",
                "integer-too-large",
                Some("#xFFFFFFFFFFFFFFFFFFFF"),
            ),
            (
                "#x-8000000000000001",
                "integer-too-large",
                Some("#x-8000000000000001"),
            ),
            (
                "#b11111111111111111111111111111111111111111111111111111111111111111",
                "integer-too-large",
                Some("#b11111111111111111111111111111111111111111111111111111111111111111"),
            ),
            (
                "#o7777777777777777777777",
                "integer-too-large",
                Some("#o7777777777777777777777"),
            ),
            (
                "#16rFFFFFFFFFFFFFFFFFFFF",
                "integer-too-large",
                Some("#16rFFFFFFFFFFFFFFFFFFFF"),
            ),
            // f64 に収まらない浮動小数も、無限大にせず誤りにする。
            ("1e999", "float-too-large", Some("1e999")),
            ("-1e999", "float-too-large", Some("-1e999")),
            ("1.5e400", "float-too-large", Some("1.5e400")),
            // e 以外の指数の記号でも同じ。:text は書かれたとおり。
            ("1d999", "float-too-large", Some("1d999")),
            ("1f999", "float-too-large", Some("1f999")),
            // 10 進の整数も、i64 に収まらなければシンボルにせず誤りにする。
            // :text はトークンとして書かれたとおりの文字列。
            (
                "99999999999999999999",
                "integer-too-large",
                Some("99999999999999999999"),
            ),
            (
                "+99999999999999999999",
                "integer-too-large",
                Some("+99999999999999999999"),
            ),
            (
                "99999999999999999999.",
                "integer-too-large",
                Some("99999999999999999999."),
            ),
            (
                "-9223372036854775809",
                "integer-too-large",
                Some("-9223372036854775809"),
            ),
            ("..", "dots-only", Some("..")),
            ("a:b:c", "invalid-colons", Some("a:b:c")),
            ("::foo", "empty-package-name", Some("::foo")),
            (":", "empty-keyword", Some(":")),
            ("foo::", "missing-symbol-name", Some("foo::")),
            (".", "lone-dot", None),
            ("(. b)", "dotted-without-car", None),
        ] {
            let err = read(src).unwrap_err();
            assert_eq!(get(&err, "kind"), Some(&kw("invalid")), "{src}: {err:?}");
            assert_eq!(get(&err, "reason"), Some(&kw(reason)), "{src}: {err:?}");
            assert_eq!(
                get(&err, "text"),
                text.map(|t| Sexp::Str(t.to_string())).as_ref(),
                "{src}: {err:?}"
            );
            assert_eq!(get(&err, "found"), None, "{src}: {err:?}");
            assert_eq!(get(&err, "expected"), None, "{src}: {err:?}");
        }
    }

    #[test]
    fn radix_integer_reads_the_i64_limits() {
        // 符号を付けたまま変換するので、i64 の最小値も読める。
        assert_eq!(read("#x-8000000000000000"), Ok(Sexp::Int(i64::MIN)));
        assert_eq!(read("#16r-8000000000000000"), Ok(Sexp::Int(i64::MIN)));
        assert_eq!(read("#x7FFFFFFFFFFFFFFF"), Ok(Sexp::Int(i64::MAX)));
        assert_eq!(read("#x+FF"), Ok(Sexp::Int(255)));
    }

    #[test]
    fn decimal_integer_reads_the_i64_limits() {
        // 符号を付けたまま変換するので、i64 の最小値も読める。
        assert_eq!(read("-9223372036854775808"), Ok(Sexp::Int(i64::MIN)));
        assert_eq!(read("9223372036854775807"), Ok(Sexp::Int(i64::MAX)));
        assert_eq!(read("9223372036854775807."), Ok(Sexp::Int(i64::MAX)));
    }

    #[test]
    fn c_radix_integer() {
        // tools() の C 風の基数。
        let tools = |s: &str| read_with(s, ReaderConfig::tools());
        assert_eq!(tools("0xFF"), Ok(Sexp::Int(255)));
        assert_eq!(tools("-0x8000000000000000"), Ok(Sexp::Int(i64::MIN)));
        assert_eq!(tools("0x7FFFFFFFFFFFFFFF"), Ok(Sexp::Int(i64::MAX)));
        // i64 に収まらなければ、シンボルにせず誤りにする。
        for src in ["0xFFFFFFFFFFFFFFFFFFFF", "-0x8000000000000001"] {
            let err = tools(src).unwrap_err();
            assert_eq!(get(&err, "reason"), Some(&kw("integer-too-large")), "{src}");
            assert_eq!(
                get(&err, "text"),
                Some(&Sexp::Str(src.to_string())),
                "{src}"
            );
        }
        // 桁の側の符号や、その基数で使えない文字は、数ではなくシンボル。
        // 以前は 0x-5 が -5 と読まれ、-0x-8000000000000000 は panic していた。
        for src in ["0x-5", "0x+5", "-0x-8000000000000000", "0xZZ", "0x"] {
            assert_eq!(tools(src), Ok(Sexp::Symbol(src.to_string())), "{src}");
        }
    }

    #[test]
    fn float_limits() {
        // 下に外れる場合は、SBCL 2.4.7 と同じく 0.0。
        assert_eq!(read("1e-999"), Ok(Sexp::Float(0.0)));
        assert_eq!(read("1.7976931348623157e308"), Ok(Sexp::Float(f64::MAX)));
    }

    #[test]
    fn every_exponent_marker_reads_as_double() {
        // e、s、f、d、l とその大文字は、どれも指数の記号として読み、倍精度にする
        // （この crate の浮動小数 `Sexp::Float` の表現は倍精度 1 つ）。
        for (src, same_as) in [
            ("1d0", "1e0"),
            ("1.5s0", "1.5e0"),
            ("2f1", "2e1"),
            ("1L2", "1e2"),
            ("1.0D-3", "1.0e-3"),
            ("-3S+2", "-3e+2"),
        ] {
            assert_eq!(read(src), read(same_as), "{src}");
            assert!(matches!(read(src), Ok(Sexp::Float(_))), "{src}");
        }
        assert_eq!(read("1d0"), Ok(Sexp::Float(1.0)));
        assert_eq!(read("2f1"), Ok(Sexp::Float(20.0)));
    }

    #[test]
    fn exponent_marker_without_digits_stays_symbol() {
        // 指数の数字が無ければ、指数として扱わず、今までどおりシンボル。
        for (src, name) in [("1d", "1D"), ("1f", "1F"), ("d5", "D5"), ("1x2", "1X2")] {
            assert_eq!(read(src), Ok(Sexp::Symbol(name.to_string())), "{src}");
        }
    }

    #[test]
    fn tokens_that_are_not_numbers_stay_symbols() {
        // 数の構文に合わないトークンは、今までどおりシンボル。
        for (src, name) in [
            ("1+", "1+"),
            ("+", "+"),
            ("-", "-"),
            ("1e", "1E"),
            ("\\99999999999999999999", "99999999999999999999"),
        ] {
            assert_eq!(read(src), Ok(Sexp::Symbol(name.to_string())), "{src}");
        }
    }

    #[test]
    fn disabled_syntax_is_an_invalid_error() {
        // tools() で無効にした構文は、:reason :disabled-syntax になる。
        for (src, text) in [
            ("#(1)", "#("),
            ("#\\a", "#\\"),
            ("`a", "`"),
            (",a", ","),
            (",@a", ",@"),
        ] {
            let err = read_with(src, ReaderConfig::tools()).unwrap_err();
            assert_eq!(get(&err, "kind"), Some(&kw("invalid")), "{src}: {err:?}");
            assert_eq!(
                get(&err, "reason"),
                Some(&kw("disabled-syntax")),
                "{src}: {err:?}"
            );
            assert_eq!(
                get(&err, "text"),
                Some(&Sexp::Str(text.to_string())),
                "{src}: {err:?}"
            );
        }
    }

    #[test]
    fn every_invalid_error_in_one_input_is_reported() {
        // 未知の文字名（標準の文字名の綴り間違い）が 2 つあると、2 件とも出る。
        let err = read("(#\\Spce #\\Retrun)").unwrap_err();
        let texts: Vec<_> = errors(&err)
            .into_iter()
            .map(|e| get(e, "text").cloned())
            .collect();
        assert_eq!(
            texts,
            [
                Some(Sexp::Str("Spce".to_string())),
                Some(Sexp::Str("Retrun".to_string()))
            ]
        );
    }

    #[test]
    fn dotted_pair_still_reads_after_lone_dot_check() {
        // 単独の "." を読むのに失敗することで、リストの要素の並びが終わり、
        // dotted pair の "." として読み直される。
        assert!(read("(a . b)").is_ok());
        assert!(read("(a b . c)").is_ok());
    }

    #[test]
    fn invalid_inside_unclosed_form_and_after_it() {
        // 閉じていない形の中の検査の誤りは、リストの読み直しで消え、
        // :end-of-input だけが残る（chumsky が選択肢を試し直すときに、
        // 記録したエラーを消すため）。
        for src in ["(#\\Spce", "(a #\\Spce"] {
            let err = read(src).unwrap_err();
            assert_eq!(
                get(&err, "kind"),
                Some(&kw("end-of-input")),
                "{src}: {err:?}"
            );
            // 中の名前が本当に未知の文字名であること（閉じると :invalid が出る）。
            // これが無いと、名前が読めるものに変わっても上の確かめは通ってしまう。
            let closed = read(&format!("{src})")).unwrap_err();
            assert_eq!(
                get(&closed, "reason"),
                Some(&kw("unknown-character-name")),
                "{src}): {closed:?}"
            );
        }
        // 読み終えた形の検査の誤りの後に、閉じていない形が続くと、2 件が並ぶ。
        let err = read_all("#\\Spce (", ReaderConfig::ansi()).unwrap_err();
        let kinds: Vec<_> = errors(&err)
            .into_iter()
            .map(|e| get(e, "kind").cloned())
            .collect();
        assert_eq!(kinds, [Some(kw("invalid")), Some(kw("end-of-input"))]);
    }

    #[test]
    fn error_reports_line_and_col_for_later_lines() {
        // 1行目・2行目は空、3行目でエラー。col の厳密な位置はトークン化
        // 方式の実装詳細なので line だけ確認する。
        let err = read("\n\n #t").unwrap_err();
        assert_eq!(get(&err, "line"), Some(&Sexp::Int(3)));
        assert!(matches!(get(&err, "col"), Some(Sexp::Int(n)) if *n >= 1));
    }

    #[test]
    fn expected_patterns_are_not_double_quoted() {
        // strip_redundant_quotes: RichPattern 自身の単引用符を剥がしておく
        // ことで、printer が二重引用符で囲んでも "'x'" のような二重
        // クォートにならない。
        let err = read("#t").unwrap_err();
        let Some(Sexp::List(expected)) = get(&err, "expected") else {
            panic!(":expected は List であるべき")
        };
        for e in expected {
            let Sexp::Str(s) = e else {
                panic!(":expected の要素は Str であるべき: {e:?}")
            };
            assert!(
                !(s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2),
                "単引用符が残っている: {s:?}"
            );
        }
    }

    #[test]
    fn error_is_printable_as_sexp() {
        // エラーも S式なので printer で整形できる。
        let err = read("#t").unwrap_err();
        assert!(print(&err).starts_with("(:ERROR :KIND :UNEXPECTED-CHAR :SPAN "));
    }

    #[test]
    fn printed_error_reads_back_as_the_same_sexp() {
        // キーワードの名前が大文字なので、既定の設定で印字して読み直すと、
        // 同じ S式に戻る。
        for src in ["#t", "(unclosed", "#\\Spce", "(#\\Spce #\\Retrun)"] {
            let err = read(src).unwrap_err();
            assert_eq!(read(&print(&err)), Ok(err.clone()), "{src}");
        }
    }
}
