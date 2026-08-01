//! `Value` を Common Lisp 風の文字列に整形する。
//!
//! chiba-s-siki の printer（`Sexp` 用）と役割は同じだが、`Value` はシンボル名
//! や cons の中身を得るのに `Vm`（ヒープ）が要るので、そちらとは独立に持つ。

use chiba_lisp_core::object::Object;
use chiba_lisp_core::package::PackageId;
use chiba_lisp_core::value::Value;
use chiba_lisp_core::vm::Vm;

pub fn print(vm: &Vm, v: Value) -> String {
    match v {
        Value::Symbol(s) => {
            if v.is_nil() {
                return "NIL".to_string();
            }
            let cell = vm.heap.symbol(s);
            let name: String = cell.name.iter().collect();
            if cell.package == Some(PackageId::KEYWORD) {
                format!(":{name}")
            } else {
                name
            }
        }
        Value::Fixnum(n) => n.to_string(),
        // `{:?}` は f64 を必ず小数点つき（例: 1.0）で出す。
        Value::Float(f) => format!("{f:?}"),
        Value::Char(c) => format!("#\\{c}"),
        Value::Cons(_) => print_list(vm, v),
        Value::Object(oid) => match vm.heap.object(oid) {
            Object::Str(s) => quote_string(&s.chars.iter().collect::<String>()),
            Object::Function(f) => match f.name {
                Some(n) => format!(
                    "#<FUNCTION {}>",
                    vm.heap.symbol(n).name.iter().collect::<String>()
                ),
                None => "#<FUNCTION (anonymous)>".to_string(),
            },
        },
        Value::Marker(_) => "#<UNBOUND>".to_string(),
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

fn quote_string(v: &str) -> String {
    let mut s = String::from("\"");
    for c in v.chars() {
        match c {
            '\\' => s.push_str("\\\\"),
            '"' => s.push_str("\\\""),
            '\n' => s.push_str("\\n"),
            '\t' => s.push_str("\\t"),
            '\r' => s.push_str("\\r"),
            _ => s.push(c),
        }
    }
    s.push('"');
    s
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
