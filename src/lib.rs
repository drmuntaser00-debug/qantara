pub mod ast;
pub mod codegen;
pub mod lexer;
pub mod parser;
pub mod types;

/// Translate Python source (within the declared subset) to Rust source.
pub fn convert(source: &str) -> Result<String, String> {
    let toks = lexer::tokenize(source)?;
    let mut p = parser::Parser::new(toks);
    let stmts = p.parse_module()?;
    codegen::generate(&stmts)
}
