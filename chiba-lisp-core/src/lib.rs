//! chiba-lisp-core: 評価器のランタイム中核（値・ヒープ・GC・シンボル・パッケージ）。
//!
//! ここには Common Lisp の言語仕様（特殊形式の実装・組み込み関数・マクロ）を
//! 置かない。25個の特殊形式や、リーダ（`chiba-s-siki`）との橋渡しは
//! `chiba-lisp` 側に置く。この crate は GC が守るべき約束事を閉じ込め、
//! 単体で検証できるようにするための土台。

pub mod boot;
pub mod cons;
pub mod control;
pub mod env;
pub mod eval;
pub mod function;
pub mod gc;
pub mod heap;
pub mod object;
pub mod package;
pub mod special_op;
pub mod symbol;
pub mod value;
pub mod values;
pub mod vm;
