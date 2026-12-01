//! 逆引用符の展開の挙動を、REPL の出力として記録する。
//!
//! `Sexp` から `Value` への変換を chiba-lisp-core に移す（2026-12-01）前の
//! 出力を期待値にしてある。展開の順序（展開結果をもう一度たどる）を変えて
//! いないことを、移した後もこのテストで確かめる。

use chiba_lisp::repl;
use std::io::Cursor;

/// 1 つの式を REPL に流し、その式の出力だけを返す。
fn eval_line(input: &str) -> String {
    let mut out = Vec::new();
    repl(Cursor::new(format!("{input}\n")), &mut out).expect("repl should not error");
    let text = String::from_utf8(out).expect("utf8 output");
    // 先頭のバナー行の後、最初のプロンプトの後ろが出力。
    let after = text.split("cbcl> ").nth(1).expect("prompt");
    after.trim_end().to_string()
}

#[test]
fn backquote_inside_quote_is_expanded() {
    assert_eq!(eval_line("'`(a ,x)"), "(CONS (QUOTE A) (CONS X NIL))");
}

#[test]
fn backquote_inside_comma_is_expanded() {
    assert_eq!(eval_line("(let ((c 3)) `(a ,`(b ,c)))"), "(A (B 3))");
}

#[test]
fn directly_nested_backquote_is_an_error() {
    assert_eq!(
        eval_line("``1"),
        ";; 対応していない構文: ネストしたバッククォートは未対応"
    );
}

#[test]
fn comma_outside_backquote_is_an_error() {
    assert_eq!(
        eval_line(",1"),
        ";; 対応していない構文: `,`/`,@` はバッククォートの外では使えない"
    );
}

#[test]
fn backquote_inside_vector_is_an_error() {
    assert_eq!(
        eval_line("#(`a)"),
        ";; 対応していない構文: この構文はまだ評価器に対応していない: Vector([Backquote(Symbol(\"A\"))])"
    );
}

#[test]
fn comma_in_dotted_tail() {
    assert_eq!(eval_line("`(a . ,(+ 1 2))"), "(A . 3)");
}

#[test]
fn comma_at_with_dotted_tail() {
    assert_eq!(eval_line("`(1 ,@(list 2 3) . 4)"), "(1 2 3 . 4)");
}
