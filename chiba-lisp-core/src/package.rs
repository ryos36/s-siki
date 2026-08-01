//! パッケージとインターン（名前からシンボルを引く／作る）。
//!
//! `find_symbol` / `intern` / `export` は `PackageTable` と `SymbolArena` の
//! 両方にまたがる操作なので、どちらかのメソッドにせず自由関数にしてある。
//! `Vm` を経由しなくても単体テストできる。

use std::collections::HashMap;

use crate::symbol::{SymbolArena, SymbolCell};
use crate::value::{SymId, Value};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct PackageId(pub u32);

impl PackageId {
    pub const COMMON_LISP: PackageId = PackageId(0);
    pub const KEYWORD: PackageId = PackageId(1);
    pub const CL_USER: PackageId = PackageId(2);
}

pub struct Package {
    pub name: Box<[char]>,
    pub nicknames: Vec<Box<[char]>>,
    /// 内部シンボル表。
    pub internal: HashMap<Box<[char]>, SymId>,
    /// 外部シンボル表（export 済み）。
    pub external: HashMap<Box<[char]>, SymId>,
    /// use-package している相手。
    pub used: Vec<PackageId>,
    /// 自分を use している相手（unuse / 衝突検査用、将来用）。
    pub used_by: Vec<PackageId>,
    /// shadowing-symbols（将来用）。
    pub shadowing: Vec<SymId>,
    pub deleted: bool,
}

impl Package {
    fn new(name: &[char], nicknames: &[&[char]], used: Vec<PackageId>) -> Package {
        Package {
            name: name.into(),
            nicknames: nicknames.iter().map(|n| (*n).into()).collect(),
            internal: HashMap::new(),
            external: HashMap::new(),
            used,
            used_by: Vec::new(),
            shadowing: Vec::new(),
            deleted: false,
        }
    }
}

pub struct PackageTable {
    packages: Vec<Package>,
    by_name: HashMap<Box<[char]>, PackageId>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PackageErr {
    /// 名前かニックネームが既存パッケージと衝突する。
    AlreadyExists,
}

/// find-symbol / intern の第2返り値。Common Lisp の :internal :external :inherited nil。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InternStatus {
    Internal,
    External,
    Inherited,
    /// nil に相当。見つからなかった（intern が新規作成した場合もこれ）。
    NotFound,
}

impl PackageTable {
    pub fn new() -> PackageTable {
        PackageTable {
            packages: Vec::new(),
            by_name: HashMap::new(),
        }
    }

    pub fn find_package(&self, name: &[char]) -> Option<PackageId> {
        self.by_name.get(name).copied()
    }

    pub fn get(&self, p: PackageId) -> &Package {
        &self.packages[p.0 as usize]
    }

    pub fn get_mut(&mut self, p: PackageId) -> &mut Package {
        &mut self.packages[p.0 as usize]
    }

    pub fn len(&self) -> usize {
        self.packages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.packages.is_empty()
    }

    /// 存在する全パッケージの識別子。mark 段階でパッケージ経由の根を辿るのに使う。
    pub fn ids(&self) -> impl Iterator<Item = PackageId> + '_ {
        (0..self.packages.len() as u32).map(PackageId)
    }

    pub fn make_package(
        &mut self,
        name: &[char],
        nicknames: &[&[char]],
        use_list: &[PackageId],
    ) -> Result<PackageId, PackageErr> {
        if self.by_name.contains_key(name) {
            return Err(PackageErr::AlreadyExists);
        }
        for nick in nicknames {
            if self.by_name.contains_key(*nick) {
                return Err(PackageErr::AlreadyExists);
            }
        }
        let id = PackageId(self.packages.len() as u32);
        self.packages
            .push(Package::new(name, nicknames, use_list.to_vec()));
        self.by_name.insert(name.into(), id);
        for nick in nicknames {
            self.by_name.insert((*nick).into(), id);
        }
        for used in use_list {
            self.packages[used.0 as usize].used_by.push(id);
        }
        Ok(id)
    }
}

impl Default for PackageTable {
    fn default() -> PackageTable {
        PackageTable::new()
    }
}

/// find-symbol。use している相手の external まで含めて探す。作らない。
pub fn find_symbol(
    packages: &PackageTable,
    name: &[char],
    pkg: PackageId,
) -> (Option<SymId>, InternStatus) {
    let p = packages.get(pkg);
    if let Some(id) = p.internal.get(name) {
        return (Some(*id), InternStatus::Internal);
    }
    if let Some(id) = p.external.get(name) {
        return (Some(*id), InternStatus::External);
    }
    for used in &p.used {
        if let Some(id) = packages.get(*used).external.get(name) {
            return (Some(*id), InternStatus::Inherited);
        }
    }
    (None, InternStatus::NotFound)
}

/// intern。無ければ作る。第2要素は「作る前の」状態
/// （新規作成なら NotFound、既存なら見つかった箇所の状態）。
///
/// `KEYWORD` パッケージへの intern は external・constant・自己評価（値が自分自身）
/// になる。Common Lisp の `:foo` の意味論をそのまま反映している。
pub fn intern(
    packages: &mut PackageTable,
    syms: &mut SymbolArena,
    name: &[char],
    pkg: PackageId,
) -> (SymId, InternStatus) {
    let (found, status) = find_symbol(packages, name, pkg);
    if let Some(id) = found {
        return (id, status);
    }
    let id = syms.alloc(SymbolCell::new(name, Some(pkg)));
    if pkg == PackageId::KEYWORD {
        packages.get_mut(pkg).external.insert(name.into(), id);
        let cell = syms.get_mut(id);
        cell.constant = true;
        cell.value = Some(Value::Symbol(id));
    } else {
        packages.get_mut(pkg).internal.insert(name.into(), id);
    }
    (id, InternStatus::NotFound)
}

/// 内部シンボルとして intern 済みのものを外部（export 済み）へ移す。
/// ANSI の `export` が行う衝突検査（コンディションが要る）は行わない簡易版。
pub fn export(packages: &mut PackageTable, pkg: PackageId, id: SymId, name: &[char]) {
    let p = packages.get_mut(pkg);
    p.internal.remove(name);
    p.external.insert(name.into(), id);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn make_package_registers_name_and_nicknames() {
        let mut t = PackageTable::new();
        let cl = t
            .make_package(&chars("COMMON-LISP"), &[&chars("CL")], &[])
            .unwrap();
        assert_eq!(t.find_package(&chars("COMMON-LISP")), Some(cl));
        assert_eq!(t.find_package(&chars("CL")), Some(cl));
    }

    #[test]
    fn make_package_rejects_duplicate_name() {
        let mut t = PackageTable::new();
        t.make_package(&chars("FOO"), &[], &[]).unwrap();
        assert_eq!(
            t.make_package(&chars("FOO"), &[], &[]),
            Err(PackageErr::AlreadyExists)
        );
    }

    #[test]
    fn intern_creates_then_reuses_same_symbol() {
        let mut t = PackageTable::new();
        let mut s = SymbolArena::new();
        let pkg = t.make_package(&chars("P"), &[], &[]).unwrap();

        let (id1, st1) = intern(&mut t, &mut s, &chars("FOO"), pkg);
        assert_eq!(st1, InternStatus::NotFound, "初回は見つからなかった状態");

        let (id2, st2) = intern(&mut t, &mut s, &chars("FOO"), pkg);
        assert_eq!(id1, id2, "同名の再 intern は同じシンボルを返す");
        assert_eq!(st2, InternStatus::Internal);
    }

    #[test]
    fn find_symbol_sees_used_packages_external_as_inherited() {
        let mut t = PackageTable::new();
        let mut s = SymbolArena::new();
        let base = t.make_package(&chars("BASE"), &[], &[]).unwrap();
        let (id, _) = intern(&mut t, &mut s, &chars("X"), base);
        export(&mut t, base, id, &chars("X"));

        let user = t.make_package(&chars("USER"), &[], &[base]).unwrap();
        let (found, status) = find_symbol(&t, &chars("X"), user);
        assert_eq!(found, Some(id));
        assert_eq!(status, InternStatus::Inherited);
    }

    #[test]
    fn find_symbol_does_not_see_internal_of_used_package() {
        let mut t = PackageTable::new();
        let mut s = SymbolArena::new();
        let base = t.make_package(&chars("BASE2"), &[], &[]).unwrap();
        intern(&mut t, &mut s, &chars("Y"), base); // export しない

        let user = t.make_package(&chars("USER2"), &[], &[base]).unwrap();
        let (found, status) = find_symbol(&t, &chars("Y"), user);
        assert_eq!(found, None);
        assert_eq!(status, InternStatus::NotFound);
    }

    #[test]
    fn keyword_package_intern_is_self_evaluating_constant() {
        let mut t = PackageTable::new();
        let mut s = SymbolArena::new();
        // 自己評価の特別扱いは PackageId::KEYWORD（= 2番目に作られたパッケージ、
        // ブート時は COMMON-LISP の次）という約束に基づく判定なので、
        // それに合わせてダミーを1個先に作ってから対象を作る。
        t.make_package(&chars("DUMMY"), &[], &[]).unwrap();
        let kw = t.make_package(&chars("KEYWORD"), &[], &[]).unwrap();
        assert_eq!(kw, PackageId::KEYWORD);
        let (id, _) = intern(&mut t, &mut s, &chars("FOO"), kw);

        let cell = s.get(id);
        assert!(cell.constant);
        match cell.value {
            Some(Value::Symbol(v)) => assert_eq!(v, id, "keyword の値は自分自身"),
            other => panic!("keyword は自己評価であるべき: {other:?}"),
        }
        // external であること。
        let (found, status) = find_symbol(&t, &chars("FOO"), kw);
        assert_eq!(found, Some(id));
        assert_eq!(status, InternStatus::External);
    }
}
