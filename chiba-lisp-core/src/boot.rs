//! 3パッケージと `NIL`/`T`、25個の特殊形式シンボルを備えた `Vm` を作る。

use crate::package::PackageId;
use crate::special_op::SpecialOp;
use crate::value::SymId;
use crate::vm::Vm;

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

/// ブート済みの `Vm` を作る。`gc-stress` フィーチャが有効なら、ブート完了後の
/// GC 方針を `StressPoison` にする（既定は `Threshold`）。
pub fn make_vm() -> Vm {
    let mut vm = Vm::new();
    // ブート中は GC しない。root 登録の規約はまだ関係が無く、
    // 途中状態のパッケージ表を GC に晒す必要も無い。
    vm.gc = crate::gc::GcPolicy::Off;

    let cl = vm
        .packages
        .make_package(&chars("COMMON-LISP"), &[&chars("CL")], &[])
        .expect("COMMON-LISP package");
    assert_eq!(cl, PackageId::COMMON_LISP);

    let kw = vm
        .packages
        .make_package(&chars("KEYWORD"), &[], &[])
        .expect("KEYWORD package");
    assert_eq!(kw, PackageId::KEYWORD);

    let cl_user = vm
        .packages
        .make_package(&chars("COMMON-LISP-USER"), &[&chars("CL-USER")], &[cl])
        .expect("COMMON-LISP-USER package");
    assert_eq!(cl_user, PackageId::CL_USER);

    // NIL(SymId(0))・T(SymId(1)) は Vm::new が値表現の公理として既に確保済み。
    // ここでは COMMON-LISP パッケージへ登録（export）するだけでよい
    // （intern で新規に作ってしまうと、既存の SymId とは別の NIL ができてしまう）。
    adopt_into(&mut vm, cl, SymId::NIL, &chars("NIL"));
    adopt_into(&mut vm, cl, SymId::T, &chars("T"));

    // 25個の特殊形式シンボル。
    for op in SpecialOp::ALL {
        let name = chars(op.name());
        let (id, _) = vm.intern(&name, cl);
        vm.heap.symbol_mut(id).special_op = Some(op);
        crate::package::export(&mut vm.packages, cl, id, &name);
    }

    vm.gc = if cfg!(feature = "gc-stress") {
        crate::gc::GcPolicy::StressPoison
    } else {
        crate::gc::GcPolicy::Threshold(vm.gc_threshold)
    };
    vm.heap.stats.alloc_since_gc = 0;
    vm
}

/// 既に確保済みのシンボル（NIL・T）を、後から作ったパッケージの外部
/// シンボルとして登録する。ANSI の `export` が行う衝突検査は行わない。
fn adopt_into(vm: &mut Vm, pkg: PackageId, id: SymId, name: &[char]) {
    vm.heap.symbol_mut(id).package = Some(pkg);
    vm.packages.get_mut(pkg).external.insert(name.into(), id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::Value;

    #[test]
    fn nil_and_t_get_fixed_ids_and_are_self_evaluating() {
        let vm = make_vm();
        assert_eq!(SymId::NIL, SymId(0));
        assert_eq!(SymId::T, SymId(1));
        assert!(vm.heap.symbol(SymId::NIL).constant);
        assert!(vm.heap.symbol(SymId::T).constant);
        match vm.heap.symbol(SymId::NIL).value {
            Some(Value::Symbol(s)) => assert_eq!(s, SymId::NIL),
            other => panic!("nil は自己評価であるべき: {other:?}"),
        }
    }

    #[test]
    fn nil_and_t_are_exported_from_common_lisp() {
        let vm = make_vm();
        let (found, status) = vm.find_symbol(&['N', 'I', 'L'], PackageId::COMMON_LISP);
        assert_eq!(found, Some(SymId::NIL));
        assert_eq!(status, crate::package::InternStatus::External);
    }

    #[test]
    fn all_25_special_forms_are_interned_and_exported() {
        let vm = make_vm();
        for op in SpecialOp::ALL {
            let name: Vec<char> = op.name().chars().collect();
            let (found, status) = vm.find_symbol(&name, PackageId::COMMON_LISP);
            let id = found.unwrap_or_else(|| panic!("{} が intern されていない", op.name()));
            assert_eq!(status, crate::package::InternStatus::External);
            assert_eq!(vm.heap.symbol(id).special_op, Some(op));
        }
    }

    #[test]
    fn cl_user_uses_common_lisp_and_inherits_nil() {
        let vm = make_vm();
        let (found, status) = vm.find_symbol(&['N', 'I', 'L'], PackageId::CL_USER);
        assert_eq!(found, Some(SymId::NIL));
        assert_eq!(status, crate::package::InternStatus::Inherited);
    }

    #[test]
    fn keyword_package_is_empty_but_ready() {
        let vm = make_vm();
        assert!(vm.packages.get(PackageId::KEYWORD).external.is_empty());
    }

    #[test]
    fn booted_vm_survives_stress_collection_without_panicking() {
        let mut vm = make_vm();
        vm.gc = crate::gc::GcPolicy::StressPoison;
        for i in 0..100 {
            vm.cons(Value::Fixnum(i), Value::NIL);
        }
    }
}
