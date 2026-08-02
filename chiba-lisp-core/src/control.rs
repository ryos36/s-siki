//! 非局所脱出の型。
//!
//! `Result<Values, Control>` の `Err` 側に載せ、Rust の `?` で伝播させる方針
//! （評価器の設計）。`block`/`tagbody`/`catch` は `Vm::exits` に自分の出口を
//! 積み、`return-from`/`go`/`throw` はそこを見て「今も動的に生きている
//! 出口かどうか」を判定する（クロージャに包んで exits の外へ持ち出した
//! block への `return-from` は control-error になる）。
//!
//! special 変数の動的束縛を巻き戻す `DynMark` はまだ無い（`progv` を
//! 実装する段階で足す。今は setq がシンボルの値セルを直接書き換えるだけで、
//! 巻き戻すべき一時的な動的束縛という概念自体が無いため）。

use crate::gc::RootMark;
use crate::value::Value;
use crate::values::Values;
use crate::vm::Vm;

/// block の識別子。動的採番の通し番号。
/// 同じ block フォームでも実行のたびに別の `BlockId` になるので、
/// クロージャが捕捉した古い block と現在の block を取り違えない。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BlockId(pub u64);

/// tagbody 1 回分の実行の識別子。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TagbodyId(pub u64);

/// go タグ。どの tagbody 実行の、本体の何番目のフォームか。
/// タグ名（シンボル・整数）はレキシカル環境側で解決済みなので、
/// 実行時の比較は id と index の整数比較だけになる。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TagId {
    pub body: TagbodyId,
    pub index: usize,
}

/// 動的に生きている出口の種別。
/// `Value` は `Eq`（f64 を含むため）を実装しないので、比較は
/// `Value::eq`（Lisp の eq）を明示的に使う。
#[derive(Clone, Copy, Debug)]
pub enum ExitKind {
    Block(BlockId),
    Tagbody(TagbodyId),
    /// catch のタグは実行時オブジェクト。eq で比較する。
    Catch(Value),
}

/// 動的に生きている出口。ここに載っているものだけが脱出先として有効。
pub struct ExitPoint {
    pub kind: ExitKind,
    /// 確立時のシャドースタックの深さ。脱出時にここまで切り詰める
    /// （途中で積まれた根の登録漏れを気にしなくてよいようにする）。
    pub root_mark: RootMark,
}

/// 非局所脱出。`Result` の `Err` 側に載せて `?` で自然に伝播させる。
#[derive(Debug)]
pub enum Control {
    /// return-from。対応する block まで巻き戻す。
    Return { block: BlockId, values: Values },
    /// go。対応する tagbody まで巻き戻し、ラベル位置から再開する。
    Go { tag: TagId },
    /// throw。tag は eq で比較する Value。
    Throw { tag: Value, values: Values },
    /// どのハンドラにも処理されなかったコンディション。トップレベルまで
    /// 一気に抜ける。ハンドラが処理する場合はここに来る前に Throw/Return に
    /// 化けるので、この variant がスタックを昇るのは「未処理」のときだけ。
    Signal { condition: Value },
}

impl Vm {
    pub fn new_block_id(&mut self) -> BlockId {
        self.next_block += 1;
        BlockId(self.next_block)
    }

    pub fn new_tagbody_id(&mut self) -> TagbodyId {
        self.next_tagbody += 1;
        TagbodyId(self.next_tagbody)
    }

    /// 出口を確立する。戻り値は `exits.truncate` で解除するときの深さ。
    pub fn push_exit(&mut self, kind: ExitKind) -> usize {
        let depth = self.exits.len();
        let root_mark = self.roots.mark();
        self.exits.push(ExitPoint { kind, root_mark });
        depth
    }

    /// `id` の block が動的に生きているか。
    pub fn block_is_live(&self, id: BlockId) -> bool {
        self.exits
            .iter()
            .any(|e| matches!(e.kind, ExitKind::Block(b) if b == id))
    }

    /// `id` の tagbody が動的に生きているか。
    pub fn tagbody_is_live(&self, id: TagbodyId) -> bool {
        self.exits
            .iter()
            .any(|e| matches!(e.kind, ExitKind::Tagbody(b) if b == id))
    }

    /// `tag` の catch が動的に生きているか（eq 比較。内側が優先）。
    pub fn catch_is_live(&self, tag: Value) -> bool {
        self.exits.iter().rev().any(|e| match e.kind {
            ExitKind::Catch(t) => t.is_eq(tag),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_id_distinguishes_different_dynamic_executions() {
        let a = BlockId(1);
        let b = BlockId(2);
        assert_ne!(a, b, "同じ block フォームでも実行ごとに別の id になる想定");
    }

    #[test]
    fn tag_id_compares_by_body_and_index() {
        let body = TagbodyId(7);
        let t1 = TagId { body, index: 0 };
        let t2 = TagId { body, index: 1 };
        let t3 = TagId {
            body: TagbodyId(8),
            index: 0,
        };
        assert_ne!(t1, t2);
        assert_ne!(t1, t3);
    }

    #[test]
    fn push_exit_makes_block_live_until_truncated() {
        let mut vm = Vm::new();
        let id = vm.new_block_id();
        assert!(!vm.block_is_live(id), "確立前は生きていない");

        let depth = vm.push_exit(ExitKind::Block(id));
        assert!(vm.block_is_live(id));

        vm.exits.truncate(depth);
        assert!(!vm.block_is_live(id), "truncate 後は生きていない");
    }

    #[test]
    fn catch_is_live_compares_by_eq_and_prefers_innermost() {
        let mut vm = Vm::new();
        let tag = Value::Fixnum(1);
        let other = Value::Fixnum(2);
        assert!(!vm.catch_is_live(tag));

        vm.push_exit(ExitKind::Catch(tag));
        assert!(vm.catch_is_live(tag));
        assert!(!vm.catch_is_live(other), "別タグには反応しない");
    }

    #[test]
    fn new_block_ids_are_distinct_across_calls() {
        let mut vm = Vm::new();
        let a = vm.new_block_id();
        let b = vm.new_block_id();
        assert_ne!(a, b, "呼ぶたびに別の id を採番する");
    }
}
