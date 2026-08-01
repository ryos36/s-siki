//! chiba-lisp: S式 REPL のライブラリ本体。
//!
//! REPL のループを `repl` としてここに置き、`main.rs`（バイナリ `cbcl`）は
//! それを標準入出力に接続して呼ぶだけにする。こうしておくと REPL の入出力を
//! 文字列で検証するテストが、プロセスを起動せずに書ける。
//!
//! eval はまだ無いので、今は read してから print した結果を返すだけ。
//! S式コアは別 crate `chiba-s-siki`（import 名 `chiba_s_siki`）にある。

use std::io::{self, BufRead, Write};

use chiba_s_siki::ast::Sexp;
use chiba_s_siki::{print, read};

/// `(quit)` かどうか。
/// reader は既定で ANSI 準拠（readtable-case :upcase）なので、`quit` と
/// 打っても `QUIT` というシンボルとして読める。
fn is_quit(sexp: &Sexp) -> bool {
    matches!(
        sexp,
        Sexp::List(items)
            if items.len() == 1 && items[0] == Sexp::Symbol("QUIT".to_string())
    )
}

/// REPL 本体。`input` から1行ずつ読み、プロンプトと結果を `out` に書く。
/// `(quit)` か入力の EOF で戻る。
pub fn repl<R: BufRead, W: Write>(mut input: R, out: &mut W) -> io::Result<()> {
    writeln!(out, "chiba-lisp (cbcl) — S式 REPL。終了は (quit)。")?;

    let mut line = String::new();
    loop {
        write!(out, "cbcl> ")?;
        out.flush()?;

        line.clear();
        let n = input.read_line(&mut line)?;
        if n == 0 {
            // EOF (Ctrl-D)
            writeln!(out)?;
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
                writeln!(out, "{}", print(&sexp))?;
            }
            Err(err) => {
                // エラーも S式。そのまま整形して表示する。
                writeln!(out, "{}", print(&err))?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::repl;
    use std::io::Cursor;

    /// 入力文字列を repl に流し、出力全体を文字列で受け取る。
    fn run(input: &str) -> String {
        let mut out = Vec::new();
        repl(Cursor::new(input), &mut out).expect("repl should not error");
        String::from_utf8(out).expect("utf8 output")
    }

    #[test]
    fn echoes_read_print_result() {
        let out = run("(1 2 3)\n");
        assert!(out.contains("(1 2 3)"), "出力: {out:?}");
    }

    #[test]
    fn quit_stops_the_loop() {
        let out = run("(quit)\n(1 2 3)\n");
        assert!(
            !out.contains("(1 2 3)"),
            "quit 後の入力は無視されるべき: {out:?}"
        );
    }

    #[test]
    fn eof_stops_the_loop_without_quit() {
        // 入力が空でも panic せず、プロンプトを出して終わること。
        let out = run("");
        assert!(out.contains("cbcl> "), "出力: {out:?}");
    }

    #[test]
    fn parse_error_is_printed_as_sexp() {
        let out = run("#t\n");
        assert!(out.contains(":error"), "出力: {out:?}");
    }

    #[test]
    fn empty_line_is_skipped() {
        let out = run("\n(42)\n");
        assert!(out.contains("(42)"), "出力: {out:?}");
    }
}
