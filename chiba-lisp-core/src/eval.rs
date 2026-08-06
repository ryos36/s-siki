//! 評価器の骨格。
//!
//! `rooted!` マクロは `$vm:ident` を捕捉するため `self` には使えない
//! （`self` は macro_rules の `ident` フラグメントにできない）。そのため
//! ここに置く関数は全て `fn f(vm: &mut Vm, ...)` の自由関数の形にしている。
//! 特殊形式の実体（quote / if / progn / setq / function / let / let\*）は
//! chiba-lisp 側が `SpecialFn` として `vm.specials` に登録する。ここにあるのは
//! ディスパッチそのものと、特殊形式の実装が共通して使う下請け関数。

use crate::control::{Control, ExitKind};
use crate::env::VarSlot;
use crate::function::{Code, Function, FunctionKind, KeyParam, LambdaList, OptionalParam};
use crate::object::Object;
use crate::package::PackageId;
use crate::value::{ConsId, EnvId, SymId, Value};
use crate::values::Values;
use crate::vm::Vm;

/// フォームを1個評価して多値を返す。ここが安全点その2（`SafePoint::EvalStep`）。
/// `form`・`env` を自分の呼び出しの間だけ根に登録するので、呼び出し側が
/// 個別に `rooted!` する必要はない。
///
/// 根への登録は安全点より必ず先に行う。sweep が動くようになった今、
/// `form` がまだどこにも根付いていない新規構築直後の値だと（bridge の
/// 変換直後の REPL 入力など）、安全点を先に通すと `form` 自身が mark に
/// 見つからず sweep で解放されてしまう。
pub fn eval(vm: &mut Vm, form: Value, env: EnvId) -> Result<Values, Control> {
    let mark = vm.roots.mark();
    vm.roots.push_value(form);
    vm.roots.push_env(env);

    vm.safepoint(crate::gc::SafePoint::EvalStep);

    vm.depth += 1;
    if vm.depth > vm.max_depth {
        vm.depth -= 1;
        vm.roots.truncate(mark);
        return Err(signal_error(vm, "CONTROL-ERROR", form));
    }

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
        // symbol-macrolet: 展開フォームを参照位置の env で評価し直す。
        crate::env::VarRef::LexicalSymbolMacro(expansion) => eval(vm, expansion, env),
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
        // handler-bind/handler-case も、ANSI では特殊形式ではなく
        // マクロ（handler-bind の上に定義できる）だが、defmacro で
        // 書けるようになる prelude 機構がまだ無いのでここに直書きしてある。
        // 詳細は eval_handler_bind/eval_handler_case のコメントを参照。
        if symbol_named(vm, op, "HANDLER-BIND") {
            return eval_handler_bind(vm, arg_forms, env);
        }
        if symbol_named(vm, op, "HANDLER-CASE") {
            return eval_handler_case(vm, arg_forms, env);
        }
        // レキシカルな関数束縛（flet/labels/macrolet）を先に見る。無ければ
        // 今まで通りグローバルの関数セルを見る。マクロかどうかは、グローバル
        // 側はシンボルセルの is_macro フラグ、レキシカル側は関数値自身の
        // kind（macrolet が Macro にして作る）で判定する（レキシカル束縛には
        // シンボルセルに相当するものが無いため）。
        let (function, is_macro) = match crate::env::resolve_function(&vm.envs, env, sym) {
            crate::env::FunctionRef::Lexical(f) => (f, function_is_macro(vm, f)),
            crate::env::FunctionRef::Global => {
                let is_macro = vm.heap.symbol(sym).is_macro;
                match vm.heap.symbol(sym).function {
                    Some(f) => (f, is_macro),
                    None => return Err(signal_error(vm, "UNDEFINED-FUNCTION", op)),
                }
            }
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
            // f はまだどこからも辿れない。eval_call の中で引数を評価する間の
            // 安全点（GC）から守るため、使うまで根に積んでおく。
            let mark = vm.roots.mark();
            vm.roots.push_value(f);
            let result = eval_call(vm, f, arg_forms, env);
            vm.roots.truncate(mark);
            return result;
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
            let params = func.params.clone();
            let closure_env = func.env;
            let call_env = bind_params(vm, &params, args, closure_env, f)?;
            eval_body(vm, body, call_env)
        }
        Code::Ast(_) => Err(signal_error(vm, "PROGRAM-ERROR", f)),
    }
}

/// 実引数 `args` をラムダリスト `params` に束縛し、呼び出し用の環境を作る。
/// `&optional`/`&key` の既定値フォームは、それより手前で束縛済みの変数を
/// 見られるよう、束縛を進めながら `call_env` の中で評価する。
///
/// `culprit` はエラー時にシグナルへ添える値（呼び出された関数そのもの）。
fn bind_params(
    vm: &mut Vm,
    params: &LambdaList,
    args: &[Value],
    closure_env: EnvId,
    culprit: Value,
) -> Result<EnvId, Control> {
    if args.len() < params.required.len() {
        return Err(signal_error(vm, "PROGRAM-ERROR", culprit));
    }
    let call_env = vm.envs.extend(closure_env, Vec::new());
    // call_env はまだどこからも辿れない新規環境なので、この関数の中で
    // default フォームを評価したり &rest のリストを組み立てたりする間の
    // 安全点（GC）から明示的に守る。
    let mark = vm.roots.mark();
    vm.roots.push_env(call_env);
    let result = bind_params_inner(vm, params, args, call_env, culprit);
    vm.roots.truncate(mark);
    result
}

fn bind_params_inner(
    vm: &mut Vm,
    params: &LambdaList,
    args: &[Value],
    call_env: EnvId,
    culprit: Value,
) -> Result<EnvId, Control> {
    let mut idx = 0;

    for &name in &params.required {
        push_var(vm, call_env, name, args[idx]);
        idx += 1;
    }

    for opt in &params.optional {
        let (value, supplied) = if idx < args.len() {
            let v = args[idx];
            idx += 1;
            (v, true)
        } else {
            (default_value(vm, opt.default, call_env)?, false)
        };
        push_var(vm, call_env, opt.name, value);
        if let Some(sp) = opt.supplied {
            push_var(vm, call_env, sp, bool_value(supplied));
        }
    }

    // required/optional の先で消費されなかった残り（&rest と &key はここを
    // 共有する。ANSI 通り `(&rest args &key ...)` の同時使用を許す）。
    let tail_start = idx;

    if let Some(rest_name) = params.rest {
        let rest_value = list_from_vec(vm, &args[tail_start..]);
        push_var(vm, call_env, rest_name, rest_value);
    }

    if !params.keys.is_empty() {
        bind_keys(vm, &params.keys, &args[tail_start..], call_env, culprit)?;
    } else if params.rest.is_none() && tail_start < args.len() {
        return Err(signal_error(vm, "PROGRAM-ERROR", culprit));
    }

    Ok(call_env)
}

/// `tail`（`&rest` と共有する残り引数）をキーワード/値の対として読み、
/// `keys` に束縛する。奇数個・未知のキーワードはどちらも PROGRAM-ERROR
/// （`&allow-other-keys` は未対応）。
fn bind_keys(
    vm: &mut Vm,
    keys: &[KeyParam],
    tail: &[Value],
    call_env: EnvId,
    culprit: Value,
) -> Result<(), Control> {
    if tail.len() % 2 != 0 {
        return Err(signal_error(vm, "PROGRAM-ERROR", culprit));
    }
    for pair in tail.chunks(2) {
        let Value::Symbol(_) = pair[0] else {
            return Err(signal_error(vm, "PROGRAM-ERROR", pair[0]));
        };
        if !keys.iter().any(|k| pair[0].is_eq(Value::Symbol(k.keyword))) {
            return Err(signal_error(vm, "PROGRAM-ERROR", pair[0]));
        }
    }
    for key in keys {
        let found = tail
            .chunks(2)
            .find(|pair| pair[0].is_eq(Value::Symbol(key.keyword)))
            .map(|pair| pair[1]);
        let (value, supplied) = match found {
            Some(v) => (v, true),
            None => (default_value(vm, key.default, call_env)?, false),
        };
        push_var(vm, call_env, key.name, value);
        if let Some(sp) = key.supplied {
            push_var(vm, call_env, sp, bool_value(supplied));
        }
    }
    Ok(())
}

fn push_var(vm: &mut Vm, env: EnvId, name: SymId, value: Value) {
    vm.envs.get_mut(env).vars.push(VarSlot { name, value });
}

fn default_value(vm: &mut Vm, default: Option<Value>, env: EnvId) -> Result<Value, Control> {
    match default {
        Some(form) => eval1(vm, form, env),
        None => Ok(Value::NIL),
    }
}

fn bool_value(b: bool) -> Value {
    if b { Value::T } else { Value::NIL }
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

/// `make_closure` のマクロ版。`defmacro`（グローバル）と `macrolet`
/// （レキシカル）の両方がこれを使う。
pub fn make_macro(
    vm: &mut Vm,
    name: Option<SymId>,
    params_and_body: Value,
    env: EnvId,
) -> Result<Value, Control> {
    make_function(vm, name, FunctionKind::Macro, params_and_body, env)
}

/// 関数値がマクロ（`FunctionKind::Macro`）かどうか。レキシカルな関数束縛
/// （macrolet）にはグローバルの `is_macro` フラグに相当するものが無いので、
/// 関数値自身が持つ種別で判定する。
fn function_is_macro(vm: &Vm, f: Value) -> bool {
    let Value::Object(oid) = f else {
        return false;
    };
    matches!(vm.heap.object(oid), Object::Function(func) if func.kind == FunctionKind::Macro)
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
    let params = parse_lambda_list(vm, &param_forms)?;
    let func = Function {
        name,
        kind,
        params,
        code: Code::Forms(body),
        env,
    };
    Ok(vm.alloc_object(Object::Function(func)))
}

/// 仮引数リストを `required` → `&optional` → `&rest` → `&key` の順で解析
/// する。順序違反や `&aux`/`&allow-other-keys` 等の未対応キーワードは
/// PROGRAM-ERROR にする。
fn parse_lambda_list(vm: &mut Vm, param_forms: &[Value]) -> Result<LambdaList, Control> {
    let n = param_forms.len();
    let mut i = 0;

    let mut required = Vec::new();
    while i < n && !is_lambda_list_keyword(vm, param_forms[i]) {
        required.push(expect_symbol(vm, param_forms[i])?);
        i += 1;
    }

    let mut optional = Vec::new();
    if i < n && symbol_named(vm, param_forms[i], "&OPTIONAL") {
        i += 1;
        while i < n && !is_lambda_list_keyword(vm, param_forms[i]) {
            optional.push(parse_optional_param(vm, param_forms[i])?);
            i += 1;
        }
    }

    let mut rest = None;
    if i < n && symbol_named(vm, param_forms[i], "&REST") {
        i += 1;
        let Some(&rest_form) = param_forms.get(i) else {
            return Err(signal_error(vm, "PROGRAM-ERROR", Value::NIL));
        };
        rest = Some(expect_symbol(vm, rest_form)?);
        i += 1;
    }

    let mut keys = Vec::new();
    if i < n && symbol_named(vm, param_forms[i], "&KEY") {
        i += 1;
        while i < n && !is_lambda_list_keyword(vm, param_forms[i]) {
            keys.push(parse_key_param(vm, param_forms[i])?);
            i += 1;
        }
    }

    if i < n {
        return Err(signal_error(vm, "PROGRAM-ERROR", param_forms[i]));
    }
    Ok(LambdaList {
        required,
        optional,
        rest,
        keys,
    })
}

/// シンボルで、名前が `&` から始まるか（`&optional` 等のラムダリスト
/// キーワード全般を、個別に対応しているかどうかに関わらず検出するため）。
fn is_lambda_list_keyword(vm: &Vm, v: Value) -> bool {
    matches!(v, Value::Symbol(s) if vm.heap.symbol(s).name.first() == Some(&'&'))
}

fn expect_symbol(vm: &mut Vm, v: Value) -> Result<SymId, Control> {
    match v {
        Value::Symbol(s) => Ok(s),
        _ => Err(signal_error(vm, "PROGRAM-ERROR", v)),
    }
}

/// `var` または `(var [default [supplied-p]])` を読む。
fn parse_optional_param(vm: &mut Vm, v: Value) -> Result<OptionalParam, Control> {
    if let Value::Symbol(s) = v {
        return Ok(OptionalParam {
            name: s,
            default: None,
            supplied: None,
        });
    }
    let items = list_to_vec(vm, v)?;
    if items.is_empty() || items.len() > 3 {
        return Err(signal_error(vm, "PROGRAM-ERROR", v));
    }
    let name = expect_symbol(vm, items[0])?;
    let default = items.get(1).copied();
    let supplied = match items.get(2) {
        Some(&sv) => Some(expect_symbol(vm, sv)?),
        None => None,
    };
    Ok(OptionalParam {
        name,
        default,
        supplied,
    })
}

/// `var` または `(var [default [supplied-p]])` を読み、キーワードは
/// `var` の名前から `KEYWORD` パッケージのシンボルとして機械的に導く。
fn parse_key_param(vm: &mut Vm, v: Value) -> Result<KeyParam, Control> {
    let (name, default, supplied) = if let Value::Symbol(s) = v {
        (s, None, None)
    } else {
        let items = list_to_vec(vm, v)?;
        if items.is_empty() || items.len() > 3 {
            return Err(signal_error(vm, "PROGRAM-ERROR", v));
        }
        let name = expect_symbol(vm, items[0])?;
        let default = items.get(1).copied();
        let supplied = match items.get(2) {
            Some(&sv) => Some(expect_symbol(vm, sv)?),
            None => None,
        };
        (name, default, supplied)
    };
    let name_chars = vm.heap.symbol(name).name.clone();
    let keyword = vm.intern(&name_chars, PackageId::KEYWORD).0;
    Ok(KeyParam {
        keyword,
        name,
        default,
        supplied,
    })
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
    let f = make_macro(vm, Some(name), rest, env)?;
    let cell = vm.heap.symbol_mut(name);
    cell.function = Some(f);
    cell.is_macro = true;
    Ok(Values::one(name_v))
}

/// `(handler-bind ((type handler-form)*) . body)` の暫定実装。
/// handler-bind 自体は ANSI では特殊形式ではなくマクロだが、defmacro で
/// 書けるようになる prelude 機構がまだ無いので、DEFUN/DEFMACRO と同じ
/// 理由でここに直書きしてある。`type` は評価しない（型指定子はリテラルの
/// シンボル）。`handler-form` は評価して関数値にする（`#'foo` や
/// `(lambda (c) ...)` 等）。
fn eval_handler_bind(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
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

/// `(handler-case protected-form (type (var) . body)*)` の暫定実装。
/// handler-bind と block/return-from の合成として組み立てる（多くの CL
/// 実装が handler-case を実際にこの形で handler-bind の上に定義している）。
/// 節ごとに `(var) (return-from <block> (progn . body))` というクロージャを
/// 作って vm.handlers に積み、一致したハンドラの中の return-from が
/// ここで確立した block まで非局所脱出して節の結果を返す。
fn eval_handler_case(vm: &mut Vm, args: Value, env: EnvId) -> Result<Values, Control> {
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
///
/// sweep が動くようになった後は、`items` の要素も直前の `cons` の結果も
/// 安全点（GC）から守る必要がある。`items` はまだ処理していない後ろの
/// 要素も含めて最初に丸ごと根へ積んでおく（1歩ずつ積むだけだと、まだ
/// 訪れていない要素が先の cons の安全点で解放されうる）。呼び出し側が
/// 既に守っている場合も二重に積むだけで害はない。
pub fn list_from_vec(vm: &mut Vm, items: &[Value]) -> Value {
    let mark = vm.roots.mark();
    vm.roots.push_values(items);
    let mut result = Value::NIL;
    for &item in items.iter().rev() {
        result = vm.cons(item, result);
        vm.roots.push_value(result);
    }
    vm.roots.truncate(mark);
    result
}

/// エラーを `Control::Signal` にする。コンディションは今も `(:kind
/// detail)` 相当の軽量な cons のまま（本格的な condition オブジェクト・
/// CLOS ベースの型階層は無い）だが、`handler-bind`/`handler-case` が
/// 積んだハンドラをここで探して呼ぶ（`vm.signal_error` 一箇所に
/// 集約してあるので、呼び出し側を変えずに済む）。
pub fn signal_error(vm: &mut Vm, kind: &str, detail: Value) -> Control {
    let kind_sym = Value::Symbol(vm.intern_str(kind, PackageId::KEYWORD));
    let mark = vm.roots.mark();
    vm.roots.push_value(detail);
    let tail = vm.cons(detail, Value::NIL);
    vm.roots.push_value(tail);
    let condition = vm.cons(kind_sym, tail);
    vm.roots.push_value(condition);

    let dispatched = dispatch_to_handlers(vm, condition);

    vm.roots.truncate(mark);
    match dispatched {
        Some(c) => c,
        None => Control::Signal { condition },
    }
}

/// `condition` に一致するハンドラを、内側のフレームから順に探して呼ぶ。
/// ハンドラが非局所脱出（`return-from`/`throw`/新たな signal）で制御を
/// 移した場合はその `Control` を返す。素通り（正常に戻る＝辞退）した
/// ハンドラは無視して次を探す。全て辞退したら `None`（呼び出し側が
/// 通常どおり未処理の `Signal` にする）。
///
/// ANSI の規定にある「ハンドラ実行中は自分自身より内側のハンドラを
/// 無効にする」という取り決めまでは実装していない（同じ型の
/// コンディションをハンドラの中で signal し直すと自分自身に再度
/// 一致しうる）。
fn dispatch_to_handlers(vm: &mut Vm, condition: Value) -> Option<Control> {
    let mut frame_idx = vm.handlers.len();
    while frame_idx > 0 {
        frame_idx -= 1;
        let handler_count = vm.handlers[frame_idx].len();
        let mut handler_idx = handler_count;
        while handler_idx > 0 {
            handler_idx -= 1;
            let Some(&(type_designator, handler_fn)) = vm
                .handlers
                .get(frame_idx)
                .and_then(|frame| frame.get(handler_idx))
            else {
                continue;
            };
            if !condition_matches(vm, condition, type_designator) {
                continue;
            }
            match apply(vm, handler_fn, &[condition]) {
                Ok(_) => continue,
                Err(c) => return Some(c),
            }
        }
    }
    None
}

/// コンディション（`(:kind detail)`）が型指定子に一致するか。CLOS の
/// 型階層は無いので、`ERROR`/`CONDITION`/`T` を万能一致、それ以外は
/// `:kind` と型指定子の名前がそのまま一致するかだけを見る
/// （パッケージやキーワードかどうかは無視する）。
fn condition_matches(vm: &Vm, condition: Value, type_designator: Value) -> bool {
    if symbol_named(vm, type_designator, "ERROR")
        || symbol_named(vm, type_designator, "CONDITION")
        || symbol_named(vm, type_designator, "T")
    {
        return true;
    }
    let Value::Symbol(desig_sym) = type_designator else {
        return false;
    };
    let Value::Cons(c) = condition else {
        return false;
    };
    let Value::Symbol(kind_sym) = vm.heap.car(c) else {
        return false;
    };
    vm.heap.symbol(kind_sym).name == vm.heap.symbol(desig_sym).name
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
        vm.roots.push_value(arg);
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
            params: LambdaList::default(),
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
        vm.roots.push_value(body);
        let params = vm.cons(Value::Symbol(x), Value::NIL);
        vm.roots.push_value(params);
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
        vm.roots.push_value(body);
        let params = vm.cons(Value::Symbol(x), Value::NIL);
        vm.roots.push_value(params);
        let params_and_body = vm.cons(params, body);
        let env = vm.global_env;
        let f = make_closure(&mut vm, None, params_and_body, env).unwrap();

        assert!(apply(&mut vm, f, &[]).is_err());
        assert!(apply(&mut vm, f, &[Value::Fixnum(1), Value::Fixnum(2)]).is_err());
    }

    #[test]
    fn parse_lambda_list_reads_all_four_sections() {
        let mut vm = crate::boot::make_vm();
        let a = vm.make_symbol(&['A']);
        let b = vm.make_symbol(&['B']);
        let r = vm.make_symbol(&['R']);
        let x = vm.make_symbol(&['X']);
        let optional_kw = vm.intern_str("&OPTIONAL", PackageId::CL_USER);
        let rest_kw = vm.intern_str("&REST", PackageId::CL_USER);
        let key_kw = vm.intern_str("&KEY", PackageId::CL_USER);

        let forms = vec![
            Value::Symbol(a),
            Value::Symbol(optional_kw),
            Value::Symbol(b),
            Value::Symbol(rest_kw),
            Value::Symbol(r),
            Value::Symbol(key_kw),
            Value::Symbol(x),
        ];
        let ll = parse_lambda_list(&mut vm, &forms).unwrap();
        assert_eq!(ll.required, vec![a]);
        assert_eq!(ll.optional.len(), 1);
        assert_eq!(ll.optional[0].name, b);
        assert_eq!(ll.rest, Some(r));
        assert_eq!(ll.keys.len(), 1);
        assert_eq!(ll.keys[0].name, x);
        // キーワードは変数名（X）から機械的に導かれる。
        assert_eq!(vm.heap.symbol(ll.keys[0].keyword).name.as_ref(), ['X']);
    }

    #[test]
    fn parse_lambda_list_rejects_out_of_order_and_unsupported_keywords() {
        let mut vm = crate::boot::make_vm();
        let x = vm.make_symbol(&['X']);
        let optional_kw = vm.intern_str("&OPTIONAL", PackageId::CL_USER);
        let key_kw = vm.intern_str("&KEY", PackageId::CL_USER);
        let aux_kw = vm.intern_str("&AUX", PackageId::CL_USER);

        // &key の後に &optional は順序違反。
        let out_of_order = vec![
            Value::Symbol(key_kw),
            Value::Symbol(x),
            Value::Symbol(optional_kw),
        ];
        assert!(parse_lambda_list(&mut vm, &out_of_order).is_err());

        // &aux は未対応。
        let with_aux = vec![Value::Symbol(x), Value::Symbol(aux_kw)];
        assert!(parse_lambda_list(&mut vm, &with_aux).is_err());
    }

    #[test]
    fn bind_params_optional_uses_default_and_reports_supplied_p() {
        let mut vm = crate::boot::make_vm();
        let a = vm.make_symbol(&['A']);
        let b = vm.make_symbol(&['B']);
        let bp = vm.make_symbol(&['B', 'P']);
        let params = LambdaList {
            required: vec![a],
            optional: vec![OptionalParam {
                name: b,
                default: Some(Value::Fixnum(10)),
                supplied: Some(bp),
            }],
            rest: None,
            keys: vec![],
        };
        let closure_env = vm.global_env;

        let supplied_env = bind_params(
            &mut vm,
            &params,
            &[Value::Fixnum(1), Value::Fixnum(2)],
            closure_env,
            Value::NIL,
        )
        .unwrap();
        assert_bound(&vm, supplied_env, b, Value::Fixnum(2));
        assert_bound(&vm, supplied_env, bp, Value::T);

        let omitted_env = bind_params(
            &mut vm,
            &params,
            &[Value::Fixnum(1)],
            closure_env,
            Value::NIL,
        )
        .unwrap();
        assert_bound(&vm, omitted_env, b, Value::Fixnum(10));
        assert_bound(&vm, omitted_env, bp, Value::NIL);
    }

    fn assert_bound(vm: &Vm, env: EnvId, sym: SymId, expected: Value) {
        match crate::env::resolve_var(&vm.envs, env, sym) {
            crate::env::VarRef::Lexical(e, i) => {
                assert!(vm.envs.get(e).vars[i].value.is_eq(expected))
            }
            _ => panic!("レキシカルに見つかるはず"),
        }
    }

    #[test]
    fn lambda_in_operator_position_is_evaluated_and_applied() {
        // ((lambda (x) x) 5) を手組みして評価する。
        let mut vm = crate::boot::make_vm();
        let lambda_sym = vm.intern_str("LAMBDA", PackageId::COMMON_LISP);
        let x = vm.make_symbol(&['X']);
        let body = vm.cons(Value::Symbol(x), Value::NIL);
        vm.roots.push_value(body);
        let params = vm.cons(Value::Symbol(x), Value::NIL);
        vm.roots.push_value(params);
        let lambda_form = {
            let params_and_body = vm.cons(params, body);
            vm.roots.push_value(params_and_body);
            vm.cons(Value::Symbol(lambda_sym), params_and_body)
        };
        vm.roots.push_value(lambda_form);
        let call_args = vm.cons(Value::Fixnum(5), Value::NIL);
        vm.roots.push_value(call_args);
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
