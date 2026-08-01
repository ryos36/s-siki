//! シンボル 1 個の中身と、それを保持するアリーナ。
//!
//! インターン（名前からシンボルを引く／作る）はパッケージの仕事なので
//! [`crate::package`] 側に置く。ここはシンボルセルの表現と生成だけを扱う。

use crate::package::PackageId;
use crate::special_op::SpecialOp;
use crate::value::{SymId, Value};

/// シンボル 1 個。値セル・関数セルは「浅い束縛」のカレント値を直接持つ
/// （動的束縛の退避・復元は呼び出し側が別途 `dyn_stack` で行う）。
pub struct SymbolCell {
    /// 名前。
    pub name: Box<[char]>,
    /// ホームパッケージ。`None` は uninterned（gensym / make-symbol）。
    pub package: Option<PackageId>,
    /// 値セル。`None` は未束縛（unbound-variable）。
    pub value: Option<Value>,
    /// 関数セル（`Object::Function` を指す `Value`）。`None` は未定義。
    pub function: Option<Value>,
    /// 関数セルの中身がマクロ関数であるか。
    pub is_macro: bool,
    /// `(setf foo)` 関数のセル。
    pub setf_function: Option<Value>,
    /// グローバルなシンボルマクロ（define-symbol-macro）。
    pub symbol_macro: Option<Value>,
    /// 特殊形式ならその種別。eval のディスパッチはここだけを見る。
    pub special_op: Option<SpecialOp>,
    /// property list。
    pub plist: Value,
    /// defvar / defparameter / proclaim special による special 宣言。
    pub special: bool,
    /// defconstant / nil / t / キーワード。setq すると program-error になる。
    pub constant: bool,
    /// 型指定子として使えるか（deftype / defstruct / defclass、将来用）。
    pub type_def: Option<Value>,
    /// GC の到達フラグ。
    pub marked: bool,
}

impl SymbolCell {
    pub fn new(name: &[char], package: Option<PackageId>) -> SymbolCell {
        SymbolCell {
            name: name.into(),
            package,
            value: None,
            function: None,
            is_macro: false,
            setf_function: None,
            symbol_macro: None,
            special_op: None,
            plist: Value::NIL,
            special: false,
            constant: false,
            type_def: None,
            marked: false,
        }
    }
}

pub struct SymbolArena {
    cells: Vec<SymbolCell>,
}

impl SymbolArena {
    pub fn new() -> SymbolArena {
        SymbolArena { cells: Vec::new() }
    }

    pub fn alloc(&mut self, cell: SymbolCell) -> SymId {
        let id = SymId(self.cells.len() as u32);
        self.cells.push(cell);
        id
    }

    /// uninterned シンボルを作る（package = None）。
    pub fn make_symbol(&mut self, name: &[char]) -> SymId {
        self.alloc(SymbolCell::new(name, None))
    }

    pub fn get(&self, id: SymId) -> &SymbolCell {
        &self.cells[id.0 as usize]
    }

    pub fn get_mut(&mut self, id: SymId) -> &mut SymbolCell {
        &mut self.cells[id.0 as usize]
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// 存在する全シンボルの識別子。mark 段階で package 経由の根を辿るのに使う。
    pub fn ids(&self) -> impl Iterator<Item = SymId> + '_ {
        (0..self.cells.len() as u32).map(SymId)
    }

    pub fn clear_marks(&mut self) {
        for c in &mut self.cells {
            c.marked = false;
        }
    }

    /// 到達済みとしてマークする。初めてのマークなら true。
    pub fn mark(&mut self, id: SymId) -> bool {
        let c = &mut self.cells[id.0 as usize];
        let first_time = !c.marked;
        c.marked = true;
        first_time
    }

    pub fn is_marked(&self, id: SymId) -> bool {
        self.cells[id.0 as usize].marked
    }

    pub fn marked_count(&self) -> usize {
        self.cells.iter().filter(|c| c.marked).count()
    }
}

impl Default for SymbolArena {
    fn default() -> SymbolArena {
        SymbolArena::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn make_symbol_is_uninterned() {
        let mut a = SymbolArena::new();
        let id = a.make_symbol(&chars("FOO"));
        assert_eq!(a.get(id).package, None);
        assert_eq!(a.get(id).name.as_ref(), chars("FOO").as_slice());
    }

    #[test]
    fn two_make_symbol_calls_with_same_name_are_distinct() {
        // uninterned なので、同名でも同一性は無い（gensym の前提）。
        let mut a = SymbolArena::new();
        let a1 = a.make_symbol(&chars("G"));
        let a2 = a.make_symbol(&chars("G"));
        assert_ne!(a1, a2);
    }

    #[test]
    fn fresh_symbol_is_unbound_and_not_special_op() {
        let mut a = SymbolArena::new();
        let id = a.make_symbol(&chars("X"));
        let cell = a.get(id);
        assert!(cell.value.is_none());
        assert!(cell.function.is_none());
        assert!(cell.special_op.is_none());
        assert!(!cell.constant);
        assert!(cell.plist.is_nil());
    }
}
