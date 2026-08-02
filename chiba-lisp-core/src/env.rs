//! レキシカル環境。
//!
//! Common Lisp は Lisp-2（変数と関数で名前空間が別）だが、第3段階では
//! flet/labels/macrolet（関数の局所束縛）がまだ無いので、環境が持つ関数の
//! 名前空間はまだ無い。block名・go タグの名前空間は変数と同じ環境チェーンに
//! 相乗りさせる（`return-from`/`go` がネストした let の内側からでも
//! 正しく外側の block/tagbody を見つけられるようにするため）。
//!
//! special 変数（動的束縛）はここでは扱わない。`resolve_var` は環境の
//! チェーンを辿って見つからなければ `VarRef::Special` を返し、実際の値は
//! `SymbolCell::value`（浅い束縛）を直接見る。

use crate::control::{BlockId, TagId};
use crate::value::{EnvId, SymId, Value};

pub struct VarSlot {
    pub name: SymId,
    pub value: Value,
}

/// レキシカル環境 1 フレーム。
pub struct Env {
    pub parent: Option<EnvId>,
    pub vars: Vec<VarSlot>,
    /// block 名前空間: block 名 -> 識別子。
    pub blocks: Vec<(SymId, BlockId)>,
    /// go タグ名前空間: タグ（シンボルか整数、eq で比較） -> 識別子。
    pub tags: Vec<(Value, TagId)>,
    /// GC の到達フラグ。
    marked: bool,
}

impl Env {
    fn empty(parent: Option<EnvId>) -> Env {
        Env {
            parent,
            vars: Vec::new(),
            blocks: Vec::new(),
            tags: Vec::new(),
            marked: false,
        }
    }
}

pub struct EnvArena {
    envs: Vec<Env>,
}

impl EnvArena {
    pub fn new() -> EnvArena {
        EnvArena { envs: Vec::new() }
    }

    /// 空の環境を作る（`parent` はレキシカルに外側を指す。トップレベルは `None`）。
    pub fn alloc(&mut self, parent: Option<EnvId>) -> EnvId {
        let id = EnvId(self.envs.len() as u32);
        self.envs.push(Env::empty(parent));
        id
    }

    /// `parent` を親とし、`bindings` を変数として持つ環境を作る
    /// （`let`/`let*`/ラムダ呼び出しの引数束縛に使う）。
    pub fn extend(&mut self, parent: EnvId, bindings: Vec<(SymId, Value)>) -> EnvId {
        let id = EnvId(self.envs.len() as u32);
        let vars = bindings
            .into_iter()
            .map(|(name, value)| VarSlot { name, value })
            .collect();
        let mut env = Env::empty(Some(parent));
        env.vars = vars;
        self.envs.push(env);
        id
    }

    /// `parent` を親とし、1個の block 名だけを持つ環境を作る（`block` 用）。
    pub fn extend_block(&mut self, parent: EnvId, name: SymId, id: BlockId) -> EnvId {
        let new_id = EnvId(self.envs.len() as u32);
        let mut env = Env::empty(Some(parent));
        env.blocks.push((name, id));
        self.envs.push(env);
        new_id
    }

    /// `parent` を親とし、`tags` を go タグとして持つ環境を作る（`tagbody` 用）。
    pub fn extend_tags(&mut self, parent: EnvId, tags: Vec<(Value, TagId)>) -> EnvId {
        let new_id = EnvId(self.envs.len() as u32);
        let mut env = Env::empty(Some(parent));
        env.tags = tags;
        self.envs.push(env);
        new_id
    }

    pub fn get(&self, id: EnvId) -> &Env {
        &self.envs[id.0 as usize]
    }

    pub fn get_mut(&mut self, id: EnvId) -> &mut Env {
        &mut self.envs[id.0 as usize]
    }

    pub fn len(&self) -> usize {
        self.envs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.envs.is_empty()
    }

    pub fn clear_marks(&mut self) {
        for e in &mut self.envs {
            e.marked = false;
        }
    }

    pub fn mark(&mut self, id: EnvId) -> bool {
        let e = &mut self.envs[id.0 as usize];
        let first_time = !e.marked;
        e.marked = true;
        first_time
    }

    pub fn is_marked(&self, id: EnvId) -> bool {
        self.envs[id.0 as usize].marked
    }
}

impl Default for EnvArena {
    fn default() -> EnvArena {
        EnvArena::new()
    }
}

/// 変数参照の解決結果。
pub enum VarRef {
    /// レキシカルに見つかった。環境と、その環境内でのスロット番号。
    Lexical(EnvId, usize),
    /// レキシカルに見つからなかった。シンボルの値セル（浅い束縛）を見る。
    /// declare/defvar による special 宣言の有無は今は区別しない
    /// （宣言の仕組み自体が未実装なので、レキシカルに無ければ全て special
    /// 相当として扱う）。
    Special(SymId),
}

/// `sym` を `env` から辿って探す。レキシカルに見つからなければ
/// `VarRef::Special` を返す（`resolve_var` 自体は失敗しない）。
pub fn resolve_var(envs: &EnvArena, env: EnvId, sym: SymId) -> VarRef {
    let mut cur = Some(env);
    while let Some(id) = cur {
        let e = envs.get(id);
        if let Some(i) = e.vars.iter().position(|slot| slot.name == sym) {
            return VarRef::Lexical(id, i);
        }
        cur = e.parent;
    }
    VarRef::Special(sym)
}

/// `name` という block 名を `env` から辿って探す。レキシカルに見えなければ
/// `None`（`return-from` する block がそもそも見えていないので program-error）。
pub fn resolve_block(envs: &EnvArena, env: EnvId, name: SymId) -> Option<BlockId> {
    let mut cur = Some(env);
    while let Some(id) = cur {
        let e = envs.get(id);
        if let Some((_, block)) = e.blocks.iter().find(|(n, _)| *n == name) {
            return Some(*block);
        }
        cur = e.parent;
    }
    None
}

/// `tag` という go タグを `env` から辿って探す（eq 比較）。
pub fn resolve_tag(envs: &EnvArena, env: EnvId, tag: Value) -> Option<TagId> {
    let mut cur = Some(env);
    while let Some(id) = cur {
        let e = envs.get(id);
        if let Some((_, t)) = e.tags.iter().find(|(v, _)| v.is_eq(tag)) {
            return Some(*t);
        }
        cur = e.parent;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extend_binds_variables_visible_via_resolve() {
        let mut envs = EnvArena::new();
        let root = envs.alloc(None);
        let x = SymId(100);
        let child = envs.extend(root, vec![(x, Value::Fixnum(5))]);

        match resolve_var(&envs, child, x) {
            VarRef::Lexical(e, i) => assert!(matches!(envs.get(e).vars[i].value, Value::Fixnum(5))),
            VarRef::Special(_) => panic!("レキシカルに見つかるはず"),
        }
    }

    #[test]
    fn resolve_walks_up_to_parent() {
        let mut envs = EnvArena::new();
        let root = envs.alloc(None);
        let x = SymId(100);
        let outer = envs.extend(root, vec![(x, Value::Fixnum(1))]);
        let inner = envs.extend(outer, vec![]);

        match resolve_var(&envs, inner, x) {
            VarRef::Lexical(e, _) => assert_eq!(e, outer),
            VarRef::Special(_) => panic!("親環境で見つかるはず"),
        }
    }

    #[test]
    fn inner_binding_shadows_outer() {
        let mut envs = EnvArena::new();
        let root = envs.alloc(None);
        let x = SymId(100);
        let outer = envs.extend(root, vec![(x, Value::Fixnum(1))]);
        let inner = envs.extend(outer, vec![(x, Value::Fixnum(2))]);

        match resolve_var(&envs, inner, x) {
            VarRef::Lexical(e, i) => {
                assert_eq!(e, inner);
                assert!(matches!(envs.get(e).vars[i].value, Value::Fixnum(2)));
            }
            VarRef::Special(_) => panic!("レキシカルに見つかるはず"),
        }
    }

    #[test]
    fn unbound_falls_back_to_special() {
        let mut envs = EnvArena::new();
        let root = envs.alloc(None);
        let y = SymId(200);
        assert!(matches!(resolve_var(&envs, root, y), VarRef::Special(_)));
    }
}
