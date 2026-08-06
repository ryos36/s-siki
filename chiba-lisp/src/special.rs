//! 特殊形式の実装（quote / if / progn / setq / function / let / let\* /
//! flet / labels / macrolet / symbol-macrolet / block / return-from /
//! tagbody / go / catch / throw / unwind-protect）。
//!
//! ディスパッチそのものと、`rooted!` が使えない事情による自由関数の形は
//! `chiba_lisp_core::eval` 側にある。ここは `SpecialFn` として
//! `vm.specials` に登録される個々の意味づけだけを持つ。

use chiba_lisp_core::control::{Control, ExitKind, TagId};
use chiba_lisp_core::env::{
    FunctionRef, VarRef, resolve_block, resolve_function, resolve_tag, resolve_var,
};
use chiba_lisp_core::eval::{
    apply, car, cdr, eval, eval_body, eval1, list_to_vec, make_closure, make_macro, signal_error,
    symbol_named,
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
        // symbol-macrolet の名前への setq は、展開先の場所への setf 相当が
        // 必要だが setf の仕組み自体がまだ無いので未対応。
        VarRef::LexicalSymbolMacro(_) => Err(signal_error(vm, "PROGRAM-ERROR", Value::Symbol(sym))),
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
        // flet/labels/macrolet で局所的に束縛された関数を先に見る。
        Value::Symbol(sym) => match resolve_function(&vm.envs, env, sym) {
            FunctionRef::Lexical(f) => Ok(Values::one(f)),
            FunctionRef::Global => match vm.heap.symbol(sym).function {
                Some(f) => Ok(Values::one(f)),
                None => Err(signal_error(vm, "UNDEFINED-FUNCTION", x)),
            },
        },
        Value::Cons(c) => {
            let head = vm.heap.car(c);
            if symbol_named(vm, head, "LAMBDA") {
                let rest = vm.heap.cdr(c);
                let f = make_closure(vm, None, rest, env)?;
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

// ============================================================
// 関数の局所束縛（flet / labels / macrolet / symbol-macrolet）
// ============================================================

/// `flet`/`labels`/`macrolet` の1束縛 `(name (params) . body)` を
/// `(name, params_and_body)` に分解する（`params_and_body` は
/// `make_closure`/`make_macro` にそのまま渡せる形）。
fn parse_function_binding(vm: &mut Vm, b: Value) -> Result<(SymId, Value), Control> {
    let name_v = car(vm, b)?;
    let Value::Symbol(name) = name_v else {
        return Err(signal_error(vm, "PROGRAM-ERROR", b));
    };
    let params_and_body = cdr(vm, b)?;
    Ok((name, params_and_body))
}

pub fn sf_flet(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let bindings_form = car(vm, args)?;
    let body = cdr(vm, args)?;
    let binding_forms = list_to_vec(vm, bindings_form)?;

    // flet の束縛同士は互いに見えない（クロージャの env は外側の env）。
    let mark = vm.roots.mark();
    let result = eval_flet_bindings(vm, &binding_forms, env, make_closure);
    vm.roots.truncate(mark);
    let bindings = result?;

    let new_env = vm.envs.extend_functions(env, bindings);
    eval_body(vm, body, new_env)
}

pub fn sf_macrolet(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let bindings_form = car(vm, args)?;
    let body = cdr(vm, args)?;
    let binding_forms = list_to_vec(vm, bindings_form)?;

    // flet と同じ扱い（互いに見えない）。マクロ関数を作る点だけが違う。
    let mark = vm.roots.mark();
    let result = eval_flet_bindings(vm, &binding_forms, env, make_macro);
    vm.roots.truncate(mark);
    let bindings = result?;

    let new_env = vm.envs.extend_functions(env, bindings);
    eval_body(vm, body, new_env)
}

/// `flet`/`macrolet` 共通の束縛評価。`make` に `make_closure` か
/// `make_macro` を渡す。
fn eval_flet_bindings(
    vm: &mut Vm,
    binding_forms: &[Value],
    env: EnvId,
    make: fn(&mut Vm, Option<SymId>, Value, EnvId) -> Result<Value, Control>,
) -> Result<Vec<(SymId, Value)>, Control> {
    let mut bindings = Vec::with_capacity(binding_forms.len());
    for &b in binding_forms {
        let (name, params_and_body) = parse_function_binding(vm, b)?;
        let f = make(vm, Some(name), params_and_body, env)?;
        vm.roots.push_value(f);
        bindings.push((name, f));
    }
    Ok(bindings)
}

pub fn sf_labels(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let bindings_form = car(vm, args)?;
    let body = cdr(vm, args)?;
    let binding_forms = list_to_vec(vm, bindings_form)?;

    let mut names = Vec::with_capacity(binding_forms.len());
    let mut specs = Vec::with_capacity(binding_forms.len());
    for &b in &binding_forms {
        let (name, params_and_body) = parse_function_binding(vm, b)?;
        names.push(name);
        specs.push(params_and_body);
    }

    // labels は互いに（自分自身も含めて）見えるので、まず名前だけを
    // 予約した env を作り、それをクロージャの closure env にしてから
    // 出来上がった関数値で埋め戻す。
    let placeholders: Vec<(SymId, Value)> = names.iter().map(|&n| (n, Value::NIL)).collect();
    let new_env = vm.envs.extend_functions(env, placeholders);

    let mark = vm.roots.mark();
    vm.roots.push_env(new_env);
    let result = fill_labels_closures(vm, &names, &specs, new_env);
    vm.roots.truncate(mark);
    result?;

    eval_body(vm, body, new_env)
}

fn fill_labels_closures(
    vm: &mut Vm,
    names: &[SymId],
    specs: &[Value],
    new_env: EnvId,
) -> Result<(), Control> {
    for (i, &params_and_body) in specs.iter().enumerate() {
        let f = make_closure(vm, Some(names[i]), params_and_body, new_env)?;
        vm.envs.get_mut(new_env).functions[i].1 = f;
    }
    Ok(())
}

/// `symbol-macrolet` の1束縛 `(name expansion)`。
fn parse_symbol_macro_binding(vm: &mut Vm, b: Value) -> Result<(SymId, Value), Control> {
    let name_v = car(vm, b)?;
    let Value::Symbol(name) = name_v else {
        return Err(signal_error(vm, "PROGRAM-ERROR", b));
    };
    let rest = cdr(vm, b)?;
    let expansion = car(vm, rest)?;
    Ok((name, expansion))
}

pub fn sf_symbol_macrolet(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let bindings_form = car(vm, args)?;
    let body = cdr(vm, args)?;
    let binding_forms = list_to_vec(vm, bindings_form)?;

    let mut bindings = Vec::with_capacity(binding_forms.len());
    for &b in &binding_forms {
        bindings.push(parse_symbol_macro_binding(vm, b)?);
    }

    let new_env = vm.envs.extend_symbol_macros(env, bindings);
    eval_body(vm, body, new_env)
}

// ============================================================
// 多値（multiple-value-call / multiple-value-prog1）
// ============================================================

/// `(multiple-value-call function-form arg-form*)`。`function-form` は
/// 主値だけを関数として使う。各 `arg-form` は多値を評価し、その全部を
/// 連結した1本の引数列にしてから `function-form` に適用する。
pub fn sf_multiple_value_call(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let func_form = car(vm, args)?;
    let rest = cdr(vm, args)?;
    let arg_forms = list_to_vec(vm, rest)?;

    let func = eval1(vm, func_form, env)?;

    let mark = vm.roots.mark();
    vm.roots.push_value(func);
    let result = collect_all_values(vm, &arg_forms, env);
    vm.roots.truncate(mark);
    let all_args = result?;

    apply(vm, func, &all_args)
}

fn collect_all_values(vm: &mut Vm, forms: &[Value], env: EnvId) -> Result<Vec<Value>, Control> {
    let mut out = Vec::new();
    for &form in forms {
        let values = eval(vm, form, env)?;
        for &v in values.as_slice() {
            vm.roots.push_value(v);
            out.push(v);
        }
    }
    Ok(out)
}

/// `(multiple-value-prog1 first-form form*)`。`first-form` の多値を全部
/// 保存しておき、残りの `form` を（値を捨てて）順に評価してから、
/// 保存しておいた `first-form` の多値をそのまま返す。
pub fn sf_multiple_value_prog1(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let first_form = car(vm, args)?;
    let rest = cdr(vm, args)?;

    let first_values = eval(vm, first_form, env)?;

    let mark = vm.roots.mark();
    vm.roots.push_values(first_values.as_slice());
    let rest_result = eval_body(vm, rest, env);
    vm.roots.truncate(mark);
    rest_result?;

    Ok(first_values)
}

// ============================================================
// 制御構造（block / return-from / tagbody / go / catch / throw /
// unwind-protect）
// ============================================================

pub fn sf_block(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let name_v = car(vm, args)?;
    let body = cdr(vm, args)?;
    let Value::Symbol(name) = name_v else {
        return Err(signal_error(vm, "PROGRAM-ERROR", name_v));
    };

    let id = vm.new_block_id();
    let benv = vm.envs.extend_block(env, name, id);
    let depth = vm.push_exit(ExitKind::Block(id));

    let r = eval_body(vm, body, benv);
    vm.exits.truncate(depth);

    match r {
        Err(Control::Return { block, values }) if block == id => Ok(values),
        other => other,
    }
}

pub fn sf_return_from(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let name_v = car(vm, args)?;
    let rest = cdr(vm, args)?;
    let Value::Symbol(name) = name_v else {
        return Err(signal_error(vm, "PROGRAM-ERROR", name_v));
    };

    // (1) レキシカルに block 名が見えるか。
    let Some(id) = resolve_block(&vm.envs, env, name) else {
        return Err(signal_error(vm, "CONTROL-ERROR", name_v));
    };
    // (2) その block の実行が動的にまだ生きているか。クロージャに block を
    //     閉じ込めて block を抜けた後に呼ぶと、環境からは名前が引けても
    //     exits には無い。この場合が control-error になる。
    if !vm.block_is_live(id) {
        return Err(signal_error(vm, "CONTROL-ERROR", name_v));
    }

    let values = if rest.is_nil() {
        Values::one(Value::NIL)
    } else {
        let form = car(vm, rest)?;
        eval(vm, form, env)?
    };
    Err(Control::Return { block: id, values })
}

/// go タグ（tagbody の本体に直接現れるシンボル・整数）かどうか。
fn is_go_tag(v: Value) -> bool {
    v.is_symbol() || matches!(v, Value::Fixnum(_))
}

pub fn sf_tagbody(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let body = list_to_vec(vm, args)?;

    let id = vm.new_tagbody_id();
    let tags: Vec<(Value, TagId)> = body
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, form)| is_go_tag(*form))
        .map(|(i, form)| (form, TagId { body: id, index: i }))
        .collect();
    let tenv = vm.envs.extend_tags(env, tags);
    let depth = vm.push_exit(ExitKind::Tagbody(id));

    let r = run_tagbody(vm, &body, tenv, id);
    vm.exits.truncate(depth);

    r.map(|()| Values::one(Value::NIL))
}

/// go を受けて pc を巻き戻すループ本体。tagbody は常に nil を返すので、
/// 本体の評価結果は捨てる。
fn run_tagbody(
    vm: &mut Vm,
    body: &[Value],
    env: EnvId,
    id: chiba_lisp_core::control::TagbodyId,
) -> Result<(), Control> {
    let mut pc = 0;
    while pc < body.len() {
        let form = body[pc];
        if is_go_tag(form) {
            pc += 1;
            continue;
        }
        match eval(vm, form, env) {
            Ok(_) => pc += 1,
            // 自分宛の go: ラベル位置から再開する。
            Err(Control::Go { tag }) if tag.body == id => pc = tag.index,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

pub fn sf_go(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    // go のタグは評価しない（リテラルのシンボル・整数として使う）。
    let tag_v = car(vm, args)?;
    let Some(tag) = resolve_tag(&vm.envs, env, tag_v) else {
        return Err(signal_error(vm, "CONTROL-ERROR", tag_v));
    };
    if !vm.tagbody_is_live(tag.body) {
        return Err(signal_error(vm, "CONTROL-ERROR", tag_v));
    }
    Err(Control::Go { tag })
}

pub fn sf_catch(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let tag_form = car(vm, args)?;
    let body = cdr(vm, args)?;
    let tag = eval1(vm, tag_form, env)?;

    let depth = vm.push_exit(ExitKind::Catch(tag));
    let r = eval_body(vm, body, env);
    vm.exits.truncate(depth);

    match r {
        Err(Control::Throw { tag: t, values }) if t.is_eq(tag) => Ok(values),
        other => other,
    }
}

pub fn sf_throw(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let tag_form = car(vm, args)?;
    let rest = cdr(vm, args)?;
    let value_form = car(vm, rest)?;

    let tag = eval1(vm, tag_form, env)?;
    // value を評価する間、tag を GC から守る。
    let mark = vm.roots.mark();
    vm.roots.push_value(tag);
    let value = eval1(vm, value_form, env);
    vm.roots.truncate(mark);
    let value = value?;

    if !vm.catch_is_live(tag) {
        return Err(signal_error(vm, "CONTROL-ERROR", tag));
    }
    Err(Control::Throw {
        tag,
        values: Values::one(value),
    })
}

pub fn sf_unwind_protect(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let protected = car(vm, args)?;
    let cleanup = cdr(vm, args)?;

    // 保護部。ここでは ? を使わない（cleanup を必ず走らせるため）。
    let result = eval(vm, protected, env);

    // 保留中の値（result の中の Values/Control のペイロード）は
    // シャドースタックに載っていないので、cleanup（評価・確保を伴う）へ
    // 入る前に根へ登録しておく。
    let mark = vm.roots.mark();
    root_pending(vm, &result);
    let cleanup_r = eval_body(vm, cleanup, env);
    vm.roots.truncate(mark);

    // cleanup 側のエラーや非局所脱出はそのまま外へ伝播し、保護部の結果は
    // 捨てられる（Common Lisp の規定通り）。cleanup が正常終了したときだけ
    // 保護部の結果（正常値でも非局所脱出でも）をそのまま返す。
    cleanup_r?;
    result
}

fn root_pending(vm: &mut Vm, r: &Result<Values, Control>) {
    match r {
        Ok(v) => vm.roots.push_values(v.as_slice()),
        Err(Control::Return { values, .. }) => vm.roots.push_values(values.as_slice()),
        Err(Control::Throw { tag, values }) => {
            vm.roots.push_value(*tag);
            vm.roots.push_values(values.as_slice());
        }
        Err(Control::Signal { condition }) => {
            vm.roots.push_value(*condition);
        }
        Err(Control::Go { .. }) => {}
    }
}

// ============================================================
// progv / locally / the / eval-when / load-time-value
// ============================================================

/// `(progv symbols-form values-form . body)`。`symbols-form`/`values-form`
/// を評価して得たリストで動的束縛を行い、`body` を実行後（正常終了でも
/// 非局所脱出でも）必ず束縛前の値に戻す。symbols の方が多ければ余りは
/// 未束縛に、values の方が多ければ余りは捨てる（ANSI の規定通り）。
pub fn sf_progv(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let symbols_form = car(vm, args)?;
    let rest1 = cdr(vm, args)?;
    let values_form = car(vm, rest1)?;
    let body = cdr(vm, rest1)?;

    let symbols_v = eval1(vm, symbols_form, env)?;
    let mark = vm.roots.mark();
    vm.roots.push_value(symbols_v);
    let values_v = eval1(vm, values_form, env);
    vm.roots.truncate(mark);
    let values_v = values_v?;

    let symbol_forms = list_to_vec(vm, symbols_v)?;
    let mut symbols = Vec::with_capacity(symbol_forms.len());
    for s in symbol_forms {
        let Value::Symbol(sym) = s else {
            return Err(signal_error(vm, "PROGRAM-ERROR", s));
        };
        symbols.push(sym);
    }
    let values = list_to_vec(vm, values_v)?;

    let saved: Vec<Option<Value>> = symbols.iter().map(|&s| vm.heap.symbol(s).value).collect();
    for (i, &sym) in symbols.iter().enumerate() {
        vm.heap.symbol_mut(sym).value = values.get(i).copied();
    }

    let result = eval_body(vm, body, env);

    for (i, &sym) in symbols.iter().enumerate() {
        vm.heap.symbol_mut(sym).value = saved[i];
    }

    result
}

/// `(locally . body)`。宣言（`declare`）はまだ無いので、実質 `progn` と同じ。
pub fn sf_locally(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    eval_body(vm, args, env)
}

/// `(the value-type form)`。型システムが無いので `value-type` は読み捨て、
/// 型検査はしない（`form` をそのまま評価して返すだけ）。
pub fn sf_the(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let rest = cdr(vm, args)?;
    let value_form = car(vm, rest)?;
    eval(vm, value_form, env)
}

/// `:execute`（レガシー記法の `eval` も含む）かどうか。
fn is_execute_situation(vm: &Vm, s: Value) -> bool {
    symbol_named(vm, s, "EXECUTE") || symbol_named(vm, s, "EVAL")
}

/// `(eval-when (situation*) . body)`。コンパイラを持たないので
/// `:compile-toplevel`/`:load-toplevel` に対応する処理系フェーズが無く、
/// `:execute`（または legacy の `eval`）が含まれるときだけ `body` を
/// 実行する。
pub fn sf_eval_when(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let situations_form = car(vm, args)?;
    let body = cdr(vm, args)?;
    let situations = list_to_vec(vm, situations_form)?;

    if situations.iter().any(|&s| is_execute_situation(vm, s)) {
        eval_body(vm, body, env)
    } else {
        Ok(Values::one(Value::NIL))
    }
}

/// `(load-time-value form [read-only-p])`。`form` はソース上のこの出現に
/// つき1度だけ評価する。`args`（`(form [read-only-p])` の cons セル自身）
/// の `ConsId` を、同じ出現かどうかの識別に使う（同じ関数本体が何度も
/// 呼ばれても、辿っている cons セルは同じなので初回の値を使い回せる）。
/// `read-only-p` は最適化のヒントで、意味は変えないので読み捨てる。
pub fn sf_load_time_value(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let Value::Cons(key) = args else {
        return Err(signal_error(vm, "PROGRAM-ERROR", args));
    };
    if let Some(&(_, cached)) = vm.load_time_values.iter().find(|(k, _)| *k == key) {
        return Ok(Values::one(cached));
    }
    let form = car(vm, args)?;
    let value = eval1(vm, form, env)?;
    vm.load_time_values.push((key, value));
    Ok(Values::one(value))
}
