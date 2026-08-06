//! GC をいつ起こすか。安全点は2種類だけに絞る（監査が検索で済むようにする）。

use crate::vm::Vm;

/// GC を起こしてよい地点。この2つ以外では GC しない。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SafePoint {
    /// 割り当て安全点: `Vm::cons` / `Vm::alloc_object` の入口。
    Alloc,
    /// 評価安全点: `Vm::eval` の入口（第3段階以降で使う）。
    EvalStep,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GcPolicy {
    /// GC しない（ブート中などに使う）。
    Off,
    /// 累積割り当て数が閾値を超えたら安全点で回収する。
    Threshold(usize),
    /// すべての安全点で全 GC + 検証。テスト用（`gc-stress` フィーチャ）。
    StressPoison,
}

impl Vm {
    #[inline]
    pub fn safepoint(&mut self, _site: SafePoint) {
        match self.gc {
            GcPolicy::Off => {}
            GcPolicy::Threshold(n) => {
                if self.heap.stats.alloc_since_gc >= n {
                    self.collect();
                }
            }
            GcPolicy::StressPoison => {
                self.collect();
                self.verify_stress_invariants();
            }
        }
    }

    /// mark してから sweep する。cons・object・env の3アリーナは
    /// mark 済みでない Live セルを解放して再利用リストに積む。シンボルは
    /// intern 済みなら常に生存扱いという既存の簡略化があるため sweep の
    /// 対象にしていない（uninterned の gensym シンボルだけが理論上の
    /// 対象だが、実利が薄いため見送っている）。
    pub fn collect(&mut self) {
        crate::gc::mark::mark_all(self);
        self.heap.cons.sweep();
        self.heap.objs.sweep();
        self.envs.sweep();
        self.heap.stats.cycles += 1;
        self.heap.stats.marked_cons = self.heap.cons.marked_count();
        self.heap.stats.marked_syms = self.heap.syms.marked_count();
        self.heap.stats.marked_objs = self.heap.objs.marked_count();
        self.heap.stats.alloc_since_gc = 0;
    }

    /// StressPoison 専用: mark 後に恒久的な根が必ずマークされていることを確認する。
    /// ここが崩れていれば、mark の実装かシャドースタックへの登録漏れがある。
    fn verify_stress_invariants(&self) {
        assert!(
            self.heap.syms.is_marked(crate::value::SymId::NIL),
            "nil は常に到達可能でなければならない"
        );
        assert!(
            self.heap.syms.is_marked(crate::value::SymId::T),
            "t は常に到達可能でなければならない"
        );
        for pkg in self.packages.ids() {
            let p = self.packages.get(pkg);
            for id in p.internal.values().chain(p.external.values()) {
                assert!(
                    self.heap.syms.is_marked(*id),
                    "パッケージに intern 済みのシンボルは必ず到達可能: {id:?}"
                );
            }
        }
    }
}
