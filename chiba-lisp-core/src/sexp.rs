//! chiba-s-siki の `Sexp`（外部表現）と、評価器の `Value`（内部形式）の相互変換。
//!
//! 内部形式を定義している crate が外部表現との対応を持つ、という方針
//! （docs/design/sexp-value-interface.md）による。
//!
//! - `Sexp` から `Value`: シンボルの intern、パッケージ修飾の解決、cons と
//!   文字列の確保を行う。逆引用符の展開は言語の側（chiba-lisp）が持つので、
//!   展開する関数を呼び出し側から受け取る（[`sexp_to_value_with`]）。
//! - `Value` から `Sexp`: 今はアトムだけ。cons は共有構造の扱いが決まって
//!   いないのでエラーにする（`Sexp` は木なので共有を表せない。TODO.md を参照）。
//!   関数オブジェクトのような読み戻せない値もエラーにする。
//!
//! `*package*`（現在のパッケージ）はまだ無いので、無印のシンボルの intern 先と、
//! `Value` から `Sexp` にするときにシンボルを修飾するかどうかの基準は、
//! どちらも `COMMON-LISP-USER` に固定している。`*package*` を入れるときに見直す。

use chiba_s_siki::ast::Sexp;

use crate::object::{LispString, Object};
use crate::package::PackageId;
use crate::value::Value;
use crate::vm::Vm;

/// 逆引用符 `` `x `` の中身を、評価すると元の構造を組み立てるコードに展開する関数。
pub type BackquoteExpander<'a> = &'a dyn Fn(&Sexp) -> Result<Sexp, String>;

/// `Sexp` を `Value` に変換する。逆引用符を含む場合はエラーになる。
pub fn sexp_to_value(vm: &mut Vm, sexp: &Sexp) -> Result<Value, String> {
    convert(vm, sexp, None)
}

/// `Sexp` を `Value` に変換する。逆引用符に出会ったら `expand` で展開し、
/// 展開結果をもう一度この変換に通す（展開結果の中の `,` の位置にある
/// 逆引用符も、そこで展開される）。
pub fn sexp_to_value_with(
    vm: &mut Vm,
    sexp: &Sexp,
    expand: BackquoteExpander,
) -> Result<Value, String> {
    convert(vm, sexp, Some(expand))
}

fn convert(vm: &mut Vm, sexp: &Sexp, expand: Option<BackquoteExpander>) -> Result<Value, String> {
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
            // 末尾から cons していく。途中の Value は、次の cons の安全点（GC）
            // から守るためその場で根に積む。
            let mark = vm.roots.mark();
            let mut result = Value::NIL;
            for item in items.iter().rev() {
                let v = match convert(vm, item, expand) {
                    Ok(v) => v,
                    Err(e) => {
                        vm.roots.truncate(mark);
                        return Err(e);
                    }
                };
                vm.roots.push_value(v);
                result = vm.cons(v, result);
                vm.roots.push_value(result);
            }
            vm.roots.truncate(mark);
            Ok(result)
        }
        Sexp::Dotted(items, tail) => {
            let mark = vm.roots.mark();
            let mut result = convert(vm, tail, expand)?;
            vm.roots.push_value(result);
            for item in items.iter().rev() {
                let v = match convert(vm, item, expand) {
                    Ok(v) => v,
                    Err(e) => {
                        vm.roots.truncate(mark);
                        return Err(e);
                    }
                };
                vm.roots.push_value(v);
                result = vm.cons(v, result);
                vm.roots.push_value(result);
            }
            vm.roots.truncate(mark);
            Ok(result)
        }
        Sexp::Backquote(inner) => match expand {
            Some(f) => {
                let code = f(inner)?;
                convert(vm, &code, expand)
            }
            None => Err("逆引用符を展開する関数が渡されていない".to_string()),
        },
        Sexp::Comma(_) | Sexp::CommaAt(_) => {
            Err("`,`/`,@` はバッククォートの外では使えない".to_string())
        }
        other => Err(format!("この構文はまだ評価器に対応していない: {other:?}")),
    }
}

/// `Value` を `Sexp` に変換する。今はアトムだけを扱う。
///
/// シンボルは、`COMMON-LISP-USER` から見た形にする（Common Lisp の印字が
/// 現在のパッケージから見た形になるのと同じ）。そのため、パッケージ修飾を
/// 書いて読んだシンボルでも、`COMMON-LISP-USER` から見えるなら修飾は付かない。
///
/// - ホームパッケージが無い: `Uninterned`
/// - `KEYWORD`: `Keyword`
/// - `COMMON-LISP-USER` から見える（そこで探して同じシンボルが見つかる）: `Symbol`
/// - それ以外: `Qualified`（ホームパッケージで export されていなければ `internal`）
///
/// cons、関数オブジェクト、`Marker` はエラーにする。
pub fn value_to_sexp(vm: &Vm, v: Value) -> Result<Sexp, String> {
    match v {
        Value::Symbol(s) => {
            if v.is_nil() {
                return Ok(Sexp::Nil);
            }
            let cell = vm.heap.symbol(s);
            let name: String = cell.name.iter().collect();
            let Some(home) = cell.package else {
                return Ok(Sexp::Uninterned(name));
            };
            if home == PackageId::KEYWORD {
                return Ok(Sexp::Keyword(name));
            }
            if vm.find_symbol(&cell.name, PackageId::CL_USER).0 == Some(s) {
                return Ok(Sexp::Symbol(name));
            }
            let pkg = vm.packages.get(home);
            Ok(Sexp::Qualified {
                package: pkg.name.iter().collect(),
                name,
                internal: !pkg.external.contains_key(&cell.name),
            })
        }
        Value::Fixnum(n) => Ok(Sexp::Int(n)),
        Value::Float(f) => Ok(Sexp::Float(f)),
        Value::Char(c) => Ok(Sexp::Char(c)),
        Value::Object(oid) => match vm.heap.object(oid) {
            Object::Str(s) => Ok(Sexp::Str(s.chars.iter().collect())),
            Object::Function(_) => Err("関数オブジェクトは S式にできない".to_string()),
        },
        Value::Cons(_) => Err("cons の S式への変換は未対応（共有構造の扱いが未決）".to_string()),
        Value::Marker(_) => Err("内部の目印（Marker）は S式にできない".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::list_to_vec;

    fn vm() -> Vm {
        crate::boot::make_vm()
    }

    fn sym(s: &str) -> Sexp {
        Sexp::Symbol(s.to_string())
    }

    // ---- Sexp から Value ----

    #[test]
    fn symbols_are_interned_into_cl_user() {
        let mut vm = vm();
        let v = sexp_to_value(&mut vm, &sym("FOO")).unwrap();
        let Value::Symbol(s) = v else {
            panic!("Symbol のはず")
        };
        assert_eq!(vm.heap.symbol(s).package, Some(PackageId::CL_USER));
    }

    #[test]
    fn keywords_are_self_evaluating() {
        let mut vm = vm();
        let v = sexp_to_value(&mut vm, &Sexp::Keyword("KW".to_string())).unwrap();
        let Value::Symbol(s) = v else {
            panic!("Symbol のはず")
        };
        assert!(vm.heap.symbol(s).constant);
    }

    #[test]
    fn lists_convert_to_cons_chains() {
        let mut vm = vm();
        let sexp = Sexp::List(vec![Sexp::Int(1), Sexp::Int(2), Sexp::Int(3)]);
        let v = sexp_to_value(&mut vm, &sexp).unwrap();
        let items = list_to_vec(&mut vm, v).unwrap();
        assert_eq!(items.len(), 3);
        assert!(matches!(items[0], Value::Fixnum(1)));
        assert!(matches!(items[2], Value::Fixnum(3)));
    }

    #[test]
    fn unsupported_syntax_is_a_clear_error() {
        let mut vm = vm();
        let sexp = Sexp::Vector(vec![Sexp::Int(1)]);
        assert!(sexp_to_value(&mut vm, &sexp).is_err());
    }

    #[test]
    fn backquote_without_expander_is_an_error() {
        let mut vm = vm();
        let sexp = Sexp::Backquote(Box::new(sym("A")));
        assert!(sexp_to_value(&mut vm, &sexp).is_err());
    }

    #[test]
    fn stray_comma_is_an_error() {
        let mut vm = vm();
        let sexp = Sexp::Comma(Box::new(Sexp::Int(1)));
        assert!(sexp_to_value(&mut vm, &sexp).is_err());
    }

    #[test]
    fn expander_result_is_converted_again() {
        // 展開関数の結果がもう一度変換に通ることを、`x を (QUOTE X) に
        // 置き換える最小の展開関数で確かめる。
        let mut vm = vm();
        let expand = |inner: &Sexp| -> Result<Sexp, String> {
            Ok(Sexp::List(vec![sym("QUOTE"), inner.clone()]))
        };
        let sexp = Sexp::Backquote(Box::new(sym("X")));
        let v = sexp_to_value_with(&mut vm, &sexp, &expand).unwrap();
        let items = list_to_vec(&mut vm, v).unwrap();
        assert_eq!(items.len(), 2);
    }

    // ---- Value から Sexp ----

    #[test]
    fn numbers_chars_and_nil() {
        let vm = vm();
        assert_eq!(
            value_to_sexp(&vm, Value::Fixnum(42)).unwrap(),
            Sexp::Int(42)
        );
        assert_eq!(
            value_to_sexp(&vm, Value::Float(1.5)).unwrap(),
            Sexp::Float(1.5)
        );
        assert_eq!(
            value_to_sexp(&vm, Value::Char(' ')).unwrap(),
            Sexp::Char(' ')
        );
        assert_eq!(value_to_sexp(&vm, Value::NIL).unwrap(), Sexp::Nil);
    }

    #[test]
    fn strings() {
        let mut vm = vm();
        let v = sexp_to_value(&mut vm, &Sexp::Str("a\nb".to_string())).unwrap();
        assert_eq!(
            value_to_sexp(&vm, v).unwrap(),
            Sexp::Str("a\nb".to_string())
        );
    }

    #[test]
    fn uninterned_symbol() {
        let mut vm = vm();
        let s = vm.make_symbol(&['G']);
        assert_eq!(
            value_to_sexp(&vm, Value::Symbol(s)).unwrap(),
            Sexp::Uninterned("G".to_string())
        );
    }

    #[test]
    fn keyword_symbol() {
        let mut vm = vm();
        let s = vm.intern_str("FOO", PackageId::KEYWORD);
        assert_eq!(
            value_to_sexp(&vm, Value::Symbol(s)).unwrap(),
            Sexp::Keyword("FOO".to_string())
        );
    }

    #[test]
    fn cl_user_own_symbol_is_unqualified() {
        let mut vm = vm();
        let s = vm.intern_str("FOO", PackageId::CL_USER);
        assert_eq!(value_to_sexp(&vm, Value::Symbol(s)).unwrap(), sym("FOO"));
    }

    #[test]
    fn inherited_cl_symbol_is_unqualified() {
        // QUOTE は COMMON-LISP が export していて、COMMON-LISP-USER が継承する。
        let mut vm = vm();
        let s = vm.intern_str("QUOTE", PackageId::COMMON_LISP);
        assert_eq!(value_to_sexp(&vm, Value::Symbol(s)).unwrap(), sym("QUOTE"));
    }

    #[test]
    fn cl_internal_symbol_is_qualified_internal() {
        let mut vm = vm();
        let s = vm.intern_str("NOT-EXPORTED-XYZ", PackageId::COMMON_LISP);
        assert_eq!(
            value_to_sexp(&vm, Value::Symbol(s)).unwrap(),
            Sexp::Qualified {
                package: "COMMON-LISP".to_string(),
                name: "NOT-EXPORTED-XYZ".to_string(),
                internal: true,
            }
        );
    }

    #[test]
    fn external_symbol_of_unused_package_is_qualified_external() {
        let mut vm = vm();
        let name: Vec<char> = "OTHER".chars().collect();
        let pkg = vm.packages.make_package(&name, &[], &[]).unwrap();
        let s = vm.intern_str("BAR", pkg);
        crate::package::export(&mut vm.packages, pkg, s, &['B', 'A', 'R']);
        assert_eq!(
            value_to_sexp(&vm, Value::Symbol(s)).unwrap(),
            Sexp::Qualified {
                package: "OTHER".to_string(),
                name: "BAR".to_string(),
                internal: false,
            }
        );
    }

    #[test]
    fn cons_function_and_marker_are_errors() {
        let mut vm = vm();
        let c = vm.cons(Value::Fixnum(1), Value::NIL);
        assert!(value_to_sexp(&vm, c).is_err());
        let s = vm.intern_str("FOO", PackageId::CL_USER);
        let env = vm.global_env;
        let f = crate::eval::make_closure(&mut vm, Some(s), Value::NIL, env).unwrap();
        assert!(value_to_sexp(&vm, f).is_err());
        let m = Value::Marker(crate::value::Marker::Unbound);
        assert!(value_to_sexp(&vm, m).is_err());
    }

    #[test]
    fn unqualified_atoms_round_trip() {
        // パッケージ修飾の無いアトムは、read → Value → Sexp で元に戻る。
        for src in [
            "42",
            "1.5",
            "#\\a",
            "#\\Space",
            "\"a\\\"b\"",
            "nil",
            "foo",
            ":kw",
            "#:g",
        ] {
            let mut vm = vm();
            let sexp = chiba_s_siki::read(src).unwrap();
            let v = sexp_to_value(&mut vm, &sexp).unwrap();
            assert_eq!(value_to_sexp(&vm, v).unwrap(), sexp, "入力: {src}");
        }
    }

    #[test]
    fn qualified_atoms_are_shown_relative_to_cl_user() {
        // 修飾を書いて読んだシンボルでも、COMMON-LISP-USER から見えるなら
        // 修飾は付かない（印字は現在のパッケージから見た形になる）。
        let mut vm = vm();
        let sexp = chiba_s_siki::read("common-lisp::quote").unwrap();
        let v = sexp_to_value(&mut vm, &sexp).unwrap();
        assert_eq!(value_to_sexp(&vm, v).unwrap(), sym("QUOTE"));
    }
}
