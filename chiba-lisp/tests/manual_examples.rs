//! 使い方説明書（docs/manual/）に載せている例のうち、
//! chiba-lisp/src/lib.rs の既存テストに無いもの（第10章のマクロ、第12章の
//! レシピ）を検証する。ここを通ってから説明書に転記する（順序を逆にしない）。

use chiba_lisp::repl;
use std::io::Cursor;

/// 入力文字列を repl に流し、出力全体を文字列で受け取る。
fn run(input: &str) -> String {
    let mut out = Vec::new();
    repl(Cursor::new(input), &mut out).expect("repl should not error");
    String::from_utf8(out).expect("utf8 output")
}

// --- 第10章: when / unless / cond を自分で定義する ---

#[test]
fn manual_10_my_when() {
    let out = run(
        "(defmacro my-when (test &rest body) `(if ,test (progn ,@body)))\n\
         (my-when t (+ 1 2) (+ 3 4))\n\
         (my-when nil (+ 1 2))\n",
    );
    assert!(out.contains("MY-WHEN"), "出力: {out:?}");
    assert!(out.contains("7"), "出力: {out:?}");
    assert!(out.contains("NIL"), "出力: {out:?}");
}

#[test]
fn manual_10_my_unless_rest_body() {
    let out = run(
        "(defmacro my-unless (test &rest body) `(if ,test nil (progn ,@body)))\n\
         (my-unless nil (+ 1 2) (+ 3 4))\n\
         (my-unless t (+ 1 2))\n",
    );
    assert!(out.contains("MY-UNLESS"), "出力: {out:?}");
    assert!(out.contains("7"), "出力: {out:?}");
    assert!(out.contains("NIL"), "出力: {out:?}");
}

#[test]
fn manual_10_my_cond() {
    let out = run("(defmacro my-cond (&rest clauses)\n\
         \x20 (if (null clauses)\n\
         \x20     nil\n\
         \x20     (list 'if (car (car clauses))\n\
         \x20           (cons 'progn (cdr (car clauses)))\n\
         \x20           (cons 'my-cond (cdr clauses)))))\n\
         (my-cond (nil 1) (t 2))\n\
         (my-cond ((< 1 2) 'less) (t 'other))\n\
         (my-cond (nil 1))\n");
    assert!(out.contains("MY-COND"), "出力: {out:?}");
    assert!(out.contains("LESS"), "出力: {out:?}");
    assert!(out.contains("2"), "出力: {out:?}");
}

// --- 第12章: この制約の中での書き方集 ---

#[test]
fn manual_12_my_length() {
    let out = run(
        "(defun my-length (lst) (if (null lst) 0 (+ 1 (my-length (cdr lst)))))\n\
         (my-length (list 1 2 3 4))\n\
         (my-length nil)\n",
    );
    assert!(out.contains("MY-LENGTH"), "出力: {out:?}");
    assert!(out.contains("4"), "出力: {out:?}");
}

#[test]
fn manual_12_my_mapcar() {
    let out = run("(defun my-mapcar (f lst)\n\
         \x20 (if (null lst) nil (cons (funcall f (car lst)) (my-mapcar f (cdr lst)))))\n\
         (my-mapcar #'(lambda (x) (* x x)) (list 1 2 3))\n");
    assert!(out.contains("(1 4 9)"), "出力: {out:?}");
}

#[test]
fn manual_12_my_reduce() {
    let out = run("(defun my-reduce (f lst acc)\n\
         \x20 (if (null lst) acc (my-reduce f (cdr lst) (funcall f acc (car lst)))))\n\
         (my-reduce #'+ (list 1 2 3 4) 0)\n");
    assert!(out.contains("10"), "出力: {out:?}");
}

#[test]
fn manual_12_my_reverse() {
    let out = run("(defun my-reverse (lst)\n\
         \x20 (labels ((rev (lst acc)\n\
         \x20            (if (null lst) acc (rev (cdr lst) (cons (car lst) acc)))))\n\
         \x20   (rev lst nil)))\n\
         (my-reverse (list 1 2 3))\n");
    assert!(out.contains("(3 2 1)"), "出力: {out:?}");
}

#[test]
fn manual_12_my_append_variadic() {
    let out = run("(defun my-append (&rest lists)\n\
         \x20 (labels ((go2 (ls)\n\
         \x20            (if (null ls)\n\
         \x20                nil\n\
         \x20                (if (null (cdr ls))\n\
         \x20                    (car ls)\n\
         \x20                    (append (car ls) (go2 (cdr ls)))))))\n\
         \x20   (go2 lists)))\n\
         (my-append (list 1 2) (list 3 4) (list 5))\n");
    assert!(out.contains("(1 2 3 4 5)"), "出力: {out:?}");
}

#[test]
fn manual_12_counter_via_recursion() {
    let out = run("(labels ((count-up (n) (if (< n 5) (count-up (+ n 1)) n))) (count-up 0))\n");
    assert!(out.contains("5"), "出力: {out:?}");
}

// --- 第6章: progv は setq 済みでない変数だと抜けた後 UNBOUND-VARIABLE に戻る ---

#[test]
fn manual_06_progv_restores_to_unbound() {
    let out = run("(progv (list 'pv) (list 42) pv)\npv\n");
    assert!(out.contains("42"), "出力: {out:?}");
    assert!(out.contains(":UNBOUND-VARIABLE PV"), "出力: {out:?}");
}
