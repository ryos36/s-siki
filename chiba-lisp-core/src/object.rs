//! cons / シンボル以外のヒープオブジェクト。
//!
//! 文字列と関数を持つ。ベクタ・ハッシュ表・構造体などは対応する段階
//! （データ型）で `Object` にバリアントを足していく。

use crate::function::Function;
use crate::value::ObjId;

/// cons でもシンボルでもないヒープオブジェクト。
pub enum Object {
    /// 文字列。`(setf (char s i))` を正しく扱えるよう `Vec<char>` で持つ。
    Str(LispString),
    /// クロージャ・組み込み関数。
    Function(Function),
}

pub struct LispString {
    pub chars: Vec<char>,
}

/// アリーナのスロット状態。sweep が入るまでは常に `Live`。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ObjCellState {
    Live,
    /// StressPoison が sweep 時に置く状態（第1段階では未使用）。
    Freed,
}

pub struct ObjArena {
    objs: Vec<Object>,
    state: Vec<ObjCellState>,
    marked: Vec<bool>,
}

impl ObjArena {
    pub fn new() -> ObjArena {
        ObjArena {
            objs: Vec::new(),
            state: Vec::new(),
            marked: Vec::new(),
        }
    }

    pub fn alloc(&mut self, o: Object) -> ObjId {
        let id = ObjId(self.objs.len() as u32);
        self.objs.push(o);
        self.state.push(ObjCellState::Live);
        self.marked.push(false);
        id
    }

    fn index(&self, id: ObjId) -> usize {
        id.0 as usize
    }

    pub fn is_live(&self, id: ObjId) -> bool {
        self.state
            .get(self.index(id))
            .is_some_and(|s| *s == ObjCellState::Live)
    }

    pub fn get(&self, id: ObjId) -> &Object {
        self.assert_live(id);
        &self.objs[self.index(id)]
    }

    pub fn get_mut(&mut self, id: ObjId) -> &mut Object {
        self.assert_live(id);
        let i = self.index(id);
        &mut self.objs[i]
    }

    fn assert_live(&self, id: ObjId) {
        assert!(
            self.is_live(id),
            "解放済み・存在しないオブジェクトを参照した: {id:?}"
        );
    }

    pub fn clear_marks(&mut self) {
        self.marked.fill(false);
    }

    pub fn mark(&mut self, id: ObjId) -> bool {
        let i = self.index(id);
        let first_time = !self.marked[i];
        self.marked[i] = true;
        first_time
    }

    pub fn is_marked(&self, id: ObjId) -> bool {
        self.marked[self.index(id)]
    }

    pub fn len(&self) -> usize {
        self.objs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.objs.is_empty()
    }

    pub fn marked_count(&self) -> usize {
        self.marked.iter().filter(|m| **m).count()
    }
}

impl Default for ObjArena {
    fn default() -> ObjArena {
        ObjArena::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alloc_string_and_read_back() {
        let mut a = ObjArena::new();
        let id = a.alloc(Object::Str(LispString {
            chars: "hi".chars().collect(),
        }));
        match a.get(id) {
            Object::Str(s) => assert_eq!(s.chars, vec!['h', 'i']),
            Object::Function(_) => panic!("Str のはず"),
        }
    }

    #[test]
    #[should_panic(expected = "解放済み")]
    fn accessing_out_of_range_id_panics() {
        let a = ObjArena::new();
        a.get(ObjId(0));
    }
}
