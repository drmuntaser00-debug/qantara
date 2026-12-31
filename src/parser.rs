use crate::ast::*;
use crate::lexer::{self, Token};

pub struct Parser {
    toks: Vec<Token>,
    lines: Vec<usize>,
    cols: Vec<usize>,
    pos: usize,
    pub lenient: bool,
    pub quiet: bool,
    gensym: usize,
}

impl Parser {
    pub fn new(toks: Vec<Token>) -> Self {
        let n = toks.len();
        Parser { toks, lines: vec![0; n], cols: vec![0; n], pos: 0, lenient: false, gensym: 0 , quiet: false }
    }

    pub fn with_lines(toks: Vec<Token>, lines: Vec<usize>) -> Self {
        let n = toks.len();
        Parser { toks, lines, cols: vec![0; n], pos: 0, lenient: false, gensym: 0 , quiet: false }
    }

    pub fn with_spans(toks: Vec<Token>, lines: Vec<usize>, cols: Vec<usize>) -> Self {
        Parser { toks, lines, cols, pos: 0, lenient: false, gensym: 0 , quiet: false }
    }

    pub fn parse_module(&mut self) -> Result<Vec<Stmt>, String> {
        let mut stmts = Vec::new();
        while !self.at(&Token::Eof) {
            stmts.push(self.parse_stmt()?);
        }
        Ok(stmts)
    }

    fn line_at(&self, pos: usize) -> usize {
        self.lines.get(pos).copied().unwrap_or(0)
    }

    fn cur_line(&self) -> usize {
        self.line_at(self.pos.min(self.toks.len().saturating_sub(1)))
    }

    fn col_at(&self, pos: usize) -> usize {
        self.cols.get(pos).copied().unwrap_or(0)
    }

    fn cur_col(&self) -> usize {
        self.col_at(self.pos.min(self.toks.len().saturating_sub(1)))
    }

    fn pos_err(&self, msg: String) -> String {
        let l = self.cur_line();
        let c = self.cur_col();
        if l > 0 && c > 0 {
            format!("line {}:{}: {}", l, c, msg)
        } else if l > 0 {
            format!("line {}: {}", l, msg)
        } else {
            msg
        }
    }

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        let start_line = self.cur_line();
        let start_col = self.cur_col();
        match self.parse_stmt_inner() {
            Ok(s) => Ok(s),
            Err(e) => {
                if start_line > 0 && !e.starts_with("line ") {
                    if start_col > 0 {
                        Err(format!("line {}:{}: {}", start_line, start_col, e))
                    } else {
                        Err(format!("line {}: {}", start_line, e))
                    }
                } else {
                    Err(e)
                }
            }
        }
    }

    fn peek(&self) -> &Token {
        &self.toks[self.pos.min(self.toks.len() - 1)]
    }

    fn peek_at(&self, n: usize) -> &Token {
        &self.toks[(self.pos + n).min(self.toks.len() - 1)]
    }

    fn next(&mut self) -> Token {
        let t = self.peek().clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }

    fn at(&self, t: &Token) -> bool {
        self.peek() == t
    }

    fn expect(&mut self, t: &Token) -> Result<(), String> {
        if self.at(t) {
            self.next();
            Ok(())
        } else {
            Err(self.pos_err(format!("expected {:?}, found {:?}", t, self.peek())))
        }
    }

    fn expect_name(&mut self) -> Result<String, String> {
        match self.peek().clone() {
            Token::Name(n) => {
                self.next();
                Ok(n)
            }
            other => Err(self.pos_err(format!("expected a name, found {:?}", other))),
        }
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, String> {
        if !self.at(&Token::Newline) {
            // Inline body: `if x: return 1`, `def f(): ...`, `class A: pass`.
            let mut stmts = Vec::new();
            stmts.push(self.parse_stmt()?);
            return Ok(stmts);
        }
        self.expect(&Token::Newline)?;
        self.expect(&Token::Indent)?;
        let mut stmts = Vec::new();
        while !self.at(&Token::Dedent) && !self.at(&Token::Eof) {
            stmts.push(self.parse_stmt()?);
        }
        self.expect(&Token::Dedent)?;
        Ok(stmts)
    }

    fn parse_elif_else(&mut self) -> Result<Vec<Stmt>, String> {
        if self.at(&Token::KwElif) {
            self.next();
            let cond = self.parse_expr()?;
            self.expect(&Token::Colon)?;
            let body = self.parse_block()?;
            let orelse = self.parse_elif_else()?;
            Ok(vec![Stmt::If { cond, body, orelse }])
        } else if self.at(&Token::KwElse) {
            self.next();
            self.expect(&Token::Colon)?;
            self.parse_block()
        } else {
            Ok(Vec::new())
        }
    }

    fn looks_like_match_stmt(&self) -> bool {
        if self.peek_at(1) == &Token::Colon {
            return false;
        }
        let mut depth = 0i32;
        let mut k = self.pos + 1;
        while k < self.toks.len() {
            match &self.toks[k] {
                Token::LParen | Token::LBracket | Token::LBrace => depth += 1,
                Token::RParen | Token::RBracket | Token::RBrace => {
                    if depth > 0 {
                        depth -= 1;
                    }
                }
                Token::Newline | Token::Eof => return false,
                Token::Assign if depth == 0 => return false,
                Token::Colon if depth == 0 => return true,
                _ => {}
            }
            k += 1;
        }
        false
    }

    fn skip_annotation(&mut self) -> Result<(), String> {
        let mut depth = 0i32;
        loop {
            match self.peek() {
                Token::LParen | Token::LBracket | Token::LBrace => {
                    depth += 1;
                    self.next();
                }
                Token::RParen | Token::RBracket | Token::RBrace => {
                    if depth == 0 {
                        return Ok(());
                    }
                    depth -= 1;
                    self.next();
                }
                Token::Comma | Token::Assign if depth == 0 => return Ok(()),
                Token::Eof => return Ok(()),
                Token::Newline | Token::Indent | Token::Dedent if depth == 0 => return Ok(()),
                Token::Colon if depth == 0 => return Ok(()),
                _ => {
                    self.next();
                }
            }
        }
    }

    fn capture_annotation(&mut self) -> Result<String, String> {
        let mut depth = 0i32;
        let mut out = String::new();
        loop {
            match self.peek() {
                Token::LParen | Token::LBracket | Token::LBrace => {
                    depth += 1;
                    let t = self.next();
                    match t {
                        Token::LParen => out.push('('),
                        Token::LBracket => out.push('['),
                        _ => out.push('{'),
                    }
                }
                Token::RParen | Token::RBracket | Token::RBrace => {
                    if depth == 0 {
                        return Ok(out);
                    }
                    depth -= 1;
                    let t = self.next();
                    match t {
                        Token::RParen => out.push(')'),
                        Token::RBracket => out.push(']'),
                        _ => out.push('}'),
                    }
                }
                Token::Comma | Token::Assign | Token::Colon if depth == 0 => return Ok(out),
                Token::Eof | Token::Newline | Token::Indent | Token::Dedent if depth == 0 => {
                    return Ok(out)
                }
                Token::Name(n) => {
                    out.push_str(&n);
                    self.next();
                }
                Token::Str(x) => {
                    out.push_str(&x);
                    self.next();
                }
                Token::Dot => {
                    out.push('.');
                    self.next();
                }
                Token::Comma => {
                    out.push(',');
                    self.next();
                }
                Token::Pipe => {
                    out.push('|');
                    self.next();
                }
                Token::Star => {
                    out.push('*');
                    self.next();
                }
                _ => {
                    self.next();
                }
            }
        }
    }

    fn parse_pattern(&mut self) -> Result<Pattern, String> {
        match self.peek().clone() {
            Token::Name(n) if n == "_" => {
                self.next();
                Ok(Pattern::Wildcard)
            }
            Token::Name(n) => {
                self.next();
                let mut cname = n.clone();
                let mut dotted = false;
                while self.at(&Token::Dot) {
                    self.next();
                    let part = self.expect_name()?;
                    cname.push('.');
                    cname.push_str(&part);
                    dotted = true;
                }
                if self.at(&Token::LParen) {
                    self.next();
                    let mut fields: Vec<(String, Pattern)> = Vec::new();
                    let mut positional: Vec<Pattern> = Vec::new();
                    while !self.at(&Token::RParen) {
                        if self.at(&Token::Comma) {
                            self.next();
                            continue;
                        }
                        if self.at(&Token::Star) {
                            return Err("star patterns are not supported".to_string());
                        }
                        let save = self.pos;
                        let fname = self.expect_name()?;
                        if !self.at(&Token::Assign) {
                            self.pos = save;
                            let pat = self.parse_pattern()?;
                            positional.push(pat);
                            if self.at(&Token::Comma) {
                                self.next();
                            }
                            continue;
                        }
                        self.next();
                        let pat = self.parse_pattern()?;
                        fields.push((fname, pat));
                        if self.at(&Token::Comma) {
                            self.next();
                        }
                    }
                    self.expect(&Token::RParen)?;
                    if !positional.is_empty() && fields.is_empty() {
                        if (n == "int" || n == "str" || n == "float" || n == "bool")
                            && positional.len() == 1
                        {
                            return Ok(Pattern::TypeCapture { name: n, var: None, inner: Box::new(positional.remove(0)) });
                        }
                        return Err(format!("class pattern '{}' with positional fields is not supported", n));
                    }
                    return Ok(Pattern::Class { name: cname, fields });
                }
                if dotted {
                    return Ok(Pattern::Value(cname));
                }
                Ok(Pattern::Capture(n))
            }
            Token::Int(v) => {
                self.next();
                Ok(Pattern::Int(v))
            }
            Token::Float(v) => {
                self.next();
                Ok(Pattern::Float(v))
            }
            Token::Str(s) => {
                self.next();
                Ok(Pattern::Str(s))
            }
            Token::KwTrue => {
                self.next();
                Ok(Pattern::Bool(true))
            }
            Token::KwFalse => {
                self.next();
                Ok(Pattern::Bool(false))
            }
            Token::KwNone => {
                self.next();
                Ok(Pattern::None)
            }
            Token::Minus => {
                self.next();
                match self.peek().clone() {
                    Token::Int(v) => {
                        self.next();
                        Ok(Pattern::Int(-v))
                    }
                    Token::Float(v) => {
                        self.next();
                        Ok(Pattern::Float(-v))
                    }
                    other => Err(format!(
                        "unsupported match pattern starting with {:?}",
                        other
                    )),
                }
            }
            Token::LBracket | Token::LParen => {
                let close = if self.at(&Token::LBracket) {
                    Token::RBracket
                } else {
                    Token::RParen
                };
                self.next();
                let mut items: Vec<Pattern> = Vec::new();
                while !self.at(&close) {
                    if self.at(&Token::Comma) {
                        self.next();
                        continue;
                    }
                    if self.at(&Token::Star) {
                        return Err("star patterns are not supported".to_string());
                    }
                    items.push(self.parse_pattern()?);
                    if self.at(&Token::Comma) {
                        self.next();
                    }
                }
                self.expect(&close)?;
                Ok(Pattern::Seq(items))
            }
            Token::LBrace => Err(
                "mapping patterns are not supported; use literals, sequences, class patterns, names, _ or '1 | 2'"
                    .to_string(),
            ),
            other => Err(format!(
                "unsupported match pattern starting with {:?}",
                other
            )),
        }
    }

    fn parse_params(&mut self) -> Result<Vec<Param>, String> {
        let mut params: Vec<Param> = Vec::new();
        let mut seen_default = false;
        let mut seen_star = false;
        let mut kwonly_mode = false;
        let mut seen_varkw = false;
        while !self.at(&Token::RParen) {
            if seen_varkw {
                return Err("**kwargs must be the last parameter".to_string());
            }
            if self.at(&Token::Slash) {
                self.next();
                if self.at(&Token::Comma) {
                    self.next();
                    continue;
                }
                break;
            }
            if self.at(&Token::Pow) {
                self.next();
                let name = self.expect_name()?;
                let annot = if self.at(&Token::Colon) {
                    self.next();
                    let a = self.capture_annotation()?;
                    if a.is_empty() { None } else { Some(a) }
                } else {
                    None
                };
                params.push(Param {
                    name,
                    default: None,
                    vararg: false,
                    varkw: true,
                    kwonly: true,
                    annot,
                });
                seen_varkw = true;
                if self.at(&Token::Comma) {
                    self.next();
                }
                continue;
            }
            if self.at(&Token::Star) {
                self.next();
                if self.at(&Token::Comma) {
                    self.next();
                    if seen_star {
                        return Err("only one *args parameter is allowed".to_string());
                    }
                    seen_star = true;
                    kwonly_mode = true;
                    continue;
                }
                if self.at(&Token::RParen) {
                    if seen_star {
                        return Err("only one *args parameter is allowed".to_string());
                    }
                    seen_star = true;
                    kwonly_mode = true;
                    break;
                }
                if seen_star {
                    return Err("only one *args parameter is allowed".to_string());
                }
                seen_star = true;
                let name = self.expect_name()?;
                let annot = if self.at(&Token::Colon) {
                    self.next();
                    let a = self.capture_annotation()?;
                    if a.is_empty() { None } else { Some(a) }
                } else {
                    None
                };
                if self.at(&Token::Assign) {
                    return Err("*args cannot have a default value".to_string());
                }
                params.push(Param {
                    name,
                    default: None,
                    vararg: true,
                    varkw: false,
                    kwonly: false,
                    annot,
                });
                kwonly_mode = true;
                if self.at(&Token::Comma) {
                    self.next();
                } else {
                    break;
                }
                continue;
            }
            let name = self.expect_name()?;
            let annot = if self.at(&Token::Colon) {
                self.next();
                let a = self.capture_annotation()?;
                if a.is_empty() { None } else { Some(a) }
            } else {
                None
            };
            let default = if self.at(&Token::Assign) {
                self.next();
                Some(self.parse_expr()?)
            } else {
                None
            };
            if !kwonly_mode {
                if default.is_some() {
                    seen_default = true;
                } else if seen_default {
                    return Err(
                        "non-default argument follows default argument".to_string(),
                    );
                }
            }
            params.push(Param {
                name,
                default,
                vararg: false,
                varkw: false,
                kwonly: kwonly_mode,
                annot,
            });
            if self.at(&Token::Comma) {
                self.next();
            } else {
                break;
            }
        }
        if seen_varkw {
            if let Some(last) = params.last() {
                if !last.varkw {
                    return Err("**kwargs must be the last parameter".to_string());
                }
            }
        }
        Ok(params)
    }

    fn parse_dotted_name(&mut self) -> Result<String, String> {
        let mut name = self.expect_name()?;
        while self.at(&Token::Dot) {
            self.next();
            let part = self.expect_name()?;
            name.push('.');
            name.push_str(&part);
        }
        Ok(name)
    }

    fn is_aug_assign(t: &Token) -> Option<BinOp> {
        match t {
            Token::PlusAssign => Some(BinOp::Add),
            Token::MinusAssign => Some(BinOp::Sub),
            Token::StarAssign => Some(BinOp::Mul),
            Token::SlashAssign => Some(BinOp::Div),
            Token::FloorDivAssign => Some(BinOp::FloorDiv),
            Token::PowAssign => Some(BinOp::Pow),
            Token::PipeAssign => Some(BinOp::BitOr),
            Token::AmpAssign => Some(BinOp::BitAnd),
            Token::CaretAssign => Some(BinOp::BitXor),
            Token::PercentAssign => Some(BinOp::Mod),
            _ => None,
        }
    }

    fn parse_assign_rhs(&mut self) -> Result<Expr, String> {
        let first = self.parse_expr()?;
        if self.at(&Token::Comma) {
            let mut items = vec![first];
            while self.at(&Token::Comma) {
                self.next();
                if self.at(&Token::Newline) {
                    break;
                }
                items.push(self.parse_expr()?);
            }
            Ok(Expr::Tuple(items))
        } else {
            Ok(first)
        }
    }

    fn parse_stmt_inner(&mut self) -> Result<Stmt, String> {
        match self.peek().clone() {
            Token::At => {
                self.next();
                let mut dec = self.expect_name()?;
                while self.at(&Token::Dot) {
                    self.next();
                    let part = self.expect_name()?;
                    dec.push('.');
                    dec.push_str(&part);
                }
                if dec == "wraps" || dec == "functools.wraps" {
                    if self.at(&Token::LParen) {
                        self.next();
                        let mut depth = 1usize;
                        while depth > 0 {
                            match self.peek() {
                                Token::LParen => depth += 1,
                                Token::RParen => depth -= 1,
                                Token::Eof => break,
                                _ => {}
                            }
                            self.next();
                        }
                    }
                    if self.at(&Token::Newline) {
                        self.next();
                    }
                    let inner = self.parse_stmt_inner()?;
                    return match inner {
                        Stmt::FuncDef { .. } => Ok(inner),
                        _ => Err("@wraps must be followed by a def".to_string()),
                    };
                }
                if dec == "lru_cache" || dec == "functools.lru_cache" {
                    if self.at(&Token::LParen) {
                        self.next();
                        let mut depth = 1usize;
                        while depth > 0 {
                            match self.peek() {
                                Token::LParen => depth += 1,
                                Token::RParen => depth -= 1,
                                Token::Eof => break,
                                _ => {}
                            }
                            self.next();
                        }
                    }
                    if self.at(&Token::Newline) {
                        self.next();
                    }
                    let inner = self.parse_stmt_inner()?;
                    return match inner {
                        Stmt::FuncDef { name, params, body, is_static, is_property, .. } => {
                            Ok(Stmt::FuncDef {
                                name,
                                params,
                                body,
                                is_static,
                                is_property,
                                is_lru_cache: true,
                            })
                        }
                        _ => Err("@lru_cache must be followed by a def".to_string()),
                    };
                }
                if dec != "staticmethod"
                    && dec != "property"
                    && dec != "classmethod"
                    && dec != "dataclass"
                {
                    if self.lenient {
                        if self.at(&Token::LParen) {
                            self.skip_balanced_parens()?;
                        }
                        if self.at(&Token::Newline) {
                            self.next();
                        }
                        if !self.quiet {
                            eprintln!(
                                "line {}: warning[E010]: decorator @{} ignored in lenient mode",
                                self.cur_line(),
                                dec
                            );
                        }
                        let inner = self.parse_stmt_inner()?;
                        return match inner {
                            Stmt::FuncDef { .. } | Stmt::ClassDef { .. } => Ok(inner),
                            _ => Err(format!("decorator @{} must be followed by a def or class", dec)),
                        };
                    }
                    return Err(format!(
                        "decorator @{} is not supported (supported: @staticmethod, @property, @classmethod, @dataclass, @lru_cache)",
                        dec
                    ));
                }
                if self.at(&Token::LParen) {
                    if dec == "dataclass" {
                        self.skip_balanced_parens()?;
                    } else {
                        return Err(format!(
                            "decorator @{} with arguments is not supported",
                            dec
                        ));
                    }
                }
                if self.at(&Token::Newline) {
                    self.next();
                }
                let inner = self.parse_stmt_inner()?;
                if dec == "dataclass" {
                    match inner {
                        Stmt::ClassDef { name, base, body, .. } => Ok(Stmt::ClassDef {
                            name,
                            base,
                            body,
                            is_dataclass: true,
                        }),
                        _ => Err("@dataclass must be followed by a class".to_string()),
                    }
                } else {
                    match inner {
                        Stmt::FuncDef { name, params, body, is_static, is_property, is_lru_cache } => {
                            if dec == "classmethod" {
                                let mut params = params;
                                if !params.is_empty() {
                                    params.remove(0);
                                }
                                return Ok(Stmt::FuncDef {
                                    name,
                                    params,
                                    body,
                                    is_static: true,
                                    is_property: false,
                                    is_lru_cache: false,
                                });
                            }
                            if is_static || is_property || is_lru_cache {
                                return Err(format!("multiple decorators are not supported (@{})", dec));
                            }
                            if dec == "staticmethod" {
                                Ok(Stmt::FuncDef {
                                    name,
                                    params,
                                    body,
                                    is_static: true,
                                    is_property: false,
                                    is_lru_cache: false,
                                })
                            } else {
                                Ok(Stmt::FuncDef {
                                    name,
                                    params,
                                    body,
                                    is_static: false,
                                    is_property: true,
                                    is_lru_cache: false,
                                })
                            }
                        }
                        _ => Err(format!("decorator @{} must be followed by a def", dec)),
                    }
                }
            }
            Token::Name(ref kw) if kw == "async" => {
                self.next();
                self.parse_stmt_inner()
            }
            Token::KwDef => {
                self.next();
                let name = self.expect_name()?;
                if self.at(&Token::LBracket) {
                    // PEP 695 type parameters: def f[T: Bound](...)
                    self.next();
                    let mut d = 1usize;
                    while d > 0 && !self.at(&Token::Eof) {
                        match self.peek() {
                            Token::LBracket => d += 1,
                            Token::RBracket => d -= 1,
                            _ => {}
                        }
                        self.next();
                    }
                }
                self.expect(&Token::LParen)?;
                let params = self.parse_params()?;
                self.expect(&Token::RParen)?;
                if self.at(&Token::Arrow) {
                    self.next();
                    self.skip_annotation()?;
                }
                self.expect(&Token::Colon)?;
                let body = self.parse_block()?;
                Ok(Stmt::FuncDef { name, params, body, is_static: false, is_property: false, is_lru_cache: false })
            }
            Token::Name(ref kw) if kw == "match" && self.looks_like_match_stmt() => {
                self.next();
                let first_subj = self.parse_expr()?;
                let subject = if self.at(&Token::Comma) {
                    let mut items = vec![first_subj];
                    while self.at(&Token::Comma) {
                        self.next();
                        if self.at(&Token::Colon) { break; }
                        items.push(self.parse_expr()?);
                    }
                    Expr::Tuple(items)
                } else { first_subj };
                self.expect(&Token::Colon)?;
                self.expect(&Token::Newline)?;
                self.expect(&Token::Indent)?;
                let mut cases: Vec<MatchCase> = Vec::new();
                while !self.at(&Token::Dedent) && !self.at(&Token::Eof) {
                    match self.peek().clone() {
                        Token::Name(ref c) if c == "case" => {
                            self.next();
                        }
                        other => {
                            return Err(format!("expected 'case', found {:?}", other));
                        }
                    }
                    let mut pat0 = self.parse_pattern()?;
                    if self.at(&Token::Comma) {
                        let mut items = vec![pat0];
                        while self.at(&Token::Comma) {
                            self.next();
                            if self.at(&Token::Colon) || self.at(&Token::KwIf) { break; }
                            items.push(self.parse_pattern()?);
                        }
                        pat0 = Pattern::Seq(items);
                    }
                    let mut patterns = vec![pat0];
                    while self.at(&Token::Pipe) {
                        self.next();
                        patterns.push(self.parse_pattern()?);
                    }
                    if patterns.len() > 1 {
                        for p in &patterns {
                            if parser_pattern_has_capture(p) {
                                return Err(
                                    "OR patterns may only contain literals or _".to_string(),
                                );
                            }
                        }
                    }
                    let guard = if self.at(&Token::KwIf) {
                        self.next();
                        Some(self.parse_expr()?)
                    } else {
                        None
                    };
                    self.expect(&Token::Colon)?;
                    let body = self.parse_block()?;
                    cases.push(MatchCase { patterns, guard, body });
                }
                self.expect(&Token::Dedent)?;
                if cases.is_empty() {
                    return Err("match block has no case clauses".to_string());
                }
                Ok(Stmt::Match { subject, cases })
            }
            Token::KwClass => {
                self.next();
                let name = self.expect_name()?;
                if self.at(&Token::LBracket) {
                    // PEP 695 type parameters: class Stack[T]:
                    self.next();
                    let mut d = 1usize;
                    while d > 0 && !self.at(&Token::Eof) {
                        match self.peek() {
                            Token::LBracket => d += 1,
                            Token::RBracket => d -= 1,
                            _ => {}
                        }
                        self.next();
                    }
                }
                let mut base = None;
                if self.at(&Token::LParen) {
                    self.next();
                    while !self.at(&Token::RParen) && !self.at(&Token::Eof) {
                        if self.at(&Token::Comma) {
                            self.next();
                            continue;
                        }
                        let is_kw = matches!(self.peek(), Token::Name(_))
                            && self.peek_at(1) == &Token::Assign;
                        if is_kw {
                            self.next();
                            self.next();
                            let _ = self.parse_expr()?;
                        } else {
                            let mut b = self.parse_dotted_name()?;
                            while self.at(&Token::LBracket) {
                                self.next();
                                let mut d = 1usize;
                                while d > 0 && !self.at(&Token::Eof) {
                                    match self.peek() {
                                        Token::LBracket => d += 1,
                                        Token::RBracket => d -= 1,
                                        _ => {}
                                    }
                                    self.next();
                                }
                                b.push_str("[]");
                            }
                            if base.is_some() {
                                if self.lenient {
                                    eprintln!(
                                        "line {}: warning[E010]: multiple inheritance is not supported; keeping first base only",
                                        self.cur_line()
                                    );
                                } else {
                                    return Err(
                                        "multiple inheritance is not supported; only a single base class is allowed"
                                            .to_string(),
                                    );
                                }
                            } else {
                                base = Some(b);
                            }
                        }
                        if self.at(&Token::Comma) {
                            self.next();
                        } else if !self.at(&Token::RParen) {
                            return Err(self.pos_err(format!(
                                "expected RParen, found {:?}",
                                self.peek()
                            )));
                        }
                    }
                    self.expect(&Token::RParen)?;
                }
                self.expect(&Token::Colon)?;
                let mut body = self.parse_block()?;
                let mut nested: Vec<Stmt> = Vec::new();
                body.retain(|st| {
                    if matches!(st, Stmt::ClassDef { .. }) {
                        nested.push(st.clone());
                        false
                    } else { true }
                });
                if !nested.is_empty() {
                    nested.push(Stmt::ClassDef { name, base, body, is_dataclass: false });
                    return Ok(Stmt::If { cond: Expr::Bool(true), body: nested, orelse: Vec::new() });
                }
                Ok(Stmt::ClassDef { name, base, body, is_dataclass: false })
            }
            Token::KwIf => {
                self.next();
                let mut cond = self.parse_expr()?;
                self.expect(&Token::Colon)?;
                let body = self.parse_block()?;
                let orelse = self.parse_elif_else()?;
                let mut pre: Vec<(String, Expr)> = Vec::new();
                extract_walrus(&mut cond, &mut pre);
                if pre.is_empty() {
                    Ok(Stmt::If { cond, body, orelse })
                } else {
                    let mut stmts: Vec<Stmt> = pre
                        .into_iter()
                        .map(|(n, v)| Stmt::Assign { name: n, value: v })
                        .collect();
                    stmts.push(Stmt::If { cond, body, orelse });
                    Ok(Stmt::If {
                        cond: Expr::Bool(true),
                        body: stmts,
                        orelse: Vec::new(),
                    })
                }
            }
            Token::KwWhile => {
                self.next();
                let mut cond = self.parse_expr()?;
                self.expect(&Token::Colon)?;
                let mut body = self.parse_block()?;
                let mut else_info: Option<(String, Vec<Stmt>)> = None;
                if self.at(&Token::KwElse) {
                    self.next();
                    self.expect(&Token::Colon)?;
                    let eb = self.parse_block()?;
                    self.gensym += 1;
                    let flag = format!("__q_loop_else_{}", self.gensym);
                    body = rewrite_loop_else_breaks(&body, &flag);
                    else_info = Some((flag, eb));
                }
                let mut pre: Vec<(String, Expr)> = Vec::new();
                extract_walrus(&mut cond, &mut pre);
                let base_stmt = if pre.is_empty() {
                    Stmt::While { cond, body }
                } else {
                    let mut inner: Vec<Stmt> = pre
                        .into_iter()
                        .map(|(n, v)| Stmt::Assign { name: n, value: v })
                        .collect();
                    inner.push(Stmt::If {
                        cond: Expr::Unary {
                            op: UnOp::Not,
                            e: Box::new(cond),
                        },
                        body: vec![Stmt::Break],
                        orelse: Vec::new(),
                    });
                    inner.extend(body);
                    Stmt::While {
                        cond: Expr::Bool(true),
                        body: inner,
                    }
                };
                if let Some((flag, eb)) = else_info {
                    Ok(Stmt::If {
                        cond: Expr::Bool(true),
                        body: vec![
                            Stmt::Assign {
                                name: flag.clone(),
                                value: Expr::Bool(true),
                            },
                            base_stmt,
                            Stmt::If {
                                cond: Expr::Name(flag),
                                body: eb,
                                orelse: Vec::new(),
                            },
                        ],
                        orelse: Vec::new(),
                    })
                } else {
                    Ok(base_stmt)
                }
            }
            Token::KwFor => {
                self.next();
                let mut vars: Vec<String> = Vec::new();
                if self.at(&Token::Star) {
                    self.next();
                    let n = self.expect_name()?;
                    vars.push(format!("__star_{}", n));
                } else {
                    self.parse_target_names(&mut vars)?;
                }
                while self.at(&Token::Comma) {
                    self.next();
                    if self.at(&Token::Star) {
                        self.next();
                        let n = self.expect_name()?;
                        vars.push(format!("__star_{}", n));
                    } else {
                        self.parse_target_names(&mut vars)?;
                    }
                }
                self.expect(&Token::KwIn)?;
                let iter = self.parse_expr()?;
                self.expect(&Token::Colon)?;
                let mut body = self.parse_block()?;
                let mut else_info: Option<(String, Vec<Stmt>)> = None;
                if self.at(&Token::KwElse) {
                    self.next();
                    self.expect(&Token::Colon)?;
                    let eb = self.parse_block()?;
                    self.gensym += 1;
                    let flag = format!("__q_loop_else_{}", self.gensym);
                    body = rewrite_loop_else_breaks(&body, &flag);
                    else_info = Some((flag, eb));
                }
                let mut range_stmt = None;
                if vars.len() == 1 {
                    if let Expr::Call { name, args, kwargs } = iter.clone() {
                        if name == "range" && kwargs.is_empty() {
                            if args.is_empty() || args.len() > 3 {
                                return Err("range() takes 1 to 3 arguments".to_string());
                            }
                            let (start_e, end_e, step_e) = match args.len() {
                                1 => (Expr::Int(0), args[0].clone(), None),
                                2 => (args[0].clone(), args[1].clone(), None),
                                _ => (args[0].clone(), args[1].clone(), Some(args[2].clone())),
                            };
                            range_stmt = Some(Stmt::ForRange {
                                var: vars.remove(0),
                                start: start_e,
                                end: end_e,
                                step: step_e,
                                body: body.clone(),
                            });
                        }
                    }
                }
                let base_stmt = if let Some(r) = range_stmt {
                    r
                } else {
                    Stmt::ForIn { vars, iter, body }
                };
                if let Some((flag, eb)) = else_info {
                    Ok(Stmt::If {
                        cond: Expr::Bool(true),
                        body: vec![
                            Stmt::Assign {
                                name: flag.clone(),
                                value: Expr::Bool(true),
                            },
                            base_stmt,
                            Stmt::If {
                                cond: Expr::Name(flag),
                                body: eb,
                                orelse: Vec::new(),
                            },
                        ],
                        orelse: Vec::new(),
                    })
                } else {
                    Ok(base_stmt)
                }
            }
            Token::KwReturn => {
                self.next();
                if self.at(&Token::Newline) {
                    self.next();
                    Ok(Stmt::Return(None))
                } else {
                    let e = self.parse_assign_rhs()?;
                    self.expect(&Token::Newline)?;
                    Ok(Stmt::Return(Some(e)))
                }
            }
            Token::KwPass => {
                self.next();
                self.expect(&Token::Newline)?;
                Ok(Stmt::Pass)
            }
            Token::KwBreak => {
                self.next();
                self.expect(&Token::Newline)?;
                Ok(Stmt::Break)
            }
            Token::KwContinue => {
                self.next();
                self.expect(&Token::Newline)?;
                Ok(Stmt::Continue)
            }
            Token::KwImport => {
                self.next();
                let mut items: Vec<(String, Option<String>)> = Vec::new();
                loop {
                    let module = self.parse_dotted_name()?;
                    let alias = if self.at(&Token::KwAs) {
                        self.next();
                        Some(self.expect_name()?)
                    } else {
                        None
                    };
                    items.push((module, alias));
                    if self.at(&Token::Comma) {
                        self.next();
                    } else {
                        break;
                    }
                }
                self.expect(&Token::Newline)?;
                if items.len() == 1 {
                    let (module, alias) = items.remove(0);
                    Ok(Stmt::Import { module, alias })
                } else {
                    let body = items
                        .into_iter()
                        .map(|(module, alias)| Stmt::Import { module, alias })
                        .collect();
                    Ok(Stmt::If {
                        cond: Expr::Bool(true),
                        body,
                        orelse: Vec::new(),
                    })
                }
            }
            Token::KwFrom => {
                self.next();
                let mut level = 0usize;
                loop {
                    if self.at(&Token::Dot) {
                        self.next();
                        level += 1;
                    } else if self.at(&Token::Ellipsis) {
                        self.next();
                        level += 3;
                    } else {
                        break;
                    }
                }
                let mut module = if matches!(self.peek(), Token::Name(_)) {
                    self.parse_dotted_name()?
                } else {
                    String::new()
                };
                if level == 0 && module.is_empty() {
                    return Err(self.pos_err("expected a module name after from".to_string()));
                }
                if level > 0 {
                    let mut pref = ".".repeat(level);
                    pref.push_str(&module);
                    module = pref;
                }
                self.expect(&Token::KwImport)?;
                let parenthesized = if self.at(&Token::LParen) {
                    self.next();
                    true
                } else {
                    false
                };
                let mut names = Vec::new();
                loop {
                    if parenthesized && self.at(&Token::RParen) {
                        break;
                    }
                    if self.at(&Token::Newline) {
                        break;
                    }
                    if self.at(&Token::Star) {
                        self.next();
                        names.push(("*".to_string(), None));
                    } else {
                        let n = self.expect_name()?;
                        let alias = if self.at(&Token::KwAs) {
                            self.next();
                            Some(self.expect_name()?)
                        } else {
                            None
                        };
                        names.push((n, alias));
                    }
                    if self.at(&Token::Comma) {
                        self.next();
                        if parenthesized && self.at(&Token::RParen) {
                            break;
                        }
                        if !parenthesized && self.at(&Token::Newline) {
                            break;
                        }
                    } else {
                        break;
                    }
                }
                if parenthesized {
                    self.expect(&Token::RParen)?;
                }
                self.expect(&Token::Newline)?;
                if module == "__future__" {
                    return Ok(Stmt::Pass);
                }
                Ok(Stmt::FromImport { module, names })
            }
            Token::KwTry => {
                self.next();
                self.expect(&Token::Colon)?;
                let body = self.parse_block()?;
                let mut handlers: Vec<ExceptHandler> = Vec::new();
                let mut bare_seen = false;
                while self.at(&Token::KwExcept) {
                    self.next();
                    let mut kinds: Vec<String> = Vec::new();
                    let mut name = None;
                    if !self.at(&Token::Colon) {
                        if bare_seen {
                            return Err("a bare except must be the last except clause".to_string());
                        }
                        let e = self.parse_expr()?;
                        match e {
                            Expr::Name(_) | Expr::Attr { .. } => {
                                if let Some(n) = expr_dotted_name(&e) {
                                    kinds.push(n);
                                } else {
                                    return Err(
                                        "except clause only supports exception type names"
                                            .to_string(),
                                    );
                                }
                            }
                            Expr::Tuple(items) => {
                                if items.is_empty() {
                                    return Err("except () is not valid".to_string());
                                }
                                for it in items {
                                    match expr_dotted_name(&it) {
                                        Some(n) => kinds.push(n),
                                        None => {
                                            return Err(
                                                "except tuple must contain exception type names"
                                                    .to_string(),
                                            )
                                        }
                                    }
                                }
                            }
                            _ => {
                                return Err(
                                    "except clause only supports exception type names".to_string(),
                                )
                            }
                        }
                        while self.at(&Token::Comma) {
                            self.next();
                            if self.at(&Token::KwAs) || self.at(&Token::Colon) {
                                break;
                            }
                            let e2 = self.parse_expr()?;
                            match expr_dotted_name(&e2) {
                                Some(n2) => kinds.push(n2),
                                None => return Err("except clause only supports exception type names".to_string()),
                            }
                        }
                        if self.at(&Token::KwAs) {
                            self.next();
                            name = Some(self.expect_name()?);
                        }
                    } else {
                        if !handlers.is_empty() || bare_seen {
                            return Err("a bare except must be the last except clause".to_string());
                        }
                        bare_seen = true;
                    }
                    self.expect(&Token::Colon)?;
                    let hbody = self.parse_block()?;
                    handlers.push(ExceptHandler { kinds, name, body: hbody });
                }
                let mut orelse = Vec::new();
                if self.at(&Token::KwElse) {
                    if handlers.is_empty() {
                        return Err("try/else needs at least one except clause".to_string());
                    }
                    self.next();
                    self.expect(&Token::Colon)?;
                    orelse = self.parse_block()?;
                }
                let mut finally = Vec::new();
                if self.at(&Token::KwFinally) {
                    self.next();
                    self.expect(&Token::Colon)?;
                    finally = self.parse_block()?;
                }
                if handlers.is_empty() && finally.is_empty() {
                    return Err("try must be followed by except or finally".to_string());
                }
                if self.at(&Token::KwExcept) {
                    return Err("except outside try is not valid".to_string());
                }
                if self.at(&Token::KwFinally) {
                    return Err("finally outside try is not valid".to_string());
                }
                Ok(Stmt::Try { body, handlers, orelse, finally })
            }
            Token::KwAssert => {
                self.next();
                let cond = self.parse_expr()?;
                let cond = if self.at(&Token::Comma) {
                    self.next();
                    let msg = self.parse_expr()?;
                    Expr::Tuple(vec![cond, msg])
                } else {
                    cond
                };
                self.expect(&Token::Newline)?;
                Ok(Stmt::Assert(cond))
            }
            Token::KwRaise => {
                self.next();
                if self.at(&Token::Newline) {
                    self.next();
                    return Ok(Stmt::Raise { kind: None, msg: None });
                }
                let save = self.pos;
                let mut general = false;
                let kind = match self.parse_dotted_name() {
                    Ok(k) => {
                        if self.at(&Token::Newline)
                            || self.at(&Token::LParen)
                            || self.at(&Token::KwFrom)
                        {
                            k
                        } else {
                            general = true;
                            String::new()
                        }
                    }
                    Err(_) => {
                        general = true;
                        String::new()
                    }
                };
                if general {
                    self.pos = save;
                    let e = self.parse_expr()?;
                    if self.at(&Token::KwFrom) {
                        self.next();
                        if !self.at(&Token::Newline) {
                            let _ = self.parse_expr()?;
                        }
                    }
                    self.expect(&Token::Newline)?;
                    return Ok(Stmt::ExprStmt(Expr::Call {
                        name: "__qantara_raise_any".to_string(),
                        args: vec![e],
                        kwargs: Vec::new(),
                    }));
                }
                let msg = if self.at(&Token::LParen) {
                    self.next();
                    let mut args: Vec<Expr> = Vec::new();
                    while !self.at(&Token::RParen) {
                        if let Token::Name(n) = self.peek().clone() {
                            if self.peek_at(1) == &Token::Assign {
                                self.next();
                                self.next();
                                args.push(self.parse_expr()?);
                                if self.at(&Token::Comma) {
                                    self.next();
                                    continue;
                                }
                                break;
                            }
                        }
                        if self.at(&Token::Star) || self.at(&Token::Pow) {
                            self.next();
                        }
                        args.push(self.parse_expr()?);
                        if self.at(&Token::Comma) {
                            self.next();
                            if self.at(&Token::RParen) {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                    self.expect(&Token::RParen)?;
                    match args.len() {
                        0 => None,
                        1 => Some(args.remove(0)),
                        _ => Some(Expr::Tuple(args)),
                    }
                } else {
                    None
                };
                if self.at(&Token::KwFrom) {
                    self.next();
                    if !self.at(&Token::Newline) {
                        let _ = self.parse_expr()?;
                    }
                }
                self.expect(&Token::Newline)?;
                Ok(Stmt::Raise { kind: Some(kind), msg })
            }
            Token::KwYield => {
                self.next();
                if self.at(&Token::KwFrom) {
                    self.next();
                    let e = self.parse_expr()?;
                    self.expect(&Token::Newline)?;
                    return Ok(Stmt::Yield(Expr::Call {
                        name: "__qantara_yield_from".to_string(),
                        args: vec![e],
                        kwargs: Vec::new(),
                    }));
                }
                if self.at(&Token::Newline) {
                    self.next();
                    return Ok(Stmt::Yield(Expr::None));
                }
                let e = self.parse_assign_rhs()?;
                self.expect(&Token::Newline)?;
                Ok(Stmt::Yield(e))
            }
            Token::KwWith => {
                self.next();
                let mut items: Vec<(Expr, Option<Vec<String>>)> = Vec::new();
                loop {
                    let e = self.parse_expr()?;
                    let as_names = if self.at(&Token::KwAs) {
                        self.next();
                        let mut names: Vec<String> = Vec::new();
                        if self.at(&Token::LParen) {
                            self.next();
                            while !self.at(&Token::RParen) && !self.at(&Token::Eof) {
                                if self.at(&Token::Comma) {
                                    self.next();
                                    continue;
                                }
                                names.push(self.expect_name()?);
                                if self.at(&Token::Comma) {
                                    self.next();
                                } else {
                                    break;
                                }
                            }
                            self.expect(&Token::RParen)?;
                        } else {
                            names.push(self.expect_name()?);
                        }
                        Some(names)
                    } else {
                        None
                    };
                    items.push((e, as_names));
                    if self.at(&Token::Comma) {
                        self.next();
                        if self.at(&Token::Colon) {
                            break;
                        }
                    } else {
                        break;
                    }
                }
                self.expect(&Token::Colon)?;
                let body = self.parse_block()?;
                if items.len() == 1
                    && matches!(&items[0].1, Some(n) if n.len() == 1)
                {
                    let open_parts = match &items[0].0 {
                        Expr::Call { name, args, kwargs }
                            if name == "open"
                                && kwargs.is_empty()
                                && (args.len() == 1 || args.len() == 2) =>
                        {
                            Some((
                                args[0].clone(),
                                if args.len() == 2 {
                                    Some(args[1].clone())
                                } else {
                                    None
                                },
                            ))
                        }
                        _ => None,
                    };
                    if let Some((path_expr, mode)) = open_parts {
                        let as_name = items.remove(0).1.unwrap().remove(0);
                        return Ok(Stmt::With {
                            path: path_expr,
                            mode,
                            as_name,
                            body,
                        });
                    }
                }
                eprintln!(
                    "line {}: warning[E010]: generic 'with' lowered without context-manager __enter__/__exit__ semantics",
                    self.cur_line()
                );
                let mut wrapped: Vec<Stmt> = Vec::new();
                for (expr, as_names) in items {
                    match as_names {
                        None => wrapped.push(Stmt::ExprStmt(expr)),
                        Some(mut names) if names.len() == 1 => wrapped.push(Stmt::Assign {
                            name: names.remove(0),
                            value: expr,
                        }),
                        Some(names) => {
                            let targets: Vec<Expr> =
                                names.into_iter().map(Expr::Name).collect();
                            self.gensym += 1;
                            let uniq = self.gensym;
                            wrapped.push(build_tuple_assign(targets, expr, uniq)?);
                        }
                    }
                }
                wrapped.extend(body);
                Ok(Stmt::If {
                    cond: Expr::Bool(true),
                    body: wrapped,
                    orelse: Vec::new(),
                })
            }
            Token::KwGlobal => {
                self.next();
                let mut names = vec![self.expect_name()?];
                while self.at(&Token::Comma) {
                    self.next();
                    names.push(self.expect_name()?);
                }
                self.expect(&Token::Newline)?;
                if self.lenient {
                    eprintln!(
                        "line {}: warning[E010]: 'global {}' accepted without module-global semantics",
                        self.cur_line(),
                        names.join(", ")
                    );
                    Ok(Stmt::Pass)
                } else {
                    Err("global is not supported: pass values as arguments or return them".to_string())
                }
            }
            Token::KwNonlocal => {
                self.next();
                let mut names = vec![self.expect_name()?];
                while self.at(&Token::Comma) {
                    self.next();
                    names.push(self.expect_name()?);
                }
                self.expect(&Token::Newline)?;
                if self.lenient {
                    eprintln!(
                        "line {}: warning[E010]: 'nonlocal {}' accepted without closure semantics",
                        self.cur_line(),
                        names.join(", ")
                    );
                    Ok(Stmt::Pass)
                } else {
                    Err("nonlocal is not supported: pass values as arguments or return them".to_string())
                }
            }
            Token::KwExcept => Err("except outside try is not valid".to_string()),
            Token::Str(_) if self.peek_at(1) == &Token::Newline => {
                self.next();
                self.next();
                Ok(Stmt::Pass)
            }
            Token::Name(_) => {
                if matches!(self.peek(), Token::Name(n) if n == "del") {
                    self.next();
                    let mut targets: Vec<Expr> = Vec::new();
                    targets.push(self.parse_expr()?);
                    while self.at(&Token::Comma) {
                        self.next();
                        if self.at(&Token::Newline) {
                            break;
                        }
                        targets.push(self.parse_expr()?);
                    }
                    self.expect(&Token::Newline)?;
                    return Ok(Stmt::ExprStmt(Expr::Call {
                        name: "__qantara_del".to_string(),
                        args: targets,
                        kwargs: Vec::new(),
                    }));
                }
                if matches!(self.peek(), Token::Name(n) if n == "type")
                    && matches!(self.peek_at(1), Token::Name(_))
                    && self.peek_at(2) == &Token::Assign
                {
                    while !self.at(&Token::Newline) && !self.at(&Token::Eof) {
                        self.next();
                    }
                    if self.at(&Token::Newline) { self.next(); }
                    return Ok(Stmt::Pass);
                }
                if self.peek_at(1) == &Token::Colon {
                    let name = self.expect_name()?;
                    self.expect(&Token::Colon)?;
                    let annot = if matches!(self.peek(), Token::Name(_)) {
                        let save = self.pos;
                        let mut simple = self.parse_dotted_name()?;
                        if matches!(
                            self.peek(),
                            Token::LBracket
                                | Token::LParen
                                | Token::Pipe
                                | Token::Star
                                | Token::Comma
                                | Token::Dot
                        ) {
                            self.pos = save;
                            self.skip_annotation()?;
                            simple = String::new();
                        }
                        simple
                    } else {
                        self.skip_annotation()?;
                        String::new()
                    };
                    let default = if self.at(&Token::Assign) {
                        self.next();
                        Some(self.parse_assign_rhs()?)
                    } else {
                        None
                    };
                    self.expect(&Token::Newline)?;
                    return Ok(Stmt::AnnAssign { name, annot, default });
                }
                let is_assign = matches!(
                    self.peek_at(1),
                    Token::Assign
                        | Token::PlusAssign
                        | Token::MinusAssign
                        | Token::StarAssign
                        | Token::SlashAssign
                        | Token::FloorDivAssign
                        | Token::PowAssign
                        | Token::PipeAssign
                        | Token::AmpAssign
                        | Token::CaretAssign
                );
                if is_assign && self.peek_at(1) == &Token::Assign {
                    let first = self.expect_name()?;
                    return self.finish_assign_or_expr(Expr::Name(first));
                }
                if is_assign {
                    let name = self.expect_name()?;
                    let op = self.next();
                    let value = self.parse_expr()?;
                    self.expect(&Token::Newline)?;
                    return match Self::is_aug_assign(&op) {
                        Some(bop) => Ok(Stmt::AugAssign {
                            target: Expr::Name(name),
                            op: bop,
                            value,
                        }),
                        None => Err("unexpected assignment operator".to_string()),
                    };
                }
                let e = self.parse_expr()?;
                self.finish_assign_or_expr(e)
            }
            Token::LParen | Token::LBracket | Token::LBrace | Token::Int(_) | Token::BigInt(_)
            | Token::Float(_) | Token::Str(_) | Token::FStr(_) => {
                let e = self.parse_expr()?;
                self.finish_assign_or_expr(e)
            }
            Token::Ellipsis => {
                self.next();
                self.expect(&Token::Newline)?;
                Ok(Stmt::Pass)
            }
            other => Err(format!("unsupported statement starting with {:?}", other)),
        }
    }

    fn parse_target_names(&mut self, out: &mut Vec<String>) -> Result<(), String> {
        if self.at(&Token::LParen) {
            self.next();
            while !self.at(&Token::RParen) {
                self.parse_target_names(out)?;
                if self.at(&Token::Comma) {
                    self.next();
                } else {
                    break;
                }
            }
            self.expect(&Token::RParen)?;
        } else if self.at(&Token::LBracket) {
            self.next();
            while !self.at(&Token::RBracket) {
                self.parse_target_names(out)?;
                if self.at(&Token::Comma) {
                    self.next();
                } else {
                    break;
                }
            }
            self.expect(&Token::RBracket)?;
        } else if self.at(&Token::Star) {
            self.next();
            let n = self.expect_name()?;
            out.push(format!("__star_{}", n));
        } else {
            let mut n = self.expect_name()?;
            if n == "_" { n = "__q_underscore".to_string(); }
            out.push(n);
        }
        Ok(())
    }

    fn emit_assign_target(&mut self, target: Expr, value: Expr, uniq: usize) -> Result<Stmt, String> {
        match target {
            Expr::Index { obj, idx } => Ok(Stmt::IndexAssign {
                obj: *obj,
                idx: *idx,
                value,
            }),
            Expr::Attr { obj, name } => Ok(Stmt::AttrAssign {
                obj: *obj,
                attr: name,
                value,
            }),
            Expr::Name(n) => Ok(Stmt::Assign { name: n, value }),
            Expr::Tuple(items) | Expr::List(items) => build_tuple_assign(items, value, uniq),
            Expr::Slice { obj, start, stop, step } => {
                let start_e = match start {
                    Some(x) => *x,
                    None => Expr::None,
                };
                let stop_e = match stop {
                    Some(x) => *x,
                    None => Expr::None,
                };
                let step_e = match step {
                    Some(x) => *x,
                    None => Expr::None,
                };
                if !matches!(step_e, Expr::None) {
                    return Ok(Stmt::ExprStmt(Expr::Call {
                        name: "__qantara_slice_assign_step".to_string(),
                        args: vec![*obj, start_e, stop_e, step_e, value],
                        kwargs: Vec::new(),
                    }));
                }
                Ok(Stmt::ExprStmt(Expr::Call {
                    name: "__qantara_slice_assign".to_string(),
                    args: vec![*obj, start_e, stop_e, value],
                    kwargs: Vec::new(),
                }))
            }
            _ => Err("unsupported assignment target".to_string()),
        }
    }

    fn finish_assign_or_expr(&mut self, e: Expr) -> Result<Stmt, String> {
        if self.at(&Token::Colon) {
            // annotated assignment to an attribute or index: self.x: T = value / a[i]: T = value
            self.next();
            self.skip_annotation()?;
            let value = if self.at(&Token::Assign) {
                self.next();
                Some(self.parse_assign_rhs()?)
            } else {
                None
            };
            self.expect(&Token::Newline)?;
            let uniq = self.pos;
            return match e {
                Expr::Name(n) => Ok(Stmt::AnnAssign {
                    name: n,
                    annot: String::new(),
                    default: value,
                }),
                Expr::Attr { obj, name } => {
                    let v = value.ok_or_else(|| "annotated attribute needs a value".to_string())?;
                    Ok(Stmt::AttrAssign {
                        obj: *obj,
                        attr: name,
                        value: v,
                    })
                }
                Expr::Index { obj, idx } => {
                    let v = value.ok_or_else(|| "annotated index needs a value".to_string())?;
                    Ok(Stmt::IndexAssign {
                        obj: *obj,
                        idx: *idx,
                        value: v,
                    })
                }
                _ => Err("unsupported assignment target".to_string()),
            };
        }
        if self.at(&Token::Gt)
            && self.peek_at(1) == &Token::Gt
            && self.peek_at(2) == &Token::Assign
            || self.at(&Token::Lt)
                && self.peek_at(1) == &Token::Lt
                && self.peek_at(2) == &Token::Assign
        {
            let is_shr = self.at(&Token::Gt);
            self.next();
            self.next();
            self.next();
            let value = self.parse_expr()?;
            self.expect(&Token::Newline)?;
            let opname = if is_shr { "__qantara_shr" } else { "__qantara_shl" };
            let call = Expr::Call {
                name: opname.to_string(),
                args: vec![e.clone(), value],
                kwargs: Vec::new(),
            };
            return match e {
                Expr::Name(n) => Ok(Stmt::Assign {
                    name: n,
                    value: call,
                }),
                Expr::Attr { obj, name } => Ok(Stmt::AttrAssign {
                    obj: *obj,
                    attr: name,
                    value: call,
                }),
                Expr::Index { obj, idx } => Ok(Stmt::IndexAssign {
                    obj: *obj,
                    idx: *idx,
                    value: call,
                }),
                _ => Err("unsupported assignment target".to_string()),
            };
        }
        if self.at(&Token::Comma) {
            let mut targets = vec![e];
            loop {
                if !self.at(&Token::Comma) {
                    break;
                }
                self.next();
                if self.at(&Token::Assign) || self.at(&Token::Newline) {
                    break;
                }
                if self.at(&Token::Star) {
                    self.next();
                    let n = self.expect_name()?;
                    targets.push(Expr::Call {
                        name: "__qantara_star_target".to_string(),
                        args: vec![Expr::Str(n)],
                        kwargs: Vec::new(),
                    });
                } else {
                    targets.push(self.parse_expr()?);
                }
            }
            if !self.at(&Token::Assign) {
                self.expect(&Token::Newline)?;
                return Ok(Stmt::ExprStmt(Expr::Tuple(targets)));
            }
            let mut all_targets: Vec<Expr> = vec![Expr::Tuple(targets)];
            let mut value_opt: Option<Expr> = None;
            loop {
                self.next();
                let rhs = self.parse_assign_rhs()?;
                if self.at(&Token::Assign) {
                    all_targets.push(rhs);
                    continue;
                }
                value_opt = Some(rhs);
                break;
            }
            let value = value_opt.unwrap();
            self.expect(&Token::Newline)?;
            let uniq = self.pos;
            if all_targets.len() == 1 {
                if let Some(Expr::Tuple(ts)) = all_targets.pop() {
                    return build_tuple_assign(ts, value, uniq);
                }
                unreachable!();
            }
            self.gensym += 1;
            let tmp = format!("__q_chain_{}", self.gensym);
            let mut body = vec![Stmt::Assign { name: tmp.clone(), value }];
            for t in all_targets {
                let st = match t {
                    Expr::Tuple(ts) => build_tuple_assign(ts, Expr::Name(tmp.clone()), uniq)?,
                    other => self.emit_assign_target(other, Expr::Name(tmp.clone()), uniq)?,
                };
                body.push(st);
            }
            return Ok(Stmt::If { cond: Expr::Bool(true), body, orelse: Vec::new() });
        }
        if self.at(&Token::Assign) {
            let mut targets: Vec<Expr> = vec![e];
            let mut value_opt: Option<Expr> = None;
            loop {
                self.next();
                let rhs = self.parse_assign_rhs()?;
                if self.at(&Token::Assign) {
                    targets.push(rhs);
                    continue;
                }
                value_opt = Some(rhs);
                break;
            }
            let value = value_opt.unwrap();
            self.expect(&Token::Newline)?;
            let uniq = self.pos;
            if targets.len() == 1 {
                let t = targets.remove(0);
                return self.emit_assign_target(t, value, uniq);
            }
            self.gensym += 1;
            let tmp = format!("__q_chain_{}", self.gensym);
            let mut body = vec![Stmt::Assign {
                name: tmp.clone(),
                value,
            }];
            for t in targets {
                let st = self.emit_assign_target(t, Expr::Name(tmp.clone()), uniq)?;
                body.push(st);
            }
            return Ok(Stmt::If {
                cond: Expr::Bool(true),
                body,
                orelse: Vec::new(),
            });
        }
        if let Some(bop) = Self::is_aug_assign(self.peek()) {
            self.next();
            let value = self.parse_expr()?;
            self.expect(&Token::Newline)?;
            return Ok(Stmt::AugAssign {
                target: e,
                op: bop,
                value,
            });
        }
        self.expect(&Token::Newline)?;
        Ok(Stmt::ExprStmt(e))
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        let body = self.parse_or()?;
        if self.at(&Token::Colon) && self.peek_at(1) == &Token::Assign {
            if let Expr::Name(n) = body.clone() {
                self.next();
                self.next();
                let val = self.parse_expr()?;
                return Ok(Expr::Call {
                    name: "__qantara_walrus".to_string(),
                    args: vec![Expr::Str(n), val],
                    kwargs: Vec::new(),
                });
            }
        }
        if self.at(&Token::KwIf) {
            self.next();
            let cond = self.parse_or()?;
            self.expect(&Token::KwElse)?;
            let orelse = self.parse_expr()?;
            return Ok(Expr::Call {
                name: "__qantara_ifexp".to_string(),
                args: vec![cond, body, orelse],
                kwargs: Vec::new(),
            });
        }
        Ok(body)
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut l = self.parse_and()?;
        while self.at(&Token::KwOr) {
            self.next();
            let r = self.parse_and()?;
            l = Expr::BoolOp {
                op: BoolOp::Or,
                l: Box::new(l),
                r: Box::new(r),
            };
        }
        Ok(l)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut l = self.parse_not()?;
        while self.at(&Token::KwAnd) {
            self.next();
            let r = self.parse_not()?;
            l = Expr::BoolOp {
                op: BoolOp::And,
                l: Box::new(l),
                r: Box::new(r),
            };
        }
        Ok(l)
    }

    fn parse_not(&mut self) -> Result<Expr, String> {
        if self.at(&Token::KwNot) {
            self.next();
            let e = self.parse_not()?;
            return Ok(Expr::Unary {
                op: UnOp::Not,
                e: Box::new(e),
            });
        }
        self.parse_cmp()
    }

    fn peek_cmp_op(&self) -> Option<CmpOp> {
        match self.peek() {
            Token::Gt if self.peek_at(1) == &Token::Gt && self.peek_at(2) == &Token::Assign => {
                None
            }
            Token::Lt if self.peek_at(1) == &Token::Lt && self.peek_at(2) == &Token::Assign => {
                None
            }
            Token::Eq => Some(CmpOp::Eq),
            Token::Ne => Some(CmpOp::Ne),
            Token::Lt => Some(CmpOp::Lt),
            Token::Le => Some(CmpOp::Le),
            Token::Gt => Some(CmpOp::Gt),
            Token::Ge => Some(CmpOp::Ge),
            Token::KwIn => Some(CmpOp::In),
            Token::KwNot if self.peek_at(1) == &Token::KwIn => Some(CmpOp::NotIn),
            Token::KwIs => {
                if self.peek_at(1) == &Token::KwNot {
                    Some(CmpOp::IsNot)
                } else {
                    Some(CmpOp::Is)
                }
            }
            _ => None,
        }
    }

    fn parse_cmp(&mut self) -> Result<Expr, String> {
        let first = self.parse_bitor()?;
        let mut lhs = first.clone();
        let mut parts: Vec<Expr> = Vec::new();
        while let Some(op) = self.peek_cmp_op() {
            match op {
                CmpOp::NotIn => {
                    self.next();
                    self.expect(&Token::KwIn)?;
                }
                CmpOp::IsNot => {
                    self.next();
                    self.expect(&Token::KwNot)?;
                }
                _ => {
                    self.next();
                }
            }
            let r = self.parse_bitor()?;
            parts.push(Expr::Compare {
                op,
                l: Box::new(lhs),
                r: Box::new(r.clone()),
            });
            lhs = r;
        }
        if parts.is_empty() {
            return Ok(first);
        }
        let mut it = parts.into_iter();
        let mut acc = it.next().unwrap();
        for p in it {
            acc = Expr::BoolOp {
                op: BoolOp::And,
                l: Box::new(acc),
                r: Box::new(p),
            };
        }
        Ok(acc)
    }

    fn parse_bitor(&mut self) -> Result<Expr, String> {
        let mut l = self.parse_bitxor()?;
        while self.at(&Token::Pipe) {
            self.next();
            let r = self.parse_bitxor()?;
            l = Expr::Bin { op: BinOp::BitOr, l: Box::new(l), r: Box::new(r) };
        }
        Ok(l)
    }

    fn parse_bitxor(&mut self) -> Result<Expr, String> {
        let mut l = self.parse_bitand()?;
        while self.at(&Token::Caret) {
            self.next();
            let r = self.parse_bitand()?;
            l = Expr::Bin { op: BinOp::BitXor, l: Box::new(l), r: Box::new(r) };
        }
        Ok(l)
    }

    fn parse_bitand(&mut self) -> Result<Expr, String> {
        let mut l = self.parse_shift()?;
        while self.at(&Token::Ampersand) {
            self.next();
            let r = self.parse_shift()?;
            l = Expr::Bin { op: BinOp::BitAnd, l: Box::new(l), r: Box::new(r) };
        }
        Ok(l)
    }

    fn parse_shift(&mut self) -> Result<Expr, String> {
        let mut l = self.parse_add()?;
        loop {
            let kind = if self.at(&Token::Lt)
                && self.peek_at(1) == &Token::Lt
                && self.peek_at(2) != &Token::Assign
            {
                Some("shl")
            } else if self.at(&Token::Gt)
                && self.peek_at(1) == &Token::Gt
                && self.peek_at(2) != &Token::Assign
            {
                Some("shr")
            } else {
                None
            };
            let k = match kind {
                Some(k) => k,
                None => break,
            };
            self.next();
            self.next();
            let r = self.parse_add()?;
            l = Expr::Call {
                name: format!("__qantara_{}", k),
                args: vec![l, r],
                kwargs: Vec::new(),
            };
        }
        Ok(l)
    }

    fn parse_add(&mut self) -> Result<Expr, String> {
        let mut l = self.parse_mul()?;
        loop {
            let op = match self.peek() {
                Token::Plus => BinOp::Add,
                Token::Minus => BinOp::Sub,
                _ => break,
            };
            self.next();
            let r = self.parse_mul()?;
            l = Expr::Bin {
                op,
                l: Box::new(l),
                r: Box::new(r),
            };
        }
        Ok(l)
    }

    fn parse_mul(&mut self) -> Result<Expr, String> {
        let mut l = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Token::Star => BinOp::Mul,
                Token::Slash => BinOp::Div,
                Token::FloorDiv => BinOp::FloorDiv,
                Token::Percent => BinOp::Mod,
                Token::At => BinOp::MatMul,
                _ => break,
            };
            self.next();
            let r = self.parse_unary()?;
            l = Expr::Bin {
                op,
                l: Box::new(l),
                r: Box::new(r),
            };
        }
        Ok(l)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        if matches!(self.peek(), Token::Name(n) if n == "await") {
            self.next();
            return self.parse_unary();
        }
        match self.peek() {
            Token::Minus => {
                self.next();
                let e = self.parse_unary()?;
                Ok(Expr::Unary {
                    op: UnOp::Neg,
                    e: Box::new(e),
                })
            }
            Token::Plus => {
                self.next();
                self.parse_unary()
            }
            Token::Tilde => {
                self.next();
                let e = self.parse_unary()?;
                Ok(Expr::Unary {
                    op: UnOp::BitNot,
                    e: Box::new(e),
                })
            }
            _ => self.parse_power(),
        }
    }

    fn parse_power(&mut self) -> Result<Expr, String> {
        let base = self.parse_postfix()?;
        if self.at(&Token::Pow) {
            self.next();
            let exp = self.parse_unary()?;
            Ok(Expr::Bin {
                op: BinOp::Pow,
                l: Box::new(base),
                r: Box::new(exp),
            })
        } else {
            Ok(base)
        }
    }

    fn parse_args(&mut self) -> Result<(Vec<Expr>, Vec<(String, Expr)>), String> {
        let mut args = Vec::new();
        let mut kwargs = Vec::new();
        while !self.at(&Token::RParen) {
            if let Token::Name(n) = self.peek().clone() {
                if self.peek_at(1) == &Token::Assign {
                    self.next();
                    self.next();
                    let v = self.parse_expr()?;
                    kwargs.push((n, v));
                    if self.at(&Token::Comma) {
                        self.next();
                        continue;
                    }
                    break;
                }
            }
            if self.at(&Token::Star) || self.at(&Token::Pow) {
                let is_kw = self.at(&Token::Pow);
                self.next();
                let mut v = self.parse_expr()?;
                if !is_kw && self.at(&Token::KwFor) {
                    v = self.parse_comp(v)?;
                }
                args.push(Expr::Call {
                    name: if is_kw {
                        "__qantara_kwargs_splat".to_string()
                    } else {
                        "__qantara_args_splat".to_string()
                    },
                    args: vec![v],
                    kwargs: Vec::new(),
                });
            } else {
                let mut a = self.parse_expr()?;
                if self.at(&Token::KwFor) {
                    a = self.parse_comp(a)?;
                }
                args.push(a);
            }
            if self.at(&Token::Comma) {
                self.next();
            } else {
                break;
            }
        }
        self.expect(&Token::RParen)?;
        Ok((args, kwargs))
    }

    fn parse_postfix(&mut self) -> Result<Expr, String> {
        let mut e = self.parse_atom()?;
        loop {
            if self.at(&Token::LBracket) {
                self.next();
                let mut items: Vec<Expr> = Vec::new();
                let mut saw_comma = false;
                loop {
                    if self.at(&Token::RBracket) {
                        break;
                    }
                    if self.at(&Token::Comma) {
                        saw_comma = true;
                        self.next();
                        continue;
                    }
                    let start = if self.at(&Token::Colon) {
                        None
                    } else {
                        let e = self.parse_expr()?;
                        if !self.at(&Token::Colon) {
                            items.push(e);
                            if self.at(&Token::Comma) {
                                saw_comma = true;
                                self.next();
                                continue;
                            }
                            break;
                        }
                        Some(e)
                    };
                    // slice starting here
                    self.expect(&Token::Colon)?;
                    let stop = if self.at(&Token::RBracket) || self.at(&Token::Comma) || self.at(&Token::Colon) {
                        None
                    } else {
                        Some(Box::new(self.parse_expr()?))
                    };
                    let step = if self.at(&Token::Colon) {
                        self.next();
                        if self.at(&Token::RBracket) || self.at(&Token::Comma) {
                            None
                        } else {
                            Some(Box::new(self.parse_expr()?))
                        }
                    } else {
                        None
                    };
                    items.push(Expr::Slice {
                        obj: Box::new(Expr::None),
                        start: start.map(Box::new),
                        stop,
                        step,
                    });
                    if self.at(&Token::Comma) {
                        saw_comma = true;
                        self.next();
                        continue;
                    }
                    break;
                }
                self.expect(&Token::RBracket)?;
                if items.len() == 1 && !saw_comma {
                    match items.pop().unwrap() {
                        Expr::Slice { start, stop, step, .. } => {
                            e = Expr::Slice { obj: Box::new(e), start, stop, step };
                        }
                        other => {
                            e = Expr::Index { obj: Box::new(e), idx: Box::new(other) };
                        }
                    }
                } else {
                    e = Expr::Index {
                        obj: Box::new(e),
                        idx: Box::new(Expr::Tuple(items)),
                    };
                }
            } else if self.at(&Token::LParen) {
                self.next();
                let (args, kwargs) = self.parse_args()?;
                let mut all = vec![e.clone()];
                all.extend(args);
                e = Expr::Call {
                    name: "__qantara_dyncall".to_string(),
                    args: all,
                    kwargs,
                };
            } else if self.at(&Token::Dot) {
                self.next();
                let name = self.expect_name()?;
                if self.at(&Token::LParen) {
                    self.next();
                    let (args, kwargs) = self.parse_args()?;
                    e = Expr::MethodCall {
                        obj: Box::new(e),
                        name,
                        args,
                        kwargs,
                    };
                } else {
                    e = Expr::Attr {
                        obj: Box::new(e),
                        name,
                    };
                }
            } else {
                break;
            }
        }
        Ok(e)
    }

    fn parse_string_concat(&mut self) -> Result<Expr, String> {
        let mut parts: Vec<FStrPart> = Vec::new();
        let mut is_fstr = false;
        loop {
            match self.peek().clone() {
                Token::Str(s) => {
                    self.next();
                    parts.push(FStrPart::Lit(s));
                }
                Token::FStr(s) => {
                    self.next();
                    is_fstr = true;
                    match parse_fstring(&s)? {
                        Expr::FStr(ps) => parts.extend(ps),
                        other => parts.push(FStrPart::Expr { expr: other, spec: None }),
                    }
                }
                _ => break,
            }
            if !matches!(self.peek(), Token::Str(_) | Token::FStr(_)) {
                break;
            }
        }
        if !is_fstr {
            let mut out = String::new();
            for p in parts {
                if let FStrPart::Lit(l) = p {
                    out.push_str(&l);
                }
            }
            return Ok(Expr::Str(out));
        }
        let mut merged: Vec<FStrPart> = Vec::new();
        for p in parts {
            if let Some(FStrPart::Lit(last)) = merged.last_mut() {
                if let FStrPart::Lit(l) = &p {
                    last.push_str(l);
                    continue;
                }
            }
            merged.push(p);
        }
        Ok(Expr::FStr(merged))
    }

    fn skip_balanced_parens(&mut self) -> Result<(), String> {
        self.expect(&Token::LParen)?;
        let mut depth = 1usize;
        while depth > 0 {
            match self.peek() {
                Token::LParen => depth += 1,
                Token::RParen => depth -= 1,
                Token::Eof => break,
                _ => {}
            }
            self.next();
        }
        Ok(())
    }

    fn parse_comp_var_list(&mut self) -> Result<String, String> {
        let mut vars: Vec<String> = Vec::new();
        self.parse_target_names(&mut vars)?;
        while self.at(&Token::Comma) {
            self.next();
            self.parse_target_names(&mut vars)?;
        }
        Ok(vars.join(","))
    }

    fn parse_comp_cond(&mut self) -> Result<Option<Box<Expr>>, String> {
        let mut cond: Option<Expr> = None;
        while self.at(&Token::KwIf) {
            self.next();
            let c = self.parse_or()?;
            cond = Some(match cond {
                None => c,
                Some(prev) => Expr::BoolOp {
                    op: BoolOp::And,
                    l: Box::new(prev),
                    r: Box::new(c),
                },
            });
        }
        Ok(cond.map(Box::new))
    }

    fn parse_comp_clauses(&mut self) -> Result<Vec<(String, Expr, Option<Box<Expr>>)>, String> {
        let mut out = Vec::new();
        while self.at(&Token::KwFor) {
            self.next();
            let var = self.parse_comp_var_list()?;
            self.expect(&Token::KwIn)?;
            let iter = self.parse_or()?;
            let cond = self.parse_comp_cond()?;
            out.push((var, iter, cond));
        }
        if out.is_empty() {
            return Err(self.pos_err("expected 'for' in comprehension".to_string()));
        }
        Ok(out)
    }

    fn build_list_comp(
        &mut self,
        elem: Expr,
        clauses: Vec<(String, Expr, Option<Box<Expr>>)>,
    ) -> Expr {
        if clauses.len() == 1 {
            let (var, iter, cond) = clauses.into_iter().next().unwrap();
            return Expr::ListComp {
                elem: Box::new(elem),
                var,
                iter: Box::new(iter),
                cond,
            };
        }
        let mut args = vec![elem];
        for (var, iter, cond) in clauses {
            args.push(Expr::Str(var));
            args.push(iter);
            args.push(cond.map(|c| *c).unwrap_or(Expr::Bool(true)));
        }
        Expr::Call {
            name: "__qantara_listcomp_chain".to_string(),
            args,
            kwargs: Vec::new(),
        }
    }

    fn build_synthetic_comp(
        &mut self,
        kind: &str,
        k: Option<Expr>,
        elem: Expr,
        clauses: Vec<(String, Expr, Option<Box<Expr>>)>,
    ) -> Expr {
        if clauses.len() == 1 {
            let (var, iter, cond) = clauses.into_iter().next().unwrap();
            if kind == "dict" {
                return Expr::Call {
                    name: "__qantara_dictcomp".to_string(),
                    args: vec![
                        k.unwrap(),
                        elem,
                        iter,
                        Expr::Str(var),
                        cond.map(|c| *c).unwrap_or(Expr::Bool(true)),
                    ],
                    kwargs: Vec::new(),
                };
            }
            return Expr::Call {
                name: "__qantara_setcomp".to_string(),
                args: vec![
                    elem,
                    iter,
                    Expr::Str(var),
                    cond.map(|c| *c).unwrap_or(Expr::Bool(true)),
                ],
                kwargs: Vec::new(),
            };
        }
        let mut args = Vec::new();
        if kind == "dict" {
            args.push(k.unwrap());
        }
        args.push(elem);
        for (var, iter, cond) in clauses {
            args.push(Expr::Str(var));
            args.push(iter);
            args.push(cond.map(|c| *c).unwrap_or(Expr::Bool(true)));
        }
        let name = if kind == "dict" {
            "__qantara_dictcomp_chain"
        } else {
            "__qantara_setcomp_chain"
        };
        Expr::Call {
            name: name.to_string(),
            args,
            kwargs: Vec::new(),
        }
    }

    fn parse_comp(&mut self, elem: Expr) -> Result<Expr, String> {
        let clauses = self.parse_comp_clauses()?;
        Ok(self.build_list_comp(elem, clauses))
    }

    fn parse_star_splat_item(&mut self) -> Result<Option<Expr>, String> {
        if self.at(&Token::Star) {
            self.next();
            let v = self.parse_expr()?;
            return Ok(Some(Expr::Call {
                name: "__qantara_args_splat".to_string(),
                args: vec![v],
                kwargs: Vec::new(),
            }));
        }
        if self.at(&Token::Pow) {
            self.next();
            let v = self.parse_expr()?;
            return Ok(Some(Expr::Call {
                name: "__qantara_dict_splat".to_string(),
                args: vec![v],
                kwargs: Vec::new(),
            }));
        }
        Ok(None)
    }

    fn parse_atom(&mut self) -> Result<Expr, String> {
        match self.peek().clone() {
            Token::Int(n) => {
                self.next();
                Ok(Expr::Int(n))
            }
            Token::BigInt(t) => {
                self.next();
                Ok(Expr::Call { name: "__qantara_bigint_literal".to_string(), args: vec![Expr::Str(t)], kwargs: Vec::new() })
            }
            Token::Float(f) => {
                self.next();
                Ok(Expr::Float(f))
            }
            Token::Imag(v) => {
                self.next();
                Ok(Expr::Call { name: "__qantara_complex".to_string(), args: vec![Expr::Float(v)], kwargs: Vec::new() })
            }
            Token::Str(_) | Token::FStr(_) => self.parse_string_concat(),
            Token::KwTrue => {
                self.next();
                Ok(Expr::Bool(true))
            }
            Token::KwFalse => {
                self.next();
                Ok(Expr::Bool(false))
            }
            Token::KwNone => {
                self.next();
                Ok(Expr::None)
            }
            Token::Ellipsis => {
                self.next();
                Ok(Expr::None)
            }
            Token::KwLambda => {
                self.next();
                let mut params = Vec::new();
                while !self.at(&Token::Colon) && !self.at(&Token::Eof) {
                    if self.at(&Token::Star) || self.at(&Token::Pow) {
                        self.next();
                        if let Token::Name(n) = self.peek().clone() {
                            self.next();
                            params.push(n);
                        }
                    } else if let Token::Name(n) = self.peek().clone() {
                        self.next();
                        params.push(n);
                        if self.at(&Token::Assign) {
                            self.next();
                            let _ = self.parse_expr()?;
                        }
                    } else {
                        self.next();
                    }
                    if self.at(&Token::Comma) {
                        self.next();
                    } else {
                        break;
                    }
                }
                self.expect(&Token::Colon)?;
                let body = self.parse_expr()?;
                Ok(Expr::Lambda {
                    params,
                    body: Box::new(body),
                })
            }
            Token::KwYield => {
                self.next();
                if self.at(&Token::KwFrom) {
                    self.next();
                    let e = self.parse_expr()?;
                    Ok(Expr::Call { name: "__qantara_yield_expr".to_string(), args: vec![e], kwargs: Vec::new() })
                } else if self.at(&Token::Newline) || self.at(&Token::RParen) || self.at(&Token::Comma) {
                    Ok(Expr::Call { name: "__qantara_yield_expr".to_string(), args: vec![Expr::None], kwargs: Vec::new() })
                } else {
                    let e = self.parse_expr()?;
                    Ok(Expr::Call { name: "__qantara_yield_expr".to_string(), args: vec![e], kwargs: Vec::new() })
                }
            }
            Token::Name(n) => {
                let n = if n == "_" { "__q_underscore".to_string() } else { n };
                self.next();
                if self.at(&Token::LParen) {
                    self.next();
                    let (args, kwargs) = self.parse_args()?;
                    Ok(Expr::Call {
                        name: n,
                        args,
                        kwargs,
                    })
                } else {
                    Ok(Expr::Name(n))
                }
            }
            Token::LParen => {
                self.next();
                if self.at(&Token::RParen) {
                    self.next();
                    return Ok(Expr::Tuple(Vec::new()));
                }
                if let Token::Name(wname) = self.peek().clone() {
                    if self.peek_at(1) == &Token::Colon && self.peek_at(2) == &Token::Assign {
                        self.next();
                        self.next();
                        self.next();
                        let wval = self.parse_expr()?;
                        self.expect(&Token::RParen)?;
                        return Ok(Expr::Call {
                            name: "__qantara_walrus".to_string(),
                            args: vec![Expr::Str(wname), wval],
                            kwargs: Vec::new(),
                        });
                    }
                }
                let mut items: Vec<Expr> = Vec::new();
                if let Some(st) = self.parse_star_splat_item()? {
                    if matches!(&st, Expr::Call { name, .. } if name == "__qantara_dict_splat") {
                        return Err("** cannot be used in a tuple literal".to_string());
                    }
                    items.push(st);
                } else {
                    let first = self.parse_expr()?;
                    if self.at(&Token::KwFor) {
                        let lc = self.parse_comp(first)?;
                        self.expect(&Token::RParen)?;
                        return Ok(lc);
                    }
                    items.push(first);
                }
                if self.at(&Token::Comma) {
                    while self.at(&Token::Comma) {
                        self.next();
                        if self.at(&Token::RParen) {
                            break;
                        }
                        if let Some(st) = self.parse_star_splat_item()? {
                            if matches!(&st, Expr::Call { name, .. } if name == "__qantara_dict_splat") {
                                return Err("** cannot be used in a tuple literal".to_string());
                            }
                            items.push(st);
                        } else {
                            items.push(self.parse_expr()?);
                        }
                    }
                    self.expect(&Token::RParen)?;
                    Ok(Expr::Tuple(items))
                } else {
                    self.expect(&Token::RParen)?;
                    Ok(items.remove(0))
                }
            }
            Token::LBracket => {
                self.next();
                if self.at(&Token::RBracket) {
                    self.next();
                    return Ok(Expr::List(Vec::new()));
                }
                let mut items: Vec<Expr> = Vec::new();
                if let Some(st) = self.parse_star_splat_item()? {
                    if matches!(&st, Expr::Call { name, .. } if name == "__qantara_dict_splat") {
                        return Err("** cannot be used in a list literal".to_string());
                    }
                    if self.at(&Token::KwFor) {
                        let lc = self.parse_comp(st)?;
                        self.expect(&Token::RBracket)?;
                        return Ok(lc);
                    }
                    items.push(st);
                } else {
                    let first = self.parse_expr()?;
                    if self.at(&Token::KwFor) {
                        let lc = self.parse_comp(first)?;
                        self.expect(&Token::RBracket)?;
                        return Ok(lc);
                    }
                    items.push(first);
                }
                while self.at(&Token::Comma) {
                    self.next();
                    if self.at(&Token::RBracket) {
                        break;
                    }
                    if let Some(st) = self.parse_star_splat_item()? {
                        if matches!(&st, Expr::Call { name, .. } if name == "__qantara_dict_splat") {
                            return Err("** cannot be used in a list literal".to_string());
                        }
                        items.push(st);
                    } else {
                        items.push(self.parse_expr()?);
                    }
                }
                self.expect(&Token::RBracket)?;
                Ok(Expr::List(items))
            }
            Token::LBrace => {
                self.next();
                if self.at(&Token::RBrace) {
                    self.next();
                    return Ok(Expr::Dict(Vec::new()));
                }
                if self.at(&Token::Pow) {
                    let mut pairs = Vec::new();
                    loop {
                        if self.at(&Token::Pow) {
                            self.next();
                            let v = self.parse_expr()?;
                            let splat = Expr::Call {
                                name: "__qantara_dict_splat".to_string(),
                                args: vec![v],
                                kwargs: Vec::new(),
                            };
                            if self.at(&Token::KwFor) {
                                let clauses = self.parse_comp_clauses()?;
                                self.expect(&Token::RBrace)?;
                                return Ok(self.build_synthetic_comp("dict", Some(Expr::Call{name:"__qantara_dictcompkey".to_string(),args:vec![splat.clone()],kwargs:Vec::new()}), splat, clauses));
                            }
                            pairs.push((splat, Expr::None));
                        } else {
                            let k = self.parse_expr()?;
                            self.expect(&Token::Colon)?;
                            let val = self.parse_expr()?;
                            pairs.push((k, val));
                        }
                        if self.at(&Token::Comma) {
                            self.next();
                            if self.at(&Token::RBrace) {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                    self.expect(&Token::RBrace)?;
                    return Ok(Expr::Dict(pairs));
                }
                if self.at(&Token::Star) {
                    let mut items = Vec::new();
                    loop {
                        if self.at(&Token::Star) {
                            self.next();
                            let v = self.parse_expr()?;
                            let splat = Expr::Call {
                                name: "__qantara_args_splat".to_string(),
                                args: vec![v],
                                kwargs: Vec::new(),
                            };
                            if self.at(&Token::KwFor) {
                                let clauses = self.parse_comp_clauses()?;
                                self.expect(&Token::RBrace)?;
                                return Ok(self.build_synthetic_comp("set", None, splat, clauses));
                            }
                            items.push(splat);
                        } else {
                            let v = self.parse_expr()?;
                            if self.at(&Token::KwFor) {
                                let clauses = self.parse_comp_clauses()?;
                                self.expect(&Token::RBrace)?;
                                return Ok(self.build_synthetic_comp("set", None, v, clauses));
                            }
                            items.push(v);
                        }
                        if self.at(&Token::Comma) {
                            self.next();
                            if self.at(&Token::RBrace) {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                    self.expect(&Token::RBrace)?;
                    return Ok(Expr::Set(items));
                }
                let first = self.parse_expr()?;
                if self.at(&Token::Colon) {
                    let mut pairs = Vec::new();
                    self.next();
                    let v = self.parse_expr()?;
                    if self.at(&Token::KwFor) {
                        let clauses = self.parse_comp_clauses()?;
                        self.expect(&Token::RBrace)?;
                        return Ok(self.build_synthetic_comp("dict", Some(first), v, clauses));
                    }
                    pairs.push((first, v));
                    while self.at(&Token::Comma) {
                        self.next();
                        if self.at(&Token::RBrace) {
                            break;
                        }
                        if self.at(&Token::Pow) {
                            self.next();
                            let v = self.parse_expr()?;
                            pairs.push((
                                Expr::Call {
                                    name: "__qantara_dict_splat".to_string(),
                                    args: vec![v],
                                    kwargs: Vec::new(),
                                },
                                Expr::None,
                            ));
                            continue;
                        }
                        let k = self.parse_expr()?;
                        self.expect(&Token::Colon)?;
                        let val = self.parse_expr()?;
                        pairs.push((k, val));
                    }
                    self.expect(&Token::RBrace)?;
                    Ok(Expr::Dict(pairs))
                } else if self.at(&Token::KwFor) {
                    let clauses = self.parse_comp_clauses()?;
                    self.expect(&Token::RBrace)?;
                    Ok(self.build_synthetic_comp("set", None, first, clauses))
                } else {
                    let mut items = vec![first];
                    while self.at(&Token::Comma) {
                        self.next();
                        if self.at(&Token::RBrace) {
                            break;
                        }
                        if self.at(&Token::Star) {
                            self.next();
                            let v = self.parse_expr()?;
                            items.push(Expr::Call {
                                name: "__qantara_args_splat".to_string(),
                                args: vec![v],
                                kwargs: Vec::new(),
                            });
                        } else {
                            items.push(self.parse_expr()?);
                        }
                    }
                    self.expect(&Token::RBrace)?;
                    Ok(Expr::Set(items))
                }
            }
            other => Err(format!("unsupported expression starting with {:?}", other)),
        }
    }
}

fn parse_fstring(content: &str) -> Result<Expr, String> {
    let chars: Vec<char> = content.chars().collect();
    let mut parts: Vec<FStrPart> = Vec::new();
    let mut lit = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c == '{' {
            if i + 1 < chars.len() && chars[i + 1] == '{' {
                lit.push('{');
                i += 2;
                continue;
            }
            if !lit.is_empty() {
                parts.push(FStrPart::Lit(std::mem::take(&mut lit)));
            }
            i += 1;
            let start = i;
            let mut bracket = 0i32;
            let mut brace = 0i32;
            let mut quote: Option<(char, bool)> = None;
            let mut escaped = false;
            let mut colon_at: Option<usize> = None;
            let mut end: Option<usize> = None;
            while i < chars.len() {
                let ch = chars[i];
                if let Some((q, tr)) = quote {
                    if escaped {
                        escaped = false;
                        i += 1;
                        continue;
                    }
                    if ch == '\\' {
                        escaped = true;
                        i += 1;
                        continue;
                    }
                    if tr && ch == q && i + 2 < chars.len() && chars[i + 1] == q && chars[i + 2] == q {
                        quote = None;
                        i += 3;
                        continue;
                    }
                    if !tr && ch == q {
                        quote = None;
                        i += 1;
                        continue;
                    }
                    i += 1;
                    continue;
                }
                match ch {
                    '\'' | '"' => {
                        let tr = i + 2 < chars.len() && chars[i + 1] == ch && chars[i + 2] == ch;
                        quote = Some((ch, tr));
                        i += if tr { 3 } else { 1 };
                    }
                    '(' | '[' => {
                        bracket += 1;
                        i += 1;
                    }
                    ')' | ']' => {
                        if bracket > 0 {
                            bracket -= 1;
                        }
                        i += 1;
                    }
                    '{' => {
                        brace += 1;
                        i += 1;
                    }
                    '}' => {
                        if brace > 0 {
                            brace -= 1;
                            i += 1;
                        } else if bracket == 0 {
                            end = Some(i);
                            break;
                        } else {
                            i += 1;
                        }
                    }
                    ':' if bracket == 0 && brace == 0 && colon_at.is_none() => {
                        colon_at = Some(i);
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            let end = match end {
                Some(e) => e,
                None => return Err("f-string: missing '}'".to_string()),
            };
            let expr_end = colon_at.unwrap_or(end);
            let expr_src: String = chars[start..expr_end].iter().collect();
            let spec = colon_at.map(|ci| chars[ci + 1..end].iter().collect::<String>());
            let mut es = expr_src.trim().to_string();
            let mut repr_wrap = false;
            let mut str_wrap = false;
            if es.ends_with("!r") || es.ends_with("!a") {
                es.truncate(es.len() - 2);
                repr_wrap = true;
            } else if es.ends_with("!s") {
                es.truncate(es.len() - 2);
                str_wrap = true;
            }
            let mut debug_prefix: Option<String> = None;
            {
                let te = es.trim_end();
                let is_debug = te.ends_with('=')
                    && !te.ends_with("==")
                    && !te.ends_with("!=")
                    && !te.ends_with("<=")
                    && !te.ends_with(">=")
                    && !te.ends_with(":=")
                    && !te.ends_with("+=")
                    && !te.ends_with("-=")
                    && !te.ends_with("*=")
                    && !te.ends_with("/=")
                    && !te[..te.len() - 1].trim().is_empty();
                if is_debug {
                    debug_prefix = Some(es.clone());
                    es = te[..te.len() - 1].trim().to_string();
                    if spec.is_none() {
                        repr_wrap = true;
                    }
                }
            }
            let es = es.trim();
            if es.is_empty() {
                return Err("f-string: empty expression in '{}'".to_string());
            }
            if let Some(prefix) = debug_prefix {
                parts.push(FStrPart::Lit(prefix));
            }
            let toks = lexer::tokenize_expr(es)?;
            let mut p = Parser::new(toks);
            let first_e = p.parse_expr()?;
            let mut expr = if p.at(&Token::Comma) {
                let mut items = vec![first_e];
                while p.at(&Token::Comma) {
                    p.next();
                    if p.at(&Token::Eof) { break; }
                    items.push(p.parse_expr()?);
                }
                Expr::Tuple(items)
            } else { first_e };
            if !p.at(&Token::Eof) {
                return Err(format!(
                    "f-string: could not parse expression '{}'",
                    es
                ));
            }
            if repr_wrap {
                expr = Expr::Call {
                    name: "repr".to_string(),
                    args: vec![expr],
                    kwargs: Vec::new(),
                };
            } else if str_wrap {
                expr = Expr::Call {
                    name: "str".to_string(),
                    args: vec![expr],
                    kwargs: Vec::new(),
                };
            }
            parts.push(FStrPart::Expr { expr, spec });
            i = end + 1;
        } else if c == '}' {
            if i + 1 < chars.len() && chars[i + 1] == '}' {
                lit.push('}');
                i += 2;
            } else {
                return Err("f-string: single '}' is not allowed".to_string());
            }
        } else {
            lit.push(c);
            i += 1;
        }
    }
    if !lit.is_empty() {
        parts.push(FStrPart::Lit(lit));
    }
    Ok(Expr::FStr(parts))
}

fn build_tuple_assign(targets: Vec<Expr>, value: Expr, uniq: usize) -> Result<Stmt, String> {
    if targets.iter().all(|t| matches!(t, Expr::Name(_))) {
        let names = targets
            .into_iter()
            .filter_map(|t| match t {
                Expr::Name(n) => Some(n),
                _ => None,
            })
            .collect();
        return Ok(Stmt::TupleAssign {
            targets: names,
            value,
        });
    }
    let tmp = format!("__q_unpack_{}", uniq);
    let mut body = vec![Stmt::Assign {
        name: tmp.clone(),
        value,
    }];
    fn emit_target(target: Expr, value: Expr, body: &mut Vec<Stmt>, tmp: &str) -> Result<(), String> {
        match target {
            Expr::Name(n) => body.push(Stmt::Assign { name: n, value }),
            Expr::Index { obj, idx } => body.push(Stmt::IndexAssign {
                obj: *obj,
                idx: *idx,
                value,
            }),
            Expr::Attr { obj, name } => body.push(Stmt::AttrAssign {
                obj: *obj,
                attr: name,
                value,
            }),
            Expr::Tuple(items) | Expr::List(items) => {
                for (j, it) in items.into_iter().enumerate() {
                    let sub = Expr::Index {
                        obj: Box::new(value.clone()),
                        idx: Box::new(Expr::Int(j as i64)),
                    };
                    emit_target(it, sub, body, tmp)?;
                }
            }
            Expr::Call { name, args, .. } if name == "__qantara_star_target" => {
                let n = match args.first() {
                    Some(Expr::Str(s)) => s.clone(),
                    _ => return Err("starred assignment target is invalid".to_string()),
                };
                let idx = match &value {
                    Expr::Index { idx, .. } => (**idx).clone(),
                    _ => Expr::Int(0),
                };
                let sl = Expr::Slice {
                    obj: Box::new(Expr::Name(tmp.to_string())),
                    start: Some(Box::new(idx)),
                    stop: None,
                    step: None,
                };
                body.push(Stmt::Assign { name: n, value: sl });
            }
            _ => return Err("unsupported assignment target".to_string()),
        }
        Ok(())
    }
    for (i, t) in targets.into_iter().enumerate() {
        let v = Expr::Index {
            obj: Box::new(Expr::Name(tmp.clone())),
            idx: Box::new(Expr::Int(i as i64)),
        };
        emit_target(t, v, &mut body, &tmp)?;
    }
    Ok(Stmt::If {
        cond: Expr::Bool(true),
        body,
        orelse: Vec::new(),
    })
}

pub fn flatten_import_ifs(stmts: &mut Vec<Stmt>) {
    let mut out: Vec<Stmt> = Vec::new();
    for s in stmts.drain(..) {
        match s {
            Stmt::If {
                cond: Expr::Bool(true),
                body,
                orelse,
            } if orelse.is_empty()
                && !body.is_empty()
                && body
                    .iter()
                    .all(|x| matches!(x, Stmt::Import { .. } | Stmt::FromImport { .. })) =>
            {
                out.extend(body);
            }
            other => out.push(other),
        }
    }
    *stmts = out;
}

fn expr_dotted_name(e: &Expr) -> Option<String> {
    match e {
        Expr::Name(n) => Some(n.clone()),
        Expr::Attr { obj, name } => {
            let mut p = expr_dotted_name(obj)?;
            p.push('.');
            p.push_str(name);
            Some(p)
        }
        _ => None,
    }
}

fn parser_pattern_has_capture(p: &Pattern) -> bool {
    match p {
        Pattern::Capture(_) => true,
        Pattern::Seq(ps) => ps.iter().any(parser_pattern_has_capture),
        Pattern::Class { fields, .. } => fields.iter().any(|(_, q)| parser_pattern_has_capture(q)),
        Pattern::TypeCapture { inner, .. } => parser_pattern_has_capture(inner),
        _ => false,
    }
}


fn extract_walrus(e: &mut Expr, out: &mut Vec<(String, Expr)>) {
    match e {
        Expr::Call { name, args, .. } if name == "__qantara_walrus" && args.len() == 2 => {
            let n = match &args[0] {
                Expr::Str(s) => s.clone(),
                _ => return,
            };
            let mut v = args[1].clone();
            extract_walrus(&mut v, out);
            *e = Expr::Name(n.clone());
            out.push((n, v));
        }
        Expr::BoolOp { l, r, .. } | Expr::Bin { l, r, .. } | Expr::Compare { l, r, .. } => {
            extract_walrus(l, out);
            extract_walrus(r, out);
        }
        Expr::Unary { e: inner, .. } => extract_walrus(inner, out),
        Expr::Call { args, kwargs, .. } => {
            for a in args.iter_mut() {
                extract_walrus(a, out);
            }
            for (_, v) in kwargs.iter_mut() {
                extract_walrus(v, out);
            }
        }
        Expr::MethodCall { obj, args, kwargs, .. } => {
            extract_walrus(obj, out);
            for a in args.iter_mut() {
                extract_walrus(a, out);
            }
            for (_, v) in kwargs.iter_mut() {
                extract_walrus(v, out);
            }
        }
        _ => {}
    }
}


fn rewrite_loop_else_breaks(stmts: &[Stmt], flag: &str) -> Vec<Stmt> {
    let mut out = Vec::new();
    for s in stmts {
        match s {
            Stmt::Break => {
                out.push(Stmt::Assign {
                    name: flag.to_string(),
                    value: Expr::Bool(false),
                });
                out.push(Stmt::Break);
            }
            Stmt::If { cond, body, orelse } => out.push(Stmt::If {
                cond: cond.clone(),
                body: rewrite_loop_else_breaks(body, flag),
                orelse: rewrite_loop_else_breaks(orelse, flag),
            }),
            Stmt::Try { body, handlers, orelse, finally } => {
                let handlers2 = handlers
                    .iter()
                    .map(|h| ExceptHandler {
                        kinds: h.kinds.clone(),
                        name: h.name.clone(),
                        body: rewrite_loop_else_breaks(&h.body, flag),
                    })
                    .collect();
                out.push(Stmt::Try {
                    body: rewrite_loop_else_breaks(body, flag),
                    handlers: handlers2,
                    orelse: rewrite_loop_else_breaks(orelse, flag),
                    finally: rewrite_loop_else_breaks(finally, flag),
                });
            }
            Stmt::With { path, mode, as_name, body } => out.push(Stmt::With {
                path: path.clone(),
                mode: mode.clone(),
                as_name: as_name.clone(),
                body: rewrite_loop_else_breaks(body, flag),
            }),
            Stmt::Match { subject, cases } => {
                let cases2 = cases
                    .iter()
                    .map(|c| MatchCase {
                        patterns: c.patterns.clone(),
                        guard: c.guard.clone(),
                        body: rewrite_loop_else_breaks(&c.body, flag),
                    })
                    .collect();
                out.push(Stmt::Match {
                    subject: subject.clone(),
                    cases: cases2,
                });
            }
            _ => out.push(s.clone()),
        }
    }
    out
}
