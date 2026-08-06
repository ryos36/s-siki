//! レキシカル環境。
//!
//! Common Lisp は Lisp-2（変数と関数で名前空間が別）。`functions` が
//! flet/labels/macrolet 用の関数の名前空間（変数とは別のチェーン走査）。
//! block名・go タグの名前空間は変数と同じ環境チェーンに相乗りさせる
//! （`return-from`/`go` がネストした let の内側からでも正しく外側の
//! block/tagbody を見つけられるようにするため）。
//!
//! `symbol_macros` は symbol-macrolet 用。変数と同じ環境チェーンを
//! 1レベルずつ揃って辿る必要がある（`(symbol-macrolet ((x 10)) (let ((x
//! 5)) x))` で内側の let が正しく勝つように）ので、`resolve_var` が
//! `vars` と同じループの中でこちらも見る。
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
    /// 関数の名前空間（flet/labels/macrolet）: 名前 -> 関数値。
    /// macrolet で定義したものは、その `Object::Function` の `kind` が
    /// `Macro` になる（マクロかどうかは値そのものが持つ）。
    pub functions: Vec<(SymId, Value)>,
    /// symbol-macrolet の局所シンボルマクロ: 名前 -> 展開フォーム
    /// （未評価のコード）。
    pub symbol_macros: Vec<(SymId, Value)>,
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
            functions: Vec::new(),
            symbol_macros: Vec::new(),
            marked: false,
        }
    }
}

/// アリーナのスロット状態。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EnvCellState {
    Live,
    /// sweep で解放済み。再利用リストに載っている。
    Freed,
}

pub struct EnvArena {
    envs: Vec<Env>,
    state: Vec<EnvCellState>,
    /// sweep が解放したスロットの再利用リスト。
    free_list: Vec<u32>,
}

impl EnvArena {
    pub fn new() -> EnvArena {
        EnvArena {
            envs: Vec::new(),
            state: Vec::new(),
            free_list: Vec::new(),
        }
    }

    /// `env` を新規スロットとして確保するか、再利用リストの空きに入れる。
    fn push_env(&mut self, env: Env) -> EnvId {
        if let Some(idx) = self.free_list.pop() {
            let i = idx as usize;
            self.envs[i] = env;
            self.state[i] = EnvCellState::Live;
            return EnvId(idx);
        }
        let id = EnvId(self.envs.len() as u32);
        self.envs.push(env);
        self.state.push(EnvCellState::Live);
        id
    }

    /// 空の環境を作る（`parent` はレキシカルに外側を指す。トップレベルは `None`）。
    pub fn alloc(&mut self, parent: Option<EnvId>) -> EnvId {
        self.push_env(Env::empty(parent))
    }

    /// `parent` を親とし、`bindings` を変数として持つ環境を作る
    /// （`let`/`let*`/ラムダ呼び出しの引数束縛に使う）。
    pub fn extend(&mut self, parent: EnvId, bindings: Vec<(SymId, Value)>) -> EnvId {
        let vars = bindings
            .into_iter()
            .map(|(name, value)| VarSlot { name, value })
            .collect();
        let mut env = Env::empty(Some(parent));
        env.vars = vars;
        self.push_env(env)
    }

    /// `parent` を親とし、1個の block 名だけを持つ環境を作る（`block` 用）。
    pub fn extend_block(&mut self, parent: EnvId, name: SymId, id: BlockId) -> EnvId {
        let mut env = Env::empty(Some(parent));
        env.blocks.push((name, id));
        self.push_env(env)
    }

    /// `parent` を親とし、`tags` を go タグとして持つ環境を作る（`tagbody` 用）。
    pub fn extend_tags(&mut self, parent: EnvId, tags: Vec<(Value, TagId)>) -> EnvId {
        let mut env = Env::empty(Some(parent));
        env.tags = tags;
        self.push_env(env)
    }

    /// `parent` を親とし、`bindings` を関数として持つ環境を作る
    /// （`flet`/`labels`/`macrolet` 用）。
    pub fn extend_functions(&mut self, parent: EnvId, bindings: Vec<(SymId, Value)>) -> EnvId {
        let mut env = Env::empty(Some(parent));
        env.functions = bindings;
        self.push_env(env)
    }

    /// `parent` を親とし、`bindings` をシンボルマクロとして持つ環境を作る
    /// （`symbol-macrolet` 用）。
    pub fn extend_symbol_macros(&mut self, parent: EnvId, bindings: Vec<(SymId, Value)>) -> EnvId {
        let mut env = Env::empty(Some(parent));
        env.symbol_macros = bindings;
        self.push_env(env)
    }

    fn index(&self, id: EnvId) -> usize {
        id.0 as usize
    }

    /// 環境が生存しているか（sweep で解放されていないか）。範囲外は false。
    pub fn is_live(&self, id: EnvId) -> bool {
        self.state
            .get(self.index(id))
            .is_some_and(|s| *s == EnvCellState::Live)
    }

    fn assert_live(&self, id: EnvId) {
        assert!(
            self.is_live(id),
            "解放済み・存在しない環境を参照した: {id:?}"
        );
    }

    pub fn get(&self, id: EnvId) -> &Env {
        self.assert_live(id);
        &self.envs[self.index(id)]
    }

    pub fn get_mut(&mut self, id: EnvId) -> &mut Env {
        self.assert_live(id);
        let i = self.index(id);
        &mut self.envs[i]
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

    /// mark 済みでない `Live` 環境を `Freed` にし、再利用リストへ積む。
    /// 戻り値は今回解放した個数。
    pub fn sweep(&mut self) -> usize {
        let mut freed = 0;
        for i in 0..self.envs.len() {
            if self.state[i] == EnvCellState::Live && !self.envs[i].marked {
                self.state[i] = EnvCellState::Freed;
                self.envs[i] = Env::empty(None);
                self.free_list.push(i as u32);
                freed += 1;
            }
        }
        freed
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
    /// レキシカルなシンボルマクロとして見つかった（symbol-macrolet）。
    /// 値は展開フォーム（未評価のコード）。呼び出し側が参照位置の env で
    /// 評価し直す。
    LexicalSymbolMacro(Value),
    /// レキシカルに見つからなかった。シンボルの値セル（浅い束縛）を見る。
    /// declare/defvar による special 宣言の有無は今は区別しない
    /// （宣言の仕組み自体が未実装なので、レキシカルに無ければ全て special
    /// 相当として扱う）。
    Special(SymId),
}

/// `sym` を `env` から辿って探す。レキシカルに見つからなければ
/// `VarRef::Special` を返す（`resolve_var` 自体は失敗しない）。
///
/// `vars` と `symbol_macros` は同じ名前空間として扱う（`let` と
/// `symbol-macrolet` が同じ環境チェーンの各段で競合しうるので、片方だけを
/// 全段先に見てしまうと内側の `let` が外側のシンボルマクロに負けてしまう）。
pub fn resolve_var(envs: &EnvArena, env: EnvId, sym: SymId) -> VarRef {
    let mut cur = Some(env);
    while let Some(id) = cur {
        let e = envs.get(id);
        if let Some(i) = e.vars.iter().position(|slot| slot.name == sym) {
            return VarRef::Lexical(id, i);
        }
        if let Some((_, expansion)) = e.symbol_macros.iter().find(|(n, _)| *n == sym) {
            return VarRef::LexicalSymbolMacro(*expansion);
        }
        cur = e.parent;
    }
    VarRef::Special(sym)
}

/// 関数参照の解決結果。
pub enum FunctionRef {
    /// レキシカルに見つかった（flet/labels/macrolet）。
    Lexical(Value),
    /// レキシカルに見つからなかった。シンボルの関数セル（グローバル）を見る。
    Global,
}

/// `sym` を `env` の関数の名前空間から辿って探す。
pub fn resolve_function(envs: &EnvArena, env: EnvId, sym: SymId) -> FunctionRef {
    let mut cur = Some(env);
    while let Some(id) = cur {
        let e = envs.get(id);
        if let Some((_, f)) = e.functions.iter().find(|(n, _)| *n == sym) {
            return FunctionRef::Lexical(*f);
        }
        cur = e.parent;
    }
    FunctionRef::Global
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
            _ => panic!("レキシカルに見つかるはず"),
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
            _ => panic!("親環境で見つかるはず"),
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
            _ => panic!("レキシカルに見つかるはず"),
        }
    }

    #[test]
    fn unbound_falls_back_to_special() {
        let mut envs = EnvArena::new();
        let root = envs.alloc(None);
        let y = SymId(200);
        assert!(matches!(resolve_var(&envs, root, y), VarRef::Special(_)));
    }

    #[test]
    fn symbol_macro_resolves_when_not_shadowed() {
        let mut envs = EnvArena::new();
        let root = envs.alloc(None);
        let x = SymId(100);
        let env = envs.extend_symbol_macros(root, vec![(x, Value::Fixnum(10))]);

        match resolve_var(&envs, env, x) {
            VarRef::LexicalSymbolMacro(v) => assert!(matches!(v, Value::Fixnum(10))),
            _ => panic!("シンボルマクロとして見つかるはず"),
        }
    }

    #[test]
    fn symbol_macro_is_shadowed_by_a_nearer_ordinary_binding() {
        // (symbol-macrolet ((x 10)) (let ((x 5)) x)) は内側の let が勝つ。
        let mut envs = EnvArena::new();
        let root = envs.alloc(None);
        let x = SymId(100);
        let outer = envs.extend_symbol_macros(root, vec![(x, Value::Fixnum(10))]);
        let inner = envs.extend(outer, vec![(x, Value::Fixnum(5))]);

        match resolve_var(&envs, inner, x) {
            VarRef::Lexical(e, i) => assert!(matches!(envs.get(e).vars[i].value, Value::Fixnum(5))),
            _ => panic!("内側の通常束縛が勝つはず"),
        }
    }

    #[test]
    fn resolve_function_finds_lexical_bindings_and_falls_back_to_global() {
        let mut envs = EnvArena::new();
        let root = envs.alloc(None);
        let f = SymId(300);
        let placeholder = Value::Fixnum(1); // テストではダミー値で十分。
        let env = envs.extend_functions(root, vec![(f, placeholder)]);

        assert!(matches!(
            resolve_function(&envs, env, f),
            FunctionRef::Lexical(Value::Fixnum(1))
        ));
        let other = SymId(301);
        assert!(matches!(
            resolve_function(&envs, env, other),
            FunctionRef::Global
        ));
    }

    #[test]
    fn sweep_frees_unmarked_live_envs_and_keeps_marked_ones() {
        let mut envs = EnvArena::new();
        let root = envs.alloc(None);
        let keep = envs.alloc(Some(root));
        let drop_me = envs.alloc(Some(root));
        // 実際の Vm では global_env が常に mark されるのにならい、root も
        // mark しておく。drop_me だけ mark しない。
        envs.mark(root);
        envs.mark(keep);

        assert_eq!(envs.sweep(), 1);
        assert!(envs.is_live(root));
        assert!(envs.is_live(keep));
        assert!(!envs.is_live(drop_me));
    }

    #[test]
    fn alloc_reuses_a_freed_env_slot() {
        let mut envs = EnvArena::new();
        let root = envs.alloc(None);
        envs.mark(root);
        let first = envs.alloc(Some(root));
        envs.sweep(); // first は mark していないので解放される。root は残る。
        assert!(envs.is_live(root));
        assert!(!envs.is_live(first));

        let second = envs.alloc(Some(root));
        assert_eq!(second, first, "解放済みスロットを再利用するはず");
        assert!(envs.is_live(second));
    }
}
