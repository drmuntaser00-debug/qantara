//! JavaScript (ES subset) frontend for Qantara (v0.24.0).
//!
//! A separate hand-written front end — lexer, parser, AST and codegen — that
//! lowers a declared subset of JavaScript to a standalone Rust program using
//! a small dynamic `JsVal` runtime, so output matches Node.js.

pub mod ast;
pub mod lexer;

use std::path::Path;

/// True when the path points at a JavaScript source file (.js or .mjs).
pub fn is_js_path(path: &Path) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => ext.eq_ignore_ascii_case("js") || ext.eq_ignore_ascii_case("mjs"),
        None => false,
    }
}
