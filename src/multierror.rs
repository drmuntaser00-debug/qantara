//! Multi-error syntax reporting without changing the parser.
//!
//! The whole module is parsed first. If that fails, the token stream is split
//! into top-level statement chunks (respecting indentation and brackets) and
//! each chunk is parsed on its own, so several syntax errors can be reported
//! in one run (up to 20). Conversion never uses partial ASTs: any error means
//! the file is skipped and no Rust is emitted for it.

use crate::ast::Stmt;
use crate::lexer::{self, Token};
use crate::parser::Parser;

const MAX_ERRORS: usize = 20;

pub fn parse_module_multi(source: &str) -> Result<Vec<Stmt>, Vec<String>> {
    let (toks, lines) = match lexer::tokenize_with_lines(source) {
        Ok(x) => x,
        Err(e) => return Err(vec![e]),
    };
    let mut whole = Parser::with_lines(toks.clone(), lines.clone());
    match whole.parse_module() {
        Ok(stmts) => return Ok(stmts),
        Err(first_err) => {
            let segs = split_top_level(&toks, &lines);
            let mut errs: Vec<String> = Vec::new();
            let mut line_no = 1usize;
            for (seg_toks, seg_lines) in segs {
                if seg_toks.is_empty() {
                    continue;
                }
                if let Some(l) = seg_lines.first() {
                    line_no = *l;
                }
                let mut p = Parser::with_lines(seg_toks, seg_lines);
                if let Err(e) = p.parse_module() {
                    let msg = if e.starts_with("line ") {
                        e
                    } else {
                        format!("line {}: {}", line_no, e)
                    };
                    errs.push(msg);
                    if errs.len() >= MAX_ERRORS {
                        errs.push(format!(
                            "line {}: too many errors, stopping after {} errors",
                            line_no, MAX_ERRORS
                        ));
                        break;
                    }
                }
            }
            if errs.is_empty() {
                return Err(vec![first_err]);
            }
            Err(errs)
        }
    }
}

fn split_top_level(toks: &[Token], lines: &[usize]) -> Vec<(Vec<Token>, Vec<usize>)> {
    let mut out: Vec<(Vec<Token>, Vec<usize>)> = Vec::new();
    let mut cur_toks: Vec<Token> = Vec::new();
    let mut cur_lines: Vec<usize> = Vec::new();
    let mut indent = 0i32;
    let mut depth = 0i32;
    let n = toks.len();
    for i in 0..n {
        let t = &toks[i];
        if matches!(t, Token::Eof) {
            break;
        }
        cur_toks.push(t.clone());
        cur_lines.push(lines.get(i).copied().unwrap_or(0));
        match t {
            Token::LParen | Token::LBracket | Token::LBrace => depth += 1,
            Token::RParen | Token::RBracket | Token::RBrace => {
                if depth > 0 {
                    depth -= 1;
                }
            }
            Token::Indent => indent += 1,
            Token::Dedent => {
                if indent > 0 {
                    indent -= 1;
                }
            }
            _ => {}
        }
        let is_nl = matches!(t, Token::Newline);
        let is_dedent = matches!(t, Token::Dedent);
        let next_is_indent = i + 1 < n && matches!(toks[i + 1], Token::Indent);
        let boundary =
            depth == 0 && indent == 0 && ((is_nl && !next_is_indent) || is_dedent);
        if boundary {
            let has_code = cur_toks
                .iter()
                .any(|x| !matches!(x, Token::Newline | Token::Indent | Token::Dedent));
            if has_code {
                let last_line = cur_lines.last().copied().unwrap_or(0);
                cur_toks.push(Token::Eof);
                cur_lines.push(last_line);
                out.push((cur_toks.clone(), cur_lines.clone()));
            }
            cur_toks.clear();
            cur_lines.clear();
        }
    }
    if !cur_toks.is_empty() {
        let has_code = cur_toks
            .iter()
            .any(|x| !matches!(x, Token::Newline | Token::Indent | Token::Dedent));
        if has_code {
            let last_line = cur_lines.last().copied().unwrap_or(0);
            cur_toks.push(Token::Eof);
            cur_lines.push(last_line);
            out.push((cur_toks, cur_lines));
        }
    }
    out
}
