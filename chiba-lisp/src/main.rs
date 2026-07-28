//! chiba-lisp バイナリ（cbcl）: S式の REPL。
//!
//! プロンプトを出して 1 行読み、S式として解釈し、Common Lisp 風に整形して返す。
//! `(quit)` で終了。eval はまだ無いので、今は read してから print した結果を返すだけ。
//! S式コアは別 crate `chiba-s-siki`（import 名 `chiba_s_siki`）にある。

use std::io::{self, Write};

use chiba_s_siki::ast::Sexp;
use chiba_s_siki::{print, read};

/// `(quit)` かどうか。
fn is_quit(sexp: &Sexp) -> bool {
    matches!(
        sexp,
        Sexp::List(items)
            if items.len() == 1 && items[0] == Sexp::Symbol("quit".to_string())
    )
}

fn main() {
    println!("chiba-lisp (cbcl) — S式 REPL。終了は (quit)。");

    let stdin = io::stdin();
    let mut line = String::new();
    loop {
        print!("cbcl> ");
        io::stdout().flush().expect("flush stdout");

        line.clear();
        let n = stdin.read_line(&mut line).expect("read line");
        if n == 0 {
            // EOF (Ctrl-D)
            println!();
            break;
        }

        let src = line.trim();
        if src.is_empty() {
            continue;
        }

        match read(src) {
            Ok(sexp) => {
                if is_quit(&sexp) {
                    break;
                }
                println!("{}", print(&sexp));
            }
            Err(err) => {
                // エラーも S式。そのまま整形して表示する。
                println!("{}", print(&err));
            }
        }
    }
}
