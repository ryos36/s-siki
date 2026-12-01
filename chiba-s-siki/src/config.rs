//! reader と printer の挙動を切り替える設定。
//!
//! reader の設定（[`ReaderConfig`]）と printer の設定（[`PrinterConfig`]）の
//! どちらにも、2 つの既定値を用意する。`ansi()` は ANSI Common Lisp 準拠寄りの設定、
//! `tools()` は `ansi()` と 3 点（大文字・小文字、C 風の基数、ベクタ・文字・
//! 逆引用符）だけが違う設定（詳しくは [`ReaderConfig::tools`]）。

/// シンボル名の大文字小文字変換（readtable-case 相当）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ReadtableCase {
    /// 英小文字を大文字に変換する。ANSI Common Lisp の既定。
    #[default]
    Upcase,
    /// 英大文字を小文字に変換する。
    Downcase,
    /// 変換しない。読んだ通りの大文字小文字を保つ。
    Preserve,
    /// 全て同じ大文字/小文字なら反転し、混在していれば変換しない。
    Invert,
}

#[derive(Clone, Copy, Debug)]
pub struct ReaderConfig {
    /// シンボル名の大文字小文字変換。
    pub case: ReadtableCase,
    /// `0x`/`0b`/`0o`（C 風の基数リテラル）を受け付けるか。ANSI Common Lisp
    /// には無い記法なので既定では無効。
    pub c_radix: bool,
    /// `#(...)`（simple-vector）を受け付けるか。
    pub vectors: bool,
    /// `#\x`（文字リテラル）を受け付けるか。
    pub characters: bool,
    /// `` ` `` `,` `,@`（逆引用符）を受け付けるか。
    pub backquote: bool,
}

impl ReaderConfig {
    /// ANSI Common Lisp 準拠寄りの既定。`read`/`parser` はこれを使う。
    pub const fn ansi() -> ReaderConfig {
        ReaderConfig {
            case: ReadtableCase::Upcase,
            c_radix: false,
            vectors: true,
            characters: true,
            backquote: true,
        }
    }

    /// `ansi()` と次の 3 点だけが違う設定。reader のその他の部分は `ansi()` と共通。
    ///
    /// - 大文字・小文字を変換しない（`ReadtableCase::Preserve`）
    /// - C 風の基数 `0x`/`0b`/`0o` を受け付ける
    /// - ベクタ `#(...)`、文字 `#\x`、逆引用符 `` ` `` `,` `,@` を受け付けない
    ///
    /// 0.3.0 で既定を ANSI 準拠に変えたときに、それまで（0.2.0）の読み方の
    /// うちこの 3 点を残すために作った。今後も残す設定である。
    ///
    /// # 0.2.0 との違い
    ///
    /// この 3 点以外は 0.3.0 以降の reader の読み方なので、0.2.0 と読み方が
    /// 違う入力がある。0.2.0 から移行するときは、次の 3 種類に当たるデータが
    /// 無いかを確かめる。
    ///
    /// 1. **0.2.0 ではエラー、`tools()` では読める**: `'x` と `#'x`
    ///    （`(quote x)`/`(function x)` になる）、`|...|` と `\` によるエスケープ、
    ///    `#| ... |#` のブロックコメント、パッケージ修飾（`a:b`、`a::b`、`#:g`）、
    ///    `a#x1` や `1+` のようなシンボル、`5.`（整数 5）。
    /// 2. **両方で読めるが、結果が違う**: `.5` は 0.2.0 ではシンボル、`tools()`
    ///    では浮動小数 0.5。`(a . nil)` と `(a . (b c))` は、0.2.0 では
    ///    `Sexp::Dotted`、`tools()` では `Sexp::List`（`(a)`、`(a b c)`）になる。
    ///    Common Lisp のデータとしては同じだが、`Sexp` の型が変わるので、
    ///    `Sexp::Dotted` で分岐している利用側には影響する。
    /// 3. **0.2.0 では読める、`tools()` ではエラー**: `(. b)` と、ドットだけの
    ///    トークン（`...`）。どちらも Common Lisp ではエラーになる書き方。
    pub const fn tools() -> ReaderConfig {
        ReaderConfig {
            case: ReadtableCase::Preserve,
            c_radix: true,
            vectors: false,
            characters: false,
            backquote: false,
        }
    }
}

impl Default for ReaderConfig {
    fn default() -> ReaderConfig {
        ReaderConfig::ansi()
    }
}

/// シンボル名のうち大文字・小文字の区別がある文字を、印字でどう書くか
/// （Common Lisp の `*print-case*` 相当）。
///
/// readtable-case が `Upcase` か `Downcase` のときにだけ効き、`Preserve` と
/// `Invert` のときは使わない（SBCL 2.4.7 と同じ）。エスケープして `|...|` で
/// 書く名前には効かない。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PrintCase {
    /// 大文字で書く。Common Lisp の既定。
    #[default]
    Upcase,
    /// 小文字で書く。
    Downcase,
    /// 英数字の並び（単語）ごとに、先頭の文字を大文字、残りを小文字で書く
    /// （`FOO-BAR` は `Foo-Bar`）。
    Capitalize,
}

/// printer の設定。
///
/// シンボルを `|...|` でエスケープするかどうかは、印字した文字列を `readtable`
/// の設定で読み直したときに同じシンボルに戻るかで決まるので、読み直すときの
/// reader の設定を持つ（Common Lisp の printer が `*readtable*` を参照するのと
/// 同じ）。
#[derive(Clone, Copy, Debug)]
pub struct PrinterConfig {
    /// 印字した文字列を読み直すときの reader の設定。
    pub readtable: ReaderConfig,
    /// 大文字・小文字の書き方。
    pub print_case: PrintCase,
}

impl PrinterConfig {
    /// [`ReaderConfig::ansi`] で読み直す前提の設定。`print` はこれを使う。
    pub const fn ansi() -> PrinterConfig {
        PrinterConfig {
            readtable: ReaderConfig::ansi(),
            print_case: PrintCase::Upcase,
        }
    }

    /// [`ReaderConfig::tools`] で読み直す前提の設定。大文字・小文字を変換
    /// しない（`Preserve`）ので、名前は書かれたとおりに出る。
    pub const fn tools() -> PrinterConfig {
        PrinterConfig {
            readtable: ReaderConfig::tools(),
            print_case: PrintCase::Upcase,
        }
    }
}

impl Default for PrinterConfig {
    fn default() -> PrinterConfig {
        PrinterConfig::ansi()
    }
}
