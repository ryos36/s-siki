//! chiba-lisp バイナリ（cbcl）。
//!
//! 引数無しなら REPL（`chiba_lisp::repl`）を標準入出力に接続する。
//! 引数（ファイルパス）が1つあれば、そのファイルを読んで順に評価する
//! （`chiba_lisp::run_file`）。

use std::env;
use std::io;

fn main() {
    let args: Vec<String> = env::args().collect();
    match args.as_slice() {
        [_, path] => {
            chiba_lisp::run_file(path, &mut io::stdout()).expect("ファイル実行 I/O エラー");
        }
        _ => {
            let stdin = io::stdin();
            chiba_lisp::repl(stdin.lock(), &mut io::stdout()).expect("repl I/O error");
        }
    }
}
