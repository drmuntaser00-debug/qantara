//! Recursive-descent parser for the JavaScript subset, with precedence
//! climbing for expressions. Errors carry `line L:C:` positions so the
//! shared diagnostics renderer can point at the source.

use super::ast::*;
use super::lexer::{tokenize, Tok, Token, TplPiece};

pub fn parse(source: &str) -> Result<Vec<JsStmt>, String> {
    parse_mode(source, false)
}

/// Parse TypeScript (the JavaScript subset plus erased type syntax, v0.26).
pub fn parse_ts(source: &str) -> Result<Vec<JsStmt>, String> {
    parse_mode(source, true)
}

fn parse_mode(source: &str, ts: bool) -> Result<Vec<JsStmt>, String> {
    let tokens = tokenize(source)?;
    let mut p = Parser {
        tokens,
        pos: 0,
        desugar_n: 0,
        ts,
    };
    p.parse_program()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    desugar_n: usize,
    ts: bool,
}

enum Pat {
    Arr(Vec<Option<String>>),
    Obj(Vec<(String, String)>),
}

fn is_unsupported_kw(s: &str) -> bool {
    matches!(
        s,
        "void" | "import" | "export" | "async" | "await" | "yield" | "super" | "with" | "debugger"
    )
}

fn default_param_init(name: &str, expr: JsExpr) -> JsStmt {
    JsStmt::If {
        cond: JsExpr::Binary {
            op: BinOp::StrictEq,
            left: Box::new(JsExpr::Ident(name.to_string())),
            right: Box::new(JsExpr::Undef),
        },
        then_body: vec![JsStmt::ExprStmt(JsExpr::Assign {
            op: AssignOp::Assign,
            target: Box::new(JsExpr::Ident(name.to_string())),
            value: Box::new(expr),
        })],
        else_body: Vec::new(),
    }
}

fn is_lvalue(e: &JsExpr) -> bool {
    matches!(
        e,
        JsExpr::Ident(_) | JsExpr::Member { .. } | JsExpr::Index { .. }
    )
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
        Tok::Ellipsis => "'...'".to_string(),
        Tok::Question => "'?'".to_string(),
        Tok::Amp => "'&'".to_string(),
        Tok::Pipe => "'|'".to_string(),
        Tok::Caret => "'^'".to_string(),
        Tok::Tilde => "'~'".to_string(),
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

    fn tok_adjacent(&self, i: usize, j: usize) -> bool {
        if i >= self.tokens.len() || j >= self.tokens.len() {
            return false;
        }
        let a = &self.tokens[i];
        let b = &self.tokens[j];
        a.line == b.line && a.col + 1 == b.col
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
            self.fail(&format!(
                "expected {} but found {}",
                what,
                describe(&self.kind())
            ))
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
            other => {
                self.fail(&format!("expected identifier but found {}", describe(&other)))
            }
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
        if self.ts {
            if let Tok::Ident(ref s) = self.kind() {
                match s.as_str() {
                    "interface" => return self.parse_interface(),
                    "type" => {
                        if matches!(self.peek_kind(1), Tok::Ident(_)) {
                            return self.parse_type_alias();
                        }
                    }
                    "enum" => {
                        if matches!(self.peek_kind(1), Tok::Ident(_)) {
                            return self.parse_enum();
                        }
                    }
                    "export" => {
                        self.bump();
                        if let Tok::Ident(ref n) = self.kind() {
                            if n == "default" {
                                self.bump();
                            }
                        }
                        if self.at(&Tok::LBrace) {
                            self.skip_balanced(Tok::LBrace, Tok::RBrace);
                            self.eat(&Tok::Semi);
                            return Ok(JsStmt::Empty);
                        }
                        return self.parse_stmt();
                    }
                    "declare" => {
                        self.bump();
                        self.skip_declaration();
                        return Ok(JsStmt::Empty);
                    }
                    "abstract" => {
                        if let Tok::Ident(ref n) = self.peek_kind(1) {
                            if n == "class" {
                                self.bump();
                                return self.parse_class();
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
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
                match s.as_str() {
                    "class" => return self.parse_class(),
                    "switch" => return self.parse_switch(),
                    "throw" => return self.parse_throw(),
                    "try" => return self.parse_try(),
                    "do" => return self.parse_do(),
                    _ => {}
                }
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

    fn parse_pattern(&mut self) -> Result<Pat, String> {
        if self.eat(&Tok::LBracket) {
            let mut items: Vec<Option<String>> = Vec::new();
            while !self.at(&Tok::RBracket) {
                if self.at(&Tok::Comma) {
                    self.bump();
                    items.push(None);
                    continue;
                }
                let name = self.expect_ident()?;
                items.push(Some(name));
                if !self.eat(&Tok::Comma) {
                    break;
                }
            }
            self.expect(&Tok::RBracket, "']'")?;
            return Ok(Pat::Arr(items));
        }
        self.expect(&Tok::LBrace, "'{'")?;
        let mut pairs: Vec<(String, String)> = Vec::new();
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
                _ => return self.fail("expected property name in destructuring"),
            };
            let local = if self.eat(&Tok::Colon) {
                self.expect_ident()?
            } else {
                key.clone()
            };
            pairs.push((key, local));
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(&Tok::RBrace, "'}'")?;
        Ok(Pat::Obj(pairs))
    }

    fn parse_var_decl_stmt(&mut self) -> Result<JsStmt, String> {
        self.bump();
        let mut decls = Vec::new();
        loop {
            let (line, col) = (self.line(), self.col());
            if self.at(&Tok::LBracket) || self.at(&Tok::LBrace) {
                let pat = self.parse_pattern()?;
                if self.ts {
                    self.skip_type_annotation();
                }
                let init = if self.eat(&Tok::Eq) {
                    Some(self.parse_assignment()?)
                } else {
                    None
                };
                let tmp = format!("__des{}", self.desugar_n);
                self.desugar_n += 1;
                decls.push(JsStmt::VarDecl {
                    name: tmp.clone(),
                    init,
                    line,
                    col,
                });
                match pat {
                    Pat::Arr(names) => {
                        for (i, n) in names.into_iter().enumerate() {
                            if let Some(nm) = n {
                                decls.push(JsStmt::VarDecl {
                                    name: nm,
                                    init: Some(JsExpr::Index {
                                        obj: Box::new(JsExpr::Ident(tmp.clone())),
                                        index: Box::new(JsExpr::Num(i as f64)),
                                    }),
                                    line,
                                    col,
                                });
                            }
                        }
                    }
                    Pat::Obj(pairs) => {
                        for (key, local) in pairs {
                            decls.push(JsStmt::VarDecl {
                                name: local,
                                init: Some(JsExpr::Member {
                                    obj: Box::new(JsExpr::Ident(tmp.clone())),
                                    prop: key,
                                }),
                                line,
                                col,
                            });
                        }
                    }
                }
            } else {
                let name = self.expect_ident()?;
                if self.ts {
                    self.eat(&Tok::Bang);
                    self.eat(&Tok::Question);
                    self.skip_type_annotation();
                }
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
            }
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
        if self.ts && self.at(&Tok::Lt) {
            self.skip_angle_generics()?;
        }
        self.expect(&Tok::LParen, "'('")?;
        let (params, rest, pre) = self.parse_params()?;
        if self.ts {
            self.skip_type_annotation();
        }
        let mut body = pre;
        body.extend(self.parse_block()?);
        Ok(JsStmt::FuncDecl {
            name,
            params,
            rest,
            body,
            line,
            col,
        })
    }

    fn parse_params(&mut self) -> Result<(Vec<String>, Option<String>, Vec<JsStmt>), String> {
        let mut params = Vec::new();
        let mut rest: Option<String> = None;
        let mut pre: Vec<JsStmt> = Vec::new();
        while !self.at(&Tok::RParen) {
            if self.ts {
                loop {
                    let word = match self.kind() {
                        Tok::Ident(s) => s,
                        _ => break,
                    };
                    if matches!(
                        word.as_str(),
                        "public" | "private" | "protected" | "readonly" | "override"
                    ) && matches!(self.peek_kind(1), Tok::Ident(_))
                    {
                        self.bump();
                    } else {
                        break;
                    }
                }
            }
            if self.eat(&Tok::Ellipsis) {
                let rn = self.expect_ident()?;
                if self.ts {
                    self.eat(&Tok::Question);
                    self.skip_type_annotation();
                }
                rest = Some(rn);
                break;
            }
            if self.at(&Tok::LBracket) || self.at(&Tok::LBrace) {
                let (line, col) = (self.line(), self.col());
                let pat = self.parse_pattern()?;
                let synth = format!("__p{}", self.desugar_n);
                self.desugar_n += 1;
                if self.ts {
                    self.eat(&Tok::Question);
                    self.skip_type_annotation();
                }
                params.push(synth.clone());
                if self.eat(&Tok::Eq) {
                    let d = self.parse_assignment()?;
                    pre.push(default_param_init(&synth, d));
                }
                match pat {
                    Pat::Arr(names) => {
                        for (i, n) in names.into_iter().enumerate() {
                            if let Some(nm) = n {
                                pre.push(JsStmt::VarDecl {
                                    name: nm,
                                    init: Some(JsExpr::Index {
                                        obj: Box::new(JsExpr::Ident(synth.clone())),
                                        index: Box::new(JsExpr::Num(i as f64)),
                                    }),
                                    line,
                                    col,
                                });
                            }
                        }
                    }
                    Pat::Obj(pairs) => {
                        for (key, local) in pairs {
                            pre.push(JsStmt::VarDecl {
                                name: local,
                                init: Some(JsExpr::Member {
                                    obj: Box::new(JsExpr::Ident(synth.clone())),
                                    prop: key,
                                }),
                                line,
                                col,
                            });
                        }
                    }
                }
            } else {
                let p = self.expect_ident()?;
                if self.ts {
                    self.eat(&Tok::Question);
                    self.skip_type_annotation();
                }
                if self.eat(&Tok::Eq) {
                    let d = self.parse_assignment()?;
                    pre.push(default_param_init(&p, d));
                }
                params.push(p);
            }
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(&Tok::RParen, "')'")?;
        Ok((params, rest, pre))
    }

    fn parse_class(&mut self) -> Result<JsStmt, String> {
        let (line, col) = (self.line(), self.col());
        self.bump();
        let name = self.expect_ident()?;
        if self.ts && self.at(&Tok::Lt) {
            self.skip_angle_generics()?;
        }
        let mut parent: Option<String> = None;
        if let Tok::Ident(ref s) = self.kind() {
            if s == "extends" {
                self.bump();
                parent = Some(self.expect_ident()?);
                if self.ts && self.at(&Tok::Lt) {
                    self.skip_angle_generics()?;
                }
            }
        }
        if self.ts {
            if let Tok::Ident(ref s) = self.kind() {
                if s == "implements" {
                    self.bump();
                    while !self.at(&Tok::LBrace) && !self.at(&Tok::Eof) {
                        self.bump();
                    }
                }
            }
        }
        self.expect(&Tok::LBrace, "'{' after class name")?;
        let mut fields: Vec<(String, JsExpr)> = Vec::new();
        let mut methods: Vec<JsMethod> = Vec::new();
        while !self.at(&Tok::RBrace) {
            if self.at(&Tok::Eof) {
                return self.fail("unexpected end of file in class body");
            }
            let is_static = self.eat_member_modifiers();
            let mut mname = match self.kind() {
                Tok::Ident(s) => {
                    self.bump();
                    s
                }
                Tok::Str(s) => {
                    self.bump();
                    s
                }
                _ => return self.fail("expected class member name"),
            };
            let mut accessor = Accessor::None;
            if (mname == "get" || mname == "set")
                && matches!(self.kind(), Tok::Ident(_) | Tok::Str(_))
            {
                accessor = if mname == "get" {
                    Accessor::Get
                } else {
                    Accessor::Set
                };
                mname = match self.kind() {
                    Tok::Ident(s) => {
                        self.bump();
                        s
                    }
                    Tok::Str(s) => {
                        self.bump();
                        s
                    }
                    _ => return self.fail("expected property name after get/set"),
                };
                if is_static {
                    return self.fail("static getters and setters are not supported");
                }
            }
            if self.ts {
                self.eat(&Tok::Question);
            }
            if self.ts && self.at(&Tok::Lt) {
                self.skip_angle_generics()?;
            }
            if self.at(&Tok::LParen) {
                self.bump();
                let (params, rest, pre) = self.parse_params()?;
                if self.ts {
                    self.skip_type_annotation();
                }
                let mut body = pre;
                body.extend(self.parse_block()?);
                methods.push(JsMethod {
                    name: mname,
                    params,
                    rest,
                    body,
                    is_static,
                    accessor,
                });
            } else {
                if self.ts {
                    self.skip_type_annotation();
                }
                if self.eat(&Tok::Eq) {
                    let e = self.parse_assignment()?;
                    self.eat(&Tok::Semi);
                    fields.push((mname, e));
                } else if self.eat(&Tok::Semi) {
                    fields.push((mname, JsExpr::Undef));
                } else if self.ts && (self.at(&Tok::RBrace) || self.at_new_line()) {
                    fields.push((mname, JsExpr::Undef));
                } else {
                    return self.fail("expected '(' or '=' after class member name");
                }
            }
        }
        self.expect(&Tok::RBrace, "'}'")?;
        Ok(JsStmt::ClassDecl {
            name,
            parent,
            fields,
            methods,
            line,
            col,
        })
    }

    fn at_new_line(&self) -> bool {
        if self.pos == 0 || self.pos >= self.tokens.len() {
            return false;
        }
        self.tokens[self.pos].line > self.tokens[self.pos - 1].line
    }

    fn eat_member_modifiers(&mut self) -> bool {
        let mut is_static = false;
        if !self.ts {
            if let Tok::Ident(ref s) = self.kind() {
                if s == "static" && !matches!(self.peek_kind(1), Tok::LParen) {
                    self.bump();
                    is_static = true;
                }
            }
            return is_static;
        }
        loop {
            let word = match self.kind() {
                Tok::Ident(s) => s,
                _ => break,
            };
            let next = self.peek_kind(1);
            let next_starts_member = matches!(next, Tok::Ident(_) | Tok::Str(_) | Tok::LBracket);
            match word.as_str() {
                "public" | "private" | "protected" | "readonly" | "override" | "abstract" => {
                    if next_starts_member {
                        self.bump();
                    } else {
                        break;
                    }
                }
                "static" => {
                    if matches!(
                        next,
                        Tok::LParen | Tok::Eq | Tok::Colon | Tok::Question | Tok::Semi | Tok::RBrace
                    ) {
                        break;
                    }
                    self.bump();
                    is_static = true;
                }
                _ => break,
            }
        }
        is_static
    }

    fn skip_balanced(&mut self, open: Tok, close: Tok) {
        if self.kind() != open {
            return;
        }
        let mut depth: i32 = 0;
        loop {
            if self.at(&Tok::Eof) {
                return;
            }
            let k = self.kind();
            if k == open {
                depth += 1;
                self.bump();
            } else if k == close {
                depth -= 1;
                self.bump();
                if depth <= 0 {
                    return;
                }
            } else {
                self.bump();
            }
        }
    }

    fn skip_angle_generics(&mut self) -> Result<(), String> {
        if !self.at(&Tok::Lt) {
            return Ok(());
        }
        let (line, col) = (self.line(), self.col());
        let mut depth: i32 = 0;
        loop {
            match self.kind() {
                Tok::Lt => {
                    depth += 1;
                    self.bump();
                }
                Tok::Gt => {
                    depth -= 1;
                    self.bump();
                    if depth <= 0 {
                        return Ok(());
                    }
                }
                Tok::Eof => {
                    return self.fail_at(line, col, "unterminated generic parameter list");
                }
                Tok::LParen => self.skip_balanced(Tok::LParen, Tok::RParen),
                Tok::LBracket => self.skip_balanced(Tok::LBracket, Tok::RBracket),
                Tok::LBrace => self.skip_balanced(Tok::LBrace, Tok::RBrace),
                _ => {
                    self.bump();
                }
            }
        }
    }

    fn skip_type_annotation(&mut self) {
        if self.eat(&Tok::Colon) {
            self.skip_type();
        }
    }

    fn skip_type(&mut self) {
        if matches!(
            self.kind(),
            Tok::Eof
                | Tok::Semi
                | Tok::Eq
                | Tok::RParen
                | Tok::RBrace
                | Tok::RBracket
                | Tok::Comma
                | Tok::Arrow
        ) {
            return;
        }
        self.skip_type_atom();
        loop {
            match self.kind() {
                Tok::Pipe | Tok::Amp => {
                    self.bump();
                    self.skip_type_atom();
                }
                Tok::LBracket if self.peek_kind(1) == Tok::RBracket => {
                    self.bump();
                    self.bump();
                }
                Tok::Lt => {
                    if self.skip_angle_generics().is_err() {
                        return;
                    }
                }
                Tok::Dot => {
                    self.bump();
                    if matches!(self.kind(), Tok::Ident(_)) {
                        self.bump();
                    }
                }
                _ => break,
            }
        }
    }

    fn skip_type_atom(&mut self) {
        match self.kind() {
            Tok::LParen => {
                self.skip_balanced(Tok::LParen, Tok::RParen);
                if self.at(&Tok::Arrow) {
                    self.bump();
                    self.skip_type();
                }
            }
            Tok::LBrace => {
                self.skip_balanced(Tok::LBrace, Tok::RBrace);
            }
            Tok::LBracket => {
                self.skip_balanced(Tok::LBracket, Tok::RBracket);
            }
            Tok::Ident(s) => {
                self.bump();
                if s == "typeof"
                    || s == "keyof"
                    || s == "readonly"
                    || s == "infer"
                    || s == "unique"
                {
                    if matches!(self.kind(), Tok::Ident(_)) {
                        self.skip_type_atom();
                    } else {
                        self.skip_type();
                    }
                } else if s == "new" && self.at(&Tok::LParen) {
                    self.skip_type_atom();
                }
            }
            Tok::Str(_) | Tok::Num(_) | Tok::True | Tok::False | Tok::Null | Tok::Undefined => {
                self.bump();
            }
            Tok::Minus => {
                self.bump();
                if matches!(self.kind(), Tok::Num(_)) {
                    self.bump();
                }
            }
            _ => {}
        }
    }

    fn parse_interface(&mut self) -> Result<JsStmt, String> {
        self.bump();
        if !matches!(self.kind(), Tok::Ident(_)) {
            return self.fail("expected interface name");
        }
        self.bump();
        if self.at(&Tok::Lt) {
            self.skip_angle_generics()?;
        }
        while !self.at(&Tok::LBrace) {
            if self.at(&Tok::Eof) {
                return self.fail("unexpected end of file in interface");
            }
            self.bump();
        }
        self.skip_balanced(Tok::LBrace, Tok::RBrace);
        Ok(JsStmt::Empty)
    }

    fn parse_type_alias(&mut self) -> Result<JsStmt, String> {
        self.bump();
        self.bump();
        if self.at(&Tok::Lt) {
            self.skip_angle_generics()?;
        }
        self.expect(&Tok::Eq, "'=' in type alias")?;
        let start_line = self.line();
        let mut depth: i32 = 0;
        let mut prev_kind = Tok::Eq;
        let mut prev_line = start_line;
        loop {
            if self.at(&Tok::Eof) {
                return Ok(JsStmt::Empty);
            }
            let k = self.kind();
            if depth == 0 {
                if k == Tok::Semi {
                    self.bump();
                    return Ok(JsStmt::Empty);
                }
                let new_line = self.line() > prev_line;
                let prev_continues = matches!(
                    &prev_kind,
                    Tok::Pipe
                        | Tok::Amp
                        | Tok::Eq
                        | Tok::Arrow
                        | Tok::Colon
                        | Tok::Lt
                        | Tok::Comma
                        | Tok::LParen
                        | Tok::LBracket
                        | Tok::LBrace
                        | Tok::Question
                        | Tok::Dot
                );
                let cur_continues = matches!(&k, Tok::Pipe | Tok::Amp);
                if new_line && !prev_continues && !cur_continues {
                    return Ok(JsStmt::Empty);
                }
            }
            match &k {
                Tok::LParen | Tok::LBracket | Tok::LBrace => depth += 1,
                Tok::RParen | Tok::RBracket | Tok::RBrace => {
                    if depth > 0 {
                        depth -= 1;
                    }
                }
                _ => {}
            }
            prev_line = self.line();
            prev_kind = k;
            self.bump();
        }
    }

    fn parse_enum(&mut self) -> Result<JsStmt, String> {
        let (line, col) = (self.line(), self.col());
        self.bump();
        let name = self.expect_ident()?;
        self.expect(&Tok::LBrace, "'{' after enum name")?;
        let mut entries: Vec<ObjItem> = Vec::new();
        let mut next_num: f64 = 0.0;
        while !self.at(&Tok::RBrace) {
            if self.at(&Tok::Eof) {
                return self.fail("unexpected end of file in enum");
            }
            let mname = match self.kind() {
                Tok::Ident(s) => {
                    self.bump();
                    s
                }
                Tok::Str(s) => {
                    self.bump();
                    s
                }
                _ => return self.fail("expected enum member name"),
            };
            let value = if self.eat(&Tok::Eq) {
                match self.kind() {
                    Tok::Str(s) => {
                        self.bump();
                        JsExpr::Str(s)
                    }
                    Tok::Num(n) => {
                        self.bump();
                        next_num = n + 1.0;
                        JsExpr::Num(n)
                    }
                    Tok::Minus => {
                        self.bump();
                        match self.kind() {
                            Tok::Num(n) => {
                                self.bump();
                                next_num = -n + 1.0;
                                JsExpr::Num(-n)
                            }
                            _ => {
                                return self
                                    .fail("only string and number enum values are supported")
                            }
                        }
                    }
                    _ => return self.fail("only string and number enum values are supported"),
                }
            } else {
                let v = JsExpr::Num(next_num);
                next_num += 1.0;
                v
            };
            entries.push(ObjItem::Prop(mname, value));
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(&Tok::RBrace, "'}' after enum")?;
        self.eat(&Tok::Semi);
        Ok(JsStmt::VarDecl {
            name,
            init: Some(JsExpr::Object(entries)),
            line,
            col,
        })
    }

    fn skip_declaration(&mut self) {
        loop {
            if self.at(&Tok::Eof) {
                return;
            }
            match self.kind() {
                Tok::LBrace => {
                    self.skip_balanced(Tok::LBrace, Tok::RBrace);
                    self.eat(&Tok::Semi);
                    return;
                }
                Tok::Semi => {
                    self.bump();
                    return;
                }
                Tok::LParen => self.skip_balanced(Tok::LParen, Tok::RParen),
                Tok::LBracket => self.skip_balanced(Tok::LBracket, Tok::RBracket),
                _ => {
                    self.bump();
                }
            }
        }
    }

    fn parse_switch(&mut self) -> Result<JsStmt, String> {
        self.bump();
        self.expect(&Tok::LParen, "'(' after switch")?;
        let disc = self.parse_expr()?;
        self.expect(&Tok::RParen, "')' after switch expression")?;
        self.expect(&Tok::LBrace, "'{' after switch")?;
        let mut cases: Vec<JsCase> = Vec::new();
        while !self.at(&Tok::RBrace) {
            if self.at(&Tok::Eof) {
                return self.fail("unexpected end of file in switch");
            }
            let mut test: Option<JsExpr> = None;
            let mut is_case = false;
            let mut is_default = false;
            if let Tok::Ident(ref s) = self.kind() {
                if s == "case" {
                    is_case = true;
                } else if s == "default" {
                    is_default = true;
                }
            }
            if is_case {
                self.bump();
                test = Some(self.parse_expr()?);
                self.expect(&Tok::Colon, "':' after case value")?;
            } else if is_default {
                self.bump();
                self.expect(&Tok::Colon, "':' after default")?;
            } else {
                return self.fail("expected 'case' or 'default' in switch");
            }
            let mut body: Vec<JsStmt> = Vec::new();
            while !self.at(&Tok::RBrace) {
                let mut boundary = false;
                if let Tok::Ident(ref s) = self.kind() {
                    if s == "case" || s == "default" {
                        boundary = true;
                    }
                }
                if boundary {
                    break;
                }
                if self.at(&Tok::Eof) {
                    return self.fail("unexpected end of file in switch");
                }
                body.push(self.parse_stmt()?);
            }
            cases.push(JsCase { test, body });
        }
        self.expect(&Tok::RBrace, "'}'")?;
        Ok(JsStmt::Switch { disc, cases })
    }

    fn parse_throw(&mut self) -> Result<JsStmt, String> {
        self.bump();
        let e = self.parse_expr()?;
        self.eat(&Tok::Semi);
        Ok(JsStmt::Throw(e))
    }

    fn parse_try(&mut self) -> Result<JsStmt, String> {
        self.bump();
        let body = self.parse_block()?;
        let mut catch_name: Option<String> = None;
        let mut catch_body: Vec<JsStmt> = Vec::new();
        let mut finally_body: Vec<JsStmt> = Vec::new();
        let mut has_catch = false;
        if let Tok::Ident(ref s) = self.kind() {
            if s == "catch" {
                has_catch = true;
                self.bump();
                if self.eat(&Tok::LParen) {
                    catch_name = Some(self.expect_ident()?);
                    if self.ts {
                        self.skip_type_annotation();
                    }
                    self.expect(&Tok::RParen, "')' after catch parameter")?;
                }
                catch_body = self.parse_block()?;
            }
        }
        if let Tok::Ident(ref s) = self.kind() {
            if s == "finally" {
                self.bump();
                finally_body = self.parse_block()?;
            }
        }
        if !has_catch && finally_body.is_empty() {
            return self.fail("try needs a catch or finally block");
        }
        Ok(JsStmt::Try {
            body,
            catch_name,
            catch_body,
            finally_body,
        })
    }

    fn parse_do(&mut self) -> Result<JsStmt, String> {
        self.bump();
        let body = stmt_to_body(self.parse_stmt()?);
        if let Tok::Ident(ref s) = self.kind() {
            if s == "while" {
                self.bump();
            } else {
                return self.fail("expected 'while' after do body");
            }
        } else {
            return self.fail("expected 'while' after do body");
        }
        self.expect(&Tok::LParen, "'(' after do..while")?;
        let cond = self.parse_expr()?;
        self.expect(&Tok::RParen, "')' after do..while condition")?;
        self.eat(&Tok::Semi);
        Ok(JsStmt::DoWhile { body, cond })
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
        let is_var_in = is_var_kw
            && matches!(self.peek_kind(1), Tok::Ident(_))
            && self.peek_kind(2) == Tok::KwIn;
        let is_plain_in =
            matches!(self.kind(), Tok::Ident(_)) && self.peek_kind(1) == Tok::KwIn;
        if is_var_in || is_plain_in {
            if is_var_kw {
                self.bump();
            }
            let name = self.expect_ident()?;
            if self.ts {
                self.eat(&Tok::Question);
                self.skip_type_annotation();
            }
            self.bump();
            let obj = self.parse_expr()?;
            self.expect(&Tok::RParen, "')' after for..in")?;
            let body = stmt_to_body(self.parse_stmt()?);
            return Ok(JsStmt::ForIn { name, obj, body });
        }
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
            if self.ts {
                self.eat(&Tok::Question);
                self.skip_type_annotation();
            }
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
        let left = self.parse_conditional()?;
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

    fn parse_conditional(&mut self) -> Result<JsExpr, String> {
        let cond = self.parse_or()?;
        if self.eat(&Tok::Question) {
            let then_e = self.parse_assignment()?;
            self.expect(&Tok::Colon, "':' in conditional expression")?;
            let else_e = self.parse_assignment()?;
            return Ok(JsExpr::Cond {
                cond: Box::new(cond),
                then_e: Box::new(then_e),
                else_e: Box::new(else_e),
            });
        }
        Ok(cond)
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
        let mut left = self.parse_bitor()?;
        while self.at(&Tok::AndAnd) {
            self.bump();
            let right = self.parse_bitor()?;
            left = JsExpr::Logical {
                op: LogOp::And,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_bitor(&mut self) -> Result<JsExpr, String> {
        let mut left = self.parse_bitxor()?;
        while self.at(&Tok::Pipe) {
            self.bump();
            let right = self.parse_bitxor()?;
            left = JsExpr::Binary {
                op: BinOp::BitOr,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_bitxor(&mut self) -> Result<JsExpr, String> {
        let mut left = self.parse_bitand()?;
        while self.at(&Tok::Caret) {
            self.bump();
            let right = self.parse_bitand()?;
            left = JsExpr::Binary {
                op: BinOp::BitXor,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_bitand(&mut self) -> Result<JsExpr, String> {
        let mut left = self.parse_equality()?;
        while self.at(&Tok::Amp) {
            self.bump();
            let right = self.parse_equality()?;
            left = JsExpr::Binary {
                op: BinOp::BitAnd,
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
        let mut left = self.parse_shift()?;
        loop {
            let op = match self.kind() {
                Tok::Ident(ref s) if s == "instanceof" => BinOp::InstanceOf,
                Tok::Lt => BinOp::Lt,
                Tok::Le => BinOp::Le,
                Tok::Gt => BinOp::Gt,
                Tok::Ge => BinOp::Ge,
                _ => break,
            };
            self.bump();
            let right = self.parse_shift()?;
            left = JsExpr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_shift(&mut self) -> Result<JsExpr, String> {
        let mut left = self.parse_additive()?;
        loop {
            let op = if self.at(&Tok::Lt)
                && self.peek_kind(1) == Tok::Lt
                && self.tok_adjacent(self.pos, self.pos + 1)
            {
                self.bump();
                self.bump();
                BinOp::Shl
            } else if self.at(&Tok::Gt)
                && self.peek_kind(1) == Tok::Gt
                && self.tok_adjacent(self.pos, self.pos + 1)
            {
                if self.peek_kind(2) == Tok::Gt && self.tok_adjacent(self.pos + 1, self.pos + 2) {
                    self.bump();
                    self.bump();
                    self.bump();
                    BinOp::UShr
                } else {
                    self.bump();
                    self.bump();
                    BinOp::Shr
                }
            } else {
                break;
            };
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
        if self.at(&Tok::Tilde) {
            self.bump();
            let e = self.parse_unary()?;
            return Ok(JsExpr::Unary {
                op: UnOp::BitNot,
                expr: Box::new(e),
            });
        }
        if let Tok::Ident(ref s) = self.kind() {
            if s == "typeof" {
                self.bump();
                let e = self.parse_unary()?;
                return Ok(JsExpr::Unary {
                    op: UnOp::TypeOf,
                    expr: Box::new(e),
                });
            }
            if s == "delete" {
                self.bump();
                let e = self.parse_unary()?;
                return Ok(JsExpr::Delete(Box::new(e)));
            }
        }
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

    fn parse_arg(&mut self) -> Result<JsExpr, String> {
        if self.eat(&Tok::Ellipsis) {
            let e = self.parse_assignment()?;
            return Ok(JsExpr::Spread(Box::new(e)));
        }
        self.parse_assignment()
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
                    args.push(self.parse_arg()?);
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
            } else if self.ts && self.at(&Tok::Bang) {
                self.bump();
            } else if self.ts && matches!(self.kind(), Tok::Ident(ref s) if s == "as") {
                self.bump();
                self.skip_type();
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
                        if i + 1 >= self.tokens.len() {
                            return false;
                        }
                        let next = &self.tokens[i + 1].kind;
                        if *next == Tok::Arrow {
                            return true;
                        }
                        if self.ts && *next == Tok::Colon {
                            let mut j = i + 2;
                            let mut bdepth: i64 = 0;
                            let mut adepth: i64 = 0;
                            while j < self.tokens.len() {
                                match self.tokens[j].kind {
                                    Tok::LParen | Tok::LBracket | Tok::LBrace => bdepth += 1,
                                    Tok::RParen | Tok::RBracket | Tok::RBrace => bdepth -= 1,
                                    Tok::Lt => adepth += 1,
                                    Tok::Gt => {
                                        if adepth > 0 {
                                            adepth -= 1;
                                        }
                                    }
                                    Tok::Arrow if bdepth == 0 && adepth == 0 => return true,
                                    Tok::Semi | Tok::Eof if bdepth <= 0 && adepth <= 0 => {
                                        return false
                                    }
                                    _ => {}
                                }
                                j += 1;
                            }
                            return false;
                        }
                        return false;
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

    fn arrow_with_preamble(
        &self,
        params: Vec<String>,
        rest: Option<String>,
        pre: Vec<JsStmt>,
        body: ArrowBody,
    ) -> JsExpr {
        let new_body = if pre.is_empty() {
            body
        } else {
            match body {
                ArrowBody::Expr(x) => {
                    let mut b = pre;
                    b.push(JsStmt::Return(Some(*x)));
                    ArrowBody::Block(b)
                }
                ArrowBody::Block(mut b) => {
                    let mut nb = pre;
                    nb.append(&mut b);
                    ArrowBody::Block(nb)
                }
            }
        };
        JsExpr::Arrow {
            params,
            rest,
            body: new_body,
        }
    }

    fn parse_primary(&mut self) -> Result<JsExpr, String> {
        if self.at(&Tok::KwFunction) {
            self.bump();
            let name = if matches!(self.kind(), Tok::Ident(_)) {
                Some(self.expect_ident()?)
            } else {
                None
            };
            if self.ts && self.at(&Tok::Lt) {
                self.skip_angle_generics()?;
            }
            self.expect(&Tok::LParen, "'('")?;
            let (params, rest, pre) = self.parse_params()?;
            if self.ts {
                self.skip_type_annotation();
            }
            let mut body = pre;
            body.extend(self.parse_block()?);
            return Ok(JsExpr::Func {
                name,
                params,
                rest,
                body,
            });
        }
        if self.ts && self.at(&Tok::Lt) {
            let save = self.pos;
            if self.skip_angle_generics().is_ok()
                && self.at(&Tok::LParen)
                && self.looks_like_arrow()
            {
                self.bump();
                let (params, rest, pre) = self.parse_params()?;
                self.skip_type_annotation();
                self.expect(&Tok::Arrow, "'=>'")?;
                let body = self.parse_arrow_body()?;
                return Ok(self.arrow_with_preamble(params, rest, pre, body));
            }
            self.pos = save;
            return self.fail("unexpected '<' in expression");
        }
        if let Tok::Ident(ref nm) = self.kind() {
            if nm == "new" {
                let (line, col) = (self.line(), self.col());
                self.bump();
                let cname = self.expect_ident()?;
                self.expect(&Tok::LParen, "'(' after new class name")?;
                let mut args = Vec::new();
                while !self.at(&Tok::RParen) {
                    args.push(self.parse_arg()?);
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.expect(&Tok::RParen, "')' after arguments")?;
                return Ok(JsExpr::New {
                    callee: Box::new(JsExpr::Ident(cname)),
                    args,
                    line,
                    col,
                });
            }
        }
        if let Tok::Ident(name) = self.kind() {
            if self.peek_kind(1) == Tok::Arrow {
                self.bump();
                self.bump();
                let body = self.parse_arrow_body()?;
                return Ok(JsExpr::Arrow {
                    params: vec![name],
                    rest: None,
                    body,
                });
            }
        }
        if self.at(&Tok::LParen) && self.looks_like_arrow() {
            self.bump();
            let (params, rest, pre) = self.parse_params()?;
            if self.ts {
                self.skip_type_annotation();
            }
            self.expect(&Tok::Arrow, "'=>'")?;
            let body = self.parse_arrow_body()?;
            return Ok(self.arrow_with_preamble(params, rest, pre, body));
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
                if s == "new" {
                    return self.fail_at(tok.line, tok.col, "'new' needs a class name and ()");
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
                    if self.at(&Tok::Comma) {
                        self.bump();
                        items.push(JsExpr::Undef);
                        continue;
                    }
                    items.push(self.parse_arg()?);
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.expect(&Tok::RBracket, "']'")?;
                Ok(JsExpr::Array(items))
            }
            Tok::LBrace => {
                let mut entries: Vec<ObjItem> = Vec::new();
                while !self.at(&Tok::RBrace) {
                    if self.eat(&Tok::Ellipsis) {
                        let e = self.parse_assignment()?;
                        entries.push(ObjItem::Spread(e));
                        if !self.eat(&Tok::Comma) {
                            break;
                        }
                        continue;
                    }
                    if let Tok::Ident(ref s) = self.kind() {
                        if (s == "get" || s == "set")
                            && matches!(self.peek_kind(1), Tok::Ident(_) | Tok::Str(_))
                            && self.peek_kind(2) == Tok::LParen
                        {
                            let acc = s.clone();
                            self.bump();
                            let pname = match self.kind() {
                                Tok::Ident(s) => {
                                    self.bump();
                                    s
                                }
                                Tok::Str(s) => {
                                    self.bump();
                                    s
                                }
                                _ => return self.fail("expected property name"),
                            };
                            self.expect(&Tok::LParen, "'('")?;
                            let (params, rest, pre) = self.parse_params()?;
                            if self.ts {
                                self.skip_type_annotation();
                            }
                            let mut body = pre;
                            body.extend(self.parse_block()?);
                            let keyname = if acc == "get" {
                                format!("__qget_{}", pname)
                            } else {
                                format!("__qset_{}", pname)
                            };
                            entries.push(ObjItem::Prop(
                                keyname,
                                JsExpr::Func {
                                    name: None,
                                    params,
                                    rest,
                                    body,
                                },
                            ));
                            if !self.eat(&Tok::Comma) {
                                break;
                            }
                            continue;
                        }
                    }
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
                    let val = if self.eat(&Tok::Colon) {
                        self.parse_assignment()?
                    } else {
                        JsExpr::Ident(key.clone())
                    };
                    entries.push(ObjItem::Prop(key, val));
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
                    let mut sub = Parser {
                        tokens: toks,
                        pos: 0,
                        desugar_n: 0,
                        ts: self.ts,
                    };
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
