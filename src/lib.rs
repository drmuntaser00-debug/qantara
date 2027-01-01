pub mod asm;
pub mod ast;
pub mod cache;
pub mod click_support;
pub mod flask_support;
pub mod codegen;
pub mod diag;
pub mod go;
pub mod hoist;
pub mod http;
pub mod ir;
pub mod js;
pub mod json;
pub mod lexer;
pub mod mcp;
pub mod multierror;
pub mod parser;
pub mod plan;
pub mod project;
pub mod project_v2;
pub mod project_mode;
pub mod project_links;
pub mod raw;
pub mod repair;
pub mod stdlib2;
pub mod symtab;
pub mod types;
pub mod wasm;

use std::path::{Path, PathBuf};
use ast::Stmt;

/// Conversion options shared by the CLI and library callers.
#[derive(Clone, Debug)]
pub struct Options {
    /// Number of worker threads for per-module parsing/conversion (1 = sequential).
    pub jobs: usize,
    /// Optional directory for the opt-in content-hash module cache.
    pub cache_dir: Option<PathBuf>,
    /// Print cache hit/miss counts to stderr (used by tests; off by default).
    pub cache_stats: bool,
    /// Run the IR optimizer (constant folding + dead branch/code removal). On by default.
    pub optimize: bool,
    /// Maximum number of diagnostics reported per file (default 20).
    pub max_errors: usize,
    /// Lenient mode: emit a panicking stub for functions/methods that fail
    /// translation and print a warning (E010) instead of refusing the file.
    pub lenient: bool,
    /// Project mode: every source file is translated on its own (local
    /// imports are not merged into the module).
    pub standalone: bool,
}

impl Options {
    pub fn new() -> Self {
        let default_jobs = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .min(8);
        let cache_dir = std::env::var("QANTARA_CACHE")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let cache_stats = std::env::var("QANTARA_CACHE_STATS")
            .ok()
            .map(|v| v == "1" || v == "true")
            .unwrap_or(false);
        let lenient = std::env::var("QANTARA_LENIENT")
            .map(|v| v == "1" || v == "true")
            .unwrap_or(false);
        Options {
            jobs: default_jobs,
            cache_dir,
            cache_stats,
            optimize: true,
            max_errors: 20,
            lenient,
            standalone: false,
        }
    }
}

impl Default for Options {
    fn default() -> Self {
        Options::new()
    }
}

/// Translate Python source (within the declared subset) to Rust source.
pub fn convert(source: &str) -> Result<String, String> {
    convert_file(source, Path::new("main.py"))
}

/// Translate JavaScript source (declared subset) to Rust source.
pub fn convert_js(source: &str) -> Result<String, String> {
    js::convert(source)
}

/// Validate JavaScript syntax only (lexer + parser); nothing is generated.
pub fn check_js(source: &str) -> Result<(), String> {
    js::check(source)
}

/// Translate TypeScript source (declared subset, types erased) to Rust source.
pub fn convert_ts(source: &str) -> Result<String, String> {
    js::convert_ts(source)
}

/// Validate TypeScript syntax only (lexer + parser); nothing is generated.
pub fn check_ts(source: &str) -> Result<(), String> {
    js::check_ts(source)
}

/// Translate Go source (declared subset) to standalone Rust source.
pub fn convert_go(source: &str) -> Result<String, String> {
    go::convert(source)
}

/// Validate Go syntax only (lexer + parser); nothing is generated.
pub fn check_go(source: &str) -> Result<(), String> {
    go::check(source)
}

/// Emit a standalone WebAssembly (WASI) module for the supported Python subset.
pub fn emit_wasm(source: &str) -> Result<Vec<u8>, String> {
    wasm::emit_wasm(source)
}

/// Emit standalone GNU as (AT&T) x86-64 Linux assembly for the supported Python subset.
pub fn emit_asm(source: &str) -> Result<String, String> {
    asm::emit_asm(source)
}

/// Emit standalone GNU as AArch64 Linux assembly for a Python-subset source file.
pub fn emit_asm_arm64(source: &str) -> Result<String, String> {
    asm::emit_asm_arm64(source)
}

/// Validate syntax only (lexer + parser); nothing is generated.
pub fn check(source: &str) -> Result<(), String> {
    let rewritten = click_support::rewrite_source(source, false)?;
    let rewritten = flask_support::rewrite_source(&rewritten, false)?;
    let (toks, lines) = lexer::tokenize_with_lines(&rewritten)?;
    let mut p = parser::Parser::with_lines(toks, lines);
    p.parse_module()?;
    Ok(())
}

/// Validate syntax only and report every recoverable syntax error.
pub fn check_all(source: &str) -> Result<(), Vec<String>> {
    check_all_opts(source, 20)
}

/// Validate syntax only, reporting up to `max_errors` syntax errors.
pub fn check_all_opts(source: &str, max_errors: usize) -> Result<(), Vec<String>> {
    let rewritten = match click_support::rewrite_source(source, false) {
        Ok(s) => s,
        Err(e) => return Err(vec![e]),
    };
    let rewritten = match flask_support::rewrite_source(&rewritten, false) {
        Ok(s) => s,
        Err(e) => return Err(vec![e]),
    };
    match multierror::parse_module_multi_opts(&rewritten, max_errors) {
        Ok(_) => Ok(()),
        Err(errs) => Err(errs),
    }
}

/// Convert a main file together with local modules it imports (merged into one file).
pub fn convert_project(source: &str, path: &Path) -> Result<Vec<Stmt>, String> {
    project_v2::convert_project(source, path)
}

/// Convert a main file (with local imports) straight to Rust source.
pub fn convert_file(source: &str, path: &Path) -> Result<String, String> {
    convert_file_opts(source, path, &Options::default()).map_err(|es| es.join("\n"))
}

/// Convert with explicit options; reports all syntax errors from a file at once.
pub fn convert_file_opts(
    source: &str,
    path: &Path,
    opts: &Options,
) -> Result<String, Vec<String>> {
    if crate::js::is_js_path(path) {
        return crate::js::convert_opts(source, &path.display().to_string());
    }
    if crate::js::is_ts_path(path) {
        return crate::js::convert_ts_opts(source, &path.display().to_string());
    }
    if crate::go::is_go_path(path) {
        return crate::go::convert_opts(source, &path.display().to_string());
    }
    let raw = raw::extract(source).map_err(|e| vec![e])?;
    let stmts = project_v2::convert_project_opts(&raw.source, path, opts)?;
    codegen::generate_collect_full(
        &stmts,
        opts.optimize,
        opts.max_errors,
        opts.lenient,
        &raw.blocks,
        &raw.rust_fns,
        &path.display().to_string(),
    )
}

/// Convert a Python source file as a project-mode module (v0.52.0): the
/// generated code imports the shared runtime module `crate::__qrt` instead of
/// embedding runtime helpers in every module.
pub fn convert_py_module_opts(
    source: &str,
    path: &Path,
    opts: &Options,
) -> Result<String, Vec<String>> {
    let raw = raw::extract(source).map_err(|e| vec![e])?;
    let stmts = project_v2::convert_project_opts(&raw.source, path, opts)?;
    codegen::generate_module_only(
        &stmts,
        opts.optimize,
        opts.max_errors,
        opts.lenient,
        &raw.blocks,
        &raw.rust_fns,
        &path.display().to_string(),
    )
}
