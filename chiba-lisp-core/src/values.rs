//! 多値。`multiple-value-call` / `multiple-value-prog1` などのために、
//! eval が返す値を単一値・複数値のどちらも表現できるようにする。
//!
//! 単一値が圧倒的多数なので `One` を持ち、通常の呼び出しでは確保が
//! 起きないようにする。

use crate::value::Value;

/// 多値。
#[derive(Debug)]
pub enum Values {
    One(Value),
    /// 0 値または 2 値以上。長さ1の `Multi` は作らない（`from_vec` が正規化する）。
    Multi(Vec<Value>),
}

impl Values {
    #[inline]
    pub const fn one(v: Value) -> Values {
        Values::One(v)
    }

    /// `(values)` — 0 値。
    #[inline]
    pub fn empty() -> Values {
        Values::Multi(Vec::new())
    }

    /// Vec から作る。1個なら `One` に正規化する。
    pub fn from_vec(mut vs: Vec<Value>) -> Values {
        if vs.len() == 1 {
            Values::One(vs.pop().unwrap())
        } else {
            Values::Multi(vs)
        }
    }

    /// 主値。0 値のときは nil。
    #[inline]
    pub fn primary(&self) -> Value {
        match self {
            Values::One(v) => *v,
            Values::Multi(vs) => vs.first().copied().unwrap_or(Value::NIL),
        }
    }

    /// 値の個数。
    #[inline]
    pub fn count(&self) -> usize {
        match self {
            Values::One(_) => 1,
            Values::Multi(vs) => vs.len(),
        }
    }

    /// n 番目の値。範囲外は nil（nth-value の意味論）。
    #[inline]
    pub fn nth(&self, n: usize) -> Value {
        match self {
            Values::One(v) => {
                if n == 0 {
                    *v
                } else {
                    Value::NIL
                }
            }
            Values::Multi(vs) => vs.get(n).copied().unwrap_or(Value::NIL),
        }
    }

    /// 全値をスライスで借りる。`One` は1要素スライスになる。
    /// GC の根登録はこれを使う。
    #[inline]
    pub fn as_slice(&self) -> &[Value] {
        match self {
            Values::One(v) => std::slice::from_ref(v),
            Values::Multi(vs) => vs.as_slice(),
        }
    }

    pub fn into_vec(self) -> Vec<Value> {
        match self {
            Values::One(v) => vec![v],
            Values::Multi(vs) => vs,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_has_primary_and_count_one() {
        let v = Values::one(Value::Fixnum(42));
        assert!(matches!(v.primary(), Value::Fixnum(42)));
        assert_eq!(v.count(), 1);
    }

    #[test]
    fn empty_has_nil_primary_but_zero_count() {
        let v = Values::empty();
        assert!(v.primary().is_nil());
        assert_eq!(v.count(), 0, "(values) と nil の1値は別物");
    }

    #[test]
    fn from_vec_normalizes_length_one_to_one() {
        let v = Values::from_vec(vec![Value::Fixnum(1)]);
        assert!(matches!(v, Values::One(_)));
        assert_eq!(v.count(), 1);
    }

    #[test]
    fn from_vec_keeps_multi_for_other_lengths() {
        let zero = Values::from_vec(vec![]);
        assert!(matches!(zero, Values::Multi(_)));
        assert_eq!(zero.count(), 0);

        let three = Values::from_vec(vec![Value::Fixnum(1), Value::Fixnum(2), Value::Fixnum(3)]);
        assert_eq!(three.count(), 3);
        assert!(matches!(three.nth(1), Value::Fixnum(2)));
        assert!(three.nth(9).is_nil(), "範囲外は nil");
    }

    #[test]
    fn as_slice_works_for_both_variants() {
        assert_eq!(Values::one(Value::Fixnum(1)).as_slice().len(), 1);
        assert_eq!(Values::empty().as_slice().len(), 0);
    }
}
