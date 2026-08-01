//! GC の根（root）をシャドースタックとして明示的に管理する。
//!
//! 値は arena の添字で参照するため、Rust のスタックを走査して根を見つける
//! 方法が使えない。生存を主張したい値をここへ積み、mark 段階はこのスタック
//! から辿る。

use crate::value::{EnvId, Value};
use crate::vm::Vm;

/// シャドースタック。Value と EnvId を別々に積む。
/// GC は非移動（mark-sweep）なので、登録の目的は生存の主張だけであり、
/// 登録後に Rust 側のローカル変数を書き戻す必要はない。
#[derive(Default)]
pub struct RootStack {
    values: Vec<Value>,
    envs: Vec<EnvId>,
}

/// シャドースタックの深さ。`RootGuard` が Drop 時にここへ戻す。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RootMark {
    pub values: usize,
    pub envs: usize,
}

impl RootStack {
    pub fn mark(&self) -> RootMark {
        RootMark {
            values: self.values.len(),
            envs: self.envs.len(),
        }
    }

    /// 登録漏れ検出用: mark 以降に積まれた分だけ切り詰める。
    /// mark より浅い位置に切り詰めようとしたら壊れているのでエラーにする
    /// （解除の順序を誤ってネストが壊れていることを示す）。
    pub fn truncate(&mut self, m: RootMark) {
        assert!(
            self.values.len() >= m.values && self.envs.len() >= m.envs,
            "RootGuard の解除順序が壊れている: 現在 {}/{} 個、戻す先 {}/{} 個",
            self.values.len(),
            self.envs.len(),
            m.values,
            m.envs
        );
        self.values.truncate(m.values);
        self.envs.truncate(m.envs);
    }

    pub fn push_value(&mut self, v: Value) -> usize {
        self.values.push(v);
        self.values.len() - 1
    }

    pub fn push_values(&mut self, vs: &[Value]) {
        self.values.extend_from_slice(vs);
    }

    pub fn push_env(&mut self, e: EnvId) {
        self.envs.push(e);
    }

    pub fn set(&mut self, slot: usize, v: Value) {
        self.values[slot] = v;
    }

    pub fn get(&self, slot: usize) -> Value {
        self.values[slot]
    }

    pub fn iter_values(&self) -> impl Iterator<Item = Value> + '_ {
        self.values.iter().copied()
    }

    pub fn iter_envs(&self) -> impl Iterator<Item = EnvId> + '_ {
        self.envs.iter().copied()
    }

    pub fn depth(&self) -> usize {
        self.values.len()
    }
}

/// RAII ガード。`Vm` への可変借用を持ち、Deref/DerefMut で `Vm` として使える。
/// `?` による早期 return でも Drop が走るので、根の解除漏れが起きない。
pub struct RootGuard<'a> {
    vm: &'a mut Vm,
    mark: RootMark,
}

impl<'a> RootGuard<'a> {
    pub fn new(vm: &'a mut Vm, values: &[Value], envs: &[EnvId]) -> RootGuard<'a> {
        let mark = vm.roots.mark();
        vm.roots.push_values(values);
        for e in envs {
            vm.roots.push_env(*e);
        }
        RootGuard { vm, mark }
    }

    /// 途中で作った値を追加で根に載せる。
    pub fn protect(&mut self, v: Value) -> usize {
        self.vm.roots.push_value(v)
    }
}

impl std::ops::Deref for RootGuard<'_> {
    type Target = Vm;
    fn deref(&self) -> &Vm {
        self.vm
    }
}
impl std::ops::DerefMut for RootGuard<'_> {
    fn deref_mut(&mut self) -> &mut Vm {
        self.vm
    }
}
impl Drop for RootGuard<'_> {
    fn drop(&mut self) {
        self.vm.roots.truncate(self.mark);
    }
}

/// ローカルの `Value` を根に登録する。以降 `$vm` はガード経由の `&mut Vm` になる。
///
/// `self` は macro_rules の `ident` フラグメントとして捕捉できないため、
/// `impl Vm` のメソッド内では使えない。自由関数 `fn f(vm: &mut Vm, ...)` の
/// 形にしてから使う。
///
/// ```ignore
/// rooted!(vm, form, tail);
/// ```
#[macro_export]
macro_rules! rooted {
    ($vm:ident, $($v:expr),+ $(,)?) => {
        let mut __root_guard = $crate::gc::RootGuard::new($vm, &[$($v),+], &[]);
        #[allow(unused_variables)]
        let $vm: &mut $crate::vm::Vm = &mut *__root_guard;
    };
}

/// `EnvId` を根に登録する。使い方は [`rooted!`] と同じ。
#[macro_export]
macro_rules! rooted_env {
    ($vm:ident, $($e:expr),+ $(,)?) => {
        let mut __root_guard = $crate::gc::RootGuard::new($vm, &[], &[$($e),+]);
        #[allow(unused_variables)]
        let $vm: &mut $crate::vm::Vm = &mut *__root_guard;
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_and_truncate_round_trip() {
        let mut s = RootStack::default();
        s.push_value(Value::Fixnum(1));
        let m = s.mark();
        s.push_value(Value::Fixnum(2));
        s.push_value(Value::Fixnum(3));
        assert_eq!(s.depth(), 3);
        s.truncate(m);
        assert_eq!(s.depth(), 1);
    }

    #[test]
    #[should_panic(expected = "解除順序")]
    fn truncate_to_a_deeper_mark_panics() {
        let mut s = RootStack::default();
        let m = s.mark();
        s.push_value(Value::Fixnum(1));
        let deeper = s.mark();
        s.truncate(m);
        // 既に浅い位置へ戻した後、より深い mark へ戻そうとするのは壊れている。
        s.truncate(deeper);
    }
}
