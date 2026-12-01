//! `Value` を Common Lisp 風の文字列に整形する。
//!
//! リストは cons をたどってここで組み立てる。リストの中に、関数オブジェクトの
//! ような `Sexp` にできない値が入りうるため、値全体を先に `Sexp` にする形には
//! しない。アトムの表記の規則（`NIL` の書き方、シンボルのエスケープ、
//! 大文字・小文字を含む）は chiba-s-siki の `print` に任せる
//! （`chiba_lisp_core::sexp::value_to_sexp` で `Sexp` にしてから印字する）。
//! cbcl の reader と printer の設定は、どちらも chiba-s-siki の既定
//! （readtable-case が `:upcase`、`*print-case*` が `:upcase`）に固定している。

use chiba_lisp_core::object::Object;
use chiba_lisp_core::sexp::value_to_sexp;
use chiba_lisp_core::value::Value;
use chiba_lisp_core::vm::Vm;

pub fn print(vm: &Vm, v: Value) -> String {
    match v {
        Value::Cons(_) => print_list(vm, v),
        Value::Object(oid) => match vm.heap.object(oid) {
            // 関数の名前も、シンボルとして chiba-s-siki の `print` で書く
            // （小文字を含む名前は `#<FUNCTION |foo|>` になる。SBCL 2.4.7 と同じ）。
            Object::Function(f) => match f.name {
                Some(n) => format!("#<FUNCTION {}>", print_atom(vm, Value::Symbol(n))),
                None => "#<FUNCTION (anonymous)>".to_string(),
            },
            Object::Str(_) => print_atom(vm, v),
        },
        Value::Marker(_) => "#<UNBOUND>".to_string(),
        _ => print_atom(vm, v),
    }
}

/// アトムを chiba-s-siki の `print` で印字する。
fn print_atom(vm: &Vm, v: Value) -> String {
    match value_to_sexp(vm, v) {
        Ok(sexp) => chiba_s_siki::print(&sexp),
        // value_to_sexp がエラーにする値（cons・関数・Marker）は print で先に
        // 扱っているので、ここには来ない。
        Err(msg) => format!("#<{msg}>"),
    }
}

fn print_list(vm: &Vm, v: Value) -> String {
    let mut parts = Vec::new();
    let mut cur = v;
    loop {
        if cur.is_nil() {
            break;
        }
        match cur {
            Value::Cons(c) => {
                parts.push(print(vm, vm.heap.car(c)));
                cur = vm.heap.cdr(c);
            }
            other => {
                parts.push(".".to_string());
                parts.push(print(vm, other));
                break;
            }
        }
    }
    format!("({})", parts.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chiba_lisp_core::package::PackageId;

    fn vm() -> Vm {
        chiba_lisp_core::boot::make_vm()
    }

    #[test]
    fn atoms() {
        let vm = vm();
        assert_eq!(print(&vm, Value::Fixnum(42)), "42");
        assert_eq!(print(&vm, Value::NIL), "NIL");
        assert_eq!(print(&vm, Value::T), "T");
    }

    #[test]
    fn keyword_prints_with_colon() {
        let mut vm = vm();
        let sym = vm.intern_str("FOO", PackageId::KEYWORD);
        assert_eq!(print(&vm, Value::Symbol(sym)), ":FOO");
    }

    #[test]
    fn lists_and_dotted() {
        let mut vm = vm();
        let tail = vm.cons(Value::Fixnum(2), Value::NIL);
        let l = vm.cons(Value::Fixnum(1), tail);
        assert_eq!(print(&vm, l), "(1 2)");
        let d = vm.cons(Value::Fixnum(1), Value::Fixnum(2));
        assert_eq!(print(&vm, d), "(1 . 2)");
    }

    #[test]
    fn string_escapes_restored() {
        let mut vm = vm();
        let s = vm.alloc_object(chiba_lisp_core::object::Object::Str(
            chiba_lisp_core::object::LispString {
                chars: "a\nb".chars().collect(),
            },
        ));
        assert_eq!(print(&vm, s), "\"a\\nb\"");
    }

    fn string_value(vm: &mut Vm, text: &str) -> Value {
        vm.alloc_object(chiba_lisp_core::object::Object::Str(
            chiba_lisp_core::object::LispString {
                chars: text.chars().collect(),
            },
        ))
    }

    /// 文字列の表示を記録する（表記の規則を chiba-s-siki に任せる前の出力）。
    /// エスケープするのは `\`、`"`、改行、タブ、復帰の 5 つだけで、他の文字
    /// （他の制御文字、日本語）はそのまま出す。
    #[test]
    fn string_output_is_recorded() {
        let mut vm = vm();
        let cases = [
            ("", "\"\""),
            ("a\\b", "\"a\\\\b\""),
            ("say \"hi\"", "\"say \\\"hi\\\"\""),
            ("l1\nl2", "\"l1\\nl2\""),
            ("t\tr\r", "\"t\\tr\\r\""),
            ("bell\u{7}", "\"bell\u{7}\""),
            ("日本語", "\"日本語\""),
        ];
        for (text, expected) in cases {
            let v = string_value(&mut vm, text);
            assert_eq!(print(&vm, v), expected, "入力: {text:?}");
        }
    }

    // ---- CLHS 22.1.3 Default Print-Object Methods から決めた期待値 ----
    //
    // 前提: cbcl の reader と printer の設定は chiba-s-siki の既定に固定している。
    // 期待値は「readtable-case が :upcase、*print-case* が :upcase、*print-escape*
    // と *print-gensym* が真、*package* が COMMON-LISP-USER」の状態のもの。
    // Lisp から設定を変えられるようにするときは、ここの期待値を見直す（TODO.md）。

    #[test]
    fn characters_with_names_print_by_name() {
        // CLHS 22.1.3.2 Printing Characters は、#\ の記法で、graphic でない文字に
        // 標準の名前があればその名前を書き、graphic な標準文字は名前を持っていても
        // 文字そのものを書く、と定めている。空白は graphic なので #\ の後に空白
        // そのものを書く（SBCL 2.4.7 も同じ）。改行とタブは graphic でないので名前を書く。
        let vm = vm();
        assert_eq!(print(&vm, Value::Char('a')), "#\\a");
        assert_eq!(print(&vm, Value::Char(' ')), "#\\ ");
        assert_eq!(print(&vm, Value::Char('\n')), "#\\Newline");
        assert_eq!(print(&vm, Value::Char('\t')), "#\\Tab");
    }

    #[test]
    fn uninterned_symbol_prints_with_sharp_colon() {
        // CLHS 22.1.3.3.1 Package Prefixes for Symbols: *print-gensym* と
        // *print-escape* が真なら、ホームパッケージの無いシンボルは #: を付ける。
        let mut vm = vm();
        let s = vm.make_symbol(&['F', 'O', 'O']);
        assert_eq!(print(&vm, Value::Symbol(s)), "#:FOO");
    }

    #[test]
    fn symbols_accessible_from_cl_user_print_without_prefix() {
        // CLHS 22.1.3.3.1 Package Prefixes for Symbols: 現在のパッケージから
        // アクセスできるシンボルには接頭辞を付けない。
        let mut vm = vm();
        let own = vm.intern_str("FOO", PackageId::CL_USER);
        assert_eq!(print(&vm, Value::Symbol(own)), "FOO");
        let inherited = vm.intern_str("QUOTE", PackageId::COMMON_LISP);
        assert_eq!(print(&vm, Value::Symbol(inherited)), "QUOTE");
    }

    #[test]
    fn internal_symbol_of_other_package_prints_with_double_colon() {
        // CLHS 22.1.3.3.1 Package Prefixes for Symbols: 現在のパッケージから
        // アクセスできないシンボルは、ホームパッケージ名と、internal なら :: を、
        // external なら : を付ける（foo::bar、foo:bar の形）。
        let mut vm = vm();
        let s = vm.intern_str("ZZZ", PackageId::COMMON_LISP);
        assert_eq!(print(&vm, Value::Symbol(s)), "COMMON-LISP::ZZZ");
    }

    #[test]
    fn external_symbol_of_unused_package_prints_with_single_colon() {
        let mut vm = vm();
        let name: Vec<char> = "OTHER".chars().collect();
        let pkg = vm.packages.make_package(&name, &[], &[]).unwrap();
        let s = vm.intern_str("BAR", pkg);
        chiba_lisp_core::package::export(&mut vm.packages, pkg, s, &['B', 'A', 'R']);
        assert_eq!(print(&vm, Value::Symbol(s)), "OTHER:BAR");
    }

    #[test]
    fn lowercase_symbol_name_is_escaped() {
        // CLHS 22.1.3.3 Printing Symbols は、*print-escape* が真のとき、同じ
        // readtable で読み直して同じシンボルに戻るように、\ か |...| でエスケープ
        // して出すと定めている。readtable-case が :upcase のとき、小文字を含む名前は
        // そのままでは大文字に変換されて別のシンボルになるので、|foo| と出す
        // （SBCL 2.4.7 も同じ）。
        let mut vm = vm();
        let s = vm.intern_str("foo", PackageId::CL_USER);
        assert_eq!(print(&vm, Value::Symbol(s)), "|foo|");
        let k = vm.intern_str("foo", PackageId::KEYWORD);
        assert_eq!(print(&vm, Value::Symbol(k)), ":|foo|");
    }

    #[test]
    fn functions_and_nil_inside_a_list() {
        let mut vm = crate::runtime::boot();
        let car_sym = vm.intern_str("CAR", PackageId::COMMON_LISP);
        let f = vm.heap.symbol(car_sym).function.unwrap();
        let tail = vm.cons(Value::NIL, Value::NIL);
        let l = vm.cons(f, tail);
        assert_eq!(print(&vm, l), "(#<FUNCTION CAR> NIL)");
    }
}
