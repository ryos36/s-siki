//! ANSI Common Lisp の特殊形式（PAIP が挙げる25個）の識別子。
//!
//! 判定はシンボルの `SymbolCell::special_op` を見るだけで済む。実際の
//! 評価（`SpecialFn` によるディスパッチ）は評価器を作る段階で足す。ここでは
//! ブート時に25個の特殊形式シンボルへこの識別子を割り当てるところまでを扱う。

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum SpecialOp {
    Quote = 0,
    Function,
    Setq,
    If,
    Block,
    ReturnFrom,
    Tagbody,
    Go,
    Catch,
    Throw,
    Let,
    LetStar,
    SymbolMacrolet,
    Flet,
    Labels,
    Macrolet,
    MultipleValueCall,
    MultipleValueProg1,
    Progn,
    Progv,
    UnwindProtect,
    Locally,
    The,
    LoadTimeValue,
    EvalWhen,
}

impl SpecialOp {
    pub const COUNT: usize = 25;

    /// 全25個。ブート時の intern に使う。
    pub const ALL: [SpecialOp; Self::COUNT] = [
        SpecialOp::Quote,
        SpecialOp::Function,
        SpecialOp::Setq,
        SpecialOp::If,
        SpecialOp::Block,
        SpecialOp::ReturnFrom,
        SpecialOp::Tagbody,
        SpecialOp::Go,
        SpecialOp::Catch,
        SpecialOp::Throw,
        SpecialOp::Let,
        SpecialOp::LetStar,
        SpecialOp::SymbolMacrolet,
        SpecialOp::Flet,
        SpecialOp::Labels,
        SpecialOp::Macrolet,
        SpecialOp::MultipleValueCall,
        SpecialOp::MultipleValueProg1,
        SpecialOp::Progn,
        SpecialOp::Progv,
        SpecialOp::UnwindProtect,
        SpecialOp::Locally,
        SpecialOp::The,
        SpecialOp::LoadTimeValue,
        SpecialOp::EvalWhen,
    ];

    /// Common Lisp 上の名前（すべて大文字。readtable-case の既定 :upcase に合わせる）。
    pub fn name(self) -> &'static str {
        match self {
            SpecialOp::Quote => "QUOTE",
            SpecialOp::Function => "FUNCTION",
            SpecialOp::Setq => "SETQ",
            SpecialOp::If => "IF",
            SpecialOp::Block => "BLOCK",
            SpecialOp::ReturnFrom => "RETURN-FROM",
            SpecialOp::Tagbody => "TAGBODY",
            SpecialOp::Go => "GO",
            SpecialOp::Catch => "CATCH",
            SpecialOp::Throw => "THROW",
            SpecialOp::Let => "LET",
            SpecialOp::LetStar => "LET*",
            SpecialOp::SymbolMacrolet => "SYMBOL-MACROLET",
            SpecialOp::Flet => "FLET",
            SpecialOp::Labels => "LABELS",
            SpecialOp::Macrolet => "MACROLET",
            SpecialOp::MultipleValueCall => "MULTIPLE-VALUE-CALL",
            SpecialOp::MultipleValueProg1 => "MULTIPLE-VALUE-PROG1",
            SpecialOp::Progn => "PROGN",
            SpecialOp::Progv => "PROGV",
            SpecialOp::UnwindProtect => "UNWIND-PROTECT",
            SpecialOp::Locally => "LOCALLY",
            SpecialOp::The => "THE",
            SpecialOp::LoadTimeValue => "LOAD-TIME-VALUE",
            SpecialOp::EvalWhen => "EVAL-WHEN",
        }
    }
}

/// 特殊形式の実装。`args` はオペレータを除いた残りのリスト。
pub type SpecialFn = fn(
    &mut crate::vm::Vm,
    crate::value::Value,
    crate::value::EnvId,
) -> Result<crate::values::Values, crate::control::Control>;

/// `SpecialOp` を添字にした関数表。chiba-lisp が起動時に埋める
/// （core は個々の特殊形式の意味を知らない）。
pub struct SpecialTable {
    fns: [Option<SpecialFn>; SpecialOp::COUNT],
}

impl SpecialTable {
    pub const fn empty() -> SpecialTable {
        SpecialTable {
            fns: [None; SpecialOp::COUNT],
        }
    }

    pub fn set(&mut self, op: SpecialOp, f: SpecialFn) {
        self.fns[op as usize] = Some(f);
    }

    #[inline]
    pub fn get(&self, op: SpecialOp) -> Option<SpecialFn> {
        self.fns[op as usize]
    }
}

impl Default for SpecialTable {
    fn default() -> SpecialTable {
        SpecialTable::empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_has_25_distinct_ops_matching_count() {
        assert_eq!(SpecialOp::ALL.len(), SpecialOp::COUNT);
        assert_eq!(SpecialOp::COUNT, 25);
        let mut names: Vec<&str> = SpecialOp::ALL.iter().map(|op| op.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 25, "名前が重複している特殊形式がある");
    }
}
