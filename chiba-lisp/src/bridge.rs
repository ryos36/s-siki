//! chiba-s-siki の `Sexp`（構文）から評価器の `Value`（意味）への橋渡し。
//!
//! シンボル・キーワードのインターン、パッケージ修飾子の解決はここで行う。
//! chiba-s-siki はインターンを知らない（構文だけを担当する）ので、その境界
//! がこのモジュール。`*package*` はまだ無いので、無印のシンボルは常に
//! COMMON-LISP-USER にインターンする（ANSI の既定 `*package*` に相当）。

use chiba_lisp_core::object::{LispString, Object};
use chiba_lisp_core::package::PackageId;
use chiba_lisp_core::value::Value;
use chiba_lisp_core::vm::Vm;
use chiba_s_siki::ast::Sexp;

pub fn sexp_to_value(vm: &mut Vm, sexp: &Sexp) -> Result<Value, String> {
    match sexp {
        Sexp::Nil => Ok(Value::NIL),
        Sexp::Symbol(name) => {
            let chars: Vec<char> = name.chars().collect();
            Ok(Value::Symbol(vm.intern(&chars, PackageId::CL_USER).0))
        }
        Sexp::Keyword(name) => {
            let chars: Vec<char> = name.chars().collect();
            Ok(Value::Symbol(vm.intern(&chars, PackageId::KEYWORD).0))
        }
        Sexp::Qualified { package, name, .. } => {
            let pkg_chars: Vec<char> = package.chars().collect();
            let pkg = vm
                .packages
                .find_package(&pkg_chars)
                .ok_or_else(|| format!("未知のパッケージ: {package}"))?;
            let name_chars: Vec<char> = name.chars().collect();
            Ok(Value::Symbol(vm.intern(&name_chars, pkg).0))
        }
        Sexp::Uninterned(name) => {
            let chars: Vec<char> = name.chars().collect();
            Ok(Value::Symbol(vm.make_symbol(&chars)))
        }
        Sexp::Int(n) => Ok(Value::Fixnum(*n)),
        Sexp::Float(f) => Ok(Value::Float(*f)),
        Sexp::Str(s) => {
            let chars: Vec<char> = s.chars().collect();
            Ok(vm.alloc_object(Object::Str(LispString { chars })))
        }
        Sexp::Char(c) => Ok(Value::Char(*c)),
        Sexp::List(items) => {
            // 末尾から cons していく。途中の Value はローカル変数のままだが、
            // sweep が無い第3段階では GC で失われる実害が無いので、根への
            // 登録は簡略化している（sweep を実装する段階で見直す）。
            let mut result = Value::NIL;
            for item in items.iter().rev() {
                let v = sexp_to_value(vm, item)?;
                result = vm.cons(v, result);
            }
            Ok(result)
        }
        Sexp::Dotted(items, tail) => {
            let mut result = sexp_to_value(vm, tail)?;
            for item in items.iter().rev() {
                let v = sexp_to_value(vm, item)?;
                result = vm.cons(v, result);
            }
            Ok(result)
        }
        other => Err(format!("この構文はまだ評価器に対応していない: {other:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chiba_lisp_core::eval::list_to_vec;

    #[test]
    fn symbols_are_interned_into_cl_user() {
        let mut vm = chiba_lisp_core::boot::make_vm();
        let v = sexp_to_value(&mut vm, &Sexp::Symbol("FOO".to_string())).unwrap();
        let Value::Symbol(s) = v else {
            panic!("Symbol のはず")
        };
        assert_eq!(vm.heap.symbol(s).package, Some(PackageId::CL_USER));
    }

    #[test]
    fn keywords_are_self_evaluating() {
        let mut vm = chiba_lisp_core::boot::make_vm();
        let v = sexp_to_value(&mut vm, &Sexp::Keyword("KW".to_string())).unwrap();
        let Value::Symbol(s) = v else {
            panic!("Symbol のはず")
        };
        assert!(vm.heap.symbol(s).constant);
    }

    #[test]
    fn lists_convert_to_cons_chains() {
        let mut vm = chiba_lisp_core::boot::make_vm();
        let sexp = Sexp::List(vec![Sexp::Int(1), Sexp::Int(2), Sexp::Int(3)]);
        let v = sexp_to_value(&mut vm, &sexp).unwrap();
        let items = list_to_vec(&mut vm, v).unwrap();
        assert_eq!(items.len(), 3);
        assert!(matches!(items[0], Value::Fixnum(1)));
        assert!(matches!(items[2], Value::Fixnum(3)));
    }

    #[test]
    fn unsupported_syntax_is_a_clear_error() {
        let mut vm = chiba_lisp_core::boot::make_vm();
        let sexp = Sexp::Vector(vec![Sexp::Int(1)]);
        assert!(sexp_to_value(&mut vm, &sexp).is_err());
    }
}
