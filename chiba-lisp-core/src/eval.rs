//! 評価器の骨格。
//!
//! `rooted!` マクロは `$vm:ident` を捕捉するため `self` には使えない
//! （`self` は macro_rules の `ident` フラグメントにできない）。そのため
//! ここに置く関数は全て `fn f(vm: &mut Vm, ...)` の自由関数の形にしている。
//! 特殊形式の実体（quote / if / progn / setq / function / let / let\*）は
//! chiba-lisp 側が `SpecialFn` として `vm.specials` に登録する。ここにあるのは
//! ディスパッチそのものと、特殊形式の実装が共通して使う下請け関数。

use crate::control::Control;
use crate::function::{Code, Function, FunctionKind, LambdaList};
use crate::object::Object;
use crate::package::PackageId;
use crate::value::{ConsId, EnvId, SymId, Value};
use crate::values::Values;
use crate::vm::Vm;

/// フォームを1個評価して多値を返す。ここが安全点その2（`SafePoint::EvalStep`）。
/// `form`・`env` を自分の呼び出しの間だけ根に登録するので、呼び出し側が
/// 個別に `rooted!` する必要はない。
pub fn eval(vm: &mut Vm, form: Value, env: EnvId) -> Result<Values, Control> {
    vm.safepoint(crate::gc::SafePoint::EvalStep);

    vm.depth += 1;
    if vm.depth > vm.max_depth {
        vm.depth -= 1;
        return Err(signal_error(vm, "CONTROL-ERROR", form));
    }

    let mark = vm.roots.mark();
    vm.roots.push_value(form);
    vm.roots.push_env(env);
    let result = eval_inner(vm, form, env);
    vm.roots.truncate(mark);

    vm.depth -= 1;
    result
}

/// 主値だけが要るとき。
pub fn eval1(vm: &mut Vm, form: Value, env: EnvId) -> Result<Value, Control> {
    Ok(eval(vm, form, env)?.primary())
}

/// 暗黙の progn。最後のフォームの多値を返す。空なら 0 値ではなく nil 1 値。
pub fn eval_body(vm: &mut Vm, forms: Value, env: EnvId) -> Result<Values, Control> {
    let items = list_to_vec(vm, forms)?;
    let mut result = Values::one(Value::NIL);
    for form in items {
        result = eval(vm, form, env)?;
    }
    Ok(result)
}

fn eval_inner(vm: &mut Vm, form: Value, env: EnvId) -> Result<Values, Control> {
    match form {
        Value::Fixnum(_) | Value::Float(_) | Value::Char(_) | Value::Object(_) => {
            Ok(Values::one(form))
        }
        Value::Marker(_) => Err(signal_error(vm, "PROGRAM-ERROR", form)),
        Value::Symbol(s) => eval_symbol(vm, s, env),
        Value::Cons(c) => eval_cons(vm, c, env),
    }
}

fn eval_symbol(vm: &mut Vm, s: SymId, env: EnvId) -> Result<Values, Control> {
    if vm.heap.symbol(s).constant {
        // nil / t / keyword は自分自身。
        return Ok(Values::one(Value::Symbol(s)));
    }
    match crate::env::resolve_var(&vm.envs, env, s) {
        crate::env::VarRef::Lexical(e, i) => Ok(Values::one(vm.envs.get(e).vars[i].value)),
        crate::env::VarRef::Special(sym) => match vm.heap.symbol(sym).value {
            Some(v) => Ok(Values::one(v)),
            None => Err(signal_error(vm, "UNBOUND-VARIABLE", Value::Symbol(sym))),
        },
    }
}

fn eval_cons(vm: &mut Vm, c: ConsId, env: EnvId) -> Result<Values, Control> {
    let op = vm.heap.car(c);
    let arg_forms = vm.heap.cdr(c);

    if let Value::Symbol(sym) = op {
        if let Some(sop) = vm.heap.symbol(sym).special_op {
            // chiba-lisp 側がまだ実体を vm.specials に登録していない特殊形式
            // （flet/labels 等、第5段階以降で足す分）は、コード側の不具合
            // ではなくユーザの入力として扱い、PROGRAM-ERROR をシグナルする。
            let Some(f) = vm.specials.get(sop) else {
                return Err(signal_error(vm, "PROGRAM-ERROR", op));
            };
            return f(vm, arg_forms, env);
        }
        // DEFUN・DEFMACRO も LAMBDA と同じ理由（マクロを定義するマクロ機構
        // 自体、まだ無い）でここに暫定的に直書きしてある。詳細は
        // defun_bootstrap/defmacro_bootstrap のコメントを参照。
        if symbol_named(vm, op, "DEFUN") {
            return defun_bootstrap(vm, arg_forms, env);
        }
        if symbol_named(vm, op, "DEFMACRO") {
            return defmacro_bootstrap(vm, arg_forms, env);
        }
        let is_macro = vm.heap.symbol(sym).is_macro;
        let function = match vm.heap.symbol(sym).function {
            Some(f) => f,
            None => return Err(signal_error(vm, "UNDEFINED-FUNCTION", op)),
        };
        if is_macro {
            // マクロは引数を評価しない。マクロ関数に「コードとしての形」の
            // ままの引数を渡して展開結果（コード）を作らせ、その展開結果を
            // 呼び出し元の環境で改めて評価する。
            let raw_args = list_to_vec(vm, arg_forms)?;
            let expansion = apply(vm, function, &raw_args)?.primary();
            return eval(vm, expansion, env);
        }
        return eval_call(vm, function, arg_forms, env);
    }

    // 演算子位置がシンボルでない場合、(lambda (params) body...) の直接呼び出し
    // だけを認める。LAMBDA は ANSI の 25 特殊形式には含まれず、本来は
    // (lambda ...) ≡ (function (lambda ...)) というマクロだが、defmacro で
    // LAMBDA 自身をまだ書き直していないのでここに暫定的に直書きしてある。
    // defmacro 自体は入った（DEFUN・DEFMACRO の分岐を参照）。
    if let Value::Cons(op_c) = op {
        let op_head = vm.heap.car(op_c);
        if symbol_named(vm, op_head, "LAMBDA") {
            let op_rest = vm.heap.cdr(op_c);
            let f = make_closure(vm, None, op_rest, env)?;
            return eval_call(vm, f, arg_forms, env);
        }
    }
    Err(signal_error(vm, "PROGRAM-ERROR", op))
}

/// 引数フォーム（未評価のリスト）を `env` で評価し、`f` に適用する。
fn eval_call(vm: &mut Vm, f: Value, arg_forms: Value, env: EnvId) -> Result<Values, Control> {
    let args = eval_args(vm, arg_forms, env)?;
    apply(vm, f, &args)
}

/// 引数リストを順に評価する。評価済みの値は、次の引数を評価する間の GC から
/// 保護するため、都度シャドースタックへ積む。
pub fn eval_args(vm: &mut Vm, arg_forms: Value, env: EnvId) -> Result<Vec<Value>, Control> {
    let forms = list_to_vec(vm, arg_forms)?;
    let mark = vm.roots.mark();
    let result = eval_args_inner(vm, &forms, env);
    vm.roots.truncate(mark);
    result
}

fn eval_args_inner(vm: &mut Vm, forms: &[Value], env: EnvId) -> Result<Vec<Value>, Control> {
    let mut out = Vec::with_capacity(forms.len());
    for &form in forms {
        let v = eval1(vm, form, env)?;
        vm.roots.push_value(v);
        out.push(v);
    }
    Ok(out)
}

/// 関数適用。`f` と `args` を自分の呼び出しの間だけ根に登録する。
pub fn apply(vm: &mut Vm, f: Value, args: &[Value]) -> Result<Values, Control> {
    let mark = vm.roots.mark();
    vm.roots.push_value(f);
    vm.roots.push_values(args);
    let result = apply_inner(vm, f, args);
    vm.roots.truncate(mark);
    result
}

fn apply_inner(vm: &mut Vm, f: Value, args: &[Value]) -> Result<Values, Control> {
    let Value::Object(oid) = f else {
        return Err(signal_error(vm, "UNDEFINED-FUNCTION", f));
    };
    let Object::Function(func) = vm.heap.object(oid) else {
        return Err(signal_error(vm, "UNDEFINED-FUNCTION", f));
    };

    match func.code {
        Code::Native(native) => native(vm, args),
        Code::Forms(body) => {
            let required = func.params.required.clone();
            let closure_env = func.env;
            if args.len() != required.len() {
                return Err(signal_error(vm, "PROGRAM-ERROR", f));
            }
            let bindings: Vec<(SymId, Value)> =
                required.into_iter().zip(args.iter().copied()).collect();
            let call_env = vm.envs.extend(closure_env, bindings);
            eval_body(vm, body, call_env)
        }
        Code::Ast(_) => Err(signal_error(vm, "PROGRAM-ERROR", f)),
    }
}

/// `(lambda params . body)` の `params . body` 部分からクロージャを作る。
/// `function` 特殊形式、演算子位置の即時 `(lambda ...)` 呼び出し、
/// `defun` の暫定実装から使う。`name` はデバッグ表示用（無名なら `None`）。
pub fn make_closure(
    vm: &mut Vm,
    name: Option<SymId>,
    params_and_body: Value,
    env: EnvId,
) -> Result<Value, Control> {
    make_function(vm, name, FunctionKind::Function, params_and_body, env)
}

/// `make_closure` の一般形。`kind` に `FunctionKind::Macro` を渡すと
/// マクロ関数になる（`defmacro` の暫定実装から使う）。
fn make_function(
    vm: &mut Vm,
    name: Option<SymId>,
    kind: FunctionKind,
    params_and_body: Value,
    env: EnvId,
) -> Result<Value, Control> {
    let params_form = car(vm, params_and_body)?;
    let body = cdr(vm, params_and_body)?;
    let param_forms = list_to_vec(vm, params_form)?;
    let mut required = Vec::with_capacity(param_forms.len());
    for p in param_forms {
        match p {
            Value::Symbol(s) => required.push(s),
            _ => return Err(signal_error(vm, "PROGRAM-ERROR", p)),
        }
    }
    let func = Function {
        name,
        kind,
        params: LambdaList { required },
        code: Code::Forms(body),
        env,
    };
    Ok(vm.alloc_object(Object::Function(func)))
}

/// `(defun name (params) . body)` の暫定実装。ANSI では `defun` は特殊形式
/// ではなくマクロ（`(lambda ...)` と同様、本来は defmacro で書けるもの）
/// だが、マクロを定義するマクロ機構自体が無いのでここで直接吸収する。
/// 名前をシンボルの関数セルに書き込んで、その名前のシンボル自身を返す
/// （CLHS の規定通り）。defmacro で defun 自身を書き直せる段階になれば
/// この分岐は不要になる。
fn defun_bootstrap(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let name_v = car(vm, args)?;
    let rest = cdr(vm, args)?;
    let Value::Symbol(name) = name_v else {
        return Err(signal_error(vm, "PROGRAM-ERROR", name_v));
    };
    let f = make_closure(vm, Some(name), rest, env)?;
    vm.heap.symbol_mut(name).function = Some(f);
    Ok(Values::one(name_v))
}

/// `(defmacro name (params) . body)` の暫定実装。`defun_bootstrap` と同様に
/// マクロを定義するマクロ機構自体がまだ無いのでここで直接吸収する。
/// `is_macro` を立てておくことで、`eval_cons` がこのシンボルの呼び出しを
/// 「引数を評価せず展開結果を評価し直す」経路に回すようになる。
fn defmacro_bootstrap(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
    let name_v = car(vm, args)?;
    let rest = cdr(vm, args)?;
    let Value::Symbol(name) = name_v else {
        return Err(signal_error(vm, "PROGRAM-ERROR", name_v));
    };
    let f = make_function(vm, Some(name), FunctionKind::Macro, rest, env)?;
    let cell = vm.heap.symbol_mut(name);
    cell.function = Some(f);
    cell.is_macro = true;
    Ok(Values::one(name_v))
}

/// `v` が `name`（大文字小文字そのまま比較）というシンボルかどうか。
pub fn symbol_named(vm: &Vm, v: Value, name: &str) -> bool {
    match v {
        Value::Symbol(s) => vm.heap.symbol(s).name.iter().copied().eq(name.chars()),
        _ => false,
    }
}

/// car。nil の car は nil（Common Lisp の規定）。cons でも nil でもなければ型エラー。
pub fn car(vm: &mut Vm, v: Value) -> Result<Value, Control> {
    if v.is_nil() {
        return Ok(Value::NIL);
    }
    match v {
        Value::Cons(c) => Ok(vm.heap.car(c)),
        _ => Err(signal_error(vm, "TYPE-ERROR", v)),
    }
}

/// cdr。car と同様。
pub fn cdr(vm: &mut Vm, v: Value) -> Result<Value, Control> {
    if v.is_nil() {
        return Ok(Value::NIL);
    }
    match v {
        Value::Cons(c) => Ok(vm.heap.cdr(c)),
        _ => Err(signal_error(vm, "TYPE-ERROR", v)),
    }
}

/// proper list を `Vec<Value>` にする。dotted なら型エラー。
pub fn list_to_vec(vm: &mut Vm, v: Value) -> Result<Vec<Value>, Control> {
    let mut out = Vec::new();
    let mut cur = v;
    loop {
        if cur.is_nil() {
            return Ok(out);
        }
        match cur {
            Value::Cons(c) => {
                out.push(vm.heap.car(c));
                cur = vm.heap.cdr(c);
            }
            _ => return Err(signal_error(vm, "TYPE-ERROR", cur)),
        }
    }
}

/// `Vec<Value>` から proper list を作る。
pub fn list_from_vec(vm: &mut Vm, items: &[Value]) -> Value {
    let mut result = Value::NIL;
    for &item in items.iter().rev() {
        result = vm.cons(item, result);
    }
    result
}

/// エラーを `Control::Signal` にする。本格的なコンディションシステムは
/// 第7段階で作る。今は `(:kind detail)` 相当の軽量な cons に留め、
/// `vm.signal_error` 一箇所に集約しておく（中身を後で差し替えられるように）。
pub fn signal_error(vm: &mut Vm, kind: &str, detail: Value) -> Control {
    let kind_sym = Value::Symbol(vm.intern_str(kind, PackageId::KEYWORD));
    let tail = vm.cons(detail, Value::NIL);
    let condition = vm.cons(kind_sym, tail);
    Control::Signal { condition }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::special_op::SpecialOp;

    #[test]
    fn self_evaluating_atoms() {
        let mut vm = crate::boot::make_vm();
        let env = vm.global_env;
        let r = eval(&mut vm, Value::Fixnum(5), env).unwrap();
        assert!(matches!(r.primary(), Value::Fixnum(5)));
    }

    #[test]
    fn unbound_symbol_signals_error() {
        let mut vm = crate::boot::make_vm();
        let env = vm.global_env;
        let sym = vm.make_symbol(&['X']);
        assert!(eval(&mut vm, Value::Symbol(sym), env).is_err());
    }

    #[test]
    fn lexical_binding_is_visible() {
        let mut vm = crate::boot::make_vm();
        let sym = vm.make_symbol(&['X']);
        let env = vm
            .envs
            .extend(vm.global_env, vec![(sym, Value::Fixnum(42))]);
        let r = eval(&mut vm, Value::Symbol(sym), env).unwrap();
        assert!(matches!(r.primary(), Value::Fixnum(42)));
    }

    /// テスト用の特殊形式: 引数リストの car をそのまま（評価せず）返す。
    fn stub_first_arg(vm: &mut Vm, args: Value, _env: EnvId) -> Result<Values, Control> {
        Ok(Values::one(car(vm, args)?))
    }

    #[test]
    fn special_form_dispatches_via_special_op_field() {
        let mut vm = crate::boot::make_vm();
        vm.specials.set(SpecialOp::If, stub_first_arg);
        let sym = vm.make_symbol(&['M', 'Y', 'O', 'P']);
        vm.heap.symbol_mut(sym).special_op = Some(SpecialOp::If);
        let arg = vm.cons(Value::Fixnum(99), Value::NIL);
        let form = vm.cons(Value::Symbol(sym), arg);

        let env = vm.global_env;
        let r = eval(&mut vm, form, env).unwrap();
        assert!(matches!(r.primary(), Value::Fixnum(99)));
    }

    #[test]
    fn special_op_without_a_registered_entity_signals_instead_of_panicking() {
        // special_op は立っているが vm.specials に実体が無い状態
        // （chiba-lisp-core 単体の Vm は全25個がこの状態）。
        let mut vm = crate::boot::make_vm();
        let sym = vm.make_symbol(&['M', 'Y', 'O', 'P']);
        vm.heap.symbol_mut(sym).special_op = Some(SpecialOp::Flet);
        let form = vm.cons(Value::Symbol(sym), Value::NIL);

        let env = vm.global_env;
        let err = eval(&mut vm, form, env).unwrap_err();
        assert!(matches!(err, Control::Signal { .. }));
    }

    #[test]
    fn undefined_function_signals_error() {
        let mut vm = crate::boot::make_vm();
        let sym = vm.make_symbol(&['F', 'O', 'O']);
        let form = vm.cons(Value::Symbol(sym), Value::NIL);
        let env = vm.global_env;
        assert!(eval(&mut vm, form, env).is_err());
    }

    fn native_add_one(_vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
        let Value::Fixnum(n) = args[0] else {
            panic!("Fixnum のはず")
        };
        Ok(Values::one(Value::Fixnum(n + 1)))
    }

    #[test]
    fn apply_native_function() {
        let mut vm = crate::boot::make_vm();
        let func = Function {
            name: None,
            kind: FunctionKind::Function,
            params: LambdaList { required: vec![] },
            code: Code::Native(native_add_one),
            env: vm.global_env,
        };
        let f = vm.alloc_object(Object::Function(func));
        let r = apply(&mut vm, f, &[Value::Fixnum(10)]).unwrap();
        assert!(matches!(r.primary(), Value::Fixnum(11)));
    }

    #[test]
    fn apply_closure_binds_required_params() {
        let mut vm = crate::boot::make_vm();
        let x = vm.make_symbol(&['X']);
        // 本体: x（そのまま返す）。
        let body = vm.cons(Value::Symbol(x), Value::NIL);
        let params = vm.cons(Value::Symbol(x), Value::NIL);
        let params_and_body = vm.cons(params, body);
        let env = vm.global_env;
        let f = make_closure(&mut vm, None, params_and_body, env).unwrap();

        let r = apply(&mut vm, f, &[Value::Fixnum(7)]).unwrap();
        assert!(matches!(r.primary(), Value::Fixnum(7)));
    }

    #[test]
    fn apply_closure_wrong_arg_count_is_error() {
        let mut vm = crate::boot::make_vm();
        let x = vm.make_symbol(&['X']);
        let body = vm.cons(Value::Symbol(x), Value::NIL);
        let params = vm.cons(Value::Symbol(x), Value::NIL);
        let params_and_body = vm.cons(params, body);
        let env = vm.global_env;
        let f = make_closure(&mut vm, None, params_and_body, env).unwrap();

        assert!(apply(&mut vm, f, &[]).is_err());
        assert!(apply(&mut vm, f, &[Value::Fixnum(1), Value::Fixnum(2)]).is_err());
    }

    #[test]
    fn lambda_in_operator_position_is_evaluated_and_applied() {
        // ((lambda (x) x) 5) を手組みして評価する。
        let mut vm = crate::boot::make_vm();
        let lambda_sym = vm.intern_str("LAMBDA", PackageId::COMMON_LISP);
        let x = vm.make_symbol(&['X']);
        let body = vm.cons(Value::Symbol(x), Value::NIL);
        let params = vm.cons(Value::Symbol(x), Value::NIL);
        let lambda_form = {
            let params_and_body = vm.cons(params, body);
            vm.cons(Value::Symbol(lambda_sym), params_and_body)
        };
        let call_args = vm.cons(Value::Fixnum(5), Value::NIL);
        let call_form = vm.cons(lambda_form, call_args);

        let env = vm.global_env;
        let r = eval(&mut vm, call_form, env).unwrap();
        assert!(matches!(r.primary(), Value::Fixnum(5)));
    }

    #[test]
    fn defun_defines_function_and_returns_its_name() {
        // (defun identity-fn (x) x) を手組みして評価する。
        let mut vm = crate::boot::make_vm();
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
        let mut vm = crate::boot::make_vm();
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

    #[test]
    fn list_conversion_helpers_round_trip() {
        let mut vm = crate::boot::make_vm();
        let items = [Value::Fixnum(1), Value::Fixnum(2), Value::Fixnum(3)];
        let list = list_from_vec(&mut vm, &items);
        let back = list_to_vec(&mut vm, list).unwrap();
        assert_eq!(back.len(), 3);
        assert!(matches!(back[0], Value::Fixnum(1)));
        assert!(matches!(back[2], Value::Fixnum(3)));
    }

    #[test]
    fn list_to_vec_rejects_dotted_list() {
        let mut vm = crate::boot::make_vm();
        let dotted = vm.cons(Value::Fixnum(1), Value::Fixnum(2));
        assert!(list_to_vec(&mut vm, dotted).is_err());
    }
}
