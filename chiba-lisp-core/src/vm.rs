//! 処理系の状態全体。第1段階では値・ヒープ・GC・シンボル・パッケージだけを持つ。
//! 環境・呼び出しフレーム・特殊形式のディスパッチ表は、評価器を作る段階で足す。

use crate::control::ExitPoint;
use crate::env::EnvArena;
use crate::gc::{GcPolicy, RootStack};
use crate::heap::Heap;
use crate::object::Object;
use crate::package::{InternStatus, PackageId, PackageTable};
use crate::special_op::SpecialTable;
use crate::symbol::SymbolCell;
use crate::value::{ConsId, EnvId, SymId, Value};

pub struct Vm {
    pub heap: Heap,
    pub packages: PackageTable,
    /// レキシカル環境。cons/symbol/object とは別の添字空間なので Heap の外に置く
    /// （`resolve_var` が `&Heap` と `&EnvArena` を同時に借りられるようにする）。
    pub envs: EnvArena,
    /// トップレベルの環境。束縛を持たない `envs` の根で、常に生存する。
    pub global_env: EnvId,
    pub roots: RootStack,
    pub gc: GcPolicy,
    pub gc_threshold: usize,
    pub gensym_counter: u64,
    /// 特殊形式のディスパッチ表。chiba-lisp が起動時に埋める
    /// （core は個々の特殊形式の意味を知らない）。
    pub specials: SpecialTable,
    /// eval の再帰の深さ。暴走（無限再帰）を Rust のスタックオーバーフローで
    /// 落ちる前に検出するためだけの簡易な上限。
    pub depth: usize,
    pub max_depth: usize,
    /// 動的に生きている block/tagbody/catch の出口。抜けた時点で truncate される。
    pub exits: Vec<ExitPoint>,
    pub next_block: u64,
    pub next_tagbody: u64,
    /// `load-time-value` が1度だけ評価するためのキャッシュ。キーはその
    /// 出現そのもの（`(load-time-value form)` の引数リストの cons セル、
    /// つまりソース上の同じ場所を指す ConsId）。同じ関数本体が何度も
    /// 呼ばれても、同じ ConsId なのでキャッシュが効く。cons/object/env の
    /// sweep は実装済みだが、このキャッシュ自体は対象にしておらず、
    /// 全エントリを常時生存扱いにしている（mark.rs 参照）。
    pub load_time_values: Vec<(ConsId, Value)>,
    /// `handler-bind`/`handler-case` が積むハンドラフレームのスタック。
    /// フレーム1個が1つの `handler-bind`（または `handler-case` が内部で
    /// 合成するそれ相当のもの）に対応し、中身は
    /// `(コンディション型指定子, ハンドラ関数)` の並び。`signal_error` が
    /// 内側のフレームから順に一致するハンドラを探して呼ぶ。
    pub handlers: Vec<Vec<(Value, Value)>>,
}

impl Vm {
    pub fn new() -> Vm {
        let mut heap = Heap::new();
        // NIL(SymId(0))・T(SymId(1)) は値表現の公理（Value::NIL / Value::T が
        // 前提にしている）なので、パッケージへの登録（boot::make_vm が行う）
        // を待たず、Vm を作った時点で必ず実体を確保しておく。
        let nil = alloc_self_evaluating(&mut heap, "NIL");
        debug_assert_eq!(nil, SymId::NIL, "NIL は必ず最初に確保される");
        let t = alloc_self_evaluating(&mut heap, "T");
        debug_assert_eq!(t, SymId::T, "T は必ず2番目に確保される");

        let mut envs = EnvArena::new();
        let global_env = envs.alloc(None);

        Vm {
            heap,
            packages: PackageTable::new(),
            envs,
            global_env,
            roots: RootStack::default(),
            gc: GcPolicy::Off,
            gc_threshold: 4096,
            gensym_counter: 0,
            specials: SpecialTable::empty(),
            depth: 0,
            max_depth: 2000,
            exits: Vec::new(),
            next_block: 0,
            next_tagbody: 0,
            load_time_values: Vec::new(),
            handlers: Vec::new(),
        }
    }

    /// 安全点その1（Alloc）を通してから cons する。`car`・`cdr` は
    /// まだどこにも根付いていないかもしれない（呼び出し側が組み立て中の
    /// 値であることが多い）ので、安全点を通す前に自分で根へ積んでおく
    /// （sweep が動くようになった今、ここを怠ると安全点で拾われずに
    /// 解放されうる）。
    pub fn cons(&mut self, car: Value, cdr: Value) -> Value {
        let mark = self.roots.mark();
        self.roots.push_value(car);
        self.roots.push_value(cdr);
        self.safepoint(crate::gc::SafePoint::Alloc);
        let id = self.heap.alloc_cons(car, cdr);
        self.roots.truncate(mark);
        Value::Cons(id)
    }

    pub fn alloc_object(&mut self, o: Object) -> Value {
        self.safepoint(crate::gc::SafePoint::Alloc);
        Value::Object(self.heap.alloc_object(o))
    }

    // ---- インターン ----

    /// intern。無ければ作る。第2要素は「作る前の」状態。
    pub fn intern(&mut self, name: &[char], pkg: PackageId) -> (SymId, InternStatus) {
        crate::package::intern(&mut self.packages, &mut self.heap.syms, name, pkg)
    }

    /// `&str` 用の薄いラッパ（ブートや Rust 側からの呼び出し用。大文字化はしない）。
    pub fn intern_str(&mut self, name: &str, pkg: PackageId) -> SymId {
        let chars: Vec<char> = name.chars().collect();
        self.intern(&chars, pkg).0
    }

    /// find-symbol。inherited まで含めて探す。作らない。
    pub fn find_symbol(&self, name: &[char], pkg: PackageId) -> (Option<SymId>, InternStatus) {
        crate::package::find_symbol(&self.packages, name, pkg)
    }

    /// make-symbol。uninterned シンボルを作る。
    pub fn make_symbol(&mut self, name: &[char]) -> SymId {
        self.heap.syms.make_symbol(name)
    }

    /// gensym。接頭辞と採番カウンタから名前を作った uninterned シンボル。
    pub fn gensym(&mut self, prefix: &str) -> SymId {
        self.gensym_counter += 1;
        let mut name: Vec<char> = prefix.chars().collect();
        name.extend(self.gensym_counter.to_string().chars());
        self.heap.syms.make_symbol(&name)
    }
}

impl Default for Vm {
    fn default() -> Vm {
        Vm::new()
    }
}

/// package = None の自己評価定数シンボルを確保する（NIL・T の構築専用）。
fn alloc_self_evaluating(heap: &mut Heap, name: &str) -> SymId {
    let name: Vec<char> = name.chars().collect();
    let id = heap.alloc_symbol(SymbolCell::new(&name, None));
    let cell = heap.symbol_mut(id);
    cell.constant = true;
    cell.value = Some(Value::Symbol(id));
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cons_allocates_and_is_readable() {
        let mut vm = Vm::new();
        let v = vm.cons(Value::Fixnum(1), Value::NIL);
        let Value::Cons(id) = v else {
            panic!("cons のはず")
        };
        assert!(matches!(vm.heap.car(id), Value::Fixnum(1)));
    }

    #[test]
    fn gensym_produces_distinct_uninterned_symbols() {
        let mut vm = Vm::new();
        let a = vm.gensym("G");
        let b = vm.gensym("G");
        assert_ne!(a, b);
        assert!(vm.heap.symbol(a).package.is_none(), "gensym は uninterned");
    }
}
