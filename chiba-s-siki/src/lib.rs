//! chiba-s-siki: Common Lisp 風 S式のライブラリ。
//!
//! 外部 crate からは `use chiba_s_siki::{read, print, ast::Sexp};` で使える。
//! reader / printer / ast を公開し、chumsky を表に出さない簡易入口 read / print も用意する。
//!
//! `read`/`parser` は [`ReaderConfig::ansi`]（ANSI Common Lisp 準拠寄り）を使う。
//! 設定ファイル読み取りなど別の用途には [`read_with`]/[`read_all`] と
//! [`ReaderConfig::tools`] を使う。

pub mod ast;
pub mod config;
pub mod printer;
pub mod reader;

use crate::ast::Sexp;
pub use crate::config::{ReaderConfig, ReadtableCase};
use chumsky::Parser;
use chumsky::error::Rich;

/// 文字列を 1 つの S式に読む（[`ReaderConfig::ansi`]）。
///
/// 成功すれば `Ok(Sexp)`、失敗すれば**エラーも S式**で返す:
/// ```text
/// (:error :span (開始 終了) :line 行 :col 列 :found "文字" :expected ("候補" ...))
/// ```
/// `:line`/`:col` は 1 始まり、`:span` の開始位置（文字単位）から数える。
/// `:found` は入力末尾（EOF）のとき `nil`。複数エラーはタグなしでそのまま並べたリスト
/// `((:error ...) (:error ...) ...)` になる。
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
fn errors_to_sexp(src: &str, errs: &[Rich<'_, char>]) -> Sexp {
    let mut forms: Vec<Sexp> = errs.iter().map(|e| error_to_sexp(src, e)).collect();
    if forms.len() == 1 {
        forms.pop().unwrap()
    } else {
        Sexp::List(forms)
    }
}

/// 1 件のパースエラーを構造化 S式にする。
fn error_to_sexp(src: &str, e: &Rich<'_, char>) -> Sexp {
    let span = e.span();
    let (line, col) = line_col(src, span.start);
    let found = match e.found() {
        Some(c) => Sexp::Str(c.to_string()),
        None => Sexp::Nil,
    };
    let expected: Vec<Sexp> = e
        .expected()
        .map(|p| Sexp::Str(strip_redundant_quotes(p.to_string())))
        .collect();
    Sexp::List(vec![
        Sexp::Keyword("error".to_string()),
        Sexp::Keyword("span".to_string()),
        Sexp::List(vec![
            Sexp::Int(span.start as i64),
            Sexp::Int(span.end as i64),
        ]),
        Sexp::Keyword("line".to_string()),
        Sexp::Int(line as i64),
        Sexp::Keyword("col".to_string()),
        Sexp::Int(col as i64),
        Sexp::Keyword("found".to_string()),
        found,
        Sexp::Keyword("expected".to_string()),
        Sexp::List(expected),
    ])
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

/// S式を Common Lisp 風の文字列に整形する。
pub fn print(sexp: &ast::Sexp) -> String {
    printer::to_string(sexp)
}

#[cfg(test)]
mod tests {
    use crate::ast::Sexp;
    use crate::{ReaderConfig, print, read, read_all, read_with};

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
        // 基数は値に持たないので 10 進出力。() は nil に正規化。
        assert_eq!(print(&read("#xFF").unwrap()), "255");
        assert_eq!(print(&read("()").unwrap()), "nil");
    }

    #[test]
    fn tools_config_keeps_0_2_0_like_behavior() {
        // 設定ファイル読み取り用途: 大文字変換しない、C風基数リテラルを許す。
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
        // （CLHS 2.4.8.3 / 2.4.8.5）なので、既定（ansi）では受理する。
        assert_eq!(
            read("#(1 2 3)"),
            Ok(Sexp::Vector(vec![Sexp::Int(1), Sexp::Int(2), Sexp::Int(3)]))
        );
        assert_eq!(read("#\\a"), Ok(Sexp::Char('a')));
    }

    // ---- エラーが構造化 S式であること ----

    #[test]
    fn error_is_structured_sexp() {
        // #t はエラーになり、found は "t" になる
        // (span・line・col の厳密な位置はトークン化方式の実装詳細なので
        // ここでは見ない。1行目なので line は 1 だけ確認する)。
        let err = read("#t").unwrap_err();
        match &err {
            Sexp::List(items) => {
                assert_eq!(items[0], Sexp::Keyword("error".to_string()));
                assert_eq!(items[1], Sexp::Keyword("span".to_string()));
                assert!(matches!(&items[2], Sexp::List(v) if v.len() == 2));
                assert_eq!(items[3], Sexp::Keyword("line".to_string()));
                assert_eq!(items[4], Sexp::Int(1));
                assert_eq!(items[5], Sexp::Keyword("col".to_string()));
                assert!(matches!(&items[6], Sexp::Int(n) if *n >= 1));
                assert_eq!(items[7], Sexp::Keyword("found".to_string()));
                assert_eq!(items[8], Sexp::Str("t".to_string()));
                assert_eq!(items[9], Sexp::Keyword("expected".to_string()));
                assert!(matches!(&items[10], Sexp::List(v) if !v.is_empty()));
            }
            other => panic!("error は List であるべき: {other:?}"),
        }
    }

    #[test]
    fn error_found_is_nil_on_eof() {
        // 末尾で閉じ括弧待ちのまま EOF: found は nil。
        let err = read("(unclosed").unwrap_err();
        match &err {
            Sexp::List(items) => {
                assert_eq!(items[7], Sexp::Keyword("found".to_string()));
                assert_eq!(items[8], Sexp::Nil);
            }
            other => panic!("error は List であるべき: {other:?}"),
        }
    }

    #[test]
    fn error_reports_line_and_col_for_later_lines() {
        // 1行目・2行目は空、3行目でエラー。col の厳密な位置はトークン化
        // 方式の実装詳細なので line だけ確認する。
        let err = read("\n\n #t").unwrap_err();
        match &err {
            Sexp::List(items) => {
                assert_eq!(items[3], Sexp::Keyword("line".to_string()));
                assert_eq!(items[4], Sexp::Int(3));
                assert_eq!(items[5], Sexp::Keyword("col".to_string()));
                assert!(matches!(&items[6], Sexp::Int(n) if *n >= 1));
            }
            other => panic!("error は List であるべき: {other:?}"),
        }
    }

    #[test]
    fn expected_patterns_are_not_double_quoted() {
        // strip_redundant_quotes: RichPattern 自身の単引用符を剥がしておく
        // ことで、printer が二重引用符で囲んでも "'x'" のような二重
        // クォートにならない。
        let err = read("#t").unwrap_err();
        let Sexp::List(items) = &err else {
            panic!("error は List であるべき")
        };
        let Sexp::List(expected) = &items[10] else {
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
        assert!(print(&err).starts_with("(:error :span "));
    }
}
