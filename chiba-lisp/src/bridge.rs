//! chiba-s-siki の `Sexp`（構文）を評価器の `Value` にする入口。
//!
//! `Sexp` と `Value` の相互変換は chiba-lisp-core（`chiba_lisp_core::sexp`）が持つ。
//! このモジュールが持つのは、言語の側の処理である逆引用符の展開だけで、
//! それを変換に渡す。

use chiba_lisp_core::value::Value;
use chiba_lisp_core::vm::Vm;
use chiba_s_siki::ast::Sexp;

/// `Sexp` を `Value` に変換する。逆引用符は [`expand_backquote`] で展開する。
pub fn sexp_to_value(vm: &mut Vm, sexp: &Sexp) -> Result<Value, String> {
    chiba_lisp_core::sexp::sexp_to_value_with(vm, sexp, &expand_backquote)
}

/// バッククォート `` `x `` の中身を、評価すると元のデータ構造を再構築する
/// コード（`cons`/`append`/`quote` の呼び出し列）に展開する。展開は
/// 構文（`Sexp`）のレベルで完結し、結果は通常の `sexp_to_value` に渡せる。
///
/// ネストしたバッククォート（二重の `` ` ``）は、内側の `,`/`,@` がどちらの
/// バッククォートに属するかを深さで区別する必要があるが未対応。検出したら
/// エラーにする。
fn expand_backquote(sexp: &Sexp) -> Result<Sexp, String> {
    match sexp {
        Sexp::Comma(inner) => Ok((**inner).clone()),
        Sexp::CommaAt(_) => Err(",@ はリストの要素の位置でのみ使える".to_string()),
        Sexp::Backquote(_) => Err("ネストしたバッククォートは未対応".to_string()),
        Sexp::List(items) => expand_backquote_seq(items, None),
        Sexp::Dotted(items, tail) => expand_backquote_seq(items, Some(tail)),
        atom => Ok(Sexp::List(vec![
            Sexp::Symbol("QUOTE".to_string()),
            atom.clone(),
        ])),
    }
}

/// リスト本体を末尾から `cons`/`append` の呼び出し列に組み立てる
/// （CLtL2 の逆引用符展開アルゴリズムに準じる）。`,@` の要素は
/// `append`、それ以外は `cons` で先頭に繋ぐ。
fn expand_backquote_seq(items: &[Sexp], tail: Option<&Sexp>) -> Result<Sexp, String> {
    let mut acc = match tail {
        None => Sexp::Nil,
        Some(Sexp::Comma(x)) => (**x).clone(),
        Some(Sexp::CommaAt(_)) => {
            return Err(",@ はドット位置（リストの末尾）では使えない".to_string());
        }
        Some(other) => expand_backquote(other)?,
    };
    for item in items.iter().rev() {
        acc = match item {
            Sexp::CommaAt(x) => {
                Sexp::List(vec![Sexp::Symbol("APPEND".to_string()), (**x).clone(), acc])
            }
            Sexp::Comma(x) => {
                Sexp::List(vec![Sexp::Symbol("CONS".to_string()), (**x).clone(), acc])
            }
            other => {
                let code = expand_backquote(other)?;
                Sexp::List(vec![Sexp::Symbol("CONS".to_string()), code, acc])
            }
        };
    }
    Ok(acc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chiba_lisp_core::eval::list_to_vec;

    /// バッククォート展開はコード（`cons`/`append` の呼び出し列）を作るだけ
    /// なので、`cons`/`append` が実際に使える `runtime::boot()` の `Vm` で
    /// 評価まで行って結果を確かめる。
    fn eval_sexp(vm: &mut chiba_lisp_core::vm::Vm, sexp: &Sexp) -> Value {
        let code = sexp_to_value(vm, sexp).unwrap();
        let env = vm.global_env;
        chiba_lisp_core::eval::eval1(vm, code, env).unwrap()
    }

    #[test]
    fn backquote_without_comma_quotes_the_structure() {
        // `(a b) は A/B を変数として評価せず、シンボルそのものをデータにする。
        let mut vm = crate::runtime::boot();
        let sexp = Sexp::Backquote(Box::new(Sexp::List(vec![
            Sexp::Symbol("A".to_string()),
            Sexp::Symbol("B".to_string()),
        ])));
        let v = eval_sexp(&mut vm, &sexp);
        let items = list_to_vec(&mut vm, v).unwrap();
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|i| matches!(i, Value::Symbol(_))));
    }

    #[test]
    fn comma_substitutes_the_evaluated_form() {
        // `(a ,(+ 1 2)) => (A 3)
        let mut vm = crate::runtime::boot();
        let sexp = Sexp::Backquote(Box::new(Sexp::List(vec![
            Sexp::Symbol("A".to_string()),
            Sexp::Comma(Box::new(Sexp::List(vec![
                Sexp::Symbol("+".to_string()),
                Sexp::Int(1),
                Sexp::Int(2),
            ]))),
        ])));
        let v = eval_sexp(&mut vm, &sexp);
        let items = list_to_vec(&mut vm, v).unwrap();
        assert_eq!(items.len(), 2);
        assert!(matches!(items[1], Value::Fixnum(3)));
    }

    #[test]
    fn comma_at_splices_the_evaluated_list() {
        // `(a ,@(list 1 2 3) b) => (A 1 2 3 B)
        let mut vm = crate::runtime::boot();
        let sexp = Sexp::Backquote(Box::new(Sexp::List(vec![
            Sexp::Symbol("A".to_string()),
            Sexp::CommaAt(Box::new(Sexp::List(vec![
                Sexp::Symbol("LIST".to_string()),
                Sexp::Int(1),
                Sexp::Int(2),
                Sexp::Int(3),
            ]))),
            Sexp::Symbol("B".to_string()),
        ])));
        let v = eval_sexp(&mut vm, &sexp);
        let items = list_to_vec(&mut vm, v).unwrap();
        assert_eq!(items.len(), 5);
        assert!(matches!(items[1], Value::Fixnum(1)));
        assert!(matches!(items[3], Value::Fixnum(3)));
    }

    #[test]
    fn stray_comma_outside_backquote_is_an_error() {
        let mut vm = chiba_lisp_core::boot::make_vm();
        let sexp = Sexp::Comma(Box::new(Sexp::Int(1)));
        assert!(sexp_to_value(&mut vm, &sexp).is_err());
    }

    #[test]
    fn comma_at_outside_a_list_is_an_error() {
        let mut vm = chiba_lisp_core::boot::make_vm();
        // `,@1 — ,@ はリストの要素としてしか意味を持たない。
        let sexp = Sexp::Backquote(Box::new(Sexp::CommaAt(Box::new(Sexp::Int(1)))));
        assert!(sexp_to_value(&mut vm, &sexp).is_err());
    }

    #[test]
    fn nested_backquote_is_rejected_rather_than_silently_wrong() {
        let mut vm = chiba_lisp_core::boot::make_vm();
        // ``1 — 深さの区別を未実装のため、黙って誤った展開をするよりエラーにする。
        let sexp = Sexp::Backquote(Box::new(Sexp::Backquote(Box::new(Sexp::Int(1)))));
        assert!(sexp_to_value(&mut vm, &sexp).is_err());
    }
}
