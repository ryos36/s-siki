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
    /// マクロ展開関数（`eval::make_macro` が作る）。
    Macro,
}

/// `&optional`/`&key` の1パラメータ。`default` は未評価のコード
/// （呼び出し時に引数が足りなければ、呼び出し環境で評価して使う。
/// 無指定なら nil 相当として `None` で表す）。`supplied` は
/// 「明示的に渡されたか」を束縛する変数（supplied-p）。
#[derive(Clone, Copy)]
pub struct OptionalParam {
    pub name: SymId,
    pub default: Option<Value>,
    pub supplied: Option<SymId>,
}

/// `&key` の1パラメータ。呼び出し側が使うキーワードは変数名から機械的に
/// 導く（`FOO` なら `:FOO`）。明示的なキーワード指定
/// `((:kw var) ...)` は未対応。
#[derive(Clone, Copy)]
pub struct KeyParam {
    pub keyword: SymId,
    pub name: SymId,
    pub default: Option<Value>,
    pub supplied: Option<SymId>,
}

/// ラムダリスト。`required` → `&optional` → `&rest` → `&key` の順のみ
/// 受け付ける。`&aux` と `&allow-other-keys` は未対応（書くとエラー）。
#[derive(Clone, Default)]
pub struct LambdaList {
    pub required: Vec<SymId>,
    pub optional: Vec<OptionalParam>,
    pub rest: Option<SymId>,
    pub keys: Vec<KeyParam>,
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
