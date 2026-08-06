//! mark 段階: シャドースタックとパッケージから辿れるものすべてに
//! 到達フラグを立てる。sweep（解放）は `gc::policy::Vm::collect` が
//! mark の直後に行う（cons/object/env の3アリーナ。symbol は対象外）。

use crate::control::ExitKind;
use crate::function::Code;
use crate::heap::GcRef;
use crate::object::Object;
use crate::value::{EnvId, SymId, Value};
use crate::vm::Vm;

pub fn mark_all(vm: &mut Vm) {
    vm.heap.cons.clear_marks();
    vm.heap.syms.clear_marks();
    vm.heap.objs.clear_marks();
    vm.envs.clear_marks();
    vm.heap.gray.clear();

    // 1. NIL と T は値表現の公理（Value::NIL / Value::T が常に指す）なので、
    //    パッケージへの登録状況（boot 前かどうか）に関わらず常に到達可能とする。
    vm.heap.gray.push(GcRef::Sym(SymId::NIL));
    vm.heap.gray.push(GcRef::Sym(SymId::T));

    // 2. シャドースタック上の値・環境を根として登録する。
    let roots: Vec<Value> = vm.roots.iter_values().collect();
    for v in roots {
        seed(&mut vm.heap.gray, v);
    }
    let root_envs: Vec<EnvId> = vm.roots.iter_envs().collect();
    for e in root_envs {
        vm.heap.gray.push(GcRef::Env(e));
    }

    // 3. パッケージに intern 済みの全シンボルを根として登録する
    //    （intern 済みシンボルは、何かに参照されていなくても常に生存する）。
    let mut interned: Vec<SymId> = Vec::new();
    for pkg in vm.packages.ids() {
        let p = vm.packages.get(pkg);
        interned.extend(p.internal.values().copied());
        interned.extend(p.external.values().copied());
    }
    for id in interned {
        vm.heap.gray.push(GcRef::Sym(id));
    }

    // グローバル環境は常に生存する（レキシカルなトップレベルの根）。
    vm.heap.gray.push(GcRef::Env(vm.global_env));

    // load-time-value のキャッシュも常に生存扱いにする（intern 済み
    // シンボルと同じ理由づけ。sweep 実装時に見直す）。
    let cached: Vec<Value> = vm.load_time_values.iter().map(|(_, v)| *v).collect();
    for v in cached {
        seed(&mut vm.heap.gray, v);
    }

    // handler-bind/handler-case が積んでいるハンドラフレームも常に生存
    // 扱いにする（動的に生きている間、型指定子・ハンドラ関数のどちらも
    // 他から辿れるとは限らないため）。
    let handler_values: Vec<Value> = vm
        .handlers
        .iter()
        .flatten()
        .flat_map(|&(t, f)| [t, f])
        .collect();
    for v in handler_values {
        seed(&mut vm.heap.gray, v);
    }

    // 動的に生きている catch のタグも根として登録する（block/tagbody の
    // 識別子は Value を持たないので辿る必要が無い）。
    let catch_tags: Vec<Value> = vm
        .exits
        .iter()
        .filter_map(|e| match e.kind {
            ExitKind::Catch(t) => Some(t),
            _ => None,
        })
        .collect();
    for t in catch_tags {
        seed(&mut vm.heap.gray, t);
    }

    // 4. gray が尽きるまで辿る。
    while let Some(r) = vm.heap.gray.pop() {
        match r {
            GcRef::Cons(c) => {
                if vm.heap.cons.mark(c) {
                    let car = vm.heap.cons.car(c);
                    let cdr = vm.heap.cons.cdr(c);
                    seed(&mut vm.heap.gray, car);
                    seed(&mut vm.heap.gray, cdr);
                }
            }
            GcRef::Obj(o) => {
                if vm.heap.objs.mark(o) {
                    match vm.heap.objs.get(o) {
                        // 文字列は葉。子を持たない。バリアントが増えたら
                        // ここで内容の Value も辿るようにする。
                        Object::Str(_) => {}
                        Object::Function(f) => {
                            vm.heap.gray.push(GcRef::Env(f.env));
                            match &f.code {
                                Code::Forms(body) => seed(&mut vm.heap.gray, *body),
                                Code::Native(_) => {}
                                Code::Ast(id) => vm.heap.gray.push(GcRef::Obj(*id)),
                            }
                            // &optional/&key の既定値フォームも Value なので辿る。
                            for opt in &f.params.optional {
                                if let Some(default) = opt.default {
                                    seed(&mut vm.heap.gray, default);
                                }
                            }
                            for key in &f.params.keys {
                                if let Some(default) = key.default {
                                    seed(&mut vm.heap.gray, default);
                                }
                            }
                        }
                    }
                }
            }
            GcRef::Sym(s) => {
                // uninterned シンボル（gensym / make-symbol）は、パッケージ
                // からではなく、値としてどこかに保持されていて初めて
                // ここに来る。interned/uninterned を区別せず、同じ経路で
                // 「保持している値」を辿る。
                if vm.heap.syms.mark(s) {
                    let cell = vm.heap.syms.get(s);
                    let held = [cell.value, cell.function, cell.setf_function];
                    let plist = cell.plist;
                    for v in held.into_iter().flatten() {
                        seed(&mut vm.heap.gray, v);
                    }
                    seed(&mut vm.heap.gray, plist);
                }
            }
            GcRef::Env(e) => {
                if vm.envs.mark(e) {
                    let env = vm.envs.get(e);
                    let parent = env.parent;
                    let values: Vec<Value> = env.vars.iter().map(|slot| slot.value).collect();
                    let tags: Vec<Value> = env.tags.iter().map(|(v, _)| *v).collect();
                    let functions: Vec<Value> = env.functions.iter().map(|(_, f)| *f).collect();
                    let symbol_macros: Vec<Value> =
                        env.symbol_macros.iter().map(|(_, v)| *v).collect();
                    for v in values
                        .into_iter()
                        .chain(tags)
                        .chain(functions)
                        .chain(symbol_macros)
                    {
                        seed(&mut vm.heap.gray, v);
                    }
                    if let Some(p) = parent {
                        vm.heap.gray.push(GcRef::Env(p));
                    }
                }
            }
        }
    }
}

fn seed(gray: &mut Vec<GcRef>, v: Value) {
    match v {
        Value::Cons(c) => gray.push(GcRef::Cons(c)),
        Value::Symbol(s) => gray.push(GcRef::Sym(s)),
        Value::Object(o) => gray.push(GcRef::Obj(o)),
        Value::Fixnum(_) | Value::Float(_) | Value::Char(_) | Value::Marker(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rooted_cons_chain_is_fully_marked() {
        let mut vm = Vm::new();
        let inner = vm.cons(Value::Fixnum(1), Value::NIL);
        let outer = vm.cons(Value::Fixnum(2), inner);
        vm.roots.push_value(outer);

        vm.collect();

        let Value::Cons(outer_id) = outer else {
            unreachable!()
        };
        let Value::Cons(inner_id) = inner else {
            unreachable!()
        };
        assert!(vm.heap.cons.is_marked(outer_id));
        assert!(
            vm.heap.cons.is_marked(inner_id),
            "根から辿れる先も到達可能になるべき"
        );
    }

    #[test]
    fn unrooted_cons_is_not_marked() {
        let mut vm = Vm::new();
        let orphan = vm.cons(Value::Fixnum(99), Value::NIL);
        // 根に載せない。

        vm.collect();

        let Value::Cons(id) = orphan else {
            unreachable!()
        };
        assert!(
            !vm.heap.cons.is_marked(id),
            "根から辿れない値はマークされないはず"
        );
    }

    #[test]
    fn collect_sweeps_unrooted_cons_and_reuses_its_slot() {
        let mut vm = Vm::new();
        let orphan = vm.cons(Value::Fixnum(99), Value::NIL);
        let Value::Cons(orphan_id) = orphan else {
            unreachable!()
        };
        // 根に載せない。

        vm.collect();

        assert!(
            !vm.heap.cons.is_live(orphan_id),
            "根から辿れない値は sweep で解放されるはず"
        );

        let reused = vm.cons(Value::Fixnum(1), Value::NIL);
        let Value::Cons(reused_id) = reused else {
            unreachable!()
        };
        assert_eq!(reused_id, orphan_id, "解放済みスロットが再利用されるはず");
    }

    #[test]
    fn collect_keeps_a_rooted_cons_chain_reusable_and_intact() {
        let mut vm = Vm::new();
        let inner = vm.cons(Value::Fixnum(1), Value::NIL);
        let outer = vm.cons(Value::Fixnum(2), inner);
        vm.roots.push_value(outer);

        vm.collect();

        let Value::Cons(outer_id) = outer else {
            unreachable!()
        };
        assert!(
            vm.heap.cons.is_live(outer_id),
            "根から辿れるので生存するはず"
        );
        assert!(matches!(vm.heap.cons.car(outer_id), Value::Fixnum(2)));
        assert!(matches!(vm.heap.cons.cdr(outer_id), Value::Cons(_)));
    }

    #[test]
    fn interned_symbols_are_always_marked_even_without_roots() {
        let mut vm = Vm::new();
        let pkg = vm.packages.make_package(&['P'], &[], &[]).unwrap();
        let (id, _) = vm.intern(&['F', 'O', 'O'], pkg);

        vm.collect();

        assert!(vm.heap.syms.is_marked(id));
    }

    #[test]
    fn uninterned_symbol_is_marked_only_when_rooted() {
        let mut vm = Vm::new();
        let held = vm.make_symbol(&['G']);
        let unrooted = vm.make_symbol(&['H']);
        vm.roots.push_value(Value::Symbol(held));

        vm.collect();

        assert!(vm.heap.syms.is_marked(held));
        assert!(
            !vm.heap.syms.is_marked(unrooted),
            "uninterned で根にも無ければ未到達"
        );
    }

    #[test]
    fn value_held_by_a_rooted_symbol_is_transitively_marked() {
        let mut vm = Vm::new();
        let holder = vm.make_symbol(&['H', 'O', 'L', 'D']);
        let payload = vm.cons(Value::Fixnum(7), Value::NIL);
        vm.heap.symbol_mut(holder).value = Some(payload);
        vm.roots.push_value(Value::Symbol(holder));

        vm.collect();

        let Value::Cons(payload_id) = payload else {
            unreachable!()
        };
        assert!(
            vm.heap.cons.is_marked(payload_id),
            "シンボルの値セル越しに辿れるべき"
        );
    }
}
