//! GC（mark-sweep）。mark（`mark::mark_all`）で到達可能なものに印を付け、
//! sweep（`Vm::collect` が呼ぶ各アリーナの `sweep`）で印の無い `Live` を
//! 解放して再利用リストに積む。

pub mod mark;
mod policy;
mod root;

pub use policy::{GcPolicy, SafePoint};
pub use root::{RootGuard, RootMark, RootStack};
