//! 算術演算の組み込み関数。
//!
//! 全ての算術をここに集約しておくことで、後で bignum・比（ratio）を足す
//! ときに触る箇所をここだけに限定する。オーバーフローは暗黙に丸めず、
//! 「bignum 未実装」を表すコンディションにする。

use chiba_lisp_core::control::Control;
use chiba_lisp_core::eval::signal_error;
use chiba_lisp_core::value::Value;
use chiba_lisp_core::values::Values;
use chiba_lisp_core::vm::Vm;

#[derive(Clone, Copy)]
enum Num {
    Int(i64),
    Float(f64),
}

fn to_num(vm: &mut Vm, v: Value) -> Result<Num, Control> {
    match v {
        Value::Fixnum(n) => Ok(Num::Int(n)),
        Value::Float(f) => Ok(Num::Float(f)),
        _ => Err(signal_error(vm, "TYPE-ERROR", v)),
    }
}

fn to_value(n: Num) -> Value {
    match n {
        Num::Int(i) => Value::Fixnum(i),
        Num::Float(f) => Value::Float(f),
    }
}

fn as_f64(n: Num) -> f64 {
    match n {
        Num::Int(i) => i as f64,
        Num::Float(f) => f,
    }
}

fn negate(n: Num) -> Num {
    match n {
        Num::Int(i) => Num::Int(-i),
        Num::Float(f) => Num::Float(-f),
    }
}

pub fn add(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    let mut acc = Num::Int(0);
    for &a in args {
        let n = to_num(vm, a)?;
        acc = match (acc, n) {
            (Num::Int(x), Num::Int(y)) => match x.checked_add(y) {
                Some(v) => Num::Int(v),
                None => return Err(signal_error(vm, "ARITHMETIC-ERROR", a)),
            },
            (x, y) => Num::Float(as_f64(x) + as_f64(y)),
        };
    }
    Ok(Values::one(to_value(acc)))
}

pub fn mul(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    let mut acc = Num::Int(1);
    for &a in args {
        let n = to_num(vm, a)?;
        acc = match (acc, n) {
            (Num::Int(x), Num::Int(y)) => match x.checked_mul(y) {
                Some(v) => Num::Int(v),
                None => return Err(signal_error(vm, "ARITHMETIC-ERROR", a)),
            },
            (x, y) => Num::Float(as_f64(x) * as_f64(y)),
        };
    }
    Ok(Values::one(to_value(acc)))
}

pub fn sub(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    if args.is_empty() {
        return Err(signal_error(vm, "PROGRAM-ERROR", Value::NIL));
    }
    if args.len() == 1 {
        let n = to_num(vm, args[0])?;
        return Ok(Values::one(to_value(negate(n))));
    }
    let mut acc = to_num(vm, args[0])?;
    for &a in &args[1..] {
        let n = to_num(vm, a)?;
        acc = match (acc, n) {
            (Num::Int(x), Num::Int(y)) => match x.checked_sub(y) {
                Some(v) => Num::Int(v),
                None => return Err(signal_error(vm, "ARITHMETIC-ERROR", a)),
            },
            (x, y) => Num::Float(as_f64(x) - as_f64(y)),
        };
    }
    Ok(Values::one(to_value(acc)))
}

fn checked_div(vm: &mut Vm, a: Num, b: Num, culprit: Value) -> Result<Num, Control> {
    match (a, b) {
        (Num::Int(x), Num::Int(y)) => {
            if y == 0 {
                return Err(signal_error(vm, "DIVISION-BY-ZERO", culprit));
            }
            if x % y == 0 {
                Ok(Num::Int(x / y))
            } else {
                // 比（ratio）はまだ無いので、割り切れないときは浮動小数にする。
                Ok(Num::Float(x as f64 / y as f64))
            }
        }
        (x, y) => {
            let yf = as_f64(y);
            if yf == 0.0 {
                return Err(signal_error(vm, "DIVISION-BY-ZERO", culprit));
            }
            Ok(Num::Float(as_f64(x) / yf))
        }
    }
}

pub fn div(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    if args.is_empty() {
        return Err(signal_error(vm, "PROGRAM-ERROR", Value::NIL));
    }
    if args.len() == 1 {
        let n = to_num(vm, args[0])?;
        let r = checked_div(vm, Num::Int(1), n, args[0])?;
        return Ok(Values::one(to_value(r)));
    }
    let mut acc = to_num(vm, args[0])?;
    for &a in &args[1..] {
        let n = to_num(vm, a)?;
        acc = checked_div(vm, acc, n, a)?;
    }
    Ok(Values::one(to_value(acc)))
}

fn compare_chain(vm: &mut Vm, args: &[Value], ok: fn(f64, f64) -> bool) -> Result<Values, Control> {
    if args.is_empty() {
        return Err(signal_error(vm, "PROGRAM-ERROR", Value::NIL));
    }
    let mut prev = as_f64(to_num(vm, args[0])?);
    for &a in &args[1..] {
        let cur = as_f64(to_num(vm, a)?);
        if !ok(prev, cur) {
            return Ok(Values::one(Value::NIL));
        }
        prev = cur;
    }
    Ok(Values::one(Value::T))
}

pub fn lt(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    compare_chain(vm, args, |a, b| a < b)
}
pub fn gt(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    compare_chain(vm, args, |a, b| a > b)
}
pub fn le(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    compare_chain(vm, args, |a, b| a <= b)
}
pub fn ge(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    compare_chain(vm, args, |a, b| a >= b)
}
pub fn num_eq(vm: &mut Vm, args: &[Value]) -> Result<Values, Control> {
    compare_chain(vm, args, |a, b| a == b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vm() -> Vm {
        chiba_lisp_core::boot::make_vm()
    }

    #[test]
    fn add_sums_fixnums() {
        let mut vm = vm();
        let r = add(
            &mut vm,
            &[Value::Fixnum(1), Value::Fixnum(2), Value::Fixnum(3)],
        )
        .unwrap();
        assert!(matches!(r.primary(), Value::Fixnum(6)));
    }

    #[test]
    fn add_with_no_args_is_zero() {
        let mut vm = vm();
        let r = add(&mut vm, &[]).unwrap();
        assert!(matches!(r.primary(), Value::Fixnum(0)));
    }

    #[test]
    fn add_promotes_to_float_when_mixed() {
        let mut vm = vm();
        let r = add(&mut vm, &[Value::Fixnum(1), Value::Float(0.5)]).unwrap();
        assert!(matches!(r.primary(), Value::Float(f) if f == 1.5));
    }

    #[test]
    fn sub_single_arg_negates() {
        let mut vm = vm();
        let r = sub(&mut vm, &[Value::Fixnum(5)]).unwrap();
        assert!(matches!(r.primary(), Value::Fixnum(-5)));
    }

    #[test]
    fn mul_multiplies() {
        let mut vm = vm();
        let r = mul(
            &mut vm,
            &[Value::Fixnum(2), Value::Fixnum(3), Value::Fixnum(4)],
        )
        .unwrap();
        assert!(matches!(r.primary(), Value::Fixnum(24)));
    }

    #[test]
    fn div_exact_stays_integer() {
        let mut vm = vm();
        let r = div(&mut vm, &[Value::Fixnum(6), Value::Fixnum(3)]).unwrap();
        assert!(matches!(r.primary(), Value::Fixnum(2)));
    }

    #[test]
    fn div_inexact_becomes_float() {
        let mut vm = vm();
        let r = div(&mut vm, &[Value::Fixnum(1), Value::Fixnum(2)]).unwrap();
        assert!(matches!(r.primary(), Value::Float(f) if f == 0.5));
    }

    #[test]
    fn div_by_zero_signals_error() {
        let mut vm = vm();
        assert!(div(&mut vm, &[Value::Fixnum(1), Value::Fixnum(0)]).is_err());
    }

    #[test]
    fn overflow_signals_error_instead_of_wrapping() {
        let mut vm = vm();
        assert!(add(&mut vm, &[Value::Fixnum(i64::MAX), Value::Fixnum(1)]).is_err());
    }

    #[test]
    fn comparison_chains() {
        let mut vm = vm();
        let r = lt(
            &mut vm,
            &[Value::Fixnum(1), Value::Fixnum(2), Value::Fixnum(3)],
        )
        .unwrap();
        assert!(r.primary().is_true());
        let r = lt(
            &mut vm,
            &[Value::Fixnum(1), Value::Fixnum(3), Value::Fixnum(2)],
        )
        .unwrap();
        assert!(!r.primary().is_true());
    }
}
