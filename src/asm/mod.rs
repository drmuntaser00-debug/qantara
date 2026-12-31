//! Direct Python -> native Linux assembly backends (x86-64 since v0.46.0, ARM64 v0.47.0).
//!
//! `emit_asm(source)` compiles the supported Python subset straight from the
//! parsed AST into GNU as (AT&T syntax) x86-64 assembly for Linux. The runtime
//! (tagged values, strings, lists, Python-matching float formatting) is
//! compiled from the same raw-int Python-subset runtime used by the WASM
//! backend, with low-level memory/float intrinsics emitted as x86-64
//! instructions. No Rust source, libc or external compiler is involved: the
//! emitted `.s` is assembled and linked directly (`as`+`ld`, or `cc`).

pub mod arm64;
pub mod x64;

use crate::ast::Stmt;
use crate::lexer;
use crate::parser;

fn parse(src: &str) -> Result<Vec<Stmt>, String> {
    let (toks, lines) = lexer::tokenize_with_lines(src)?;
    let mut p = parser::Parser::with_lines(toks, lines);
    p.parse_module()
}

fn friendly_error_named(e: String, backend: &str) -> String {
    let p = format!("{}: ", backend);
    if e.contains("__qantara_listcomp") {
        return format!("{}list comprehensions are not supported yet", p);
    }
    if e.contains("__qantara_dictcomp") || e.contains("__qantara_setcomp") {
        return format!("{}dict/set comprehensions are not supported yet", p);
    }
    if e.contains("__qantara_ifexp") {
        return format!(
            "{}conditional expressions (a if c else b) are not supported yet",
            p
        );
    }
    if e.contains("__qantara_walrus") {
        return format!("{}the walrus operator ':=' is not supported yet", p);
    }
    if e.contains("__qantara_shl") || e.contains("__qantara_shr") {
        return format!(
            "{}bit shift operators (<<, >>) are not supported yet in Python code",
            p
        );
    }
    if e.contains("__qantara_args_splat")
        || e.contains("__qantara_kwargs_splat")
        || e.contains("__qantara_dict_splat")
        || e.contains("__qantara_star_target")
    {
        return format!("{}star unpacking is not supported yet", p);
    }
    if e.contains("__qantara_slice_assign") {
        return format!("{}slice assignment is not supported yet", p);
    }
    if e.contains("__qantara_del") {
        return format!("{}del is not supported yet", p);
    }
    if e.contains("__qantara_raise") {
        return format!("{}raise is not supported yet", p);
    }
    if e.contains("__qantara_yield") {
        return format!("{}yield / generators are not supported yet", p);
    }
    if e.contains("__qantara_dyncall") {
        return format!("{}dynamic calls are not supported yet", p);
    }
    if e.contains("__qantara_") {
        return format!("{}this Python feature is not supported yet", p);
    }
    e
}

fn friendly_error(e: String) -> String {
    friendly_error_named(e, "x86-64 asm backend")
}

/// Emit standalone GNU as (AT&T) x86-64 Linux assembly for a Python-subset source file.
pub fn emit_asm(source: &str) -> Result<String, String> {
    let user = parse(source)?;
    let rt_src = format!("\n{}\n{}", crate::wasm::runtime::RUNTIME_SRC, crate::wasm::SHIFT_RT);
    let rt = parse(&rt_src)?;
    let c = x64::Compiler::new(&user, &rt).map_err(friendly_error)?;
    c.compile(&user, &rt).map_err(friendly_error)
}

/// Emit standalone GNU as (AArch64) ARM64 Linux assembly for a Python-subset source file.
pub fn emit_asm_arm64(source: &str) -> Result<String, String> {
    let user = parse(source)?;
    let rt_src = format!("\n{}\n{}", crate::wasm::runtime::RUNTIME_SRC, crate::wasm::SHIFT_RT);
    let rt = parse(&rt_src)?;
    let c = arm64::Compiler::new(&user, &rt)
        .map_err(|e| friendly_error_named(e, "ARM64 asm backend"))?;
    c.compile(&user, &rt)
        .map_err(|e| friendly_error_named(e, "ARM64 asm backend"))
}
