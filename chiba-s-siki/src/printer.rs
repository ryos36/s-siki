//! printer: [`Sexp`] を文字列に変換する（Common Lisp 風）。
//!
//! reader と往復できることを目標にする:
//! - キーワードは `:FOO`、`Sexp::Nil` は `NIL`、dotted pair は `(A . B)`。
//! - シンボルの名前は、印字した文字列を同じ設定（[`PrinterConfig::readtable`]）
//!   で読み直すと同じシンボルに戻るように書く。戻らない名前は `|...|` で囲む
//!   （CLHS 22.1.3.3 Printing Symbols は、`*print-escape*` が真のとき、同じ
//!   readtable で読み直して同じシンボルになるように、必要ならエスケープして
//!   書くと定めている）。どの名前をエスケープするか、大文字・小文字をどう書くかは
//!   SBCL 2.4.7 に合わせる（CLAUDE.md の「CLHS が処理系ごとに違ってよいと
//!   している箇所は SBCL に合わせる」）。
//! - 文字列はエスケープを復元（`\\` `\"` `\n` `\t` `\r`）。
//! - 浮動小数は必ず小数点を含む形で出し、読み戻しても Float になるようにする。

use crate::ast::Sexp;
use crate::config::{PrintCase, PrinterConfig, ReadtableCase};
use crate::reader::{is_plain_name_char, name_part_reads_as, plain_token_reads_as_symbol};

/// S式を 1 行の文字列に整形する（[`PrinterConfig::ansi`]）。
pub fn to_string(s: &Sexp) -> String {
    to_string_with(s, PrinterConfig::ansi())
}

/// S式を、設定を指定して 1 行の文字列に整形する。
///
/// `Sexp::Symbol("NIL")` は `Sexp::Nil` と同じシンボル（NIL）を表すものとして、
/// `Sexp::Nil` と同じに書く。読み直すと `Sexp::Nil` になる。
pub fn to_string_with(s: &Sexp, cfg: PrinterConfig) -> String {
    let list =
        |items: &[Sexp]| -> Vec<String> { items.iter().map(|x| to_string_with(x, cfg)).collect() };
    match s {
        Sexp::Nil => symbol_name(crate::reader::NIL_NAME, NamePosition::Symbol, cfg),
        Sexp::Symbol(name) => symbol_name(name, NamePosition::Symbol, cfg),
        Sexp::Keyword(k) => format!(":{}", symbol_name(k, NamePosition::Part, cfg)),
        Sexp::Qualified {
            package,
            name,
            internal,
        } => {
            let sep = if *internal { "::" } else { ":" };
            format!(
                "{}{sep}{}",
                symbol_name(package, NamePosition::Part, cfg),
                symbol_name(name, NamePosition::Part, cfg)
            )
        }
        Sexp::Uninterned(name) => format!("#:{}", symbol_name(name, NamePosition::Part, cfg)),
        Sexp::Int(n) => n.to_string(),
        // `{:?}` は f64 を必ず小数点つき（例: 1.0）で出すので往復が安定する。
        Sexp::Float(f) => format!("{f:?}"),
        Sexp::Str(v) => quote_string(v),
        Sexp::Char(c) => format!("#\\{}", char_name(*c)),
        Sexp::List(items) => format!("({})", list(items).join(" ")),
        Sexp::Dotted(items, tail) => {
            let mut parts = list(items);
            parts.push(".".to_string());
            parts.push(to_string_with(tail, cfg));
            format!("({})", parts.join(" "))
        }
        Sexp::Vector(items) => format!("#({})", list(items).join(" ")),
        Sexp::Backquote(x) => format!("`{}", to_string_with(x, cfg)),
        Sexp::Comma(x) => format!(",{}", to_string_with(x, cfg)),
        Sexp::CommaAt(x) => format!(",@{}", to_string_with(x, cfg)),
    }
}

/// 名前を書く位置。読み直したときの解釈が違う。
#[derive(Clone, Copy)]
enum NamePosition {
    /// パッケージ修飾の無いシンボル。トークン全体が数や NIL として読まれうる。
    Symbol,
    /// キーワードの名前、パッケージ修飾のパッケージ名と名前、uninterned の名前。
    /// 大文字・小文字の変換だけが関わる。
    Part,
}

/// シンボルの名前（またはその部分）を書く。エスケープが要らなければ
/// 大文字・小文字の書き方を当てた名前を、要れば `|...|` で囲んだ名前を返す。
fn symbol_name(name: &str, pos: NamePosition, cfg: PrinterConfig) -> String {
    let text = apply_print_case(name, cfg);
    if needs_escape(name, &text, pos, cfg) {
        escape_name(name)
    } else {
        text
    }
}

/// `name` を `text` とエスケープせずに書くと、読み直して同じ名前に戻らないか。
fn needs_escape(name: &str, text: &str, pos: NamePosition, cfg: PrinterConfig) -> bool {
    if name.is_empty() {
        return true;
    }
    if !name.chars().all(is_plain_name_char) {
        return true;
    }
    // ドットだけのトークンは、シンボルとしては読めない（CLHS 2.3.3 The Consing Dot）。
    if name.chars().all(|c| c == '.') {
        return true;
    }
    if is_potential_number(text) {
        return true;
    }
    match pos {
        NamePosition::Symbol => !plain_token_reads_as_symbol(text, name, cfg.readtable),
        NamePosition::Part => !name_part_reads_as(text, name, cfg.readtable),
    }
}

/// 名前を `|...|` で囲む。中の `|` と `\` には `\` を付ける。
fn escape_name(name: &str) -> String {
    let mut s = String::from("|");
    for c in name.chars() {
        if c == '|' || c == '\\' {
            s.push('\\');
        }
        s.push(c);
    }
    s.push('|');
    s
}

/// エスケープせずに書くときの、大文字・小文字の書き方（SBCL 2.4.7 に合わせる）。
///
/// - readtable-case が `Upcase` か `Downcase`: `*print-case*` に従う。
///   `Downcase` で `*print-case*` が `:upcase` なら、名前 `foo` を `FOO` と書く
///   （読むと小文字に変換されて `foo` に戻る）。
/// - `Preserve`: そのまま。
/// - `Invert`: 大文字・小文字の区別がある文字がすべて大文字ならすべて小文字に、
///   すべて小文字ならすべて大文字にし、混ざっていればそのまま。
///
/// エスケープが要る名前に当てた結果は使わない（`symbol_name`）。
fn apply_print_case(name: &str, cfg: PrinterConfig) -> String {
    match (cfg.readtable.case, cfg.print_case) {
        (ReadtableCase::Upcase | ReadtableCase::Downcase, PrintCase::Upcase) => {
            name.chars().map(to_upper).collect()
        }
        (ReadtableCase::Upcase | ReadtableCase::Downcase, PrintCase::Downcase) => {
            name.chars().map(to_lower).collect()
        }
        (ReadtableCase::Upcase | ReadtableCase::Downcase, PrintCase::Capitalize) => {
            capitalize(name)
        }
        (ReadtableCase::Preserve, _) => name.to_string(),
        (ReadtableCase::Invert, _) => {
            let has_upper = name.chars().any(char::is_uppercase);
            let has_lower = name.chars().any(char::is_lowercase);
            if has_upper && !has_lower {
                name.chars().map(to_lower).collect()
            } else if has_lower && !has_upper {
                name.chars().map(to_upper).collect()
            } else {
                name.to_string()
            }
        }
    }
}

/// 英数字の並び（単語）ごとに、先頭の文字を大文字、残りを小文字にする
/// （SBCL 2.4.7 は `FOO-BAR` を `Foo-Bar`、`1FOO` を `1foo` と書く）。
fn capitalize(name: &str) -> String {
    let mut out = String::new();
    let mut in_word = false;
    for c in name.chars() {
        if c.is_alphanumeric() {
            out.push(if in_word { to_lower(c) } else { to_upper(c) });
            in_word = true;
        } else {
            out.push(c);
            in_word = false;
        }
    }
    out
}

/// 大文字にした文字。大文字が 1 文字に決まらない文字（`ß` など）はそのまま。
fn to_upper(c: char) -> char {
    single(c.to_uppercase()).unwrap_or(c)
}

/// 小文字にした文字。小文字が 1 文字に決まらない文字はそのまま。
fn to_lower(c: char) -> char {
    single(c.to_lowercase()).unwrap_or(c)
}

fn single(mut it: impl Iterator<Item = char>) -> Option<char> {
    match (it.next(), it.next()) {
        (Some(c), None) => Some(c),
        _ => None,
    }
}

/// 大文字と小文字の対を持つ文字か（Common Lisp の `both-case-p` に当たる）。
fn has_case(c: char) -> bool {
    to_upper(c) != c || to_lower(c) != c
}

/// 10 進で読むときに、`text` が CLHS 2.3.1.1 Potential Numbers as Tokens の
/// potential number に当たるか。
///
/// 2.3.1.1 は、次のすべてを満たすトークンを potential number としている。
/// - 数字、符号（`+` `-`）、比の記号（`/`）、小数点（`.`）、拡張文字（`^` `_`）、
///   number marker だけから成る。number marker は文字（letter）で、ほかの
///   文字と隣り合う文字は number marker にならない。
/// - 数字を 1 つ以上含む（文字が数字になるかは基数による。ここでは 10 進なので
///   `0` から `9` だけ）。
/// - 数字、符号、小数点、拡張文字のどれかで始まる。
/// - 符号で終わらない。
///
/// potential number のうち数の構文に合わないものは、処理系が意味を持たせて
/// よいトークンとされているので、そういう名前のシンボルはエスケープして書く。
/// SBCL 2.4.7 もそうしている（`|1A2|`、`|1E|`、`|^1|` など）。number marker に
/// なる文字は、SBCL 2.4.7 の結果（`|1Δ|` はエスケープし、`1日` と `1ß` は
/// しない）から、大文字と小文字の対を持つ文字（[`has_case`]）とする。
fn is_potential_number(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let (Some(&first), Some(&last)) = (chars.first(), chars.last()) else {
        return false;
    };
    let is_sign = |c: char| c == '+' || c == '-';
    if !chars.iter().any(char::is_ascii_digit) {
        return false;
    }
    if !(first.is_ascii_digit() || is_sign(first) || matches!(first, '.' | '^' | '_')) {
        return false;
    }
    if is_sign(last) {
        return false;
    }
    chars.iter().enumerate().all(|(i, &c)| {
        if c.is_ascii_digit() || is_sign(c) || matches!(c, '/' | '.' | '^' | '_') {
            return true;
        }
        if !has_case(c) {
            return false;
        }
        let prev_is_letter = i > 0 && has_case(chars[i - 1]);
        let next_is_letter = chars.get(i + 1).is_some_and(|&n| has_case(n));
        !prev_is_letter && !next_is_letter
    })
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
        assert_eq!(to_string(&sym("FOO")), "FOO");
        assert_eq!(to_string(&Sexp::Keyword("KW".to_string())), ":KW");
        assert_eq!(to_string(&Sexp::Nil), "NIL");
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
            to_string(&Sexp::Dotted(vec![sym("A")], Box::new(sym("B")))),
            "(A . B)"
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

    // ---- シンボルの書き方（期待値は SBCL 2.4.7 で確かめた。2026-12-02） ----

    use super::to_string_with;
    use crate::config::{PrintCase, PrinterConfig, ReaderConfig, ReadtableCase};

    fn config(case: ReadtableCase, print_case: PrintCase) -> PrinterConfig {
        PrinterConfig {
            readtable: ReaderConfig {
                case,
                ..ReaderConfig::ansi()
            },
            print_case,
        }
    }

    fn kw(s: &str) -> Sexp {
        Sexp::Keyword(s.to_string())
    }

    fn qualified(package: &str, name: &str, internal: bool) -> Sexp {
        Sexp::Qualified {
            package: package.to_string(),
            name: name.to_string(),
            internal,
        }
    }

    #[test]
    fn symbol_escape_matches_sbcl() {
        // 既定の設定（readtable-case :upcase、*print-case* :upcase）。
        for (name, expected) in [
            ("FOO", "FOO"),
            ("foo", "|foo|"),
            ("Foo", "|Foo|"),
            ("A B", "|A B|"),
            ("\t", "|\t|"),
            ("", "||"),
            (".", "|.|"),
            ("..", "|..|"),
            ("A.B", "A.B"),
            ("A:B", "|A:B|"),
            ("A:", "|A:|"),
            ("X|Y", "|X\\|Y|"),
            ("A\\B", "|A\\\\B|"),
            ("A(B", "|A(B|"),
            ("A;B", "|A;B|"),
            ("A\"B", "|A\"B|"),
            ("A`B", "|A`B|"),
            ("A,B", "|A,B|"),
            ("A'", "|A'|"),
            ("A#", "|A#|"),
            ("#A", "|#A|"),
            ("#", "|#|"),
            ("日本", "日本"),
            ("Δ", "Δ"),
            ("δ", "|δ|"),
            ("äbc", "|äbc|"),
            // 数として読める名前。
            ("1", "|1|"),
            ("12", "|12|"),
            ("+1", "|+1|"),
            ("+5", "|+5|"),
            (".5", "|.5|"),
            ("-.5", "|-.5|"),
            ("1.", "|1.|"),
            ("1.5", "|1.5|"),
            ("1/2", "|1/2|"),
            ("1E3", "|1E3|"),
            ("1E5", "|1E5|"),
            ("1E1", "|1E1|"),
            ("1.0D0", "|1.0D0|"),
        ] {
            assert_eq!(to_string(&sym(name)), expected, "{name:?}");
        }
    }

    #[test]
    fn potential_numbers_are_escaped_like_sbcl() {
        // CLHS 2.3.1.1 の potential number に当たる名前はエスケープする。
        for name in [
            "1A2", "1E", "1.2.3", "1/", "1/2/3", "+.5A", "1^2", "1_2", "-1A", ".1A", "1A", "1.5E",
            "2/3A", "0X10", "1+2", "1..2", "123A456", "1D", "1S2X", "^1", "_1", "./1", "1E5X",
            "1-A", ".5^", "1.E", "1+A", "1-2", "1.5.", "1/A", "1Δ", "1Δ2",
        ] {
            assert_eq!(to_string(&sym(name)), format!("|{name}|"), "{name:?}");
        }
        // 当たらない名前（符号で終わる、数字が無い、文字が隣り合う、文字で
        // 始まる、比の記号で始まる、大文字・小文字の対を持たない文字を含む）。
        for name in [
            "1+", "1-", "+", "-", "1E+", "A1", "A^", "A_", "+^", "1A+", "+1-", "/1", "/", "+/",
            "A1/2", "+.", "..A", ".A", "+A", "^", "_", "^A", "1EE", "1日", "日1", "1ΔΕ",
        ] {
            assert_eq!(to_string(&sym(name)), name, "{name:?}");
        }
        // パッケージ修飾の部分とキーワード、uninterned にも当てる。
        assert_eq!(to_string(&kw("1")), ":|1|");
        assert_eq!(to_string(&kw("1A")), ":|1A|");
        assert_eq!(to_string(&Sexp::Uninterned("1".to_string())), "#:|1|");
        assert_eq!(to_string(&qualified("1", "X", true)), "|1|::X");
    }

    #[test]
    fn keyword_qualified_and_uninterned_parts_match_sbcl() {
        assert_eq!(to_string(&kw("NIL")), ":NIL");
        assert_eq!(to_string(&kw("")), ":||");
        assert_eq!(to_string(&kw("A B")), ":|A B|");
        assert_eq!(to_string(&kw("foo")), ":|foo|");
        assert_eq!(to_string(&Sexp::Uninterned("NIL".to_string())), "#:NIL");
        assert_eq!(to_string(&Sexp::Uninterned("".to_string())), "#:||");
        assert_eq!(to_string(&Sexp::Uninterned("foo".to_string())), "#:|foo|");
        assert_eq!(to_string(&qualified("foo", "BAR", true)), "|foo|::BAR");
        assert_eq!(to_string(&qualified("Q R", "X", true)), "|Q R|::X");
        assert_eq!(to_string(&qualified("foo", "bar", true)), "|foo|::|bar|");
        assert_eq!(to_string(&qualified("foo", "baz", false)), "|foo|:|baz|");
        assert_eq!(to_string(&qualified("NIL", "X", true)), "NIL::X");
        let capitalize = config(ReadtableCase::Upcase, PrintCase::Capitalize);
        let downcase = config(ReadtableCase::Upcase, PrintCase::Downcase);
        assert_eq!(
            to_string_with(&qualified("1", "X", true), capitalize),
            "|1|::X"
        );
        assert_eq!(to_string_with(&kw("FOO"), capitalize), ":Foo");
        assert_eq!(
            to_string_with(&qualified("1", "X", true), downcase),
            "|1|::x"
        );
        assert_eq!(to_string_with(&kw("FOO"), downcase), ":foo");
        assert_eq!(
            to_string_with(&Sexp::Uninterned("FOO".to_string()), downcase),
            "#:foo"
        );
    }

    #[test]
    fn readtable_case_and_print_case_combinations_match_sbcl() {
        // 4 つの readtable-case と 3 つの *print-case* の 12 通り。
        let names = [
            sym("FOO"),
            sym("foo"),
            sym("Foo"),
            sym("FOO-BAR"),
            sym("foo-bar"),
            sym("fOO"),
            Sexp::Nil,
            kw("FOO"),
            Sexp::Uninterned("FOO".to_string()),
            sym("1A"),
            sym("A1B"),
            sym("FOO1BAR"),
            sym("1a"),
        ];
        let list = Sexp::List(names.to_vec());
        use PrintCase as P;
        use ReadtableCase as R;
        for (case, print_case, expected) in [
            (
                R::Upcase,
                P::Upcase,
                "(FOO |foo| |Foo| FOO-BAR |foo-bar| |fOO| NIL :FOO #:FOO |1A| A1B FOO1BAR |1a|)",
            ),
            (
                R::Upcase,
                P::Downcase,
                "(foo |foo| |Foo| foo-bar |foo-bar| |fOO| nil :foo #:foo |1A| a1b foo1bar |1a|)",
            ),
            (
                R::Upcase,
                P::Capitalize,
                "(Foo |foo| |Foo| Foo-Bar |foo-bar| |fOO| Nil :Foo #:Foo |1A| A1b Foo1bar |1a|)",
            ),
            (
                R::Downcase,
                P::Upcase,
                "(|FOO| FOO |Foo| |FOO-BAR| FOO-BAR |fOO| |NIL| :|FOO| #:|FOO| |1A| |A1B| |FOO1BAR| |1a|)",
            ),
            (
                R::Downcase,
                P::Downcase,
                "(|FOO| foo |Foo| |FOO-BAR| foo-bar |fOO| |NIL| :|FOO| #:|FOO| |1A| |A1B| |FOO1BAR| |1a|)",
            ),
            (
                R::Downcase,
                P::Capitalize,
                "(|FOO| Foo |Foo| |FOO-BAR| Foo-Bar |fOO| |NIL| :|FOO| #:|FOO| |1A| |A1B| |FOO1BAR| |1a|)",
            ),
            (
                R::Preserve,
                P::Upcase,
                "(FOO foo Foo FOO-BAR foo-bar fOO NIL :FOO #:FOO |1A| A1B FOO1BAR |1a|)",
            ),
            (
                R::Preserve,
                P::Downcase,
                "(FOO foo Foo FOO-BAR foo-bar fOO NIL :FOO #:FOO |1A| A1B FOO1BAR |1a|)",
            ),
            (
                R::Preserve,
                P::Capitalize,
                "(FOO foo Foo FOO-BAR foo-bar fOO NIL :FOO #:FOO |1A| A1B FOO1BAR |1a|)",
            ),
            (
                R::Invert,
                P::Upcase,
                "(foo FOO Foo foo-bar FOO-BAR fOO nil :foo #:foo |1A| a1b foo1bar |1a|)",
            ),
            (
                R::Invert,
                P::Downcase,
                "(foo FOO Foo foo-bar FOO-BAR fOO nil :foo #:foo |1A| a1b foo1bar |1a|)",
            ),
            (
                R::Invert,
                P::Capitalize,
                "(foo FOO Foo foo-bar FOO-BAR fOO nil :foo #:foo |1A| a1b foo1bar |1a|)",
            ),
        ] {
            assert_eq!(
                to_string_with(&list, config(case, print_case)),
                expected,
                "{case:?} {print_case:?}"
            );
        }
    }

    #[test]
    fn capitalize_and_invert_details_match_sbcl() {
        let capitalize = config(ReadtableCase::Upcase, PrintCase::Capitalize);
        for (name, expected) in [
            ("FOO-BAR-BAZ", "Foo-Bar-Baz"),
            ("FOO_BAR", "Foo_Bar"),
            ("1FOO", "1foo"),
            ("-FOO", "-Foo"),
            ("FOO*BAR", "Foo*Bar"),
            ("*FOO*", "*Foo*"),
            ("X", "X"),
            ("ÄBC", "Äbc"),
            ("AB日本CD", "Ab日本cd"),
            ("AΔB", "Aδb"),
            ("ÉCOLE", "École"),
        ] {
            assert_eq!(to_string_with(&sym(name), capitalize), expected, "{name:?}");
        }
        let downcase = config(ReadtableCase::Upcase, PrintCase::Downcase);
        for (name, expected) in [("ÄBC", "äbc"), ("ΔEF", "δef"), ("ÉCOLE", "école")] {
            assert_eq!(to_string_with(&sym(name), downcase), expected, "{name:?}");
        }
        let invert = config(ReadtableCase::Invert, PrintCase::Upcase);
        for (name, expected) in [
            ("FOO1", "foo1"),
            ("1FOO", "1foo"),
            ("A-B", "a-b"),
            ("日本", "日本"),
            ("FOO日", "foo日"),
            ("foo日", "FOO日"),
            ("ÉCOLE", "école"),
            ("école", "ÉCOLE"),
        ] {
            assert_eq!(to_string_with(&sym(name), invert), expected, "{name:?}");
        }
    }

    #[test]
    fn symbol_nil_prints_as_nil_and_reads_back_as_nil() {
        // Sexp::Symbol("NIL") は Sexp::Nil と同じシンボルとして書き、読み直すと
        // Sexp::Nil になる。
        assert_eq!(to_string(&sym("NIL")), "NIL");
        assert_eq!(crate::read(&to_string(&sym("NIL"))), Ok(Sexp::Nil));
        let downcase = config(ReadtableCase::Downcase, PrintCase::Upcase);
        assert_eq!(to_string_with(&sym("NIL"), downcase), "|NIL|");
        assert_eq!(to_string_with(&Sexp::Nil, downcase), "|NIL|");
    }

    #[test]
    fn printed_symbols_read_back_with_the_same_config() {
        // 印字した文字列を同じ設定で読むと、元の S式に戻る。入力は reader が
        // 返しうる形（Sexp::Symbol("NIL") を含まない）。
        let names = [
            "FOO", "foo", "Foo", "fOO", "FOO-BAR", "foo-bar", "", ".", "..", "A B", "X|Y", "A\\B",
            "A:B", "A#", "1", "1A", "1a", "1A2", "1E", "1+", "+", "-", ".5", "1.", "0X10", "0x10",
            "日本", "Δ", "δ", "äbc", "nil", "Nil",
        ];
        let mut forms = vec![Sexp::Nil];
        for name in names {
            forms.push(sym(name));
            forms.push(kw(name));
            forms.push(Sexp::Uninterned(name.to_string()));
            forms.push(qualified(name, name, true));
            forms.push(qualified(name, name, false));
        }
        for case in [
            ReadtableCase::Upcase,
            ReadtableCase::Downcase,
            ReadtableCase::Preserve,
            ReadtableCase::Invert,
        ] {
            for print_case in [
                PrintCase::Upcase,
                PrintCase::Downcase,
                PrintCase::Capitalize,
            ] {
                for c_radix in [false, true] {
                    let mut cfg = config(case, print_case);
                    cfg.readtable.c_radix = c_radix;
                    for form in &forms {
                        // 名前が空のキーワード・uninterned・パッケージ修飾は、この
                        // reader では読めない（`:||` が `:` と同じ誤りになる）ので
                        // 除く。SBCL 2.4.7 は `:||` を読める。
                        let empty_part = match form {
                            Sexp::Keyword(n) | Sexp::Uninterned(n) => n.is_empty(),
                            Sexp::Qualified { package, name, .. } => {
                                package.is_empty() || name.is_empty()
                            }
                            _ => false,
                        };
                        if empty_part {
                            continue;
                        }
                        let printed = to_string_with(form, cfg);
                        assert_eq!(
                            crate::read_with(&printed, cfg.readtable).as_ref(),
                            Ok(form),
                            "{case:?} {print_case:?} c_radix={c_radix}: {printed:?}"
                        );
                    }
                }
            }
        }
    }
}
