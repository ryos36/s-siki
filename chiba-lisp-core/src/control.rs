//! 非局所脱出の型。
//!
//! `Result<Values, Control>` の `Err` 側に載せ、Rust の `?` で伝播させる方針
//! （評価器の設計）。ここでは型定義だけを置く。`block`/`tagbody`/`catch` が
//! 実際にこれを生成・捕捉する仕組み（`Vm::exits` による有効性判定、
//! `DynMark` を使った動的束縛の巻き戻し）は、環境の実装と合わせて
//! 制御構造の段階で足す。

use crate::values::Values;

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
    Catch(crate::value::Value),
}

/// 非局所脱出。`Result` の `Err` 側に載せて `?` で自然に伝播させる。
#[derive(Debug)]
pub enum Control {
    /// return-from。対応する block まで巻き戻す。
    Return { block: BlockId, values: Values },
    /// go。対応する tagbody まで巻き戻し、ラベル位置から再開する。
    Go { tag: TagId },
    /// throw。tag は eq で比較する Value。
    Throw {
        tag: crate::value::Value,
        values: Values,
    },
    /// どのハンドラにも処理されなかったコンディション。トップレベルまで
    /// 一気に抜ける。ハンドラが処理する場合はここに来る前に Throw/Return に
    /// 化けるので、この variant がスタックを昇るのは「未処理」のときだけ。
    Signal { condition: crate::value::Value },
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
}
