//! Direct Python -> x86-64 Linux assembly backend (v0.46.0).
//!
//! `emit_asm(source)` compiles the supported Python subset straight from the
//! parsed AST into GNU as (AT&T syntax) x86-64 assembly for Linux. The runtime
//! (tagged values, strings, lists, Python-matching float formatting) is
//! compiled from the same raw-int Python-subset runtime used by the WASM
//! backend, with low-level memory/float intrinsics emitted as x86-64
//! instructions. No Rust source, libc or external compiler is involved: the
//! emitted `.s` is assembled and linked directly (`as`+`ld`, or `cc`).

pub mod x64;

use crate::ast::Stmt;
use crate::lexer;
use crate::parser;

fn parse(src: &str) -> Result<Vec<Stmt>, String> {
    let (toks, lines) = lexer::tokenize_with_lines(src)?;
    let mut p = parser::Parser::with_lines(toks, lines);
    p.parse_module()
}

fn friendly_error(e: String) -> String {
    if e.contains("__qantara_listcomp") {
        return "x86-64 asm backend: list comprehensions are not supported yet".to_string();
    }
    if e.contains("__qantara_dictcomp") || e.contains("__qantara_setcomp") {
        return "x86-64 asm backend: dict/set comprehensions are not supported yet".to_string();
    }
    if e.contains("__qantara_ifexp") {
        return "x86-64 asm backend: conditional expressions (a if c else b) are not supported yet"
            .to_string();
    }
    if e.contains("__qantara_walrus") {
        return "x86-64 asm backend: the walrus operator ':=' is not supported yet".to_string();
    }
    if e.contains("__qantara_shl") || e.contains("__qantara_shr") {
        return "x86-64 asm backend: bit shift operators (<<, >>) are not supported yet in Python code"
            .to_string();
    }
    if e.contains("__qantara_args_splat")
        || e.contains("__qantara_kwargs_splat")
        || e.contains("__qantara_dict_splat")
        || e.contains("__qantara_star_target")
    {
        return "x86-64 asm backend: star unpacking is not supported yet".to_string();
    }
    if e.contains("__qantara_slice_assign") {
        return "x86-64 asm backend: slice assignment is not supported yet".to_string();
    }
    if e.contains("__qantara_del") {
        return "x86-64 asm backend: del is not supported yet".to_string();
    }
    if e.contains("__qantara_raise") {
        return "x86-64 asm backend: raise is not supported yet".to_string();
    }
    if e.contains("__qantara_yield") {
        return "x86-64 asm backend: yield / generators are not supported yet".to_string();
    }
    if e.contains("__qantara_dyncall") {
        return "x86-64 asm backend: dynamic calls are not supported yet".to_string();
    }
    if e.contains("__qantara_") {
        return "x86-64 asm backend: this Python feature is not supported yet".to_string();
    }
    e
}

/// Emit standalone GNU as (AT&T) x86-64 Linux assembly for a Python-subset source file.
pub fn emit_asm(source: &str) -> Result<String, String> {
    let user = parse(source)?;
    let rt_src = format!("\n{}\n{}", crate::wasm::runtime::RUNTIME_SRC, crate::wasm::SHIFT_RT);
    let rt = parse(&rt_src)?;
    let c = x64::Compiler::new(&user, &rt).map_err(friendly_error)?;
    c.compile(&user, &rt).map_err(friendly_error)
}
