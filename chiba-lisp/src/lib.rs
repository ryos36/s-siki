#![doc = include_str!("../README.md")]

pub mod bridge;
pub mod builtins;
pub mod numeric;
pub mod operators;
pub mod printer;
pub mod runtime;
pub mod special;

use std::io::{self, BufRead, Write};

use chiba_lisp_core::control::Control;
use chiba_lisp_core::vm::Vm;
use chiba_s_siki::ast::Sexp;
use chiba_s_siki::read;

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
/// 閉じていない括弧などで1行では読み切れない入力は、閉じるまで次の行を
/// 読み足す（複数行入力）。`(quit)` か入力の EOF で戻る。`Vm` はこの
/// 呼び出しの間ずっと1つを使うので、`(setq x 10)` のような大域状態は
/// 次の行にも引き継がれる。
pub fn repl<R: BufRead, W: Write>(mut input: R, out: &mut W) -> io::Result<()> {
    writeln!(
        out,
        "chiba-lisp (cbcl) — Common Lisp 風 small lisp。終了は (quit)。"
    )?;
    let mut vm = runtime::boot();

    let mut buffer = String::new();
    let mut line = String::new();
    loop {
        write!(out, "cbcl> ")?;
        out.flush()?;

        line.clear();
        let n = input.read_line(&mut line)?;
        if n == 0 {
            // EOF (Ctrl-D)。閉じていない入力が残っていても、それは
            // 単に捨てる（続きを読み足す相手がもういない）。
            writeln!(out)?;
            break;
        }

        buffer.push_str(&line);
        // 前の空白と、行末の改行だけを除く。行末の空白は除かない。`#\ `
        // （空白文字のリテラル）の空白まで除くと `#\` で途切れたと見なされる。
        let src = buffer.trim_start().trim_end_matches(['\n', '\r']);
        if src.trim().is_empty() {
            buffer.clear();
            continue;
        }

        match read(src) {
            Ok(sexp) => {
                buffer.clear();
                if is_quit(&sexp) {
                    break;
                }
                writeln!(out, "{}", eval_and_print(&mut vm, &sexp))?;
            }
            Err(err) if is_incomplete_input(&err) => {
                // 閉じ括弧待ちなどで入力がまだ終わっていない。buffer は
                // 残したまま、次の行を読み足して同じフォームの続きとして
                // 再度読む。
            }
            Err(err) => {
                // reader のエラーは S式なので chiba-s-siki の printer で表示する。
                buffer.clear();
                writeln!(out, "{}", chiba_s_siki::print(&err))?;
            }
        }
    }
    Ok(())
}

/// reader のエラー S式が「入力の途中で尽きた」ことだけを示しているか。
/// エラーが `(:ERROR :KIND :END-OF-INPUT ...)` の 1 件だけなら、閉じ括弧などを
/// 待っている途中とみなし、続きの行を読み足す（複数行入力）。
///
/// 複数のエラーが並んだタグなしリストは、`:end-of-input` を含んでいても
/// 対象外にする（その場でエラーとして表示する）。並ぶ他のエラー
/// （`:invalid` や `:unexpected-char`）は読み終えた部分の誤りで、続きを
/// 入力しても直らないので、読み足すと直らない誤りを抱えたまま次の行を
/// 待つことになる。
fn is_incomplete_input(err: &Sexp) -> bool {
    let Sexp::List(items) = err else {
        return false;
    };
    if items.first() != Some(&Sexp::Keyword("ERROR".to_string())) {
        return false;
    }
    let Some(kind_pos) = items
        .iter()
        .position(|v| *v == Sexp::Keyword("KIND".to_string()))
    else {
        return false;
    };
    items.get(kind_pos + 1) == Some(&Sexp::Keyword("END-OF-INPUT".to_string()))
}

/// ファイルを読み込み、中の全フォームを順に評価する（バッチ実行）。
/// `repl` と違ってプロンプトは出さず、各フォームの評価結果だけを1行ずつ
/// 出力する。構文エラーがあれば、その場でエラーを表示して打ち切る
/// （`read_all` は複数フォームをまとめて読むため、どのフォームまでが
/// 正しく読めたかを個別には教えてくれない）。
pub fn run_file<W: Write>(path: &str, out: &mut W) -> io::Result<()> {
    let src = std::fs::read_to_string(path)?;
    let mut vm = runtime::boot();

    let forms = match chiba_s_siki::read_all(&src, chiba_s_siki::ReaderConfig::ansi()) {
        Ok(forms) => forms,
        Err(err) => {
            writeln!(out, "{}", chiba_s_siki::print(&err))?;
            return Ok(());
        }
    };

    for sexp in &forms {
        if is_quit(sexp) {
            break;
        }
        writeln!(out, "{}", eval_and_print(&mut vm, sexp))?;
    }
    Ok(())
}

fn eval_and_print(vm: &mut Vm, sexp: &Sexp) -> String {
    let value = match bridge::sexp_to_value(vm, sexp) {
        Ok(v) => v,
        Err(msg) => return format!(";; 対応していない構文: {msg}"),
    };
    let env = vm.global_env;
    match chiba_lisp_core::eval::eval1(vm, value, env) {
        Ok(v) => printer::print(vm, v),
        Err(Control::Signal { condition }) => {
            format!(";; エラー: {}", printer::print(vm, condition))
        }
        Err(_) => ";; 制御が予期せず最上位まで抜けた（block/catch はまだ未実装）".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{repl, run_file};
    use std::io::Cursor;

    /// 入力文字列を repl に流し、出力全体を文字列で受け取る。
    fn run(input: &str) -> String {
        let mut out = Vec::new();
        repl(Cursor::new(input), &mut out).expect("repl should not error");
        String::from_utf8(out).expect("utf8 output")
    }

    #[test]
    fn space_character_at_end_of_line_is_read() {
        // 行末の #\  の空白は文字のリテラルの一部。表示した #\  をそのまま
        // 入力し直せること。
        let out = run("#\\ \n(list #\\  1)\n");
        assert_eq!(out.matches("#\\ ").count(), 2, "出力: {out:?}");
        assert!(out.contains("(#\\  1)"), "出力: {out:?}");
    }

    #[test]
    fn surrounding_whitespace_of_a_line_is_ignored() {
        // 行の前の空白と、行末の改行は今までどおり読み飛ばす。空白だけの行は無視する。
        let out = run("   (+ 1 2)\n   \n\t42\r\n");
        assert!(out.contains("cbcl> 3\n"), "出力: {out:?}");
        assert!(out.contains("cbcl> 42\n"), "出力: {out:?}");
    }

    #[test]
    fn evaluates_arithmetic() {
        let out = run("(+ 1 2)\n");
        assert!(out.contains("3"), "出力: {out:?}");
    }

    #[test]
    fn let_binds_and_computes() {
        let out = run("(let ((x 5)) (* x x))\n");
        assert!(out.contains("25"), "出力: {out:?}");
    }

    #[test]
    fn let_star_sees_earlier_bindings() {
        let out = run("(let* ((x 2) (y (* x 3))) y)\n");
        assert!(out.contains("6"), "出力: {out:?}");
    }

    #[test]
    fn immediate_lambda_call() {
        let out = run("((lambda (x y) (if (< x y) x y)) 3 7)\n");
        assert!(out.contains("3"), "出力: {out:?}");
    }

    #[test]
    fn function_and_funcall_style_apply() {
        let out = run("(let* ((f (function car)) (l (list 1 2 3))) f)\n");
        assert!(out.contains("FUNCTION"), "出力: {out:?}");
    }

    #[test]
    fn defun_defines_a_named_function() {
        let out = run("(defun square (x) (* x x))\n(square 5)\n");
        assert!(
            out.contains("SQUARE"),
            "defun は名前のシンボルを返すはず: {out:?}"
        );
        assert!(out.contains("25"), "出力: {out:?}");
    }

    #[test]
    fn defun_supports_recursion() {
        let out = run("(defun fact (n) (if (< n 2) 1 (* n (fact (- n 1)))))\n(fact 5)\n");
        assert!(out.contains("120"), "出力: {out:?}");
    }

    #[test]
    fn defun_can_use_funcall_and_function() {
        let out = run("(defun add1 (x) (+ x 1))\n(funcall (function add1) 41)\n");
        assert!(out.contains("42"), "出力: {out:?}");
    }

    #[test]
    fn defmacro_expands_and_evaluates() {
        // test を評価せずコードとして受け取り、(if test nil then) を組み立てて
        // 展開する、という往復ができること。
        let out = run(
            "(defmacro my-unless (test then) (list 'if test nil then))\n(my-unless nil 42)\n(my-unless t 42)\n",
        );
        assert!(out.contains("42"), "出力: {out:?}");
        assert!(out.contains("NIL"), "test が真なら nil を返すはず: {out:?}");
    }

    #[test]
    fn defmacro_generated_code_can_be_called_from_defun() {
        let out = run(
            "(defmacro sq (x) (list '* x x))\n(defun sum-of-squares (a b) (+ (sq a) (sq b)))\n(sum-of-squares 3 4)\n",
        );
        assert!(out.contains("25"), "出力: {out:?}");
    }

    #[test]
    fn defmacro_can_use_backquote_instead_of_manual_list_building() {
        // (list 'if test nil then) の手作業組み立てを `(if ,test nil ,then) に置き換えても動くこと。
        let out = run(
            "(defmacro my-unless (test then) `(if ,test nil ,then))\n(my-unless nil 42)\n(my-unless t 42)\n",
        );
        assert!(out.contains("42"), "出力: {out:?}");
        assert!(out.contains("NIL"), "test が真なら nil を返すはず: {out:?}");
    }

    #[test]
    fn defmacro_can_splice_with_comma_at() {
        // xs には未評価のまま渡された生の引数フォーム (1 2 3) が束縛される。
        // ,@xs でそれをスプライスし、末尾の 99 と合わせて (1 2 3 99) を作る。
        let out = run("(defmacro wrap-list (xs) `(list ,@xs 99))\n(wrap-list (1 2 3))\n");
        assert!(out.contains("(1 2 3 99)"), "出力: {out:?}");
    }

    #[test]
    fn optional_params_use_default_and_report_supplied_p() {
        // b-p は b と同じ仕様の中に書く（`(b default b-p)`）。
        let out = run("(defun f (a &optional (b 10 b-p)) (list a b b-p))\n(f 1)\n(f 1 2)\n");
        assert!(out.contains("(1 10 NIL)"), "出力: {out:?}");
        assert!(out.contains("(1 2 T)"), "出力: {out:?}");
    }

    #[test]
    fn rest_param_collects_trailing_args() {
        let out = run("(defun f (a &rest r) (list a r))\n(f 1 2 3)\n");
        assert!(out.contains("(1 (2 3))"), "出力: {out:?}");
    }

    #[test]
    fn key_params_use_default_and_accept_out_of_order_keywords() {
        let out = run("(defun f (&key (x 1) (y 2)) (list x y))\n(f)\n(f :y 20)\n(f :y 20 :x 9)\n");
        assert!(out.contains("(1 2)"), "出力: {out:?}");
        assert!(out.contains("(1 20)"), "出力: {out:?}");
        assert!(out.contains("(9 20)"), "出力: {out:?}");
    }

    #[test]
    fn too_few_required_args_is_an_error() {
        let out = run("(defun f (a b) (+ a b))\n(f 1)\n");
        assert!(out.contains(";; エラー"), "出力: {out:?}");
    }

    #[test]
    fn extra_args_without_rest_or_key_is_an_error() {
        let out = run("(defun f (a) a)\n(f 1 2)\n");
        assert!(out.contains(";; エラー"), "出力: {out:?}");
    }

    #[test]
    fn unknown_keyword_is_an_error() {
        let out = run("(defun f (&key x) x)\n(f :z 1)\n");
        assert!(out.contains(";; エラー"), "出力: {out:?}");
    }

    #[test]
    fn defmacro_rest_param_enables_splicing_a_variadic_body() {
        // これで defmacro が可変長の本体を受け取れるようになる
        // （逆引用符の橋渡し時点では &rest 未対応で書けなかった）。
        let out =
            run("(defmacro my-progn (&rest body) `(progn ,@body))\n(my-progn (+ 1 2) (+ 3 4))\n");
        assert!(out.contains("7"), "出力: {out:?}");
    }

    #[test]
    fn flet_binds_a_local_function() {
        let out = run("(flet ((sq (x) (* x x))) (sq 5))\n");
        assert!(out.contains("25"), "出力: {out:?}");
    }

    #[test]
    fn flet_bindings_cannot_see_each_other() {
        // b の本体から a は見えない（flet は並行束縛）。
        let out = run("(flet ((a () 1) (b () (a))) (b))\n");
        assert!(out.contains(";; エラー"), "出力: {out:?}");
    }

    #[test]
    fn flet_function_is_visible_via_function_special_form() {
        let out = run("(flet ((f (x) (+ x 1))) (funcall #'f 10))\n");
        assert!(out.contains("11"), "出力: {out:?}");
    }

    #[test]
    fn labels_supports_recursion() {
        let out = run("(labels ((fact (n) (if (< n 2) 1 (* n (fact (- n 1)))))) (fact 5))\n");
        assert!(out.contains("120"), "出力: {out:?}");
    }

    #[test]
    fn labels_bindings_see_each_other_for_mutual_recursion() {
        let out = run(
            "(labels ((even-p (n) (if (= n 0) t (odd-p (- n 1)))) (odd-p (n) (if (= n 0) nil (even-p (- n 1))))) (even-p 10))\n",
        );
        assert!(out.contains("T"), "出力: {out:?}");
    }

    #[test]
    fn macrolet_defines_a_local_macro() {
        let out = run("(macrolet ((double (x) `(* 2 ,x))) (double 21))\n");
        assert!(out.contains("42"), "出力: {out:?}");
    }

    #[test]
    fn symbol_macrolet_expands_a_reference() {
        let out = run("(symbol-macrolet ((x 42)) x)\n");
        assert!(out.contains("42"), "出力: {out:?}");
    }

    #[test]
    fn symbol_macrolet_is_shadowed_by_an_inner_let() {
        let out = run("(symbol-macrolet ((x 10)) (let ((x 5)) x))\n");
        assert!(out.contains("5"), "出力: {out:?}");
    }

    #[test]
    fn multiple_value_call_flattens_all_values_into_one_arg_list() {
        let out = run("(multiple-value-call #'+ (values 1 2) (values 3 4))\n");
        assert!(out.contains("10"), "出力: {out:?}");
        let out2 = run("(multiple-value-call #'list (values 1 2) 3)\n");
        assert!(out2.contains("(1 2 3)"), "出力: {out2:?}");
    }

    #[test]
    fn multiple_value_prog1_preserves_all_values_of_the_first_form() {
        // multiple-value-prog1 自体の戻り値は REPL では主値しか見えないので、
        // multiple-value-call で受けて全部見えることを確かめる。
        let out = run("(multiple-value-call #'list (multiple-value-prog1 (values 1 2) 999))\n");
        assert!(out.contains("(1 2)"), "出力: {out:?}");
    }

    #[test]
    fn multiple_value_prog1_still_runs_the_remaining_forms_for_effect() {
        let out = run("(setq x 0)\n(multiple-value-prog1 (values 1 2) (setq x 42))\nx\n");
        assert!(
            out.contains("42"),
            "残りのフォームの副作用が起きるはず: {out:?}"
        );
    }

    #[test]
    fn locally_behaves_like_progn() {
        let out = run("(locally (+ 1 2) (+ 3 4))\n");
        assert!(out.contains("7"), "出力: {out:?}");
    }

    #[test]
    fn the_ignores_the_type_and_returns_the_value() {
        let out = run("(the integer (+ 1 2))\n");
        assert!(out.contains("3"), "出力: {out:?}");
    }

    #[test]
    fn eval_when_runs_the_body_for_execute() {
        let out = run("(eval-when (:execute) (+ 1 2))\n");
        assert!(out.contains("3"), "出力: {out:?}");
    }

    #[test]
    fn eval_when_skips_the_body_without_execute() {
        // コンパイラを持たないので :compile-toplevel は素通りする。
        let out = run("(eval-when (:compile-toplevel) (+ 1 2))\n");
        assert!(out.contains("NIL"), "出力: {out:?}");
    }

    #[test]
    fn progv_dynamically_binds_and_then_restores() {
        let out = run("(progv (list 'x) (list 42) x)\nx\n");
        assert!(out.contains("42"), "束縛中は見えるはず: {out:?}");
        assert!(
            out.contains(";; エラー"),
            "抜けたら元の未束縛に戻るはず: {out:?}"
        );
    }

    #[test]
    fn load_time_value_evaluates_its_occurrence_only_once() {
        // f を3回呼んでも counter は1回しか増えない
        // （同じソース上の出現なのでキャッシュされる）。
        let out = run(
            "(setq counter 0)\n(defun next () (setq counter (+ counter 1)) counter)\n(defun f () (load-time-value (next)))\n(f)\n(f)\n(f)\n",
        );
        let ones = out.matches("cbcl> 1\n").count();
        assert_eq!(ones, 3, "3回とも同じキャッシュ値 1 のはず: {out:?}");
    }

    #[test]
    fn handler_case_catches_by_specific_kind_name() {
        // (car 5) は TYPE-ERROR を signal する。
        let out = run("(handler-case (car 5) (type-error (c) 99))\n");
        assert!(out.contains("99"), "出力: {out:?}");
    }

    #[test]
    fn handler_case_error_is_a_catch_all() {
        let out = run("(handler-case (undefined-fn) (error (c) 'caught))\n");
        assert!(out.contains("CAUGHT"), "出力: {out:?}");
    }

    #[test]
    fn handler_case_does_not_run_a_non_matching_clause() {
        let out = run("(handler-case (car 5) (unbound-variable (c) 'nope))\n");
        assert!(out.contains(";; エラー"), "出力: {out:?}");
    }

    #[test]
    fn handler_case_returns_the_protected_forms_value_when_nothing_is_signaled() {
        let out = run("(handler-case (+ 1 2) (error (c) 99))\n");
        assert!(out.contains("3"), "出力: {out:?}");
    }

    #[test]
    fn handler_bind_handler_can_escape_via_return_from() {
        // handler-form は評価される値の位置なので (lambda ...) 単体では
        // なく #'(lambda ...) が要る（この lambda は演算子位置ではない）。
        let out = run(
            "(block esc (handler-bind ((error #'(lambda (c) (return-from esc 'handled)))) (car 5)))\n",
        );
        assert!(out.contains("HANDLED"), "出力: {out:?}");
    }

    #[test]
    fn handler_bind_declining_handler_still_lets_the_error_propagate() {
        // ハンドラは呼ばれるが素通り（正常に戻る）するだけなら、
        // 元のシグナルはそのまま未処理として伝播する。
        let out = run(
            "(setq log 0)\n(handler-bind ((error #'(lambda (c) (setq log (+ log 1))))) (car 5))\nlog\n",
        );
        assert!(out.contains(";; エラー"), "出力: {out:?}");
        assert!(
            out.contains("\ncbcl> 1\n"),
            "ハンドラは呼ばれて log を1にするはず: {out:?}"
        );
    }

    #[test]
    fn quit_stops_the_loop() {
        let out = run("(quit)\n(+ 1 2)\n");
        assert!(!out.contains("3"), "quit 後の入力は無視されるべき: {out:?}");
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
        assert!(out.contains(":ERROR"), "出力: {out:?}");
    }

    #[test]
    fn empty_line_is_skipped() {
        let out = run("\n(+ 40 2)\n");
        assert!(out.contains("42"), "出力: {out:?}");
    }

    #[test]
    fn state_persists_across_lines() {
        let out = run("(setq x 10)\n(+ x 1)\n");
        assert!(out.contains("11"), "出力: {out:?}");
    }

    #[test]
    fn unclosed_form_reads_the_rest_from_the_next_line() {
        let out = run("(+ 1\n 2)\n");
        assert!(out.contains("3"), "出力: {out:?}");
    }

    #[test]
    fn unclosed_form_can_span_more_than_two_lines() {
        let out = run("(+ 1\n 2\n 3)\n");
        assert!(out.contains("6"), "出力: {out:?}");
    }

    #[test]
    fn genuine_syntax_error_is_still_reported_immediately() {
        // #t はどれだけ行を継ぎ足しても閉じない構文エラーなので、
        // 次の行を待たずにその場でエラー表示するはず。
        let out = run("#t\n(+ 1 2)\n");
        assert!(out.contains(":ERROR"), "出力: {out:?}");
        assert!(out.contains("3"), "続く行は普通に評価されるはず: {out:?}");
    }

    #[test]
    fn invalid_token_is_reported_immediately() {
        // 読んだ後の検査の誤り（:invalid）は、続きを入力しても直らないので、
        // 次の行を待たずにその場で表示する。以前は :found nil になって
        // 入力の途中とみなされ、次の行が飲み込まれていた。
        // i64 に収まらない整数は、以前はシンボルとして読まれ、評価すると
        // UNBOUND-VARIABLE になっていた。
        // #\Spce は、標準の文字名 Space の綴り間違い（未知の文字名）。
        for bad in [":", "(. b)", "foo::", "#\\Spce", "99999999999999999999"] {
            let out = run(&format!("{bad}\n(+ 1 2)\n"));
            assert!(out.contains(":KIND :INVALID"), "{bad}: 出力: {out:?}");
            assert!(
                out.contains("> 3\n"),
                "{bad}: 続く行は評価されるはず: {out:?}"
            );
        }
    }

    #[test]
    fn invalid_inside_unclosed_form_is_reported_after_closing() {
        // (#\Spce の時点では、検査の誤りはリストの読み直しで消え、
        // :end-of-input だけが残るので、次の行を読み足す。閉じると :invalid が出る。
        // （#\Spce は、標準の文字名 Space の綴り間違い）
        let out = run("(#\\Spce\n)\n");
        assert!(
            out.contains(":REASON :UNKNOWN-CHARACTER-NAME"),
            "出力: {out:?}"
        );
    }

    #[test]
    fn invalid_followed_by_unclosed_form_is_reported_immediately() {
        // 検査の誤りと、閉じていない形が 1 行に並ぶと、エラーは複数になる。
        // :end-of-input を含んでいても、その場で表示する。
        let out = run("#\\Spce (\n(+ 1 2)\n");
        assert!(
            out.contains(":REASON :UNKNOWN-CHARACTER-NAME"),
            "出力: {out:?}"
        );
        assert!(out.contains("> 3\n"), "続く行は評価されるはず: {out:?}");
    }

    #[test]
    fn run_file_evaluates_each_form_in_the_file() {
        let mut path = std::env::temp_dir();
        path.push(format!("chiba-lisp-test-{}.lisp", std::process::id()));
        std::fs::write(&path, "(+ 1 2)\n(defun sq (x) (* x x))\n(sq 5)\n").unwrap();

        let mut out = Vec::new();
        run_file(path.to_str().unwrap(), &mut out).unwrap();
        let out = String::from_utf8(out).unwrap();
        std::fs::remove_file(&path).ok();

        assert!(out.contains("3"), "出力: {out:?}");
        assert!(out.contains("25"), "出力: {out:?}");
    }

    #[test]
    fn run_file_reports_a_syntax_error_and_stops() {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "chiba-lisp-test-syntax-{}.lisp",
            std::process::id()
        ));
        std::fs::write(&path, "#t\n").unwrap();

        let mut out = Vec::new();
        run_file(path.to_str().unwrap(), &mut out).unwrap();
        let out = String::from_utf8(out).unwrap();
        std::fs::remove_file(&path).ok();

        assert!(out.contains(":ERROR"), "出力: {out:?}");
    }

    #[test]
    fn unbound_variable_reports_error_without_crashing() {
        let out = run("undefined-name\n");
        assert!(out.contains("エラー"), "出力: {out:?}");
    }

    // ---- 制御構造（block/return-from/tagbody/go/catch/throw/unwind-protect） ----

    #[test]
    fn block_return_from_exits_early() {
        let out = run("(block nil (return-from nil 1) 2)\n");
        assert!(out.contains("1"), "出力: {out:?}");
    }

    #[test]
    fn block_without_return_runs_to_completion() {
        let out = run("(block nil 1 2 3)\n");
        assert!(out.contains("3"), "出力: {out:?}");
    }

    #[test]
    fn tagbody_loop_with_go() {
        let out = run("(let ((n 0)) (tagbody top (setq n (+ n 1)) (if (< n 5) (go top))) n)\n");
        assert!(out.contains("5"), "出力: {out:?}");
    }

    #[test]
    fn catch_without_throw_returns_body_value() {
        let out = run("(catch 'tag 42)\n");
        assert!(out.contains("42"), "出力: {out:?}");
    }

    #[test]
    fn catch_catches_matching_throw() {
        let out = run("(catch 'tag (throw 'tag 7) 99)\n");
        assert!(out.contains("7") && !out.contains("99"), "出力: {out:?}");
    }

    #[test]
    fn unwind_protect_runs_cleanup_on_normal_exit() {
        let out = run("(setq flag 0)\n(unwind-protect 42 (setq flag 1))\nflag\n");
        assert!(out.contains("1"), "出力: {out:?}");
    }

    #[test]
    fn unwind_protect_runs_cleanup_on_non_local_exit() {
        let out = run(
            "(setq flag 0)\n(block b (unwind-protect (return-from b 1) (setq flag 1)))\nflag\n",
        );
        assert!(out.contains("1"), "出力: {out:?}");
    }

    #[test]
    fn return_from_stale_block_is_control_error() {
        // block を抜けた後にクロージャ越しに return-from すると control-error。
        let out = run(
            "(setq escaper (block outer (function (lambda () (return-from outer 1)))))\n(funcall escaper)\n",
        );
        assert!(out.contains("エラー"), "出力: {out:?}");
    }

    #[test]
    fn throw_to_stale_catch_is_control_error() {
        let out = run(
            "(setq thrower (catch 'tag (function (lambda () (throw 'tag 1)))))\n(funcall thrower)\n",
        );
        assert!(out.contains("エラー"), "出力: {out:?}");
    }

    #[test]
    fn go_to_undefined_tag_is_control_error() {
        let out = run("(tagbody (go missing))\n");
        assert!(out.contains("エラー"), "出力: {out:?}");
    }

    #[test]
    fn return_from_undefined_block_is_control_error() {
        let out = run("(return-from nowhere 1)\n");
        assert!(out.contains("エラー"), "出力: {out:?}");
    }
}
