//! reader: 文字列を [`Sexp`] に変換する。
//!
//! ANSI Common Lisp のリーダは「トークンを集める」「集めたトークン全体を
//! 解釈する」の2段構えになっている（CLHS 2.2 Reader Algorithm が、文字を
//! 1つずつ読んでトークンを集め、集め終えたトークンを数値かシンボルとして
//! 解釈する手順を定め、その解釈の規則を 2.3 Interpretation of Tokens が
//! 定めている）。この実装も同じ構造を
//! 取る: リスト・文字列・`#` から始まるディスパッチ構文（基数リテラル・
//! ベクタ・文字リテラルなど）は chumsky の構造的なパーサで読み、それ以外
//! （シンボル・数値・キーワード・パッケージ修飾シンボル）はまず1つの
//! トークンとして文字を集めてから、その中身を解釈する
//! （[`token`] と [`interpret_token`]）。
//!
//! 大文字小文字変換・C 風基数リテラルの可否・ベクタ/文字/逆引用符の可否は
//! [`ReaderConfig`] で切り替えられる。既定（[`ReaderConfig::ansi`]）は
//! ANSI Common Lisp 準拠寄り。大文字・小文字を変換しない、C 風の基数を受け付ける
//! などの読み方が要るときは [`ReaderConfig::tools`] を使う。

use chumsky::prelude::*;

use crate::ast::Sexp;
use crate::config::{ReaderConfig, ReadtableCase};

// ============================================================
// 読んだ後の検査で見つけた誤り
// ============================================================

/// 構文としては読めたが、その後の検査で誤りと分かったときの種類。
/// エラーの S式では `:reason` の keyword になる（[`InvalidReason::keyword`]）。
/// 文言ではなく種類で表すのは、エラーの S式がプログラムの読むデータだから。
/// 文言は表示する側が作る。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InvalidReason {
    /// `#\` に続く名前が、知っている文字名でない。
    UnknownCharacterName,
    /// `#nr` の基数が 2〜36 でない。
    InvalidRadix,
    /// `#nr` の桁に、その基数で使えない文字がある。
    InvalidDigit,
    /// 整数の値が、整数の表現（i64）に収まらない。
    IntegerTooLarge,
    /// 浮動小数の値が、浮動小数の表現（f64）に収まらない（大きすぎる）。
    FloatTooLarge,
    /// [`ReaderConfig`] で無効にした構文（ベクタ・文字・逆引用符）。
    DisabledSyntax,
    /// dotted pair の位置ではない単独の `.`。
    LoneDot,
    /// 2 個以上のドットだけから成るトークン。
    DotsOnly,
    /// パッケージ修飾子の `:` が離れて現れる、または 3 個以上続く。
    InvalidColons,
    /// パッケージ名が空の `::`（`::foo`）。
    EmptyPackageName,
    /// `:` だけのキーワード。
    EmptyKeyword,
    /// パッケージ修飾子の後にシンボル名が無い（`foo:`、`foo::`）。
    MissingSymbolName,
    /// car の無い dotted pair（`(. b)`）。
    DottedWithoutCar,
}

impl InvalidReason {
    /// エラーの S式の `:reason` に入れる keyword の名前（`:` を除く）。
    pub(crate) fn keyword(self) -> &'static str {
        match self {
            InvalidReason::UnknownCharacterName => "unknown-character-name",
            InvalidReason::InvalidRadix => "invalid-radix",
            InvalidReason::InvalidDigit => "invalid-digit",
            InvalidReason::IntegerTooLarge => "integer-too-large",
            InvalidReason::FloatTooLarge => "float-too-large",
            InvalidReason::DisabledSyntax => "disabled-syntax",
            InvalidReason::LoneDot => "lone-dot",
            InvalidReason::DotsOnly => "dots-only",
            InvalidReason::InvalidColons => "invalid-colons",
            InvalidReason::EmptyPackageName => "empty-package-name",
            InvalidReason::EmptyKeyword => "empty-keyword",
            InvalidReason::MissingSymbolName => "missing-symbol-name",
            InvalidReason::DottedWithoutCar => "dotted-without-car",
        }
    }
}

/// 検査で見つけた誤り。`text` は誤りの対象の文字列で、エラーの S式の
/// `:text` になる（対象が無い誤りでは `None`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Invalid {
    pub(crate) reason: InvalidReason,
    pub(crate) text: Option<String>,
}

impl Invalid {
    fn new(reason: InvalidReason, text: impl Into<String>) -> Self {
        Invalid {
            reason,
            text: Some(text.into()),
        }
    }

    fn without_text(reason: InvalidReason) -> Self {
        Invalid { reason, text: None }
    }
}

/// chumsky の `Rich` を `Debug` で表示するために要る（テストの失敗表示など）。
/// 文言は作らず、エラーの S式と同じ keyword と対象の文字列だけを出す。
impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.text {
            Some(text) => write!(f, ":{} {text:?}", self.reason.keyword()),
            None => write!(f, ":{}", self.reason.keyword()),
        }
    }
}

/// reader のエラー。chumsky の `Rich` の独自の内容（`Custom`）に [`Invalid`] を持つ。
pub(crate) type ReadError<'a> = Rich<'a, char, SimpleSpan, Invalid>;

/// reader のパーサが使う chumsky の付加情報（エラー型）。
type Extra<'a> = extra::Err<ReadError<'a>>;

/// 検査の結果を、chumsky の `validate` の中で値にする。誤りなら記録して、
/// 仮の値 `Sexp::Nil` を返す。記録したエラーがあると `into_result` は `Err`
/// だけを返すので、仮の値は外に出ない。
///
/// `try_map` で失敗させずに `validate` で記録するのは、`try_map` のエラーは
/// 読み始めの位置に置かれ、選択肢の間で、より先の位置まで読んだ他の選択肢の
/// エラーに負けて捨てられるため（例: 未知の文字名 `#\Spce` の誤りが、`#x` などの選択肢が
/// 2 文字目で失敗したエラーに置き換わる）。
fn emit_invalid(
    result: Result<Sexp, Invalid>,
    span: SimpleSpan,
    emitter: &mut chumsky::input::Emitter<ReadError<'_>>,
) -> Sexp {
    match result {
        Ok(v) => v,
        Err(invalid) => {
            emitter.emit(Rich::custom(span, invalid));
            Sexp::Nil
        }
    }
}

// ============================================================
// トークン蓄積（CLHS 2.2 Reader Algorithm のうち、トークンを集める手順に相当）
// ============================================================

/// トークン中の1文字と、エスケープ経由で得られたかどうか。
/// エスケープされた文字は大文字小文字変換の対象にならず、`.` `:` `#` などの
/// 構造的な意味も失う（例: `\:` はただの `:` という文字になる）。
#[derive(Clone, Copy)]
struct TokenChar {
    ch: char,
    escaped: bool,
}

/// トークンを終わらせる文字（空白と終端マクロ文字）。
fn is_terminator(c: char) -> bool {
    c.is_whitespace() || "()\";'`,".contains(c)
}

/// トークンの構成文字として許す文字（先頭以外）。終端文字と `\` `|` を除く
/// 任意の文字。`#` はここでは普通の構成文字として扱う。
/// トークン先頭でだけディスパッチマクロとして特別扱いされ、途中に現れれば
/// ただの文字になる（`a#x1` が1つのシンボルになるのはこのため）。
/// `:` も構成文字として集め、パッケージ修飾子としての意味は集め終えた後の
/// 解釈段階（[`interpret_token`]）で扱う。
fn is_token_char(c: char) -> bool {
    !is_terminator(c) && c != '\\' && c != '|'
}

/// トークン先頭の1文字として許す文字。無エスケープの `#` は先頭では常に
/// ディスパッチマクロとして先に試されるため、ここから除く。これにより
/// `#z` のような未知のディスパッチは symbol へフォールバックせず、
/// 確実にエラーになる。
fn is_token_start_char(c: char) -> bool {
    is_token_char(c) && c != '#'
}

/// トークンの断片1つ（複数エスケープ `|...|` の中身・単一エスケープ `\x`・
/// 普通の文字のいずれか）を読む。
fn fragment<'a>(first: bool) -> impl Parser<'a, &'a str, Vec<TokenChar>, Extra<'a>> + Clone {
    let single_escape = just('\\').ignore_then(any()).map(|c| {
        vec![TokenChar {
            ch: c,
            escaped: true,
        }]
    });

    let multiple_escape_char =
        choice((just('\\').ignore_then(any()), none_of("|"))).map(|c| TokenChar {
            ch: c,
            escaped: true,
        });
    let multiple_escape = multiple_escape_char
        .repeated()
        .collect::<Vec<_>>()
        .delimited_by(just('|'), just('|'));

    let plain = any()
        .filter(move |c: &char| {
            if first {
                is_token_start_char(*c)
            } else {
                is_token_char(*c)
            }
        })
        .map(|c| {
            vec![TokenChar {
                ch: c,
                escaped: false,
            }]
        });

    choice((multiple_escape, single_escape, plain))
}

/// 1つのトークンを読む。少なくとも1つの断片（空の `||` でもよい）が要る。
fn token<'a>() -> impl Parser<'a, &'a str, Vec<TokenChar>, Extra<'a>> + Clone {
    fragment(true)
        .then(fragment(false).repeated().collect::<Vec<Vec<TokenChar>>>())
        .map(|(first, rest)| {
            let mut v = first;
            for r in rest {
                v.extend(r);
            }
            v
        })
}

// ============================================================
// トークン解釈（CLHS 2.3 Interpretation of Tokens 相当）
// ============================================================

/// トークンの解釈。数か、パッケージ修飾シンボル/キーワードか、
/// 普通のシンボルかを判定する。
/// 単独の "." は呼び出し側（`token_atom`）で先に除いてある。
/// 誤りのときは [`Invalid`] を返す。`source` はトークンの元の文字列で、`:text` に使う。
fn interpret_token(raw: &[TokenChar], cfg: ReaderConfig, source: &str) -> Result<Sexp, Invalid> {
    // 2個以上のドットだけのトークンは無効。CLHS 2.3.3 The Consing Dot は、
    // エスケープを含まずドットだけから成るトークンを reader-error とし、例外は
    // dotted pair の記法がドットを許す位置にある単独の "." だけとしている。
    if raw.len() >= 2 && raw.iter().all(|tc| !tc.escaped && tc.ch == '.') {
        return Err(Invalid::new(InvalidReason::DotsOnly, source));
    }

    let has_escape = raw.iter().any(|tc| tc.escaped);

    let colon_positions: Vec<usize> = raw
        .iter()
        .enumerate()
        .filter(|(_, tc)| !tc.escaped && tc.ch == ':')
        .map(|(i, _)| i)
        .collect();
    if !colon_positions.is_empty() {
        return interpret_qualified(raw, &colon_positions, cfg, source);
    }

    if !has_escape {
        let literal: String = raw.iter().map(|tc| tc.ch).collect();
        if cfg.c_radix {
            if let Some(sexp) = try_c_radix(&literal)? {
                return Ok(sexp);
            }
        }
        if let Some(sexp) = try_number(&literal)? {
            return Ok(sexp);
        }
    }

    // NIL かどうかは、大文字・小文字の変換をした後の名前で決める。エスケープの
    // 有無は問わない（`|NIL|` も NIL）。そのため readtable-case が :upcase なら
    // `nil` も NIL だが、:downcase と :preserve では `nil` は NIL ではない別の
    // シンボルになる（SBCL 2.4.7 と同じ）。
    let name = apply_case(raw, cfg);
    if name == NIL_NAME {
        return Ok(Sexp::Nil);
    }
    Ok(Sexp::Symbol(name))
}

/// パッケージ修飾子（無エスケープの `:` の並び）を含むトークンの解釈。
/// `:foo` はキーワード、`pkg:foo` は外部アクセス、`pkg::foo` は内部アクセス。
/// マーカが2箇所以上に分かれている・3個以上連続している・パッケージ名や
/// シンボル名が要るのに空、はいずれもエラーにする。
fn interpret_qualified(
    raw: &[TokenChar],
    colon_positions: &[usize],
    cfg: ReaderConfig,
    source: &str,
) -> Result<Sexp, Invalid> {
    let first = colon_positions[0];
    let last = *colon_positions.last().expect("colon_positions は空でない");
    let count = colon_positions.len();
    let contiguous = colon_positions.windows(2).all(|w| w[1] == w[0] + 1);
    if !contiguous || count > 2 {
        return Err(Invalid::new(InvalidReason::InvalidColons, source));
    }

    let before = &raw[..first];
    let after = &raw[last + 1..];

    if before.is_empty() {
        if count != 1 {
            return Err(Invalid::new(InvalidReason::EmptyPackageName, source));
        }
        if after.is_empty() {
            return Err(Invalid::new(InvalidReason::EmptyKeyword, source));
        }
        return Ok(Sexp::Keyword(apply_case(after, cfg)));
    }
    if after.is_empty() {
        return Err(Invalid::new(InvalidReason::MissingSymbolName, source));
    }
    Ok(Sexp::Qualified {
        package: apply_case(before, cfg),
        name: apply_case(after, cfg),
        internal: count == 2,
    })
}

/// トークンの大文字小文字変換。エスケープされた文字は変換しない。
/// `Invert` はトークン全体（無エスケープの文字だけ）を見て、全て同じ
/// 大文字/小文字なら反転し、混在していれば変換しない（readtable-case の
/// 仕様通り。1文字ずつ独立に反転するわけではない）。
fn apply_case(raw: &[TokenChar], cfg: ReaderConfig) -> String {
    let effective = match cfg.case {
        ReadtableCase::Invert => {
            let mut has_upper = false;
            let mut has_lower = false;
            for tc in raw {
                if tc.escaped {
                    continue;
                }
                has_upper |= tc.ch.is_uppercase();
                has_lower |= tc.ch.is_lowercase();
            }
            if has_upper && !has_lower {
                ReadtableCase::Downcase
            } else if has_lower && !has_upper {
                ReadtableCase::Upcase
            } else {
                ReadtableCase::Preserve
            }
        }
        other => other,
    };
    raw.iter()
        .map(|tc| {
            if tc.escaped {
                tc.ch
            } else {
                match effective {
                    ReadtableCase::Upcase => tc.ch.to_uppercase().next().unwrap_or(tc.ch),
                    ReadtableCase::Downcase => tc.ch.to_lowercase().next().unwrap_or(tc.ch),
                    ReadtableCase::Preserve | ReadtableCase::Invert => tc.ch,
                }
            }
        })
        .collect()
}

// ------------------------------------------------------------
// printer が使う判定（エスケープせずに書いた名前を読み直すとどうなるか）
// ------------------------------------------------------------

/// エスケープせずにトークンの中に書いてよい文字か。トークンの構成文字のうち、
/// パッケージ修飾子の `:` と、ディスパッチマクロ文字の `#` を除く。`#` は
/// トークンの途中ならこの reader は普通の文字として読むが、SBCL 2.4.7 は
/// 途中の `#` も `|A#|` のようにエスケープするので、それに合わせる。
pub(crate) fn is_plain_name_char(c: char) -> bool {
    is_token_char(c) && c != ':' && c != '#'
}

/// `text` の文字を、どれもエスケープされていない構成文字として並べる。
fn unescaped_token(text: &str) -> Vec<TokenChar> {
    text.chars()
        .map(|ch| TokenChar { ch, escaped: false })
        .collect()
}

/// `text` をエスケープせずに 1 つのトークンとして書いたとき、`cfg` で読むと
/// 名前が `name` のシンボルになるか。`name` が NIL なら、`Sexp::Nil` になるかを
/// 見る。`text` は [`is_plain_name_char`] の文字だけから成り、ドットだけでは
/// ないこと（呼び出し側で確かめる）。
pub(crate) fn plain_token_reads_as_symbol(text: &str, name: &str, cfg: ReaderConfig) -> bool {
    let expected = if name == NIL_NAME {
        Sexp::Nil
    } else {
        Sexp::Symbol(name.to_string())
    };
    matches!(interpret_token(&unescaped_token(text), cfg, text), Ok(s) if s == expected)
}

/// キーワードの名前、パッケージ修飾のパッケージ名と名前、uninterned の名前の
/// 部分として `text` をエスケープせずに書いたとき、`cfg` で読むと `name` に
/// なるか。これらの部分には数や NIL の解釈が無く、大文字・小文字の変換だけが
/// 関わる。
pub(crate) fn name_part_reads_as(text: &str, name: &str, cfg: ReaderConfig) -> bool {
    apply_case(&unescaped_token(text), cfg) == name
}

/// NIL の名前。読んだシンボルの名前がこれなら `Sexp::Nil` にする。
pub(crate) const NIL_NAME: &str = "NIL";

/// 10進の整数・浮動小数として解釈できるか試す。トークン全体を数として
/// 消費しきれなければ `Ok(None)`（呼び出し側はシンボルへフォールバックする）。
/// 整数末尾の "." （例 "5."）は10進を明示する記法として受理し、
/// 整数部が空でも小数部があれば浮動小数として受理する（例 ".5"）。
///
/// 整数の構文に合うのに i64 に収まらないときは、シンボルにせず
/// `:integer-too-large` の誤りにする（CLHS では整数の大きさに上限が無く、
/// SBCL は多倍長整数として読む。`Sexp` は多倍長整数を持たないので、黙って
/// シンボルとして読むのではなく、読めないことを知らせる）。
fn try_number(s: &str) -> Result<Option<Sexp>, Invalid> {
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    let negative = match chars.first() {
        Some('-') => {
            i += 1;
            true
        }
        Some('+') => {
            i += 1;
            false
        }
        _ => false,
    };

    let int_start = i;
    while i < chars.len() && chars[i].is_ascii_digit() {
        i += 1;
    }
    let int_digits = i - int_start;

    let mut frac_digits = 0;
    if i < chars.len() && chars[i] == '.' {
        i += 1;
        let frac_start = i;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        frac_digits = i - frac_start;
    }

    // 指数の記号。CLHS 2.3.2.2 Syntax of a Float は、e、s、f、d、l とその大文字を
    // 指数の記号とし、e は既定の形式、s、f、d、l はそれぞれ short-float、
    // single-float、double-float、long-float を表すと定めている。`Sexp::Float` の
    // 表現は倍精度 1 つだけで、どの記号でも倍精度として読む。CLHS の型
    // SHORT-FLOAT, SINGLE-FLOAT, DOUBLE-FLOAT, LONG-FLOAT のページは、表現が 4 つより
    // 少なくてよく、1 つだけなら 1 つの値が 4 つの型すべてに同時に属するとしている。
    let mut has_exp = false;
    let mut exp_marker: Option<usize> = None;
    if i < chars.len() && "esfdlESFDL".contains(chars[i]) {
        let save = i;
        i += 1;
        if i < chars.len() && (chars[i] == '+' || chars[i] == '-') {
            i += 1;
        }
        let exp_start = i;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        if i > exp_start {
            has_exp = true;
            exp_marker = Some(save);
        } else {
            i = save;
        }
    }

    if i != chars.len() || (int_digits == 0 && frac_digits == 0) {
        return Ok(None);
    }

    if frac_digits > 0 || has_exp {
        // Rust の f64 の変換は、範囲外でも失敗せず無限大を返す。無限大のまま
        // 読むと `inf` と表示され、読み直すとシンボルになるので、SBCL 2.4.7 と
        // 同じく誤りにする。下に外れる場合（1e-999）は、SBCL 2.4.7 と同じく 0.0。
        // Rust の f64 の変換は指数の記号に e しか受け付けないので、記号を e に
        // 置き換えてから変換する（誤りの :text には、書かれたとおりの s を入れる）。
        let for_parse: String = match exp_marker {
            Some(pos) => chars
                .iter()
                .enumerate()
                .map(|(k, c)| if k == pos { 'e' } else { *c })
                .collect(),
            None => s.to_string(),
        };
        match for_parse.parse::<f64>() {
            Ok(v) if v.is_infinite() => Err(Invalid::new(InvalidReason::FloatTooLarge, s)),
            Ok(v) => Ok(Some(Sexp::Float(v))),
            Err(_) => Ok(None),
        }
    } else if int_digits > 0 {
        // 整数。末尾の "." は10進を明示する記法として許すが値には関係しない。
        // 符号を付けたまま変換するので、i64 の最小値も読める。
        let digits: String = chars[int_start..int_start + int_digits].iter().collect();
        let signed = if negative {
            format!("-{digits}")
        } else {
            digits
        };
        match signed.parse::<i64>() {
            Ok(v) => Ok(Some(Sexp::Int(v))),
            Err(err) if is_overflow(&err) => Err(Invalid::new(InvalidReason::IntegerTooLarge, s)),
            // 桁が 10 進の数字だけであることは上で確かめてあるので、ここには来ない。
            Err(_) => Ok(None),
        }
    } else {
        Ok(None)
    }
}

/// 整数の変換の失敗が、値が i64 に収まらないことによるものか。
fn is_overflow(err: &std::num::ParseIntError) -> bool {
    matches!(
        err.kind(),
        std::num::IntErrorKind::PosOverflow | std::num::IntErrorKind::NegOverflow
    )
}

/// C 風の基数リテラル `0x`/`0b`/`0o`（`ReaderConfig::c_radix` が有効なときだけ試す）。
/// 符号は接頭辞の前の `-` だけを認める。接頭辞の後はその基数の桁だけで、
/// 桁の側の符号（`0x-5`、`0x+5`）は認めない（数ではないのでシンボルになる）。
/// 桁が i64 に収まらないときは `:integer-too-large` の誤りにする。
fn try_c_radix(s: &str) -> Result<Option<Sexp>, Invalid> {
    let (negative, rest) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s),
    };
    let (radix, digits) = if let Some(d) = rest.strip_prefix("0x") {
        (16, d)
    } else if let Some(d) = rest.strip_prefix("0b") {
        (2, d)
    } else if let Some(d) = rest.strip_prefix("0o") {
        (8, d)
    } else {
        return Ok(None);
    };
    // i64::from_str_radix は先頭の符号を受け付けるので、桁だけであることを先に確かめる。
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return Ok(None);
    }
    // 符号を付けたまま変換するので、i64 の最小値も読め、符号の反転で溢れることもない。
    let signed = if negative {
        format!("-{digits}")
    } else {
        digits.to_string()
    };
    match i64::from_str_radix(&signed, radix) {
        Ok(v) => Ok(Some(Sexp::Int(v))),
        Err(err) if is_overflow(&err) => Err(Invalid::new(InvalidReason::IntegerTooLarge, s)),
        // 桁がその基数の数字だけであることは上で確かめてあるので、ここには来ない。
        Err(_) => Ok(None),
    }
}

/// `#x`/`#b`/`#o`/`#nr` の符号と桁を、`radix` 進の整数にする。
/// 符号を付けたまま変換するので、i64 の最小値（`#x-8000000000000000`）も読める。
/// 値が i64 に収まらなければ `:integer-too-large`、その基数で使えない文字が
/// あれば `:invalid-digit` にする。`:text` は誤りの対象の文字列で、
/// `:integer-too-large` では整数そのもの（`written`。`#x` などの接頭辞を含む、
/// 書かれたとおりの文字列）、`:invalid-digit` では桁（符号を除く）。
fn radix_integer(
    sign: Option<char>,
    digits: &str,
    radix: u32,
    written: &str,
) -> Result<Sexp, Invalid> {
    let signed = match sign {
        Some('-') => format!("-{digits}"),
        _ => digits.to_string(),
    };
    i64::from_str_radix(&signed, radix)
        .map(Sexp::Int)
        .map_err(|err| {
            if is_overflow(&err) {
                Invalid::new(InvalidReason::IntegerTooLarge, written)
            } else {
                Invalid::new(InvalidReason::InvalidDigit, digits)
            }
        })
}

/// `#\` に続く文字列を文字名として解釈する（複数文字のときだけ使う。
/// 1文字だけならその文字をそのまま使うので、ここには来ない）。
fn interpret_char_name(name: &str) -> Result<char, Invalid> {
    match name.to_uppercase().as_str() {
        "SPACE" => Ok(' '),
        "NEWLINE" | "LINEFEED" => Ok('\n'),
        "TAB" => Ok('\t'),
        "RETURN" => Ok('\r'),
        "BACKSPACE" => Ok('\u{8}'),
        "PAGE" => Ok('\u{c}'),
        // Delete と Del は CLHS 13.1.7 Character Names に無い名前（13.1.7 が U+007F に
        // 挙げるのは半標準の Rubout だけ）。SBCL 2.4.7 はどちらも読むので、それに
        // 合わせる。表示は Rubout（printer の char_name）。
        "RUBOUT" | "DELETE" | "DEL" => Ok('\u{7f}'),
        // NUL 文字は CLHS 13.1.7 Character Names に名前が無い（13.1.7 が挙げるのは、
        // すべての処理系にある Newline と Space、半標準の Rubout、Page、Tab、
        // Backspace、Return、Linefeed だけ）。SBCL 2.4.7 は
        // Nul と印字し、Nul と Null の両方を読むので、それに合わせる。
        "NUL" | "NULL" => Ok('\0'),
        _ => Err(Invalid::new(InvalidReason::UnknownCharacterName, name)),
    }
}

// ============================================================
// 構文（CLHS 2.4 Standard Macro Characters 相当）
// ============================================================

/// 文字列を1つの S式として読むパーサ（[`ReaderConfig::ansi`]）。末尾まで消費する。
/// テストだけが使う（公開 API の [`crate::read`] は [`parser_with`] を使う）。
#[cfg(test)]
fn parser<'a>() -> impl Parser<'a, &'a str, Sexp, Extra<'a>> {
    parser_with(ReaderConfig::ansi())
}

/// 文字列を1つの S式として読むパーサ。設定を指定できる版。末尾まで消費する。
pub(crate) fn parser_with<'a>(cfg: ReaderConfig) -> impl Parser<'a, &'a str, Sexp, Extra<'a>> {
    value_parser_with(cfg).then_ignore(end())
}

/// 複数フォームを順に読むパーサ（ファイル読み込み用）。空白・コメントで
/// 区切られた0個以上のフォームを末尾まで読む。
pub(crate) fn forms_parser_with<'a>(
    cfg: ReaderConfig,
) -> impl Parser<'a, &'a str, Vec<Sexp>, Extra<'a>> {
    value_parser_with(cfg)
        .repeated()
        .collect::<Vec<Sexp>>()
        .then_ignore(end())
}

/// 値（1フォーム）を読むパーサそのもの。前後の空白・コメントも消費するが、
/// 入力の終端は要求しない（`parser_with`/`forms_parser_with` が要求する）。
fn value_parser_with<'a>(cfg: ReaderConfig) -> impl Parser<'a, &'a str, Sexp, Extra<'a>> {
    // 空白・`;` 行コメント・`#|...|#` ブロックコメント（入れ子可）を読み飛ばす padding。
    let block_comment = recursive(|block_comment| {
        just("#|")
            .ignore_then(
                choice((
                    block_comment.ignored(),
                    just("|#").not().rewind().ignore_then(any().ignored()),
                ))
                .repeated(),
            )
            .then_ignore(just("|#"))
    });
    let pad = choice((
        any().filter(|c: &char| c.is_whitespace()).ignored(),
        just(';')
            .then(none_of("\n").repeated().to_slice())
            .ignored(),
        block_comment.ignored(),
    ))
    .repeated()
    .ignored();

    recursive(|value| {
        // --- Common Lisp の `#` 基数記法: #x（16進）/ #b（2進）/ #o（8進）。
        // #X #B #O も可。符号は接頭辞の後（例: #x-FF）。常に有効（ANSI 標準）。
        let cl_hex = just('#')
            .ignore_then(one_of("xX"))
            .ignore_then(one_of("+-").or_not())
            .then(text::digits(16).at_least(1).to_slice())
            .validate(|(sign, digits): (Option<char>, &str), e, emitter| {
                emit_invalid(
                    radix_integer(sign, digits, 16, e.slice()),
                    e.span(),
                    emitter,
                )
            });
        let cl_bin = just('#')
            .ignore_then(one_of("bB"))
            .ignore_then(one_of("+-").or_not())
            .then(text::digits(2).at_least(1).to_slice())
            .validate(|(sign, digits): (Option<char>, &str), e, emitter| {
                emit_invalid(radix_integer(sign, digits, 2, e.slice()), e.span(), emitter)
            });
        let cl_oct = just('#')
            .ignore_then(one_of("oO"))
            .ignore_then(one_of("+-").or_not())
            .then(text::digits(8).at_least(1).to_slice())
            .validate(|(sign, digits): (Option<char>, &str), e, emitter| {
                emit_invalid(radix_integer(sign, digits, 8, e.slice()), e.span(), emitter)
            });
        // #nr（n 進）。n は 10 進で 2〜36 の基数、r/R の後に符号・桁が続く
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
            .validate(
                |((radix_str, sign), digits): ((&str, Option<char>), &str), e, emitter| {
                    // 基数が u32 に収まらないときも、2〜36 の範囲外と同じ誤りにする。
                    let result = match radix_str.parse::<u32>() {
                        Ok(radix) if (2..=36).contains(&radix) => {
                            radix_integer(sign, digits, radix, e.slice())
                        }
                        _ => Err(Invalid::new(InvalidReason::InvalidRadix, radix_str)),
                    };
                    emit_invalid(result, e.span(), emitter)
                },
            );

        // --- #' function 糖衣（常に有効。ANSI 標準）。 ---
        let hash_function = just("#'")
            .ignore_then(value.clone())
            .map(|v| Sexp::List(vec![Sexp::Symbol("FUNCTION".to_string()), v]));

        // --- #:foo uninterned シンボル。 ---
        let hash_uninterned = just("#:")
            .ignore_then(token())
            .map(move |raw| Sexp::Uninterned(apply_case(&raw, cfg)));

        // --- #( ベクタ。cfg.vectors が無効なら常にエラー。 ---
        let hash_vector = value
            .clone()
            .repeated()
            .collect::<Vec<Sexp>>()
            .delimited_by(
                just("#(").padded_by(pad.clone()),
                just(')').padded_by(pad.clone()),
            )
            .validate(move |items, e, emitter| {
                let result = if cfg.vectors {
                    Ok(Sexp::Vector(items))
                } else {
                    Err(Invalid::new(InvalidReason::DisabledSyntax, "#("))
                };
                emit_invalid(result, e.span(), emitter)
            });

        // --- #\ 文字。cfg.characters が無効なら常にエラー。
        // 先頭の1文字は終端文字であっても構わずそのまま読む（#\( #\) #\Space 等）。
        // 2文字目以降は通常のトークン構成文字が続く限り読み、複数文字なら
        // 文字名として解釈する。 ---
        let hash_char = just("#\\")
            .ignore_then(any())
            .then(
                any()
                    .filter(|c: &char| is_token_char(*c))
                    .repeated()
                    .collect::<String>(),
            )
            .validate(move |(first, rest), e, emitter| {
                let result = if !cfg.characters {
                    Err(Invalid::new(InvalidReason::DisabledSyntax, "#\\"))
                } else if rest.is_empty() {
                    Ok(Sexp::Char(first))
                } else {
                    let mut name = String::new();
                    name.push(first);
                    name.push_str(&rest);
                    interpret_char_name(&name).map(Sexp::Char)
                };
                emit_invalid(result, e.span(), emitter)
            });

        let hash_dispatch = choice((
            cl_radix_n,
            cl_hex,
            cl_bin,
            cl_oct,
            hash_function,
            hash_uninterned,
            hash_vector,
            hash_char,
        ));

        // --- ' quote 糖衣。 (quote x) へ展開。 ---
        let quote_sugar = just('\'')
            .ignore_then(value.clone())
            .map(|v| Sexp::List(vec![Sexp::Symbol("QUOTE".to_string()), v]));

        // --- ` , ,@ 逆引用符。cfg.backquote が無効なら常にエラー。
        // 展開結果は ANSI で実装依存なので、構文をそのまま Sexp に残す。 ---
        let backquote_sugar =
            just('`')
                .ignore_then(value.clone())
                .validate(move |v, e, emitter| {
                    let result = if cfg.backquote {
                        Ok(Sexp::Backquote(Box::new(v)))
                    } else {
                        Err(Invalid::new(InvalidReason::DisabledSyntax, "`"))
                    };
                    emit_invalid(result, e.span(), emitter)
                });
        let comma_at_sugar =
            just(",@")
                .ignore_then(value.clone())
                .validate(move |v, e, emitter| {
                    let result = if cfg.backquote {
                        Ok(Sexp::CommaAt(Box::new(v)))
                    } else {
                        Err(Invalid::new(InvalidReason::DisabledSyntax, ",@"))
                    };
                    emit_invalid(result, e.span(), emitter)
                });
        let comma_sugar = just(',')
            .ignore_then(value.clone())
            .validate(move |v, e, emitter| {
                let result = if cfg.backquote {
                    Ok(Sexp::Comma(Box::new(v)))
                } else {
                    Err(Invalid::new(InvalidReason::DisabledSyntax, ","))
                };
                emit_invalid(result, e.span(), emitter)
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

        // --- トークン（シンボル・数値・キーワード・パッケージ修飾シンボル）。 ---
        // 単独の "." だけは try_map で失敗させる（validate で記録しない）。
        // リストの要素を読む部分（下の items）は、"." を読むのに失敗することで
        // 要素の並びを終え、続く tail で dotted pair の "." として読み直すため。
        // 単独の "." を最上位に書いたときは、他の選択肢も同じ位置で失敗し、
        // chumsky は同じ位置のエラーを合わせるときに独自の内容のエラーを
        // 優先するので、このエラーは捨てられない。
        let token_atom = token()
            .try_map(|raw, span| {
                if raw.len() == 1 && !raw[0].escaped && raw[0].ch == '.' {
                    Err(Rich::custom(
                        span,
                        Invalid::without_text(InvalidReason::LoneDot),
                    ))
                } else {
                    Ok(raw)
                }
            })
            .validate(move |raw, e, emitter| {
                let result = interpret_token(&raw, cfg, e.slice());
                emit_invalid(result, e.span(), emitter)
            });

        let atom = choice((
            hash_dispatch,
            comma_at_sugar,
            comma_sugar,
            backquote_sugar,
            quote_sugar,
            string,
            token_atom,
        ));

        // --- リスト（dotted pair 対応、`()` は nil） ---
        let items = value.clone().repeated().collect::<Vec<_>>();
        let tail = just('.').padded_by(pad.clone()).ignore_then(value.clone());
        let list = items
            .then(tail.or_not())
            .delimited_by(
                just('(').padded_by(pad.clone()),
                just(')').padded_by(pad.clone()),
            )
            .validate(|(items, tail): (Vec<Sexp>, Option<Sexp>), e, emitter| {
                emit_invalid(make_list(items, tail), e.span(), emitter)
            });

        choice((list, atom)).padded_by(pad)
    })
}

/// dotted tail を正規化してリストを組み立てる。
/// `(a . nil)` は `(a)` と、`(a . (b c))` は `(a b c)` と同一になる。
/// `(. b)`（car が無いのに dot がある）はエラーにする。
fn make_list(items: Vec<Sexp>, tail: Option<Sexp>) -> Result<Sexp, Invalid> {
    match tail {
        None if items.is_empty() => Ok(Sexp::Nil),
        None => Ok(Sexp::List(items)),
        Some(_) if items.is_empty() => Err(Invalid::without_text(InvalidReason::DottedWithoutCar)),
        Some(Sexp::Nil) => Ok(Sexp::List(items)),
        Some(Sexp::List(rest)) => {
            let mut v = items;
            v.extend(rest);
            Ok(Sexp::List(v))
        }
        Some(Sexp::Dotted(rest, t)) => {
            let mut v = items;
            v.extend(rest);
            Ok(Sexp::Dotted(v, t))
        }
        Some(t) => Ok(Sexp::Dotted(items, Box::new(t))),
    }
}

#[cfg(test)]
mod tests {
    use crate::ast::Sexp;
    use crate::config::{ReaderConfig, ReadtableCase};
    use chumsky::Parser;

    /// ANSI 設定でパースして Sexp を取り出す（失敗なら panic）。
    fn parse(s: &str) -> Sexp {
        super::parser()
            .parse(s)
            .into_result()
            .expect("should parse")
    }

    /// 指定した設定でパースして Sexp を取り出す（失敗なら panic）。
    fn parse_with(s: &str, cfg: ReaderConfig) -> Sexp {
        super::parser_with(cfg)
            .parse(s)
            .into_result()
            .expect("should parse")
    }

    /// ANSI 設定でパースが失敗するか。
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
        // 既定（ANSI）は readtable-case :upcase なので小文字は大文字になる。
        assert_eq!(parse("foo"), sym("FOO"));
        assert_eq!(parse("t"), sym("T")); // t は普通のシンボル
        assert_eq!(parse(":kw"), Sexp::Keyword("KW".to_string()));
        assert_eq!(parse(r#""ab""#), Sexp::Str("ab".to_string()));
    }

    #[test]
    fn nil_is_decided_after_case_conversion() {
        // 変換の後の名前が NIL なら、エスケープの有無を問わず NIL（SBCL 2.4.7 と同じ）。
        assert_eq!(parse("|NIL|"), Sexp::Nil);
        assert_eq!(parse(r"N\IL"), Sexp::Nil);
        assert_eq!(parse("|nil|"), sym("nil"));
        let with_case = |case: ReadtableCase| ReaderConfig {
            case,
            ..ReaderConfig::ansi()
        };
        assert_eq!(
            parse_with("NIL", with_case(ReadtableCase::Downcase)),
            sym("nil")
        );
        assert_eq!(
            parse_with("nil", with_case(ReadtableCase::Downcase)),
            sym("nil")
        );
        assert_eq!(
            parse_with("|NIL|", with_case(ReadtableCase::Downcase)),
            Sexp::Nil
        );
        assert_eq!(
            parse_with("nil", with_case(ReadtableCase::Invert)),
            Sexp::Nil
        );
        assert_eq!(
            parse_with("NIL", with_case(ReadtableCase::Invert)),
            sym("nil")
        );
        assert_eq!(parse_with("nil", ReaderConfig::tools()), sym("nil"));
        assert_eq!(parse_with("NIL", ReaderConfig::tools()), Sexp::Nil);
    }

    #[test]
    fn nil_and_empty_list_are_same() {
        assert_eq!(parse("nil"), Sexp::Nil);
        assert_eq!(parse("NIL"), Sexp::Nil);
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
        // ANSI に無い記法なので c_radix を有効にした設定で試す。
        let cfg = ReaderConfig {
            c_radix: true,
            ..ReaderConfig::ansi()
        };
        assert_eq!(parse_with("0xFF", cfg), Sexp::Int(255));
        assert_eq!(parse_with("0b1010", cfg), Sexp::Int(10));
        assert_eq!(parse_with("0o17", cfg), Sexp::Int(15));
        assert_eq!(parse_with("-0x10", cfg), Sexp::Int(-16));
        assert_eq!(parse_with("-0o17", cfg), Sexp::Int(-15));
        // c_radix が無効（既定）なら symbol として読める。
        assert_eq!(parse("0xFF"), sym("0XFF"));
    }

    #[test]
    fn radix_cl_style() {
        // #x #b #o は C 風と違い ANSI 標準なので既定で常に使える。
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
            Sexp::List(vec![sym("A"), Sexp::List(vec![sym("B"), sym("C")])])
        );
    }

    #[test]
    fn keyword_with_dot() {
        // `:0.1` のように、パッケージ記号の後ろが数値の形のトークンは、CLHS では
        // 未規定（2.3.5 の図 2-17 で undefined、2.3.1.1 で unspecified）。
        // chiba-s-siki は 0.2.0 から keyword（名前 "0.1"）として読んでいる。
        // SBCL 2.4.7 と CLISP 2.49.93 も同じ読み方をする（2026-12-01 に確認）。
        assert_eq!(
            parse("(:version :0.1)"),
            Sexp::List(vec![
                Sexp::Keyword("VERSION".to_string()),
                Sexp::Keyword("0.1".to_string()),
            ])
        );
    }

    #[test]
    fn dotted_pairs() {
        assert_eq!(
            parse("(a . b)"),
            Sexp::Dotted(vec![sym("A")], Box::new(sym("B")))
        );
        assert_eq!(
            parse("(a b . c)"),
            Sexp::Dotted(vec![sym("A"), sym("B")], Box::new(sym("C")))
        );
    }

    #[test]
    fn dotted_tail_is_normalized() {
        // (a . nil) は (a) と、(a . (b c)) は (a b c) と同一になる。
        // reader.rs:192-196（旧実装）にあった正規化漏れの修正。
        assert_eq!(parse("(a . nil)"), parse("(a)"));
        assert_eq!(parse("(a . (b c))"), parse("(a b c)"));
    }

    #[test]
    fn dot_without_car_is_error() {
        // car の無い dotted pair `(. b)` は無効。
        assert!(is_err("(. b)"));
    }

    #[test]
    fn symbols_with_dot() {
        // Common Lisp では . はシンボル構成文字。単独の "." だけが
        // consing dot として特別扱いされる。
        assert_eq!(parse("a.b"), sym("A.B"));
        assert_eq!(parse("a."), sym("A."));
        assert_eq!(parse(".a."), sym(".A."));
    }

    #[test]
    fn lone_dot_is_not_a_symbol() {
        // 単独の "." は consing dot 用の予約トークンで、list の外では
        // 意味を持たずエラーになる。
        assert!(is_err("."));
    }

    #[test]
    fn multiple_dots_only_token_is_error() {
        // consing dot として特別なのは単独の "." だけ。2個以上のドットだけの
        // トークンは Common Lisp では無効（CLHS 2.3.3 The Consing Dot が、
        // ドットだけから成るトークンを reader-error としている）。
        assert!(is_err(".."));
        assert!(is_err("..."));
    }

    #[test]
    fn dot_needs_both_side_space_for_consing() {
        // consing dot として機能するのは "." が独立したトークンの場合のみ。
        // 片側にでも空白がなければシンボルの一部として飲み込まれる。
        assert_eq!(parse("(a.b)"), Sexp::List(vec![sym("A.B")]));
        assert_eq!(parse("(a .b)"), Sexp::List(vec![sym("A"), sym(".B")]));
        assert_eq!(parse("(a. b)"), Sexp::List(vec![sym("A."), sym("B")]));
    }

    #[test]
    fn colon_prefixed_symbol_is_keyword() {
        assert_eq!(parse(":a"), Sexp::Keyword("A".to_string()));
        assert_eq!(
            parse("(:a :b)"),
            Sexp::List(vec![
                Sexp::Keyword("A".to_string()),
                Sexp::Keyword("B".to_string())
            ])
        );
    }

    #[test]
    fn lone_colon_is_error() {
        assert!(is_err(":"));
        assert!(is_err("(:)"));
    }

    #[test]
    fn colon_forms_package_qualified_symbol() {
        // package:name（外部アクセス）と package::name（内部アクセス）。
        // 以前はエラーになっていたが、トークン方式への組み替えで
        // Common Lisp のパッケージ修飾子として正しく読めるようになった。
        assert_eq!(
            parse("a:b"),
            Sexp::Qualified {
                package: "A".to_string(),
                name: "B".to_string(),
                internal: false
            }
        );
        assert_eq!(
            parse("a::b"),
            Sexp::Qualified {
                package: "A".to_string(),
                name: "B".to_string(),
                internal: true
            }
        );
        assert_eq!(
            parse("(a:b)"),
            Sexp::List(vec![Sexp::Qualified {
                package: "A".to_string(),
                name: "B".to_string(),
                internal: false
            }])
        );
    }

    #[test]
    fn malformed_qualifier_is_error() {
        assert!(is_err("a:")); // コロンの後にシンボル名が無い
        assert!(is_err("::a")); // パッケージ名が空の ::
        assert!(is_err("a:b:c")); // コロンの並びが2箇所に分かれている
    }

    #[test]
    fn lone_hash_is_error() {
        assert!(is_err("#"));
        assert!(is_err("(#)"));
    }

    #[test]
    fn hash_mid_token_is_a_plain_symbol_char() {
        // Common Lisp では # はトークン先頭以外では通常のシンボル構成文字。
        // 以前は a、#、x1 の3トークンに分解される既知の問題があったが、
        // トークン方式への組み替えで1つのシンボルとして読めるようになった。
        assert_eq!(parse("a#b"), sym("A#B"));
        assert_eq!(parse("a#x1"), sym("A#X1"));
        assert_eq!(parse("(a#x1)"), Sexp::List(vec![sym("A#X1")]));
    }

    #[test]
    fn uninterned_symbol() {
        assert_eq!(parse("#:foo"), Sexp::Uninterned("FOO".to_string()));
    }

    #[test]
    fn character_literals() {
        assert_eq!(parse("#\\a"), Sexp::Char('a'));
        // 1文字だけの場合は大文字小文字変換の対象にならない（#\a と #\A は別の文字）。
        assert_eq!(parse("#\\A"), Sexp::Char('A'));
        assert_eq!(parse("#\\Space"), Sexp::Char(' '));
        assert_eq!(parse("#\\Newline"), Sexp::Char('\n'));
        assert_eq!(parse("#\\Tab"), Sexp::Char('\t'));
        // 終端文字扱いの `(` `)` `.` もそのまま1文字として読める。
        assert_eq!(
            parse("(#\\( #\\))"),
            Sexp::List(vec![Sexp::Char('('), Sexp::Char(')')])
        );
    }

    #[test]
    fn vector_literal() {
        assert_eq!(
            parse("#(1 2 3)"),
            Sexp::Vector(vec![Sexp::Int(1), Sexp::Int(2), Sexp::Int(3)])
        );
        assert_eq!(parse("#()"), Sexp::Vector(vec![]));
    }

    #[test]
    fn quote_sugar_expands_to_quote_form() {
        assert_eq!(parse("'foo"), Sexp::List(vec![sym("QUOTE"), sym("FOO")]));
    }

    #[test]
    fn function_sugar_expands_to_function_form() {
        assert_eq!(
            parse("#'foo"),
            Sexp::List(vec![sym("FUNCTION"), sym("FOO")])
        );
    }

    #[test]
    fn backquote_comma_syntax() {
        assert_eq!(
            parse("`(a ,b ,@c)"),
            Sexp::Backquote(Box::new(Sexp::List(vec![
                sym("A"),
                Sexp::Comma(Box::new(sym("B"))),
                Sexp::CommaAt(Box::new(sym("C"))),
            ])))
        );
    }

    #[test]
    fn multiple_escape_preserves_case_and_allows_terminators() {
        // |...| の中は大文字小文字変換されず、空白や括弧も普通の文字になる。
        assert_eq!(parse("|foo bar|"), sym("foo bar"));
        assert_eq!(parse("|FOO|"), sym("FOO"));
    }

    #[test]
    fn single_escape_preserves_one_character() {
        assert_eq!(parse("\\a"), sym("a"));
    }

    #[test]
    fn block_comment_is_skipped_and_can_nest() {
        assert_eq!(parse("#| comment |# 42"), Sexp::Int(42));
        assert_eq!(
            parse("#| outer #| inner |# still outer |# 42"),
            Sexp::Int(42)
        );
    }

    #[test]
    fn readtable_case_modes() {
        let with_case = |case: ReadtableCase| ReaderConfig {
            case,
            ..ReaderConfig::ansi()
        };
        assert_eq!(
            parse_with("Foo", with_case(ReadtableCase::Upcase)),
            sym("FOO")
        );
        assert_eq!(
            parse_with("Foo", with_case(ReadtableCase::Downcase)),
            sym("foo")
        );
        assert_eq!(
            parse_with("Foo", with_case(ReadtableCase::Preserve)),
            sym("Foo")
        );
        assert_eq!(
            parse_with("FOO", with_case(ReadtableCase::Invert)),
            sym("foo")
        );
        assert_eq!(
            parse_with("foo", with_case(ReadtableCase::Invert)),
            sym("FOO")
        );
        // 大文字小文字が混在していれば invert は変換しない。
        assert_eq!(
            parse_with("FoO", with_case(ReadtableCase::Invert)),
            sym("FoO")
        );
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
        // #t #f #nil は Scheme 固有で Common Lisp には無いので拒否する。
        assert!(is_err("#t"));
        assert!(is_err("#f"));
        assert!(is_err("#nil"));
    }

    #[test]
    fn accepts_ansi_vector_and_char() {
        // #( と #\ は Scheme 固有ではなく ANSI Common Lisp の標準構文
        // （CLHS 2.4.8.3 Sharpsign Left-Parenthesis が #( をベクタの記法として、
        // 2.4.8.1 Sharpsign Backslash が #\ を文字の記法として定めている）。
        // Scheme 固有で拒否すべきは #t #f #nil の方。
        assert_eq!(
            parse("#(1 2 3)"),
            Sexp::Vector(vec![Sexp::Int(1), Sexp::Int(2), Sexp::Int(3)])
        );
        assert_eq!(parse("#\\a"), Sexp::Char('a'));
    }

    #[test]
    fn scheme_boolean_inside_list_is_still_error() {
        assert!(is_err("(a #t b)"));
    }

    #[test]
    fn vector_inside_list_now_succeeds() {
        assert_eq!(
            parse("(1 #(2) 3)"),
            Sexp::List(vec![
                Sexp::Int(1),
                Sexp::Vector(vec![Sexp::Int(2)]),
                Sexp::Int(3)
            ])
        );
    }

    #[test]
    fn rejects_malformed() {
        assert!(is_err("(unclosed"));
        assert!(is_err(")"));
        assert!(is_err("#xZZ")); // 不正な16進
    }
}
