//! GC（mark-sweep）。第1段階では mark 段階と根の規約だけを実装する。
//! sweep（解放）は根の規約が固まってから足す。

pub mod mark;
mod policy;
mod root;

pub use policy::{GcPolicy, SafePoint};
pub use root::{RootGuard, RootMark, RootStack};
