//! 値空間のアリーナ3本（cons・シンボル・その他オブジェクト）と GC の会計。
//!
//! 環境（`EnvArena`）は Value ではないのでここには含めない。`Vm` 直下の
//! 別フィールド（`Vm::envs`）に置く。

use crate::cons::ConsArena;
use crate::object::{LispString, ObjArena, Object};
use crate::symbol::{SymbolArena, SymbolCell};
use crate::value::{ConsId, EnvId, ObjId, SymId, Value};

/// GC が辿る参照の種別。mark 段階の作業リスト（`gray`）の要素。
#[derive(Clone, Copy)]
pub enum GcRef {
    Cons(ConsId),
    Sym(SymId),
    Obj(ObjId),
    Env(EnvId),
}

#[derive(Default)]
pub struct GcStats {
    pub cycles: u64,
    pub marked_cons: usize,
    pub marked_syms: usize,
    pub marked_objs: usize,
    pub alloc_since_gc: usize,
}

pub struct Heap {
    pub cons: ConsArena,
    pub syms: SymbolArena,
    pub objs: ObjArena,
    /// mark の作業リスト。再帰を避けて明示スタックで走査する。
    pub gray: Vec<GcRef>,
    pub stats: GcStats,
}

impl Heap {
    pub fn new() -> Heap {
        Heap {
            cons: ConsArena::new(),
            syms: SymbolArena::new(),
            objs: ObjArena::new(),
            gray: Vec::new(),
            stats: GcStats::default(),
        }
    }

    // ---- cons ----
    pub fn alloc_cons(&mut self, car: Value, cdr: Value) -> ConsId {
        self.stats.alloc_since_gc += 1;
        self.cons.alloc(car, cdr)
    }
    pub fn car(&self, c: ConsId) -> Value {
        self.cons.car(c)
    }
    pub fn cdr(&self, c: ConsId) -> Value {
        self.cons.cdr(c)
    }
    pub fn set_car(&mut self, c: ConsId, v: Value) {
        self.cons.set_car(c, v)
    }
    pub fn set_cdr(&mut self, c: ConsId, v: Value) {
        self.cons.set_cdr(c, v)
    }

    // ---- object ----
    pub fn alloc_object(&mut self, o: Object) -> ObjId {
        self.stats.alloc_since_gc += 1;
        self.objs.alloc(o)
    }
    pub fn object(&self, id: ObjId) -> &Object {
        self.objs.get(id)
    }
    pub fn object_mut(&mut self, id: ObjId) -> &mut Object {
        self.objs.get_mut(id)
    }

    /// 文字列生成のショートカット。
    pub fn alloc_string(&mut self, s: &str) -> ObjId {
        self.alloc_object(Object::Str(LispString {
            chars: s.chars().collect(),
        }))
    }
    pub fn string_chars(&self, id: ObjId) -> &[char] {
        match self.object(id) {
            Object::Str(s) => &s.chars,
            Object::Function(_) => panic!("文字列ではなく関数だった: {id:?}"),
        }
    }

    // ---- symbol ----
    pub fn alloc_symbol(&mut self, cell: SymbolCell) -> SymId {
        self.syms.alloc(cell)
    }
    pub fn symbol(&self, id: SymId) -> &crate::symbol::SymbolCell {
        self.syms.get(id)
    }
    pub fn symbol_mut(&mut self, id: SymId) -> &mut crate::symbol::SymbolCell {
        self.syms.get_mut(id)
    }
}

impl Default for Heap {
    fn default() -> Heap {
        Heap::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alloc_cons_and_read_back() {
        let mut h = Heap::new();
        let id = h.alloc_cons(Value::Fixnum(1), Value::NIL);
        assert!(matches!(h.car(id), Value::Fixnum(1)));
        assert!(h.cdr(id).is_nil());
    }

    #[test]
    fn alloc_string_round_trip() {
        let mut h = Heap::new();
        let id = h.alloc_string("hi");
        assert_eq!(h.string_chars(id), &['h', 'i']);
    }

    #[test]
    fn alloc_since_gc_counts_both_cons_and_object() {
        let mut h = Heap::new();
        h.alloc_cons(Value::NIL, Value::NIL);
        h.alloc_string("x");
        assert_eq!(h.stats.alloc_since_gc, 2);
    }
}
