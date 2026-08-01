//! 関数（クロージャ・組み込み）の表現。
//!
//! `Code` で本体を抽象化しておくことで、素朴な木の走査（`Forms`）から
//! 事前解析（`Ast`、今は未使用）へ後で移行しても呼び出し側を変えずに済む。

use crate::control::Control;
use crate::value::{EnvId, ObjId, SymId, Value};
use crate::values::Values;
use crate::vm::Vm;

/// 組み込み関数の実体。引数は評価済みの値の並び。
pub type BuiltinFn = fn(&mut Vm, &[Value]) -> Result<Values, Control>;

/// 関数本体の表現。全バリアントが Copy な型なので `Code` 自体も Copy にできる。
/// `apply` が `&Function`（`vm.heap` からの借用）越しに `code` を読んだ直後、
/// `vm` を可変で使い直せるようにするため（Copy でないと借用が競合する）。
#[derive(Clone, Copy)]
pub enum Code {
    /// インタプリタ: 本体フォームのリスト（暗黙の progn）。
    Forms(Value),
    /// 組み込み関数。
    Native(BuiltinFn),
    /// コンパイル済み表現（将来用。今は構築しない）。
    Ast(ObjId),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FunctionKind {
    Function,
    /// マクロ展開関数（第5段階以降で使う。今は構築しない）。
    Macro,
}

/// ラムダリスト。第3段階では必須引数だけを扱う
/// （`&optional` `&rest` `&key` は第5段階で足す）。
pub struct LambdaList {
    pub required: Vec<SymId>,
}

pub struct Function {
    /// デバッグ表示用。無名なら `None`。
    pub name: Option<SymId>,
    pub kind: FunctionKind,
    pub params: LambdaList,
    pub code: Code,
    /// クロージャが捕捉したレキシカル環境。組み込みはトップレベル環境を指す。
    pub env: EnvId,
}
