//! 数値以外の組み込み関数（cons 操作・述語・funcall）。

use chiba_lisp_core::control::Control;
use chiba_lisp_core::eval::{apply, car, cdr, list_from_vec, list_to_vec, signal_error};
use chiba_lisp_core::value::Value;
use chiba_lisp_core::values::Values;
use chiba_lisp_core::vm::Vm;

fn bool_value(b: bool) -> Value {
    if b { Value::T } else { Value::NIL }
}

fn arg1(vm: &mut Vm, args: &[Value]) -> Result<Value, Control> {
    args.first()
        .copied()
        .ok_or_else(|| signal_error(vm, "PROGRAM-ERROR", Value::NIL))
}

fn arg2(vm: &mut Vm, args: &[Value]) -> Result<(Value, Value), Control> {
    if args.len() != 2 {
        return Err(signal_error(vm, "PROGRAM-ERROR", Value::NIL));
    }
    Ok((args[0], args[1]))
}

pub fn car_fn(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    let a = arg1(vm, args)?;
    Ok(Values::one(car(vm, a)?))
}

pub fn cdr_fn(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    let a = arg1(vm, args)?;
    Ok(Values::one(cdr(vm, a)?))
}

pub fn cons_fn(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    let (a, b) = arg2(vm, args)?;
    Ok(Values::one(vm.cons(a, b)))
}

pub fn list_fn(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    Ok(Values::one(list_from_vec(vm, args)))
}

/// `(values a b ...)`。渡された引数をそのまま多値として返す。
pub fn values_fn(_vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    Ok(Values::from_vec(args.to_vec()))
}

/// `(append list tail)`。`list` の cons を複製しながら `tail` の手前まで
/// 繋げる。逆引用符の `,@` 展開が必要とするのは2引数版のみなので、
/// Common Lisp 本来の可変長 `append` は未実装。
pub fn append_fn(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    let (a, b) = arg2(vm, args)?;
    let items = list_to_vec(vm, a)?;
    let mark = vm.roots.mark();
    vm.roots.push_value(b);
    let mut result = b;
    for item in items.iter().rev() {
        vm.roots.push_value(*item);
        result = vm.cons(*item, result);
        vm.roots.push_value(result);
    }
    vm.roots.truncate(mark);
    Ok(Values::one(result))
}

pub fn eq_fn(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    let (a, b) = arg2(vm, args)?;
    Ok(Values::one(bool_value(a.is_eq(b))))
}

pub fn not_fn(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    let a = arg1(vm, args)?;
    Ok(Values::one(bool_value(a.is_nil())))
}

pub fn null_fn(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    not_fn(vm, args)
}

pub fn atom_fn(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    let a = arg1(vm, args)?;
    Ok(Values::one(bool_value(a.is_atom())))
}

pub fn consp_fn(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    let a = arg1(vm, args)?;
    Ok(Values::one(bool_value(a.is_cons())))
}

pub fn symbolp_fn(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    let a = arg1(vm, args)?;
    Ok(Values::one(bool_value(a.is_symbol())))
}

/// `(funcall f arg...)`。第1引数を関数として残りの引数に適用する。
pub fn funcall_fn(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    if args.is_empty() {
        return Err(signal_error(vm, "PROGRAM-ERROR", Value::NIL));
    }
    apply(vm, args[0], &args[1..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vm() -> Vm {
        chiba_lisp_core::boot::make_vm()
    }

    #[test]
    fn cons_car_cdr_round_trip() {
        let mut vm = vm();
        let c = cons_fn(&mut vm, &[Value::Fixnum(1), Value::Fixnum(2)])
            .unwrap()
            .primary();
        assert!(matches!(
            car_fn(&mut vm, &[c]).unwrap().primary(),
            Value::Fixnum(1)
        ));
        assert!(matches!(
            cdr_fn(&mut vm, &[c]).unwrap().primary(),
            Value::Fixnum(2)
        ));
    }

    #[test]
    fn list_builds_proper_list() {
        let mut vm = vm();
        let l = list_fn(&mut vm, &[Value::Fixnum(1), Value::Fixnum(2)])
            .unwrap()
            .primary();
        let items = chiba_lisp_core::eval::list_to_vec(&mut vm, l).unwrap();
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn eq_compares_by_identity() {
        let mut vm = vm();
        assert!(
            eq_fn(&mut vm, &[Value::Fixnum(1), Value::Fixnum(1)])
                .unwrap()
                .primary()
                .is_true()
        );
        let a = cons_fn(&mut vm, &[Value::Fixnum(1), Value::NIL])
            .unwrap()
            .primary();
        // a を根に積んでおく（sweep が動くので、次の cons_fn の中の安全点で
        // 未使用と判定されて b と同じスロットに再利用されるのを防ぐ）。
        vm.roots.push_value(a);
        let b = cons_fn(&mut vm, &[Value::Fixnum(1), Value::NIL])
            .unwrap()
            .primary();
        assert!(!eq_fn(&mut vm, &[a, b]).unwrap().primary().is_true());
    }

    #[test]
    fn not_and_null_are_true_only_for_nil() {
        let mut vm = vm();
        assert!(not_fn(&mut vm, &[Value::NIL]).unwrap().primary().is_true());
        assert!(
            !not_fn(&mut vm, &[Value::Fixnum(0)])
                .unwrap()
                .primary()
                .is_true()
        );
    }
}
