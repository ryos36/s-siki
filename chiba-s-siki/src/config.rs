//! reader の挙動を切り替える設定。
//!
//! 用途が異なる2つの既定値を用意する。`ansi()` は ANSI Common Lisp 準拠、
//! `tools()` は vsm-linker のような設定ファイル読み取り用途（0.2.0 までの
//! 挙動に近い）。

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

    /// 設定ファイル読み取り用途。0.2.0 までの挙動に近い
    /// （大文字変換しない、C 風基数リテラルを許す、ベクタ・文字・逆引用符は
    /// 使わない前提で無効）。vsm-linker のような用途で使う。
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
