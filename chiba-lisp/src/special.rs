//! 特殊形式の実装（quote / if / progn / setq / function / let / let\*）。
//!
//! ディスパッチそのものと、`rooted!` が使えない事情による自由関数の形は
//! `chiba_lisp_core::eval` 側にある。ここは `SpecialFn` として
//! `vm.specials` に登録される個々の意味づけだけを持つ。

use chiba_lisp_core::control::Control;
use chiba_lisp_core::env::{VarRef, resolve_var};
use chiba_lisp_core::eval::{
    car, cdr, eval, eval_body, eval1, list_to_vec, make_closure, signal_error, symbol_named,
};
use chiba_lisp_core::value::{EnvId, SymId, Value};
use chiba_lisp_core::values::Values;
use chiba_lisp_core::vm::Vm;

pub fn sf_quote(vm: &mut Vm, args: Value, _env: EnvId) -> Result<Values, Control> {
    Ok(Values::one(car(vm, args)?))
}

pub fn sf_if(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let items = list_to_vec(vm, args)?;
    if items.len() < 2 || items.len() > 3 {
        return Err(signal_error(vm, "PROGRAM-ERROR", args));
    }
    let test = eval1(vm, items[0], env)?;
    if test.is_true() {
        eval(vm, items[1], env)
    } else if items.len() == 3 {
        eval(vm, items[2], env)
    } else {
        Ok(Values::one(Value::NIL))
    }
}

pub fn sf_progn(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    eval_body(vm, args, env)
}

pub fn sf_setq(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let items = list_to_vec(vm, args)?;
    if items.len() % 2 != 0 {
        return Err(signal_error(vm, "PROGRAM-ERROR", args));
    }
    let mut result = Value::NIL;
    let mut i = 0;
    while i < items.len() {
        let Value::Symbol(sym) = items[i] else {
            return Err(signal_error(vm, "PROGRAM-ERROR", items[i]));
        };
        let val = eval1(vm, items[i + 1], env)?;
        set_var(vm, env, sym, val)?;
        result = val;
        i += 2;
    }
    Ok(Values::one(result))
}

fn set_var(vm: &mut Vm, env: EnvId, sym: SymId, val: Value) -> Result<(), Control> {
    match resolve_var(&vm.envs, env, sym) {
        VarRef::Lexical(e, i) => {
            vm.envs.get_mut(e).vars[i].value = val;
            Ok(())
        }
        VarRef::Special(s) => {
            if vm.heap.symbol(s).constant {
                return Err(signal_error(vm, "PROGRAM-ERROR", Value::Symbol(s)));
            }
            vm.heap.symbol_mut(s).value = Some(val);
            Ok(())
        }
    }
}

pub fn sf_function(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let x = car(vm, args)?;
    match x {
        Value::Symbol(sym) => match vm.heap.symbol(sym).function {
            Some(f) => Ok(Values::one(f)),
            None => Err(signal_error(vm, "UNDEFINED-FUNCTION", x)),
        },
        Value::Cons(c) => {
            let head = vm.heap.car(c);
            if symbol_named(vm, head, "LAMBDA") {
                let rest = vm.heap.cdr(c);
                let f = make_closure(vm, rest, env)?;
                Ok(Values::one(f))
            } else {
                Err(signal_error(vm, "PROGRAM-ERROR", x))
            }
        }
        _ => Err(signal_error(vm, "PROGRAM-ERROR", x)),
    }
}

/// `let`/`let*` の1束縛。`x` だけなら初期値は nil、`(x init)` なら init を評価する。
fn parse_binding(vm: &mut Vm, b: Value) -> Result<(SymId, Value), Control> {
    match b {
        Value::Symbol(s) => Ok((s, Value::NIL)),
        Value::Cons(_) => {
            let sym_v = car(vm, b)?;
            let Value::Symbol(s) = sym_v else {
                return Err(signal_error(vm, "PROGRAM-ERROR", b));
            };
            let rest = cdr(vm, b)?;
            let init = if rest.is_nil() {
                Value::NIL
            } else {
                car(vm, rest)?
            };
            Ok((s, init))
        }
        _ => Err(signal_error(vm, "PROGRAM-ERROR", b)),
    }
}

pub fn sf_let(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let bindings_form = car(vm, args)?;
    let body = cdr(vm, args)?;
    let binding_forms = list_to_vec(vm, bindings_form)?;

    // 初期値は全て外側の env で評価する（let の並行束縛）。
    let mark = vm.roots.mark();
    let result = eval_let_bindings(vm, &binding_forms, env);
    vm.roots.truncate(mark);
    let bindings = result?;

    let new_env = vm.envs.extend(env, bindings);
    eval_body(vm, body, new_env)
}

fn eval_let_bindings(
    vm: &mut Vm,
    binding_forms: &[Value],
    env: EnvId,
) -> Result<Vec<(SymId, Value)>, Control> {
    let mut bindings = Vec::with_capacity(binding_forms.len());
    for &b in binding_forms {
        let (sym, init) = parse_binding(vm, b)?;
        let val = eval1(vm, init, env)?;
        vm.roots.push_value(val);
        bindings.push((sym, val));
    }
    Ok(bindings)
}

pub fn sf_let_star(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let bindings_form = car(vm, args)?;
    let body = cdr(vm, args)?;
    let binding_forms = list_to_vec(vm, bindings_form)?;

    // let* は直前までの束縛が見える env を1個ずつ継ぎ足しながら評価する。
    let mark = vm.roots.mark();
    let result = eval_let_star_bindings(vm, &binding_forms, env);
    vm.roots.truncate(mark);
    let cur_env = result?;

    eval_body(vm, body, cur_env)
}

fn eval_let_star_bindings(
    vm: &mut Vm,
    binding_forms: &[Value],
    env: EnvId,
) -> Result<EnvId, Control> {
    let mut cur_env = env;
    for &b in binding_forms {
        vm.roots.push_env(cur_env);
        let (sym, init) = parse_binding(vm, b)?;
        let val = eval1(vm, init, cur_env)?;
        vm.roots.push_value(val);
        cur_env = vm.envs.extend(cur_env, vec![(sym, val)]);
    }
    Ok(cur_env)
}
