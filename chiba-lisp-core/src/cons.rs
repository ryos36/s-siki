//! cons セルのアリーナ。
//!
//! 解放（sweep）はまだ実装しない。確保は常に新しいスロットを追加する。
//! sweep を入れる段階で、解放済みスロットの再利用リストをここに足す。

use crate::value::{ConsId, Value};

/// cons セル 1 個（car・cdr の組）。
#[derive(Clone, Copy, Debug)]
pub struct Cons {
    pub car: Value,
    pub cdr: Value,
}

/// アリーナのスロット状態。sweep が入るまでは常に `Live`。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CellState {
    Live,
    /// StressPoison が sweep 時に置く状態（第1段階では未使用）。
    Freed,
}

pub struct ConsArena {
    cells: Vec<Cons>,
    state: Vec<CellState>,
    /// 直近の mark 段階での到達フラグ。collect のたびにリセットされる。
    marked: Vec<bool>,
}

impl ConsArena {
    pub fn new() -> ConsArena {
        ConsArena {
            cells: Vec::new(),
            state: Vec::new(),
            marked: Vec::new(),
        }
    }

    pub fn alloc(&mut self, car: Value, cdr: Value) -> ConsId {
        let id = ConsId(self.cells.len() as u32);
        self.cells.push(Cons { car, cdr });
        self.state.push(CellState::Live);
        self.marked.push(false);
        id
    }

    fn index(&self, id: ConsId) -> usize {
        id.0 as usize
    }

    /// セルが生存しているか（`Poisoned` でないか）。範囲外は false。
    pub fn is_live(&self, id: ConsId) -> bool {
        self.state
            .get(self.index(id))
            .is_some_and(|s| *s == CellState::Live)
    }

    pub fn car(&self, id: ConsId) -> Value {
        self.assert_live(id);
        self.cells[self.index(id)].car
    }

    pub fn cdr(&self, id: ConsId) -> Value {
        self.assert_live(id);
        self.cells[self.index(id)].cdr
    }

    pub fn set_car(&mut self, id: ConsId, v: Value) {
        self.assert_live(id);
        let i = self.index(id);
        self.cells[i].car = v;
    }

    pub fn set_cdr(&mut self, id: ConsId, v: Value) {
        self.assert_live(id);
        let i = self.index(id);
        self.cells[i].cdr = v;
    }

    fn assert_live(&self, id: ConsId) {
        assert!(
            self.is_live(id),
            "解放済み・存在しない cons を参照した: {id:?}"
        );
    }

    /// mark 段階の入口: 全セルの到達フラグを下ろす。
    pub fn clear_marks(&mut self) {
        self.marked.fill(false);
    }

    /// 到達済みとしてマークする。初めてのマークなら true（呼び出し側はこれで
    /// 「まだ子を辿っていないので gray に積む」かどうかを判断する）。
    pub fn mark(&mut self, id: ConsId) -> bool {
        let i = self.index(id);
        let first_time = !self.marked[i];
        self.marked[i] = true;
        first_time
    }

    pub fn is_marked(&self, id: ConsId) -> bool {
        self.marked[self.index(id)]
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// mark 済みセルの数。GcStats の照合に使う。
    pub fn marked_count(&self) -> usize {
        self.marked.iter().filter(|m| **m).count()
    }
}

impl Default for ConsArena {
    fn default() -> ConsArena {
        ConsArena::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alloc_then_car_cdr() {
        let mut a = ConsArena::new();
        let id = a.alloc(Value::Fixnum(1), Value::Fixnum(2));
        assert!(matches!(a.car(id), Value::Fixnum(1)));
        assert!(matches!(a.cdr(id), Value::Fixnum(2)));
    }

    #[test]
    fn set_car_set_cdr_mutate_in_place() {
        let mut a = ConsArena::new();
        let id = a.alloc(Value::NIL, Value::NIL);
        a.set_car(id, Value::Fixnum(42));
        a.set_cdr(id, Value::Fixnum(7));
        assert!(matches!(a.car(id), Value::Fixnum(42)));
        assert!(matches!(a.cdr(id), Value::Fixnum(7)));
    }

    #[test]
    #[should_panic(expected = "解放済み")]
    fn accessing_out_of_range_id_panics() {
        let a = ConsArena::new();
        a.car(ConsId(0));
    }

    #[test]
    fn mark_is_idempotent_and_reports_first_time() {
        let mut a = ConsArena::new();
        let id = a.alloc(Value::NIL, Value::NIL);
        assert!(!a.is_marked(id));
        assert!(a.mark(id), "初回は true");
        assert!(!a.mark(id), "2回目は false（既にマーク済み）");
        assert!(a.is_marked(id));
    }

    #[test]
    fn clear_marks_resets_all() {
        let mut a = ConsArena::new();
        let id = a.alloc(Value::NIL, Value::NIL);
        a.mark(id);
        a.clear_marks();
        assert!(!a.is_marked(id));
    }
}
