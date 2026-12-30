//! JavaScript (ES subset) + TypeScript frontend for Qantara (v0.27.0).
//!
//! A separate hand-written front end — lexer, parser, AST and codegen — that
//! lowers a declared subset of JavaScript to a standalone Rust program using
//! a small dynamic `JsVal` runtime, so output matches Node.js.

pub mod ast;
pub mod codegen;
pub mod js_emit;
pub mod lexer;
pub mod parser;

use std::path::Path;

/// True when the path points at a JavaScript source file (.js or .mjs).
pub fn is_js_path(path: &Path) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => ext.eq_ignore_ascii_case("js") || ext.eq_ignore_ascii_case("mjs"),
        None => false,
    }
}

/// True when the path points at a TypeScript source file (.ts or .mts).
pub fn is_ts_path(path: &Path) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => ext.eq_ignore_ascii_case("ts") || ext.eq_ignore_ascii_case("mts"),
        None => false,
    }
}

/// Translate JavaScript source (declared subset) to standalone Rust source.
pub fn convert(source: &str) -> Result<String, String> {
    convert_opts(source, "main.js").map_err(|es| es.join("\n"))
}

/// Like `convert`, but reports every collected error as its own string.
pub fn convert_opts(source: &str, label: &str) -> Result<String, Vec<String>> {
    let stmts = parser::parse(source).map_err(|e| vec![e])?;
    codegen::generate(&stmts, label)
}

/// Validate JavaScript syntax only (lexer + parser); nothing is generated.
pub fn check(source: &str) -> Result<(), String> {
    parser::parse(source).map(|_| ())
}

/// Validate syntax and return the error list (same shape as the Python path).
pub fn check_all(source: &str) -> Result<(), Vec<String>> {
    parser::parse(source).map(|_| ()).map_err(|e| vec![e])
}

/// Translate TypeScript source (JavaScript subset + erased types) to Rust.
pub fn convert_ts(source: &str) -> Result<String, String> {
    convert_ts_opts(source, "main.ts").map_err(|es| es.join("\n"))
}

/// Like `convert_ts`, but reports every collected error as its own string.
pub fn convert_ts_opts(source: &str, label: &str) -> Result<String, Vec<String>> {
    let stmts = parser::parse_ts(source).map_err(|e| vec![e])?;
    codegen::generate(&stmts, label)
}

/// Validate TypeScript syntax only (lexer + parser); nothing is generated.
pub fn check_ts(source: &str) -> Result<(), String> {
    parser::parse_ts(source).map(|_| ())
}

/// Validate TypeScript syntax and return the error list.
pub fn check_all_ts(source: &str) -> Result<(), Vec<String>> {
    parser::parse_ts(source).map(|_| ()).map_err(|e| vec![e])
}

/// Strip TypeScript type syntax and return plain JavaScript (used to compare
/// with Node.js in `verify` and the TS fixture tests).
pub fn strip_types(source: &str) -> Result<String, String> {
    let stmts = parser::parse_ts(source)?;
    Ok(js_emit::emit(&stmts))
}
