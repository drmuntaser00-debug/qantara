//! Go (subset) frontend for Qantara (v0.29.0).
//!
//! A separate hand-written front end — lexer, parser, AST and a typed
//! code generator — that lowers a declared subset of Go to standalone Rust
//! (std only). Because Go is statically typed, the generated Rust keeps real
//! types (int -> i64, float64 -> f64, string -> String, []T -> Vec<T>,
//! map[K]V -> HashMap<K, V>, structs -> owned Rust structs).

pub mod ast;
pub mod codegen;
pub mod codegen2;
pub mod codegen3;
pub mod codegen4;
pub mod lexer;
pub mod parser;
pub mod parser2;
pub mod v29;

use std::path::Path;

/// True when the path points at a Go source file (.go).
pub fn is_go_path(path: &Path) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => ext.eq_ignore_ascii_case("go"),
        None => false,
    }
}

/// Translate Go source (declared subset) to standalone Rust source.
pub fn convert(source: &str) -> Result<String, String> {
    convert_opts(source, "main.go").map_err(|es| es.join("\n"))
}

/// Like `convert`, but reports every collected error as its own string.
pub fn convert_opts(source: &str, _label: &str) -> Result<String, Vec<String>> {
    let prog = match parser::parse(source) {
        Ok(p) => p,
        Err(e) => return Err(vec![e]),
    };
    match codegen::generate(&prog) {
        Ok(code) => Ok(code),
        Err(e) => Err(vec![e]),
    }
}

/// Validate Go syntax only (lexer + parser); nothing is generated.
pub fn check(source: &str) -> Result<(), String> {
    parser::parse(source).map(|_| ())
}

/// Validate syntax and return the error list (same shape as the other frontends).
pub fn check_all(source: &str) -> Result<(), Vec<String>> {
    parser::parse(source).map(|_| ()).map_err(|e| vec![e])
}
