pub mod ast;
pub mod codegen;
pub mod lexer;
pub mod parser;
pub mod project;
pub mod types;

use std::path::Path;
use ast::Stmt;

/// Translate Python source (within the declared subset) to Rust source.
pub fn convert(source: &str) -> Result<String, String> {
    let toks = lexer::tokenize(source)?;
    let mut p = parser::Parser::new(toks);
    let stmts = p.parse_module()?;
    codegen::generate(&stmts)
}

/// Validate syntax only (lexer + parser); nothing is generated.
pub fn check(source: &str) -> Result<(), String> {
    let (toks, lines) = lexer::tokenize_with_lines(source)?;
    let mut p = parser::Parser::with_lines(toks, lines);
    p.parse_module()?;
    Ok(())
}

/// Convert a main file together with local modules it imports (merged into one file).
pub fn convert_project(source: &str, path: &Path) -> Result<Vec<Stmt>, String> {
    project::convert_project(source, path)
}

/// Convert a main file (with local imports) straight to Rust source.
pub fn convert_file(source: &str, path: &Path) -> Result<String, String> {
    let stmts = convert_project(source, path)?;
    codegen::generate(&stmts)
}
