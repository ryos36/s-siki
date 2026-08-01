//! Lisp の値そのものと、ヒープ上のオブジェクトを指す添字型。
//!
//! 値は arena（Vec）に置き、添字（ハンドル）で参照する。Rust のスタックを
//! 走査して GC の根を見つける方法が使えないため、根はシャドースタック
//! （[`crate::gc::RootStack`]）で明示的に管理する。

/// cons セルの識別子。cons アリーナの添字。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ConsId(pub u32);

/// シンボルの識別子。シンボルアリーナの添字。
/// `SymId::NIL` が `0`、`SymId::T` が `1` に固定される（ブート時に最初に確保する）。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct SymId(pub u32);

/// cons でもシンボルでもないヒープオブジェクト（文字列など）の識別子。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ObjId(pub u32);

/// レキシカル環境の識別子。第3段階（環境の実装）まで型だけを先に置く。
/// Value のバリアントではないので値空間には現れない。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct EnvId(pub u32);

impl SymId {
    pub const NIL: SymId = SymId(0);
    pub const T: SymId = SymId(1);
}

/// 処理系内部専用のマーカー。ユーザコードの値としては見えてはいけない。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Marker {
    /// シンボルの値セル・関数セルが未束縛であることを示す。
    Unbound,
    /// StressPoison が解放済みセルに書き込む墓標。読み出すと panic する。
    Poison,
}

/// Lisp の値 1 個。16 バイト・Copy。
///
/// `nil` は独立したバリアントではなく `Value::Symbol(SymId::NIL)`。真偽判定や
/// リスト終端判定は必ず `is_nil` / `is_cons` などの述語 API を通し、呼び出し側が
/// enum を直接 match しない（nil の特別扱いを 1 箇所に閉じ込める）。
#[derive(Clone, Copy, Debug)]
pub enum Value {
    Symbol(SymId),
    Cons(ConsId),
    Fixnum(i64),
    Float(f64),
    Char(char),
    Object(ObjId),
    Marker(Marker),
}

// Value が 16 バイトに収まることをコンパイル時に固定する。
const _: () = assert!(core::mem::size_of::<Value>() == 16);

impl Value {
    pub const NIL: Value = Value::Symbol(SymId::NIL);
    pub const T: Value = Value::Symbol(SymId::T);
    pub const UNBOUND: Value = Value::Marker(Marker::Unbound);

    #[inline]
    pub fn is_nil(self) -> bool {
        matches!(self, Value::Symbol(SymId::NIL))
    }

    #[inline]
    pub fn is_true(self) -> bool {
        !self.is_nil()
    }

    #[inline]
    pub fn is_cons(self) -> bool {
        matches!(self, Value::Cons(_))
    }

    #[inline]
    pub fn is_atom(self) -> bool {
        !self.is_cons()
    }

    /// proper/dotted を問わず「nil か cons」。
    #[inline]
    pub fn is_listp(self) -> bool {
        self.is_nil() || self.is_cons()
    }

    #[inline]
    pub fn is_symbol(self) -> bool {
        matches!(self, Value::Symbol(_))
    }

    #[inline]
    pub fn is_number(self) -> bool {
        matches!(self, Value::Fixnum(_) | Value::Float(_))
    }

    #[inline]
    pub fn as_cons(self) -> Option<ConsId> {
        match self {
            Value::Cons(c) => Some(c),
            _ => None,
        }
    }

    #[inline]
    pub fn as_symbol(self) -> Option<SymId> {
        match self {
            Value::Symbol(s) => Some(s),
            _ => None,
        }
    }

    #[inline]
    pub fn as_object(self) -> Option<ObjId> {
        match self {
            Value::Object(o) => Some(o),
            _ => None,
        }
    }

    /// Common Lisp の eq。`std::cmp::PartialEq::eq` と紛らわしいので
    /// `is_eq` という名前にする（`Value` は構造的等価性ではなく同一性の
    /// 比較しか持たないため、あえて `PartialEq` は実装しない）。
    /// 浮動小数はビット比較する（Common Lisp の仕様上 eq の結果自体は
    /// 未規定だが、処理系内で一貫させるため）。
    pub fn is_eq(self, other: Value) -> bool {
        match (self, other) {
            (Value::Symbol(a), Value::Symbol(b)) => a == b,
            (Value::Cons(a), Value::Cons(b)) => a == b,
            (Value::Object(a), Value::Object(b)) => a == b,
            (Value::Fixnum(a), Value::Fixnum(b)) => a == b,
            (Value::Char(a), Value::Char(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a.to_bits() == b.to_bits(),
            (Value::Marker(a), Value::Marker(b)) => a == b,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nil_is_symbol_zero() {
        assert!(Value::NIL.is_nil());
        assert!(Value::NIL.is_symbol());
        assert_eq!(Value::NIL.as_symbol(), Some(SymId::NIL));
        assert!(!Value::NIL.is_true());
    }

    #[test]
    fn t_is_true_and_not_nil() {
        assert!(!Value::T.is_nil());
        assert!(Value::T.is_true());
    }

    #[test]
    fn nil_and_cons_are_listp_others_are_not() {
        assert!(Value::NIL.is_listp());
        assert!(Value::Cons(ConsId(0)).is_listp());
        assert!(!Value::Fixnum(0).is_listp());
    }

    #[test]
    fn eq_compares_by_identity_not_by_float_value() {
        assert!(Value::Fixnum(1).is_eq(Value::Fixnum(1)));
        assert!(!Value::Fixnum(1).is_eq(Value::Fixnum(2)));
        // eq は同じ ConsId でなければ真にならない（値が同じでも別セルなら偽）。
        assert!(Value::Cons(ConsId(0)).is_eq(Value::Cons(ConsId(0))));
        assert!(!Value::Cons(ConsId(0)).is_eq(Value::Cons(ConsId(1))));
        // 型が違えば偽。
        assert!(!Value::Fixnum(0).is_eq(Value::NIL));
    }

    #[test]
    fn eq_on_float_is_bitwise() {
        assert!(Value::Float(1.5).is_eq(Value::Float(1.5)));
        // NaN 同士でもビット表現が一致すれば eq（Common Lisp の eq に値の比較意味論はない）。
        let nan = f64::NAN;
        assert!(Value::Float(nan).is_eq(Value::Float(nan)));
    }
}
