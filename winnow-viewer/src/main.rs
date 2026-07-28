//! winnow で書いた Common Lisp 風 S式 viewer。
//!
//! 方針は chumsky 版と同じ:
//! - Common Lisp 風。`:keyword` に対応。
//! - Scheme 構文（`#t` `#x..` `#(..)` 等）は **受け付けない**（`#` を読む規則を持たない）。
//! - `nil` ≡ `()` ≡ 偽。どちらも `Sexp::Nil` に統一する。
//! - 数値は今は 10 進のみ。将来 `0x` / `0b` は parse_number の先頭に分岐を足す。
//!
//! winnow らしさ:
//! - パーサは `fn(&mut &str) -> ModalResult<T>` の関数。再帰は普通の関数呼び出し。
//! - `.context(StrContext::Label(..))` と `cut_err` でエラー位置・文脈を出せる。

use winnow::{
    ascii::{digit1, multispace1},
    combinator::{alt, cut_err, delimited, opt, preceded, repeat, terminated},
    error::StrContext,
    prelude::*,
    token::{none_of, one_of, take_while},
};

/// 抽象構文木。
#[derive(Clone, Debug)]
enum Sexp {
    /// `nil` と `()` の両方。Common Lisp では同一物で、偽でもある。
    Nil,
    Symbol(String),
    /// `:foo` の `foo` 部分。
    Keyword(String),
    Int(i64),
    Float(f64),
    Str(String),
    List(Vec<Sexp>),
    Dotted(Vec<Sexp>, Box<Sexp>),
}

/// シンボル構成文字。`.` `#` `:` `(` `)` `"` `;` 空白は含めない。
fn is_sym_char(c: char) -> bool {
    c.is_alphanumeric() || "+-*/=<>!?_&%$@~^".contains(c)
}

/// 空白と `;` 行コメントを読み飛ばす。
fn ws(i: &mut &str) -> ModalResult<()> {
    repeat(
        0..,
        alt((
            multispace1.void(),
            (';', take_while(0.., |c: char| c != '\n')).void(),
        )),
    )
    .parse_next(i)
}

/// 数値: 整数 / 浮動小数（10 進のみ）。
/// 将来 0x / 0b を足すなら、この関数の alt 先頭に
///   preceded("0x", hex_digits) / preceded("0b", bin_digits)
/// を入れる。
fn parse_number(i: &mut &str) -> ModalResult<Sexp> {
    (
        opt(one_of(['+', '-'])),
        digit1,
        opt(('.', digit1)),
        opt((one_of(['e', 'E']), opt(one_of(['+', '-'])), digit1)),
    )
        .take()
        .map(|s: &str| {
            if s.contains(['.', 'e', 'E']) {
                Sexp::Float(s.parse().unwrap())
            } else {
                match s.parse::<i64>() {
                    Ok(n) => Sexp::Int(n),
                    Err(_) => Sexp::Float(s.parse().unwrap()),
                }
            }
        })
        .parse_next(i)
}

/// 文字列。エスケープは `\\` `\"` `\n` `\t` `\r`。
fn parse_string(i: &mut &str) -> ModalResult<Sexp> {
    let escaped = preceded(
        '\\',
        alt((
            '\\'.value('\\'),
            '"'.value('"'),
            'n'.value('\n'),
            't'.value('\t'),
            'r'.value('\r'),
        )),
    );
    let ch = alt((escaped, none_of(['\\', '"'])));
    delimited(
        '"',
        repeat(0.., ch).fold(String::new, |mut acc: String, c: char| {
            acc.push(c);
            acc
        }),
        cut_err('"').context(StrContext::Label("文字列の閉じ \"")),
    )
    .map(Sexp::Str)
    .parse_next(i)
}

/// キーワード `:foo`。`:` を見たら以降は文字必須（cut_err で確定）。
fn parse_keyword(i: &mut &str) -> ModalResult<Sexp> {
    preceded(':', cut_err(take_while(1.., is_sym_char)))
        .context(StrContext::Label("キーワード"))
        .map(|s: &str| Sexp::Keyword(s.to_owned()))
        .parse_next(i)
}

/// シンボル。`nil` だけ特別扱い。
fn parse_symbol(i: &mut &str) -> ModalResult<Sexp> {
    take_while(1.., is_sym_char)
        .map(|s: &str| {
            if s == "nil" {
                Sexp::Nil
            } else {
                Sexp::Symbol(s.to_owned())
            }
        })
        .parse_next(i)
}

/// アトム。数値を先に試す（数字始まりは数値）。
fn parse_atom(i: &mut &str) -> ModalResult<Sexp> {
    alt((parse_number, parse_string, parse_keyword, parse_symbol)).parse_next(i)
}

/// リスト（dotted pair 対応、`()` は nil）。
fn parse_list(i: &mut &str) -> ModalResult<Sexp> {
    let inner = (
        repeat(0.., parse_expr),
        opt(preceded((ws, '.'), parse_expr)),
    );
    delimited(
        '(',
        inner,
        preceded(
            ws,
            cut_err(')').context(StrContext::Label("リストの閉じ )")),
        ),
    )
    .map(|(items, tail): (Vec<Sexp>, Option<Sexp>)| match tail {
        Some(t) => Sexp::Dotted(items, Box::new(t)),
        None if items.is_empty() => Sexp::Nil,
        None => Sexp::List(items),
    })
    .parse_next(i)
}

/// 1 つの式。先頭の空白/コメントを食ってからリストかアトム。
fn parse_expr(i: &mut &str) -> ModalResult<Sexp> {
    preceded(ws, alt((parse_list, parse_atom))).parse_next(i)
}

/// トップレベル: 式 1 つ + 末尾の空白。`.parse()` が入力全消費を要求する。
fn parse_top(i: &mut &str) -> ModalResult<Sexp> {
    terminated(parse_expr, ws).parse_next(i)
}

/// 1 ノードを 1 行のラベルにする。
fn label(s: &Sexp) -> String {
    match s {
        Sexp::Nil => "nil  ; ≡ () ≡ 偽".to_string(),
        Sexp::Symbol(name) if name == "t" => "Symbol t  ; 真".to_string(),
        Sexp::Symbol(name) => format!("Symbol {name}"),
        Sexp::Keyword(k) => format!("Keyword :{k}"),
        Sexp::Int(n) => format!("Int {n}"),
        Sexp::Float(f) => format!("Float {f}"),
        Sexp::Str(v) => format!("String {v:?}"),
        Sexp::List(_) => "List".to_string(),
        Sexp::Dotted(_, _) => "List (dotted)".to_string(),
    }
}

/// ツリー表示。
fn view(s: &Sexp, indent: usize) {
    let pad = "  ".repeat(indent);
    println!("{pad}{}", label(s));
    match s {
        Sexp::List(items) => {
            for it in items {
                view(it, indent + 1);
            }
        }
        Sexp::Dotted(items, tail) => {
            for it in items {
                view(it, indent + 1);
            }
            println!("{pad}  . (dotted tail)");
            view(tail, indent + 1);
        }
        _ => {}
    }
}

fn main() {
    let src = r#"
        (config
          :name "viewer"      ; 文字列
          :version 2
          :ratio 0.75
          :enabled t          ; 真
          :disabled nil       ; 偽
          :empty ()           ; nil と同一の表現になる
          :tags (:alpha :beta :gamma)
          :window (:width 800 :height 600)
          :nested (a (b (c 1 2 3)))
          :pair (key . value))
    "#;

    println!("=== 入力 S式 ===");
    println!("{}", src.trim());

    match parse_top.parse(src) {
        Ok(sexp) => {
            println!("\n=== ツリー表示 ===");
            view(&sexp, 0);
        }
        Err(e) => {
            eprintln!("パース失敗:\n{e}");
        }
    }

    // Scheme 構文が確実に拒否されることの確認。
    println!("\n=== Scheme 構文の拒否確認（全部エラーになるべき） ===");
    let scheme = ["#t", "#f", "#nil", "#x1F", "#b1010", "#(1 2 3)", "#\\a"];
    for s in scheme {
        match parse_top.parse(s) {
            Ok(v) => println!("  受理 ✗  {s:<10} => {v:?}"),
            Err(_) => println!("  拒否 ✓  {s}"),
        }
    }

    // エラー表示の例（winnow の Display は位置と文脈を出す）。
    println!("\n=== エラー表示の例 ===");
    for bad in ["(a #t b)", "(unclosed 1 2", "(:bad )"] {
        println!("--- 入力: {bad:?} ---");
        if let Err(e) = parse_top.parse(bad) {
            println!("{e}");
        }
    }
}
