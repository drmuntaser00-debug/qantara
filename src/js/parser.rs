//! Recursive-descent parser for the JavaScript subset, with precedence
//! climbing for expressions. Errors carry `line L:C:` positions so the
//! shared diagnostics renderer can point at the source.

use super::ast::*;
use super::lexer::{tokenize, Tok, Token, TplPiece};

pub fn parse(source: &str) -> Result<Vec<JsStmt>, String> {
    let tokens = tokenize(source)?;
    let mut p = Parser { tokens, pos: 0 };
    p.parse_program()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

fn is_unsupported_kw(s: &str) -> bool {
    matches!(
        s,
        "class"
            | "new"
            | "throw"
            | "try"
            | "catch"
            | "finally"
            | "switch"
            | "case"
            | "default"
            | "do"
            | "typeof"
            | "instanceof"
            | "delete"
            | "void"
            | "import"
            | "export"
            | "async"
            | "await"
            | "yield"
            | "super"
            | "this"
            | "extends"
            | "with"
            | "debugger"
    )
}

fn is_lvalue(e: &JsExpr) -> bool {
    matches!(e, JsExpr::Ident(_) | JsExpr::Member { .. } | JsExpr::Index { .. })
}

fn stmt_to_body(s: JsStmt) -> Vec<JsStmt> {
    match s {
        JsStmt::Block(v) => v,
        other => vec![other],
    }
}

fn number_key(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{}", n)
    }
}

fn describe(k: &Tok) -> String {
    match k {
        Tok::Ident(s) => format!("identifier '{}'", s),
        Tok::Num(n) => format!("number {}", n),
        Tok::Str(_) => "string".to_string(),
        Tok::Template(_) => "template literal".to_string(),
        Tok::Eof => "end of file".to_string(),
        Tok::Semi => "';'".to_string(),
        Tok::Comma => "','".to_string(),
        Tok::Dot => "'.'".to_string(),
        Tok::Colon => "':'".to_string(),
        Tok::LParen => "'('".to_string(),
        Tok::RParen => "')'".to_string(),
        Tok::LBrace => "'{'".to_string(),
        Tok::RBrace => "'}'".to_string(),
        Tok::LBracket => "'['".to_string(),
        Tok::RBracket => "']'".to_string(),
        Tok::Arrow => "'=>'".to_string(),
        Tok::Eq => "'='".to_string(),
        other => format!("{:?}", other),
    }
}

impl Parser {
    fn cur(&self) -> &Token {
        let i = if self.pos < self.tokens.len() {
            self.pos
        } else {
            self.tokens.len() - 1
        };
        &self.tokens[i]
    }

    fn kind(&self) -> Tok {
        self.cur().kind.clone()
    }

    fn at(&self, k: &Tok) -> bool {
        &self.cur().kind == k
    }

    fn peek_kind(&self, off: usize) -> Tok {
        let i = (self.pos + off).min(self.tokens.len() - 1);
        self.tokens[i].kind.clone()
    }

    fn line(&self) -> usize {
        self.cur().line
    }

    fn col(&self) -> usize {
        self.cur().col
    }

    fn bump(&mut self) -> Token {
        let t = self.cur().clone();
        if self.pos < self.tokens.len() - 1 {
            self.pos += 1;
        }
        t
    }

    fn fail<T>(&self, msg: &str) -> Result<T, String> {
        Err(format!("line {}:{}: {}", self.line(), self.col(), msg))
    }

    fn fail_at<T>(&self, line: usize, col: usize, msg: &str) -> Result<T, String> {
        Err(format!("line {}:{}: {}", line, col, msg))
    }

    fn expect(&mut self, k: &Tok, what: &str) -> Result<Token, String> {
        if self.at(k) {
            Ok(self.bump())
        } else {
            self.fail(&format!("expected {} but found {}", what, describe(&self.kind())))
        }
    }

    fn eat(&mut self, k: &Tok) -> bool {
        if self.at(k) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect_ident(&mut self) -> Result<String, String> {
        match self.kind() {
            Tok::Ident(s) => {
                self.bump();
                Ok(s)
            }
            other => self.fail(&format!("expected identifier but found {}", describe(&other))),
        }
    }

    fn parse_program(&mut self) -> Result<Vec<JsStmt>, String> {
        let mut out = Vec::new();
        while !self.at(&Tok::Eof) {
            out.push(self.parse_stmt()?);
        }
        Ok(out)
    }

    fn parse_block(&mut self) -> Result<Vec<JsStmt>, String> {
        self.expect(&Tok::LBrace, "'{'")?;
        let mut out = Vec::new();
        while !self.at(&Tok::RBrace) {
            if self.at(&Tok::Eof) {
                return self.fail("unexpected end of file, expected '}'");
            }
            out.push(self.parse_stmt()?);
        }
        self.expect(&Tok::RBrace, "'}'")?;
        Ok(out)
    }

    fn parse_stmt(&mut self) -> Result<JsStmt, String> {
        let k = self.kind();
        match k {
            Tok::Semi => {
                self.bump();
                Ok(JsStmt::Empty)
            }
            Tok::LBrace => {
                let body = self.parse_block()?;
                Ok(JsStmt::Block(body))
            }
            Tok::KwLet | Tok::KwConst | Tok::KwVar => self.parse_var_decl_stmt(),
            Tok::KwFunction => self.parse_func_decl(),
            Tok::KwIf => self.parse_if(),
            Tok::KwWhile => self.parse_while(),
            Tok::KwFor => self.parse_for(),
            Tok::KwReturn => {
                self.bump();
                if self.at(&Tok::Semi) || self.at(&Tok::RBrace) || self.at(&Tok::Eof) {
                    self.eat(&Tok::Semi);
                    return Ok(JsStmt::Return(None));
                }
                let v = self.parse_expr()?;
                self.eat(&Tok::Semi);
                Ok(JsStmt::Return(Some(v)))
            }
            Tok::KwBreak => {
                self.bump();
                self.eat(&Tok::Semi);
                Ok(JsStmt::Break)
            }
            Tok::KwContinue => {
                self.bump();
                self.eat(&Tok::Semi);
                Ok(JsStmt::Continue)
            }
            Tok::Ident(ref s) => {
                if is_unsupported_kw(s) {
                    let msg = format!("unsupported JavaScript feature '{}'", s);
                    return self.fail(&msg);
                }
                let e = self.parse_expr()?;
                self.eat(&Tok::Semi);
                Ok(JsStmt::ExprStmt(e))
            }
            _ => {
                let e = self.parse_expr()?;
                self.eat(&Tok::Semi);
                Ok(JsStmt::ExprStmt(e))
            }
        }
    }

    fn parse_var_decl_stmt(&mut self) -> Result<JsStmt, String> {
        self.bump();
        let mut decls = Vec::new();
        loop {
            let (line, col) = (self.line(), self.col());
            let name = self.expect_ident()?;
            let init = if self.eat(&Tok::Eq) {
                Some(self.parse_assignment()?)
            } else {
                None
            };
            decls.push(JsStmt::VarDecl {
                name,
                init,
                line,
                col,
            });
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.eat(&Tok::Semi);
        if decls.len() == 1 {
            Ok(decls.remove(0))
        } else {
            Ok(JsStmt::Block(decls))
        }
    }

    fn parse_func_decl(&mut self) -> Result<JsStmt, String> {
        let (line, col) = (self.line(), self.col());
        self.bump();
        let name = self.expect_ident()?;
        self.expect(&Tok::LParen, "'('")?;
        let params = self.parse_params()?;
        let body = self.parse_block()?;
        Ok(JsStmt::FuncDecl {
            name,
            params,
            body,
            line,
            col,
        })
    }

    fn parse_params(&mut self) -> Result<Vec<String>, String> {
        let mut params = Vec::new();
        while !self.at(&Tok::RParen) {
            let p = self.expect_ident()?;
            params.push(p);
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(&Tok::RParen, "')'")?;
        Ok(params)
    }

    fn parse_if(&mut self) -> Result<JsStmt, String> {
        self.bump();
        self.expect(&Tok::LParen, "'(' after if")?;
        let cond = self.parse_expr()?;
        self.expect(&Tok::RParen, "')' after if condition")?;
        let then_stmt = self.parse_stmt()?;
        let then_body = stmt_to_body(then_stmt);
        let mut else_body = Vec::new();
        if self.eat(&Tok::KwElse) {
            let else_stmt = self.parse_stmt()?;
            else_body = stmt_to_body(else_stmt);
        }
        Ok(JsStmt::If {
            cond,
            then_body,
            else_body,
        })
    }

    fn parse_while(&mut self) -> Result<JsStmt, String> {
        self.bump();
        self.expect(&Tok::LParen, "'(' after while")?;
        let cond = self.parse_expr()?;
        self.expect(&Tok::RParen, "')' after while condition")?;
        let body = stmt_to_body(self.parse_stmt()?);
        Ok(JsStmt::While { cond, body })
    }

    fn parse_for(&mut self) -> Result<JsStmt, String> {
        self.bump();
        self.expect(&Tok::LParen, "'(' after for")?;
        let is_var_kw = matches!(self.kind(), Tok::KwLet | Tok::KwConst | Tok::KwVar);
        if is_var_kw
            && matches!(self.peek_kind(1), Tok::Ident(_))
            && self.peek_kind(2) == Tok::KwOf
        {
            self.bump();
            let name = self.expect_ident()?;
            self.bump();
            let iter = self.parse_expr()?;
            self.expect(&Tok::RParen, "')' after for..of")?;
            let body = stmt_to_body(self.parse_stmt()?);
            return Ok(JsStmt::ForOf { name, iter, body });
        }
        let init: Option<Box<JsStmt>> = if self.at(&Tok::Semi) {
            None
        } else if is_var_kw {
            let (line, col) = (self.line(), self.col());
            self.bump();
            let name = self.expect_ident()?;
            let init_e = if self.eat(&Tok::Eq) {
                Some(self.parse_assignment()?)
            } else {
                None
            };
            Some(Box::new(JsStmt::VarDecl {
                name,
                init: init_e,
                line,
                col,
            }))
        } else {
            let e = self.parse_expr()?;
            Some(Box::new(JsStmt::ExprStmt(e)))
        };
        self.expect(&Tok::Semi, "';' in for loop")?;
        let cond = if self.at(&Tok::Semi) {
            None
        } else {
            Some(self.parse_expr()?)
        };
        self.expect(&Tok::Semi, "';' in for loop")?;
        let step = if self.at(&Tok::RParen) {
            None
        } else {
            Some(self.parse_expr()?)
        };
        self.expect(&Tok::RParen, "')' after for")?;
        let body = stmt_to_body(self.parse_stmt()?);
        Ok(JsStmt::For {
            init,
            cond,
            step,
            body,
        })
    }

    fn parse_expr(&mut self) -> Result<JsExpr, String> {
        self.parse_assignment()
    }

    fn parse_assignment(&mut self) -> Result<JsExpr, String> {
        let left = self.parse_or()?;
        let op = match self.kind() {
            Tok::Eq => Some(AssignOp::Assign),
            Tok::PlusEq => Some(AssignOp::Add),
            Tok::MinusEq => Some(AssignOp::Sub),
            Tok::StarEq => Some(AssignOp::Mul),
            Tok::SlashEq => Some(AssignOp::Div),
            Tok::PercentEq => Some(AssignOp::Rem),
            _ => None,
        };
        if let Some(op) = op {
            if !is_lvalue(&left) {
                return self.fail("invalid assignment target");
            }
            self.bump();
            let right = self.parse_assignment()?;
            return Ok(JsExpr::Assign {
                op,
                target: Box::new(left),
                value: Box::new(right),
            });
        }
        Ok(left)
    }

    fn parse_or(&mut self) -> Result<JsExpr, String> {
        let mut left = self.parse_and()?;
        while self.at(&Tok::OrOr) {
            self.bump();
            let right = self.parse_and()?;
            left = JsExpr::Logical {
                op: LogOp::Or,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<JsExpr, String> {
        let mut left = self.parse_equality()?;
        while self.at(&Tok::AndAnd) {
            self.bump();
            let right = self.parse_equality()?;
            left = JsExpr::Logical {
                op: LogOp::And,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_equality(&mut self) -> Result<JsExpr, String> {
        let mut left = self.parse_relational()?;
        loop {
            let op = match self.kind() {
                Tok::EqEq => BinOp::Eq,
                Tok::NotEq => BinOp::Ne,
                Tok::EqEqEq => BinOp::StrictEq,
                Tok::NotEqEq => BinOp::StrictNe,
                _ => break,
            };
            self.bump();
            let right = self.parse_relational()?;
            left = JsExpr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_relational(&mut self) -> Result<JsExpr, String> {
        let mut left = self.parse_additive()?;
        loop {
            let op = match self.kind() {
                Tok::Lt => BinOp::Lt,
                Tok::Le => BinOp::Le,
                Tok::Gt => BinOp::Gt,
                Tok::Ge => BinOp::Ge,
                _ => break,
            };
            self.bump();
            let right = self.parse_additive()?;
            left = JsExpr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_additive(&mut self) -> Result<JsExpr, String> {
        let mut left = self.parse_multiplicative()?;
        loop {
            let op = match self.kind() {
                Tok::Plus => BinOp::Add,
                Tok::Minus => BinOp::Sub,
                _ => break,
            };
            self.bump();
            let right = self.parse_multiplicative()?;
            left = JsExpr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_multiplicative(&mut self) -> Result<JsExpr, String> {
        let mut left = self.parse_exponent()?;
        loop {
            let op = match self.kind() {
                Tok::Star => BinOp::Mul,
                Tok::Slash => BinOp::Div,
                Tok::Percent => BinOp::Rem,
                _ => break,
            };
            self.bump();
            let right = self.parse_exponent()?;
            left = JsExpr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_exponent(&mut self) -> Result<JsExpr, String> {
        let left = self.parse_unary()?;
        if self.at(&Tok::StarStar) {
            self.bump();
            let right = self.parse_exponent()?;
            return Ok(JsExpr::Binary {
                op: BinOp::Pow,
                left: Box::new(left),
                right: Box::new(right),
            });
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<JsExpr, String> {
        if self.at(&Tok::Bang) {
            self.bump();
            let e = self.parse_unary()?;
            return Ok(JsExpr::Unary {
                op: UnOp::Not,
                expr: Box::new(e),
            });
        }
        if self.at(&Tok::Minus) {
            self.bump();
            let e = self.parse_unary()?;
            return Ok(JsExpr::Unary {
                op: UnOp::Neg,
                expr: Box::new(e),
            });
        }
        if self.at(&Tok::Plus) {
            self.bump();
            let e = self.parse_unary()?;
            return Ok(JsExpr::Unary {
                op: UnOp::Plus,
                expr: Box::new(e),
            });
        }
        if self.at(&Tok::PlusPlus) {
            self.bump();
            let e = self.parse_unary()?;
            if !is_lvalue(&e) {
                return self.fail("'++' needs a variable or property");
            }
            return Ok(JsExpr::Update {
                inc: true,
                prefix: true,
                target: Box::new(e),
            });
        }
        if self.at(&Tok::MinusMinus) {
            self.bump();
            let e = self.parse_unary()?;
            if !is_lvalue(&e) {
                return self.fail("'--' needs a variable or property");
            }
            return Ok(JsExpr::Update {
                inc: false,
                prefix: true,
                target: Box::new(e),
            });
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<JsExpr, String> {
        let mut e = self.parse_primary()?;
        loop {
            if self.at(&Tok::Dot) {
                self.bump();
                let prop = self.parse_property_name()?;
                e = JsExpr::Member {
                    obj: Box::new(e),
                    prop,
                };
            } else if self.at(&Tok::LBracket) {
                self.bump();
                let idx = self.parse_expr()?;
                self.expect(&Tok::RBracket, "']'")?;
                e = JsExpr::Index {
                    obj: Box::new(e),
                    index: Box::new(idx),
                };
            } else if self.at(&Tok::LParen) {
                let (line, col) = (self.line(), self.col());
                self.bump();
                let mut args = Vec::new();
                while !self.at(&Tok::RParen) {
                    args.push(self.parse_assignment()?);
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.expect(&Tok::RParen, "')' after arguments")?;
                e = JsExpr::Call {
                    callee: Box::new(e),
                    args,
                    line,
                    col,
                };
            } else if self.at(&Tok::PlusPlus) {
                if !is_lvalue(&e) {
                    return self.fail("'++' needs a variable or property");
                }
                self.bump();
                e = JsExpr::Update {
                    inc: true,
                    prefix: false,
                    target: Box::new(e),
                };
            } else if self.at(&Tok::MinusMinus) {
                if !is_lvalue(&e) {
                    return self.fail("'--' needs a variable or property");
                }
                self.bump();
                e = JsExpr::Update {
                    inc: false,
                    prefix: false,
                    target: Box::new(e),
                };
            } else {
                break;
            }
        }
        Ok(e)
    }

    fn parse_property_name(&mut self) -> Result<String, String> {
        let name = match self.kind() {
            Tok::Ident(s) => s,
            Tok::KwOf => "of".to_string(),
            Tok::KwIn => "in".to_string(),
            Tok::KwFor => "for".to_string(),
            Tok::KwLet => "let".to_string(),
            Tok::KwConst => "const".to_string(),
            Tok::KwVar => "var".to_string(),
            Tok::KwReturn => "return".to_string(),
            Tok::KwIf => "if".to_string(),
            Tok::KwElse => "else".to_string(),
            Tok::KwWhile => "while".to_string(),
            Tok::KwFunction => "function".to_string(),
            Tok::KwBreak => "break".to_string(),
            Tok::KwContinue => "continue".to_string(),
            Tok::True => "true".to_string(),
            Tok::False => "false".to_string(),
            Tok::Null => "null".to_string(),
            Tok::Undefined => "undefined".to_string(),
            _ => return self.fail("expected property name after '.'"),
        };
        self.bump();
        Ok(name)
    }

    fn looks_like_arrow(&self) -> bool {
        let mut i = self.pos;
        let mut depth: i64 = 0;
        while i < self.tokens.len() {
            match self.tokens[i].kind {
                Tok::LParen => depth += 1,
                Tok::RParen => {
                    depth -= 1;
                    if depth <= 0 {
                        let next = if i + 1 < self.tokens.len() {
                            &self.tokens[i + 1].kind
                        } else {
                            &Tok::Eof
                        };
                        return *next == Tok::Arrow;
                    }
                }
                Tok::Eof => return false,
                _ => {}
            }
            i += 1;
        }
        false
    }

    fn parse_arrow_body(&mut self) -> Result<ArrowBody, String> {
        if self.at(&Tok::LBrace) {
            let body = self.parse_block()?;
            Ok(ArrowBody::Block(body))
        } else {
            let e = self.parse_assignment()?;
            Ok(ArrowBody::Expr(Box::new(e)))
        }
    }

    fn parse_primary(&mut self) -> Result<JsExpr, String> {
        if let Tok::Ident(name) = self.kind() {
            if self.peek_kind(1) == Tok::Arrow {
                self.bump();
                self.bump();
                let body = self.parse_arrow_body()?;
                return Ok(JsExpr::Arrow {
                    params: vec![name],
                    body,
                });
            }
        }
        if self.at(&Tok::LParen) && self.looks_like_arrow() {
            self.bump();
            let params = self.parse_params()?;
            self.expect(&Tok::Arrow, "'=>'")?;
            let body = self.parse_arrow_body()?;
            return Ok(JsExpr::Arrow { params, body });
        }
        let tok = self.bump();
        match tok.kind {
            Tok::Num(n) => Ok(JsExpr::Num(n)),
            Tok::Str(s) => Ok(JsExpr::Str(s)),
            Tok::Template(pieces) => self.build_template(pieces),
            Tok::True => Ok(JsExpr::Bool(true)),
            Tok::False => Ok(JsExpr::Bool(false)),
            Tok::Null => Ok(JsExpr::Null),
            Tok::Undefined => Ok(JsExpr::Undef),
            Tok::Ident(s) => {
                if s == "NaN" {
                    return Ok(JsExpr::Num(f64::NAN));
                }
                if s == "Infinity" {
                    return Ok(JsExpr::Num(f64::INFINITY));
                }
                if is_unsupported_kw(&s) {
                    let msg = format!("unsupported JavaScript feature '{}'", s);
                    return self.fail_at(tok.line, tok.col, &msg);
                }
                Ok(JsExpr::Ident(s))
            }
            Tok::LParen => {
                let e = self.parse_expr()?;
                self.expect(&Tok::RParen, "')'")?;
                Ok(e)
            }
            Tok::LBracket => {
                let mut items = Vec::new();
                while !self.at(&Tok::RBracket) {
                    items.push(self.parse_assignment()?);
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.expect(&Tok::RBracket, "']'")?;
                Ok(JsExpr::Array(items))
            }
            Tok::LBrace => {
                let mut entries: Vec<(String, JsExpr)> = Vec::new();
                while !self.at(&Tok::RBrace) {
                    let key = match self.kind() {
                        Tok::Ident(s) => {
                            self.bump();
                            s
                        }
                        Tok::Str(s) => {
                            self.bump();
                            s
                        }
                        Tok::Num(n) => {
                            self.bump();
                            number_key(n)
                        }
                        _ => return self.fail("expected property name in object literal"),
                    };
                    self.expect(&Tok::Colon, "':' after object key")?;
                    let val = self.parse_assignment()?;
                    entries.push((key, val));
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.expect(&Tok::RBrace, "'}'")?;
                Ok(JsExpr::Object(entries))
            }
            other => {
                let msg = format!("unexpected {} in expression", describe(&other));
                self.fail_at(tok.line, tok.col, &msg)
            }
        }
    }

    fn build_template(&mut self, pieces: Vec<TplPiece>) -> Result<JsExpr, String> {
        let mut parts = Vec::new();
        for p in pieces {
            match p {
                TplPiece::Text(t) => parts.push(TplPart::Text(t)),
                TplPiece::Tokens(toks) => {
                    let mut sub = Parser { tokens: toks, pos: 0 };
                    if sub.at(&Tok::Eof) {
                        return self.fail("empty expression inside template literal");
                    }
                    let e = sub.parse_expr()?;
                    if !sub.at(&Tok::Eof) {
                        return sub.fail("unexpected token in template expression");
                    }
                    parts.push(TplPart::Expr(e));
                }
            }
        }
        Ok(JsExpr::Template(parts))
    }
}
