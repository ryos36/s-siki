//! chiba-lisp バイナリ（cbcl）。
//!
//! REPL 本体は `chiba_lisp::repl` にある。ここでは標準入出力に接続するだけ。

use std::io;

fn main() {
    let stdin = io::stdin();
    chiba_lisp::repl(stdin.lock(), &mut io::stdout()).expect("repl I/O error");
}
