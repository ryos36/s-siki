//! `defun`・`defmacro`・`handler-bind`・`handler-case` を、演算子の位置の
//! どのシンボルで認識するかを記録する。
//!
//! 今は名前だけを比べているので、演算子の位置に同じ名前の keyword や
//! uninterned シンボルを書いても、これらの形式として動く。Common Lisp では
//! UNDEFINED-FUNCTION になるのが正しい（4 つを chiba-lisp に移すときに直す）。

use chiba_lisp::repl;
use std::io::Cursor;

/// 入力の各行の出力を返す。
fn eval_lines(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    repl(Cursor::new(input.to_string()), &mut out).expect("repl should not error");
    let text = String::from_utf8(out).expect("utf8 output");
    text.split("cbcl> ")
        .skip(1)
        .map(|s| s.trim_end().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

#[test]
fn defun_written_normally_works() {
    assert_eq!(eval_lines("(defun nf () 1)\n(nf)\n"), vec!["NF", "1"]);
}

#[test]
fn keyword_defun_is_not_defun() {
    assert_eq!(eval_lines("(:defun kf () 1)\n"), vec!["KF"]);
}

#[test]
fn uninterned_defun_is_not_defun() {
    assert_eq!(eval_lines("(#:defun uf () 2)\n"), vec!["UF"]);
}

#[test]
fn keyword_handler_case_is_not_handler_case() {
    assert_eq!(
        eval_lines("(:handler-case (car 5) (error (c) 'h))\n"),
        vec!["H"]
    );
}
