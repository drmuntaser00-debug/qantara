//! Direct Python -> WebAssembly backend (v0.45.0).
//!
//! `emit_wasm(source)` compiles the supported Python subset straight from the
//! parsed AST into a standalone WebAssembly 1.0 module with a linear-memory
//! runtime and WASI `fd_write` printing. No Rust source or external compiler is
//! involved: the `.wasm` binary is assembled directly.

pub mod asm;
pub mod compile;
pub mod runtime;

use crate::ast::Stmt;
use crate::lexer;
use crate::parser;

fn parse(src: &str) -> Result<Vec<Stmt>, String> {
    let (toks, lines) = lexer::tokenize_with_lines(src)?;
    let mut p = parser::Parser::with_lines(toks, lines);
    p.parse_module()
}

/// Emit a standalone WebAssembly (WASI) module for a Python-subset source file.
/// Returns the raw `.wasm` bytes (version 1).
pub fn emit_wasm(source: &str) -> Result<Vec<u8>, String> {
    let user = parse(source)?;
    let rt = parse(runtime::RUNTIME_SRC)?;
    let c = compile::Compiler::new(&user, &rt)?;
    c.compile(&user, &rt)
}
