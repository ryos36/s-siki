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
            // 末尾から cons していく。sweep が動くので、途中の Value は
            // 次の cons の安全点（GC）から守るためその場で根に積む。
            let mark = vm.roots.mark();
            let mut result = Value::NIL;
            for item in items.iter().rev() {
                let v = sexp_to_value(vm, item)?;
                vm.roots.push_value(v);
                result = vm.cons(v, result);
                vm.roots.push_value(result);
            }
            vm.roots.truncate(mark);
            Ok(result)
        }
        Sexp::Dotted(items, tail) => {
            let mark = vm.roots.mark();
            let mut result = sexp_to_value(vm, tail)?;
            vm.roots.push_value(result);
            for item in items.iter().rev() {
                let v = sexp_to_value(vm, item)?;
                vm.roots.push_value(v);
                result = vm.cons(v, result);
                vm.roots.push_value(result);
            }
            vm.roots.truncate(mark);
            Ok(result)
        }
        Sexp::Backquote(inner) => {
            let code = expand_backquote(inner)?;
            sexp_to_value(vm, &code)
        }
        Sexp::Comma(_) | Sexp::CommaAt(_) => {
            Err("`,`/`,@` はバッククォートの外では使えない".to_string())
        }
        other => Err(format!("この構文はまだ評価器に対応していない: {other:?}")),
    }
}

/// バッククォート `` `x `` の中身を、評価すると元のデータ構造を再構築する
/// コード（`cons`/`append`/`quote` の呼び出し列）に展開する。展開は
/// 構文（`Sexp`）のレベルで完結し、結果は通常の `sexp_to_value` に渡せる。
///
/// ネストしたバッククォート（二重の `` ` ``）は、内側の `,`/`,@` がどちらの
/// バッククォートに属するかを深さで区別する必要があるが未対応。検出したら
/// エラーにする。
fn expand_backquote(sexp: &Sexp) -> Result<Sexp, String> {
    match sexp {
        Sexp::Comma(inner) => Ok((**inner).clone()),
        Sexp::CommaAt(_) => Err(",@ はリストの要素の位置でのみ使える".to_string()),
        Sexp::Backquote(_) => Err("ネストしたバッククォートは未対応".to_string()),
        Sexp::List(items) => expand_backquote_seq(items, None),
        Sexp::Dotted(items, tail) => expand_backquote_seq(items, Some(tail)),
        atom => Ok(Sexp::List(vec![
            Sexp::Symbol("QUOTE".to_string()),
            atom.clone(),
        ])),
    }
}

/// リスト本体を末尾から `cons`/`append` の呼び出し列に組み立てる
/// （CLtL2 の逆引用符展開アルゴリズムに準じる）。`,@` の要素は
/// `append`、それ以外は `cons` で先頭に繋ぐ。
fn expand_backquote_seq(items: &[Sexp], tail: Option<&Sexp>) -> Result<Sexp, String> {
    let mut acc = match tail {
        None => Sexp::Nil,
        Some(Sexp::Comma(x)) => (**x).clone(),
        Some(Sexp::CommaAt(_)) => {
            return Err(",@ はドット位置（リストの末尾）では使えない".to_string());
        }
        Some(other) => expand_backquote(other)?,
    };
    for item in items.iter().rev() {
        acc = match item {
            Sexp::CommaAt(x) => {
                Sexp::List(vec![Sexp::Symbol("APPEND".to_string()), (**x).clone(), acc])
            }
            Sexp::Comma(x) => {
                Sexp::List(vec![Sexp::Symbol("CONS".to_string()), (**x).clone(), acc])
            }
            other => {
                let code = expand_backquote(other)?;
                Sexp::List(vec![Sexp::Symbol("CONS".to_string()), code, acc])
            }
        };
    }
    Ok(acc)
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

    /// バッククォート展開はコード（`cons`/`append` の呼び出し列）を作るだけ
    /// なので、`cons`/`append` が実際に使える `runtime::boot()` の `Vm` で
    /// 評価まで行って結果を確かめる。
    fn eval_sexp(vm: &mut chiba_lisp_core::vm::Vm, sexp: &Sexp) -> Value {
        let code = sexp_to_value(vm, sexp).unwrap();
        let env = vm.global_env;
        chiba_lisp_core::eval::eval1(vm, code, env).unwrap()
    }

    #[test]
    fn backquote_without_comma_quotes_the_structure() {
        // `(a b) は A/B を変数として評価せず、シンボルそのものをデータにする。
        let mut vm = crate::runtime::boot();
        let sexp = Sexp::Backquote(Box::new(Sexp::List(vec![
            Sexp::Symbol("A".to_string()),
            Sexp::Symbol("B".to_string()),
        ])));
        let v = eval_sexp(&mut vm, &sexp);
        let items = list_to_vec(&mut vm, v).unwrap();
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|i| matches!(i, Value::Symbol(_))));
    }

    #[test]
    fn comma_substitutes_the_evaluated_form() {
        // `(a ,(+ 1 2)) => (A 3)
        let mut vm = crate::runtime::boot();
        let sexp = Sexp::Backquote(Box::new(Sexp::List(vec![
            Sexp::Symbol("A".to_string()),
            Sexp::Comma(Box::new(Sexp::List(vec![
                Sexp::Symbol("+".to_string()),
                Sexp::Int(1),
                Sexp::Int(2),
            ]))),
        ])));
        let v = eval_sexp(&mut vm, &sexp);
        let items = list_to_vec(&mut vm, v).unwrap();
        assert_eq!(items.len(), 2);
        assert!(matches!(items[1], Value::Fixnum(3)));
    }

    #[test]
    fn comma_at_splices_the_evaluated_list() {
        // `(a ,@(list 1 2 3) b) => (A 1 2 3 B)
        let mut vm = crate::runtime::boot();
        let sexp = Sexp::Backquote(Box::new(Sexp::List(vec![
            Sexp::Symbol("A".to_string()),
            Sexp::CommaAt(Box::new(Sexp::List(vec![
                Sexp::Symbol("LIST".to_string()),
                Sexp::Int(1),
                Sexp::Int(2),
                Sexp::Int(3),
            ]))),
            Sexp::Symbol("B".to_string()),
        ])));
        let v = eval_sexp(&mut vm, &sexp);
        let items = list_to_vec(&mut vm, v).unwrap();
        assert_eq!(items.len(), 5);
        assert!(matches!(items[1], Value::Fixnum(1)));
        assert!(matches!(items[3], Value::Fixnum(3)));
    }

    #[test]
    fn stray_comma_outside_backquote_is_an_error() {
        let mut vm = chiba_lisp_core::boot::make_vm();
        let sexp = Sexp::Comma(Box::new(Sexp::Int(1)));
        assert!(sexp_to_value(&mut vm, &sexp).is_err());
    }

    #[test]
    fn comma_at_outside_a_list_is_an_error() {
        let mut vm = chiba_lisp_core::boot::make_vm();
        // `,@1 — ,@ はリストの要素としてしか意味を持たない。
        let sexp = Sexp::Backquote(Box::new(Sexp::CommaAt(Box::new(Sexp::Int(1)))));
        assert!(sexp_to_value(&mut vm, &sexp).is_err());
    }

    #[test]
    fn nested_backquote_is_rejected_rather_than_silently_wrong() {
        let mut vm = chiba_lisp_core::boot::make_vm();
        // ``1 — 深さの区別を未実装のため、黙って誤った展開をするよりエラーにする。
        let sexp = Sexp::Backquote(Box::new(Sexp::Backquote(Box::new(Sexp::Int(1)))));
        assert!(sexp_to_value(&mut vm, &sexp).is_err());
    }
}
