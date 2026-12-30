//! Multi-error syntax reporting without changing the parser.
//!
//! The whole module is parsed first. If that fails, the token stream is split
//! into top-level statement chunks (respecting indentation and brackets) and
//! each chunk is parsed on its own, so several syntax errors can be reported
//! in one run (up to the configured limit, 20 by default). Conversion never
//! uses partial ASTs: any error means the file is skipped and no Rust is
//! emitted for it.

use crate::ast::Stmt;
use crate::lexer::{self, Token};
use crate::parser::Parser;

const MAX_ERRORS: usize = 20;

pub fn parse_module_multi(source: &str) -> Result<Vec<Stmt>, Vec<String>> {
    parse_module_multi_opts(source, MAX_ERRORS)
}

pub fn parse_module_multi_opts(source: &str, max_errors: usize) -> Result<Vec<Stmt>, Vec<String>> {
    parse_module_multi_opts_lenient(source, max_errors, false)
}

pub fn parse_module_multi_opts_lenient(
    source: &str,
    max_errors: usize,
    lenient: bool,
) -> Result<Vec<Stmt>, Vec<String>> {
    let max_errors = max_errors.max(1);
    let (toks, spans) = match lexer::tokenize_with_spans(source) {
        Ok(x) => x,
        Err(e) => return Err(vec![e]),
    };
    let lines: Vec<usize> = spans.iter().map(|(l, _)| *l).collect();
    let cols: Vec<usize> = spans.iter().map(|(_, c)| *c).collect();
    let mut whole = Parser::with_spans(toks.clone(), lines.clone(), cols.clone());
    whole.lenient = lenient;
    match whole.parse_module() {
        Ok(stmts) => return Ok(stmts),
        Err(first_err) => {
            let segs = split_top_level(&toks, &lines, &cols);
            let mut errs: Vec<String> = Vec::new();
            let mut line_no = 1usize;
            let mut col_no = 0usize;
            for (seg_toks, seg_lines, seg_cols) in segs {
                if seg_toks.is_empty() {
                    continue;
                }
                if let Some(l) = seg_lines.first() {
                    line_no = *l;
                }
                if let Some(c) = seg_cols.first() {
                    col_no = *c;
                }
                let mut p = Parser::with_spans(seg_toks, seg_lines, seg_cols);
                p.lenient = lenient;
                if let Err(e) = p.parse_module() {
                    let msg = if e.starts_with("line ") {
                        e
                    } else if col_no > 0 {
                        format!("line {}:{}: {}", line_no, col_no, e)
                    } else {
                        format!("line {}: {}", line_no, e)
                    };
                    errs.push(msg);
                    if errs.len() >= max_errors {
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

fn split_top_level(
    toks: &[Token],
    lines: &[usize],
    cols: &[usize],
) -> Vec<(Vec<Token>, Vec<usize>, Vec<usize>)> {
    let mut out: Vec<(Vec<Token>, Vec<usize>, Vec<usize>)> = Vec::new();
    let mut cur_toks: Vec<Token> = Vec::new();
    let mut cur_lines: Vec<usize> = Vec::new();
    let mut cur_cols: Vec<usize> = Vec::new();
    let mut indent = 0i32;
    let mut depth = 0i32;
    let mut decorator_pending = false;
    let n = toks.len();
    for i in 0..n {
        let t = &toks[i];
        if matches!(t, Token::Eof) {
            break;
        }
        if cur_toks.iter().all(|x| matches!(x, Token::Newline | Token::Indent | Token::Dedent))
            && matches!(t, Token::At)
        {
            decorator_pending = true;
        }
        cur_toks.push(t.clone());
        cur_lines.push(lines.get(i).copied().unwrap_or(0));
        cur_cols.push(cols.get(i).copied().unwrap_or(0));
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
        let mut next_significant = i + 1;
        while next_significant < n
            && matches!(
                toks[next_significant],
                Token::Newline | Token::Indent | Token::Dedent
            )
        {
            next_significant += 1;
        }
        let next_continues = next_significant < n
            && matches!(
                toks[next_significant],
                Token::KwElse
                    | Token::KwElif
                    | Token::KwExcept
                    | Token::KwFinally
            );
        let mut boundary =
            depth == 0 && indent == 0 && ((is_nl && !next_is_indent) || is_dedent);
        if boundary && next_continues {
            boundary = false;
        }
        if boundary && is_nl && decorator_pending {
            boundary = false;
        }
        if boundary {
            let has_code = cur_toks
                .iter()
                .any(|x| !matches!(x, Token::Newline | Token::Indent | Token::Dedent));
            if has_code {
                let last_line = cur_lines.last().copied().unwrap_or(0);
                let last_col = cur_cols.last().copied().unwrap_or(0);
                cur_toks.push(Token::Eof);
                cur_lines.push(last_line);
                cur_cols.push(last_col);
                out.push((cur_toks.clone(), cur_lines.clone(), cur_cols.clone()));
            }
            cur_toks.clear();
            cur_lines.clear();
            cur_cols.clear();
            decorator_pending = false;
        }
    }
    if !cur_toks.is_empty() {
        let has_code = cur_toks
            .iter()
            .any(|x| !matches!(x, Token::Newline | Token::Indent | Token::Dedent));
        if has_code {
            let last_line = cur_lines.last().copied().unwrap_or(0);
            let last_col = cur_cols.last().copied().unwrap_or(0);
            cur_toks.push(Token::Eof);
            cur_lines.push(last_line);
            cur_cols.push(last_col);
            out.push((cur_toks, cur_lines, cur_cols));
        }
    }
    out
}
