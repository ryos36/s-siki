//! 評価器つきの `Vm` を組み立てる。
//!
//! `chiba_lisp_core::boot::make_vm` が作る素の `Vm`（値・ヒープ・GC・
//! シンボル・パッケージ・25個の特殊形式シンボルまで）に、特殊形式の実体
//! （`vm.specials`）と組み込み関数（各シンボルの関数セル）を配線する。

use chiba_lisp_core::function::{BuiltinFn, Code, Function, FunctionKind, LambdaList};
use chiba_lisp_core::object::Object;
use chiba_lisp_core::package::{self, PackageId};
use chiba_lisp_core::special_op::SpecialOp;
use chiba_lisp_core::vm::Vm;

use crate::{builtins, numeric, special};

pub fn boot() -> Vm {
    let mut vm = chiba_lisp_core::boot::make_vm();

    vm.specials.set(SpecialOp::Quote, special::sf_quote);
    vm.specials.set(SpecialOp::If, special::sf_if);
    vm.specials.set(SpecialOp::Progn, special::sf_progn);
    vm.specials.set(SpecialOp::Setq, special::sf_setq);
    vm.specials.set(SpecialOp::Function, special::sf_function);
    vm.specials.set(SpecialOp::Let, special::sf_let);
    vm.specials.set(SpecialOp::LetStar, special::sf_let_star);
    vm.specials.set(SpecialOp::Flet, special::sf_flet);
    vm.specials.set(SpecialOp::Labels, special::sf_labels);
    vm.specials.set(SpecialOp::Macrolet, special::sf_macrolet);
    vm.specials
        .set(SpecialOp::SymbolMacrolet, special::sf_symbol_macrolet);
    vm.specials.set(
        SpecialOp::MultipleValueCall,
        special::sf_multiple_value_call,
    );
    vm.specials.set(
        SpecialOp::MultipleValueProg1,
        special::sf_multiple_value_prog1,
    );
    vm.specials.set(SpecialOp::Block, special::sf_block);
    vm.specials
        .set(SpecialOp::ReturnFrom, special::sf_return_from);
    vm.specials.set(SpecialOp::Tagbody, special::sf_tagbody);
    vm.specials.set(SpecialOp::Go, special::sf_go);
    vm.specials.set(SpecialOp::Catch, special::sf_catch);
    vm.specials.set(SpecialOp::Throw, special::sf_throw);
    vm.specials
        .set(SpecialOp::UnwindProtect, special::sf_unwind_protect);

    install_builtin(&mut vm, "+", numeric::add);
    install_builtin(&mut vm, "-", numeric::sub);
    install_builtin(&mut vm, "*", numeric::mul);
    install_builtin(&mut vm, "/", numeric::div);
    install_builtin(&mut vm, "<", numeric::lt);
    install_builtin(&mut vm, ">", numeric::gt);
    install_builtin(&mut vm, "<=", numeric::le);
    install_builtin(&mut vm, ">=", numeric::ge);
    install_builtin(&mut vm, "=", numeric::num_eq);

    install_builtin(&mut vm, "CAR", builtins::car_fn);
    install_builtin(&mut vm, "CDR", builtins::cdr_fn);
    install_builtin(&mut vm, "CONS", builtins::cons_fn);
    install_builtin(&mut vm, "LIST", builtins::list_fn);
    install_builtin(&mut vm, "APPEND", builtins::append_fn);
    install_builtin(&mut vm, "VALUES", builtins::values_fn);
    install_builtin(&mut vm, "EQ", builtins::eq_fn);
    install_builtin(&mut vm, "NOT", builtins::not_fn);
    install_builtin(&mut vm, "NULL", builtins::null_fn);
    install_builtin(&mut vm, "ATOM", builtins::atom_fn);
    install_builtin(&mut vm, "CONSP", builtins::consp_fn);
    install_builtin(&mut vm, "SYMBOLP", builtins::symbolp_fn);
    install_builtin(&mut vm, "FUNCALL", builtins::funcall_fn);

    vm
}

/// 組み込み関数を COMMON-LISP にインターンし、export した上で関数セルに載せる。
/// export しないと COMMON-LISP-USER（`use` している側）から見えない。
fn install_builtin(vm: &mut Vm, name: &str, f: BuiltinFn) {
    let chars: Vec<char> = name.chars().collect();
    let sym = vm.intern_str(name, PackageId::COMMON_LISP);
    package::export(&mut vm.packages, PackageId::COMMON_LISP, sym, &chars);

    let func = Function {
        name: Some(sym),
        kind: FunctionKind::Function,
        params: LambdaList::default(),
        code: Code::Native(f),
        env: vm.global_env,
    };
    let fval = vm.alloc_object(Object::Function(func));
    vm.heap.symbol_mut(sym).function = Some(fval);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chiba_lisp_core::value::Value;

    #[test]
    fn builtins_are_visible_from_cl_user() {
        let vm = boot();
        let (found, status) = vm.find_symbol(&['+'], PackageId::CL_USER);
        assert!(found.is_some(), "+ が CL-USER から見えるはず");
        assert_eq!(status, chiba_lisp_core::package::InternStatus::Inherited);
        assert!(vm.heap.symbol(found.unwrap()).function.is_some());
    }

    /// `boot()` が実体を配線している特殊形式（現状 20 個）。
    /// 残り（progv/locally/the/load-time-value/eval-when）は TODO.md の
    /// 未着手項目で、書くと PROGRAM-ERROR がシグナルされる
    /// （unregistered_special_form_signals_a_program_error 参照）。
    #[test]
    fn currently_wired_specials_are_registered() {
        let vm = boot();
        for op in [
            SpecialOp::Quote,
            SpecialOp::If,
            SpecialOp::Progn,
            SpecialOp::Setq,
            SpecialOp::Function,
            SpecialOp::Let,
            SpecialOp::LetStar,
            SpecialOp::Flet,
            SpecialOp::Labels,
            SpecialOp::Macrolet,
            SpecialOp::SymbolMacrolet,
            SpecialOp::MultipleValueCall,
            SpecialOp::MultipleValueProg1,
            SpecialOp::Block,
            SpecialOp::ReturnFrom,
            SpecialOp::Tagbody,
            SpecialOp::Go,
            SpecialOp::Catch,
            SpecialOp::Throw,
            SpecialOp::UnwindProtect,
        ] {
            assert!(
                vm.specials.get(op).is_some(),
                "{} が登録されていない",
                op.name()
            );
        }
    }

    #[test]
    fn unregistered_special_form_signals_a_program_error() {
        // progv はまだ実体を登録していない。symbol の special_op は
        // boot::make_vm 側で立っているので、評価器が panic せず
        // PROGRAM-ERROR をシグナルすることを確かめる。
        let mut vm = boot();
        let sym = vm.intern_str("PROGV", PackageId::COMMON_LISP);
        let form = chiba_lisp_core::eval::list_from_vec(&mut vm, &[Value::Symbol(sym)]);
        let env = vm.global_env;
        let err = chiba_lisp_core::eval::eval(&mut vm, form, env).unwrap_err();
        assert!(matches!(
            err,
            chiba_lisp_core::control::Control::Signal { .. }
        ));
    }

    #[test]
    fn plus_builtin_actually_adds() {
        let mut vm = boot();
        let (sym, _) = vm.find_symbol(&['+'], PackageId::CL_USER);
        let sym = sym.unwrap();
        let f = vm.heap.symbol(sym).function.unwrap();
        let r = chiba_lisp_core::eval::apply(&mut vm, f, &[Value::Fixnum(1), Value::Fixnum(2)])
            .unwrap();
        assert!(matches!(r.primary(), Value::Fixnum(3)));
    }
}
