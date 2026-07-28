//! lexpr を使った S式 viewer の例。
//!
//! Common Lisp 風の `:keyword` 構文を有効にして S式をパースし、
//! 構造を型注釈つきのツリーとして表示する。

use lexpr::parse::{KeywordSyntax, NilSymbol, Options, TSymbol};
use lexpr::print;
use lexpr::{Cons, Value};

/// Common Lisp 風にパースするためのオプション。
/// - `:foo` 形式のキーワード
/// - `nil` を空リスト、`t` を真として扱う（Scheme の `#t`/`#f` ではなく）
fn cl_parse_options() -> Options {
    Options::new()
        .with_keyword_syntax(KeywordSyntax::ColonPrefix)
        .with_nil_symbol(NilSymbol::EmptyList)
        .with_t_symbol(TSymbol::True)
}

/// Common Lisp 風に出力するためのオプション。
/// - キーワードは `:foo`（Scheme の `#:foo` ではなく）
/// - 真偽は `t` / `nil`（Scheme の `#t`/`#f` ではなく）
fn cl_print_options() -> print::Options {
    print::Options::default()
        .with_keyword_syntax(KeywordSyntax::ColonPrefix)
        .with_bool_syntax(print::BoolSyntax::Symbol)
}

/// Cons を「proper list の要素列」と「末尾（dotted 部分）」に分解する。
/// `(a b c)` なら (要素=[a,b,c], 末尾=Nil)、
/// `(a b . c)` なら (要素=[a,b], 末尾=c) を返す。
fn split_list(cons: &Cons) -> (Vec<&Value>, &Value) {
    let mut items = Vec::new();
    let mut cur = cons;
    loop {
        items.push(cur.car());
        match cur.cdr() {
            Value::Cons(next) => {
                cur = next;
            }
            tail => {
                return (items, tail);
            }
        }
    }
}

/// 1 ノードの「型と値」を 1 行のラベルにする。
/// コンテナ（Cons / Vector）は子を持つので、ここでは見出しだけ返す。
fn label(value: &Value) -> String {
    match value {
        // 厳密 Common Lisp では nil ≡ () ≡ 偽。`EmptyList` 指定で nil と () は
        // どちらもこの Value::Null に統一される。Value::Nil は使われない。
        Value::Nil => "nil".to_string(),
        Value::Null => "nil  ; ≡ () ≡ 偽".to_string(),
        // 真は t、偽は nil として表示（Common Lisp に偽の専用トークンは無い）。
        Value::Bool(b) => {
            if *b {
                "t".to_string()
            } else {
                "nil  ; 偽".to_string()
            }
        }
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                format!("Number(i64) {i}")
            } else if let Some(u) = n.as_u64() {
                format!("Number(u64) {u}")
            } else if let Some(f) = n.as_f64() {
                format!("Number(f64) {f}")
            } else {
                format!("Number {n}")
            }
        }
        Value::Char(c) => format!("Char {c:?}"),
        Value::String(s) => format!("String {s:?}"),
        Value::Symbol(s) => format!("Symbol {s}"),
        Value::Keyword(k) => format!("Keyword :{k}"),
        Value::Bytes(b) => format!("Bytes {b:?}"),
        Value::Cons(_) => "List".to_string(),
        Value::Vector(_) => "Vector".to_string(),
    }
}

/// ツリー表示。`indent` はインデント段数。
fn view(value: &Value, indent: usize) {
    let pad = "  ".repeat(indent);
    println!("{pad}{}", label(value));

    match value {
        Value::Cons(cons) => {
            let (items, tail) = split_list(cons);
            for item in items {
                view(item, indent + 1);
            }
            if !matches!(tail, Value::Nil | Value::Null) {
                println!("{pad}  . (dotted tail)");
                view(tail, indent + 1);
            }
        }
        Value::Vector(items) => {
            for item in items.iter() {
                view(item, indent + 1);
            }
        }
        _ => {}
    }
}

fn main() {
    // Common Lisp 風の設定ファイルを模した S式サンプル。
    let src = r#"
        (config
          :name "viewer"
          :version 2
          :ratio 0.75
          :enabled t
          :disabled nil
          :empty ()
          :tags #(:alpha :beta :gamma)
          :window (:width 800 :height 600)
          :nested (a (b (c 1 2 3)))
          :pair (key . value))
    "#;

    println!("=== 入力 S式 ===");
    println!("{}", src.trim());

    let value = match lexpr::from_str_custom(src, cl_parse_options()) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("パース失敗: {e}");
            std::process::exit(1);
        }
    };

    println!("\n=== ツリー表示 ===");
    view(&value, 0);

    println!("\n=== 再シリアライズ（Display: Scheme 風がデフォルト） ===");
    println!("{value}");

    println!("\n=== 再シリアライズ（Common Lisp 風オプション指定） ===");
    let cl = lexpr::print::to_string_custom(&value, cl_print_options())
        .expect("print failed");
    println!("{cl}");
}
