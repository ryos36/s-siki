//! ANSI ではマクロだが、マクロで書く仕組み（prelude）がまだ無いので、特殊形式と
//! 同じ形（未評価の引数フォームと環境を受け取る `SpecialFn`）で chiba-lisp-core に
//! 注入する演算子: `defun`、`defmacro`、`handler-bind`、`handler-case`。
//!
//! `runtime.rs` が COMMON-LISP のシンボルとして intern・export し、
//! `SpecialTable::set_by_symbol` で登録する。CLHS 3.1.2.1.2.2 Macro Forms は、
//! 処理系はマクロを特殊形式として実装してよいが、それは同じ働きのマクロ定義も
//! 用意する場合に限る、と定めている。そのマクロ定義はまだ用意していない
//! （TODO.md の「prelude 機構」）。

use chiba_lisp_core::control::{Control, ExitKind};
use chiba_lisp_core::eval::{
    car, cdr, eval, eval_body, eval1, list_from_vec, list_to_vec, make_closure, make_macro,
    signal_error,
};
use chiba_lisp_core::package::PackageId;
use chiba_lisp_core::value::{EnvId, SymId, Value};
use chiba_lisp_core::values::Values;
use chiba_lisp_core::vm::Vm;

/// `(defun name (params) . body)`。名前をシンボルの関数セルに書き込んで、
/// その名前のシンボル自身を返す（CLHS の Macro DEFUN の項は、構文を
/// `(defun function-name lambda-list ...) => function-name` とし、定義した
/// 関数の名前を返すと定めている）。
pub fn defun(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let name_v = car(vm, args)?;
    let rest = cdr(vm, args)?;
    let Value::Symbol(name) = name_v else {
        return Err(signal_error(vm, "PROGRAM-ERROR", name_v));
    };
    let f = make_closure(vm, Some(name), rest, env)?;
    vm.heap.symbol_mut(name).function = Some(f);
    Ok(Values::one(name_v))
}

/// `(defmacro name (params) . body)`。`is_macro` を立てておくことで、`eval_cons` がこのシンボルの呼び出しを
/// 「引数を評価せず展開結果を評価し直す」経路に回すようになる。
pub fn defmacro(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let name_v = car(vm, args)?;
    let rest = cdr(vm, args)?;
    let Value::Symbol(name) = name_v else {
        return Err(signal_error(vm, "PROGRAM-ERROR", name_v));
    };
    let f = make_macro(vm, Some(name), rest, env)?;
    let cell = vm.heap.symbol_mut(name);
    cell.function = Some(f);
    cell.is_macro = true;
    Ok(Values::one(name_v))
}

/// `(handler-bind ((type handler-form)*) . body)`。`type` は評価しない（型指定子はリテラルの
/// シンボル）。`handler-form` は評価して関数値にする（`#'foo` や
/// `(lambda (c) ...)` 等）。
pub fn handler_bind(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let bindings_form = car(vm, args)?;
    let body = cdr(vm, args)?;
    let binding_forms = list_to_vec(vm, bindings_form)?;

    let mark = vm.roots.mark();
    let result = eval_handler_bindings(vm, &binding_forms, env);
    vm.roots.truncate(mark);
    let handlers = result?;

    vm.handlers.push(handlers);
    let body_result = eval_body(vm, body, env);
    vm.handlers.pop();
    body_result
}

fn eval_handler_bindings(
    vm: &mut Vm,
    binding_forms: &[Value],
    env: EnvId,
) -> Result<Vec<(Value, Value)>, Control> {
    let mut handlers = Vec::with_capacity(binding_forms.len());
    for &b in binding_forms {
        let type_designator = car(vm, b)?;
        let rest = cdr(vm, b)?;
        let handler_form = car(vm, rest)?;
        let handler_fn = eval1(vm, handler_form, env)?;
        vm.roots.push_value(type_designator);
        vm.roots.push_value(handler_fn);
        handlers.push((type_designator, handler_fn));
    }
    Ok(handlers)
}

/// `(handler-case protected-form (type (var) . body)*)`。
/// handler-bind と block/return-from の合成として組み立てる（多くの Common Lisp
/// 処理系が handler-case を実際にこの形で handler-bind の上に定義している）。
/// 節ごとに `(var) (return-from <block> (progn . body))` というクロージャを
/// 作って vm.handlers に積み、一致したハンドラの中の return-from が
/// ここで確立した block まで非局所脱出して節の結果を返す。
pub fn handler_case(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let protected = car(vm, args)?;
    let clauses_form = cdr(vm, args)?;
    let clause_forms = list_to_vec(vm, clauses_form)?;

    let block_sym = vm.gensym("HANDLER-CASE-BLOCK-");
    let block_id = vm.new_block_id();
    let benv = vm.envs.extend_block(env, block_sym, block_id);

    let mark = vm.roots.mark();
    vm.roots.push_env(benv);
    let result = build_handler_case_handlers(vm, &clause_forms, block_sym, benv);
    vm.roots.truncate(mark);
    let handlers = result?;

    vm.handlers.push(handlers);
    let depth = vm.push_exit(ExitKind::Block(block_id));
    let body_result = eval(vm, protected, benv);
    vm.exits.truncate(depth);
    vm.handlers.pop();

    match body_result {
        Err(Control::Return { block, values }) if block == block_id => Ok(values),
        other => other,
    }
}

fn build_handler_case_handlers(
    vm: &mut Vm,
    clause_forms: &[Value],
    block_sym: SymId,
    benv: EnvId,
) -> Result<Vec<(Value, Value)>, Control> {
    let return_from_sym = vm.intern_str("RETURN-FROM", PackageId::COMMON_LISP);
    let progn_sym = vm.intern_str("PROGN", PackageId::COMMON_LISP);

    let mut handlers = Vec::with_capacity(clause_forms.len());
    for &clause in clause_forms {
        let type_designator = car(vm, clause)?;
        let rest = cdr(vm, clause)?;
        let params_form = car(vm, rest)?;
        let clause_body = cdr(vm, rest)?;

        let progn_form = vm.cons(Value::Symbol(progn_sym), clause_body);
        vm.roots.push_value(progn_form);
        let return_form = list_from_vec(
            vm,
            &[
                Value::Symbol(return_from_sym),
                Value::Symbol(block_sym),
                progn_form,
            ],
        );
        vm.roots.push_value(return_form);
        let handler_body = vm.cons(return_form, Value::NIL);
        vm.roots.push_value(handler_body);
        let handler_params_and_body = vm.cons(params_form, handler_body);
        vm.roots.push_value(handler_params_and_body);
        let handler_fn = make_closure(vm, None, handler_params_and_body, benv)?;
        vm.roots.push_value(type_designator);
        vm.roots.push_value(handler_fn);

        handlers.push((type_designator, handler_fn));
    }
    Ok(handlers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chiba_lisp_core::object::Object;

    #[test]
    fn defun_defines_function_and_returns_its_name() {
        // (defun identity-fn (x) x) を手組みして評価する。
        let mut vm = crate::runtime::boot();
        let defun_sym = vm.intern_str("DEFUN", PackageId::COMMON_LISP);
        let name = vm.intern_str("IDENTITY-FN", PackageId::COMMON_LISP);
        let x = vm.make_symbol(&['X']);
        let params = list_from_vec(&mut vm, &[Value::Symbol(x)]);
        let defun_form = list_from_vec(
            &mut vm,
            &[
                Value::Symbol(defun_sym),
                Value::Symbol(name),
                params,
                Value::Symbol(x),
            ],
        );

        let env = vm.global_env;
        let r = eval(&mut vm, defun_form, env).unwrap();
        assert!(
            matches!(r.primary(), Value::Symbol(s) if s == name),
            "defun は名前のシンボル自身を返すはず"
        );

        // 定義した関数を名前で呼べること。
        let call_form = list_from_vec(&mut vm, &[Value::Symbol(name), Value::Fixnum(9)]);
        let r2 = eval(&mut vm, call_form, env).unwrap();
        assert!(matches!(r2.primary(), Value::Fixnum(9)));

        // Function::name に記録されていること（デバッグ表示用）。
        let f = vm.heap.symbol(name).function.unwrap();
        let Value::Object(oid) = f else {
            panic!("Function のはず")
        };
        let Object::Function(func) = vm.heap.object(oid) else {
            panic!("Function のはず")
        };
        assert_eq!(func.name, Some(name));
    }

    #[test]
    fn defmacro_sets_is_macro_and_does_not_evaluate_arguments() {
        // (defmacro ignore-arg (x) 99) を手組みする。本体は x を一切使わず
        // 定数 99 を返すだけ。もし引数が普通の関数のように先に評価されて
        // いたら、値セルを持たない UNDEFINED を渡した時点でエラーになる。
        let mut vm = crate::runtime::boot();
        let defmacro_sym = vm.intern_str("DEFMACRO", PackageId::COMMON_LISP);
        let name = vm.intern_str("IGNORE-ARG", PackageId::COMMON_LISP);
        let x = vm.make_symbol(&['X']);
        let undefined = vm.intern_str("UNDEFINED", PackageId::COMMON_LISP);

        let params = list_from_vec(&mut vm, &[Value::Symbol(x)]);
        let defmacro_form = list_from_vec(
            &mut vm,
            &[
                Value::Symbol(defmacro_sym),
                Value::Symbol(name),
                params,
                Value::Fixnum(99),
            ],
        );
        let env = vm.global_env;
        eval(&mut vm, defmacro_form, env).unwrap();

        assert!(
            vm.heap.symbol(name).is_macro,
            "defmacro は is_macro を立てるはず"
        );

        let call_form = list_from_vec(&mut vm, &[Value::Symbol(name), Value::Symbol(undefined)]);
        let r = eval(&mut vm, call_form, env).unwrap();
        assert!(
            matches!(r.primary(), Value::Fixnum(99)),
            "未束縛の引数がエラーにならず、本体の定数がそのまま返るはず"
        );
    }
}
