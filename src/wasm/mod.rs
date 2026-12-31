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

/// Shift operators `<<` and `>>` are parsed into calls to `__qantara_shl` /
/// `__qantara_shr`. The compiler runtime is written in the raw-int subset where
/// these helpers are just doubling/halving loops (the parser always rewrites
/// shift tokens into calls, so the helpers themselves avoid shift operators).
pub(crate) const SHIFT_RT: &str = r#"
def __qantara_shl(a, b):
    r = a
    i = 0
    while i < b:
        r = r * 2
        i += 1
    return r

def __qantara_shr(a, b):
    r = a
    i = 0
    while i < b:
        if r < 0:
            r = (r - 1) // 2
        else:
            r = r // 2
        i += 1
    return r
"#;

fn parse(src: &str) -> Result<Vec<Stmt>, String> {
    let (toks, lines) = lexer::tokenize_with_lines(src)?;
    let mut p = parser::Parser::with_lines(toks, lines);
    p.parse_module()
}

fn friendly_error(e: String) -> String {
    if e.contains("__qantara_listcomp") {
        return "WASM backend: list comprehensions are not supported yet".to_string();
    }
    if e.contains("__qantara_dictcomp") || e.contains("__qantara_setcomp") {
        return "WASM backend: dict/set comprehensions are not supported yet".to_string();
    }
    if e.contains("__qantara_ifexp") {
        return "WASM backend: conditional expressions (a if c else b) are not supported yet"
            .to_string();
    }
    if e.contains("__qantara_walrus") {
        return "WASM backend: the walrus operator ':=' is not supported yet".to_string();
    }
    if e.contains("__qantara_shl") || e.contains("__qantara_shr") {
        return "WASM backend: bit shift operators (<<, >>) are not supported yet in Python code"
            .to_string();
    }
    if e.contains("__qantara_args_splat")
        || e.contains("__qantara_kwargs_splat")
        || e.contains("__qantara_dict_splat")
        || e.contains("__qantara_star_target")
    {
        return "WASM backend: star unpacking is not supported yet".to_string();
    }
    if e.contains("__qantara_slice_assign") {
        return "WASM backend: slice assignment is not supported yet".to_string();
    }
    if e.contains("__qantara_del") {
        return "WASM backend: del is not supported yet".to_string();
    }
    if e.contains("__qantara_raise") {
        return "WASM backend: raise is not supported yet".to_string();
    }
    if e.contains("__qantara_yield") {
        return "WASM backend: yield / generators are not supported yet".to_string();
    }
    if e.contains("__qantara_dyncall") {
        return "WASM backend: dynamic calls are not supported yet".to_string();
    }
    if e.contains("__qantara_") {
        return "WASM backend: this Python feature is not supported yet".to_string();
    }
    e
}

/// Emit a standalone WebAssembly (WASI) module for a Python-subset source file.
/// Returns the raw `.wasm` bytes (version 1).
pub fn emit_wasm(source: &str) -> Result<Vec<u8>, String> {
    let user = parse(source)?;
    let rt_src = format!("{}\n{}", runtime::RUNTIME_SRC, SHIFT_RT);
    let rt = parse(&rt_src)?;
    let c = compile::Compiler::new(&user, &rt).map_err(friendly_error)?;
    c.compile(&user, &rt).map_err(friendly_error)
}
