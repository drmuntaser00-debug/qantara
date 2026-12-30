//! Recursive-descent parser for the Go subset (v0.29.0).

use crate::go::ast::*;
use crate::go::lexer::{tokenize, Tok, Token};

pub fn parse(src: &str) -> Result<Program, String> {
    let toks = tokenize(src)?;
    let mut p = Parser {
        toks,
        pos: 0,
        no_struct: false,
        aliases: Vec::new(),
    };
    p.parse_program()
}

pub(crate) struct Parser {
    pub(crate) toks: Vec<Token>,
    pub(crate) pos: usize,
    pub(crate) no_struct: bool,
    pub(crate) aliases: Vec<(String, Type)>,
}

impl Parser {
    pub(crate) fn peek(&self) -> &Tok {
        match self.toks.get(self.pos) {
            Some(t) => &t.tok,
            None => &Tok::Eof,
        }
    }
    pub(crate) fn line(&self) -> usize {
        self.toks.get(self.pos).map(|t| t.line).unwrap_or(0)
    }
    pub(crate) fn col(&self) -> usize {
        self.toks.get(self.pos).map(|t| t.col).unwrap_or(0)
    }
    pub(crate) fn bump(&mut self) -> Token {
        let t = match self.toks.get(self.pos) {
            Some(t) => t.clone(),
            None => Token {
                tok: Tok::Eof,
                line: 0,
                col: 0,
            },
        };
        if self.pos < self.toks.len() {
            self.pos += 1;
        }
        t
    }
    pub(crate) fn is_eof(&self) -> bool {
        matches!(self.peek(), Tok::Eof)
    }
    pub(crate) fn is_punct(&self, s: &str) -> bool {
        match self.peek() {
            Tok::Punct(p) => p == s,
            _ => false,
        }
    }
    pub(crate) fn is_ident(&self, s: &str) -> bool {
        match self.peek() {
            Tok::Ident(n) => n == s,
            _ => false,
        }
    }
    pub(crate) fn eat_punct(&mut self, s: &str) -> bool {
        if self.is_punct(s) {
            self.bump();
            true
        } else {
            false
        }
    }
    pub(crate) fn eat_ident(&mut self, s: &str) -> bool {
        if self.is_ident(s) {
            self.bump();
            true
        } else {
            false
        }
    }
    pub(crate) fn expect_punct(&mut self, s: &str) -> Result<(), String> {
        if self.is_punct(s) {
            self.bump();
            Ok(())
        } else {
            Err(self.err(&format!("expected '{}'", s)))
        }
    }
    pub(crate) fn expect_ident(&mut self) -> Result<String, String> {
        match self.peek().clone() {
            Tok::Ident(n) => {
                self.bump();
                Ok(n)
            }
            _ => Err(self.err("expected an identifier")),
        }
    }
    pub(crate) fn err(&self, msg: &str) -> String {
        self.err_at(self.line(), self.col(), msg)
    }
    pub(crate) fn err_at(&self, line: usize, col: usize, msg: &str) -> String {
        format!("line {}:{}: {}", line, col, msg)
    }
    pub(crate) fn skip_semis(&mut self) {
        while self.is_punct(";") {
            self.bump();
        }
    }

    pub(crate) fn parse_program(&mut self) -> Result<Program, String> {
        let mut prog = Program {
            imports: Vec::new(),
            structs: Vec::new(),
            aliases: Vec::new(),
            consts: Vec::new(),
            funcs: Vec::new(),
        };
        self.skip_semis();
        if !self.is_ident("package") {
            return Err(self.err("expected `package main` at the start of the file"));
        }
        self.bump();
        let (line, col) = (self.line(), self.col());
        let pkg = self.expect_ident()?;
        if pkg != "main" {
            return Err(self.err_at(
                line,
                col,
                &format!("unsupported package '{}': only `package main` is supported", pkg),
            ));
        }
        self.skip_semis();
        while !self.is_eof() {
            self.skip_semis();
            if self.is_eof() {
                break;
            }
            if self.is_ident("import") {
                self.parse_import(&mut prog)?;
            } else if self.is_ident("func") {
                let f = self.parse_func()?;
                prog.funcs.push(f);
            } else if self.is_ident("type") {
                self.parse_type_decl(&mut prog)?;
            } else if self.is_ident("const") {
                self.parse_top_const(&mut prog)?;
            } else if self.is_ident("var") {
                return Err(self.err("package-level var is not supported; declare variables inside a function"));
            } else {
                return Err(self.err("unexpected token at top level (only package, import, func, type and const are supported)"));
            }
            self.skip_semis();
        }
        Ok(prog)
    }

    pub(crate) fn read_import_name(&mut self) -> Result<String, String> {
        let (line, col) = (self.line(), self.col());
        match self.bump().tok {
            Tok::Str(s) => {
                if s == "fmt"
                    || s == "strings"
                    || s == "strconv"
                    || s == "math"
                    || s == "sort"
                    || s == "slices"
                    || s == "os"
                    || s == "errors"
                {
                    Ok(s)
                } else {
                    Err(self.err_at(
                        line,
                        col,
                        &format!(
                            "unsupported import \"{}\": only fmt, strings, strconv, math, sort, slices, os and errors are supported",
                            s
                        ),
                    ))
                }
            }
            _ => Err(self.err_at(line, col, "expected an import path string")),
        }
    }

    pub(crate) fn parse_import(&mut self, prog: &mut Program) -> Result<(), String> {
        self.bump();
        if self.eat_punct("(") {
            loop {
                self.skip_semis();
                if self.eat_punct(")") {
                    break;
                }
                if self.is_eof() {
                    return Err(self.err("unclosed import block"));
                }
                let name = self.read_import_name()?;
                prog.imports.push(name);
            }
        } else {
            let name = self.read_import_name()?;
            prog.imports.push(name);
        }
        Ok(())
    }

    pub(crate) fn parse_type_decl(&mut self, prog: &mut Program) -> Result<(), String> {
        self.bump();
        let grouped = self.eat_punct("(");
        loop {
            self.skip_semis();
            if grouped && self.eat_punct(")") {
                break;
            }
            if !grouped && self.is_punct(";") {
                break;
            }
            if self.is_eof() {
                if grouped {
                    return Err(self.err("unclosed type block"));
                }
                break;
            }
            let name = self.expect_ident()?;
            if self.is_ident("struct") {
                self.bump();
                self.expect_punct("{")?;
                let mut fields: Vec<(String, Type)> = Vec::new();
                loop {
                    self.skip_semis();
                    if self.eat_punct("}") {
                        break;
                    }
                    if self.is_eof() {
                        return Err(self.err("unclosed struct declaration"));
                    }
                    let mut names: Vec<String> = Vec::new();
                    loop {
                        let n = self.expect_ident()?;
                        names.push(n);
                        if self.eat_punct(",") {
                            continue;
                        }
                        break;
                    }
                    if self.is_punct(";") || self.is_punct("}") {
                        return Err(self.err("embedded struct fields are not supported"));
                    }
                    let ty = self.parse_type()?;
                    if let Tok::Str(_) = self.peek().clone() {
                        self.bump();
                    }
                    for n in names {
                        fields.push((n, ty.clone()));
                    }
                    self.eat_punct(";");
                }
                prog.structs.push(StructDecl { name, fields });
            } else {
                let ty = self.parse_type()?;
                self.aliases.push((name.clone(), ty.clone()));
                prog.aliases.push((name, ty));
            }
            self.skip_semis();
            if !grouped {
                break;
            }
        }
        Ok(())
    }

    pub(crate) fn parse_top_const(&mut self, prog: &mut Program) -> Result<(), String> {
        self.bump();
        let grouped = self.eat_punct("(");
        loop {
            self.skip_semis();
            if grouped && self.eat_punct(")") {
                break;
            }
            if !grouped && self.is_punct(";") {
                break;
            }
            if self.is_eof() {
                if grouped {
                    return Err(self.err("unclosed const block"));
                }
                break;
            }
            let (line, col) = (self.line(), self.col());
            let name = self.expect_ident()?;
            let mut ty: Option<Type> = None;
            if !self.is_punct("=") {
                ty = Some(self.parse_type()?);
            }
            if !self.eat_punct("=") {
                return Err(self.err_at(line, col, "const declaration needs '= value'"));
            }
            let value = self.parse_expr()?;
            prog.consts.push(ConstDecl { name, ty, value });
            self.skip_semis();
            if !grouped {
                break;
            }
        }
        Ok(())
    }

    pub(crate) fn parse_type(&mut self) -> Result<Type, String> {
        let (line, col) = (self.line(), self.col());
        if self.eat_punct("*") {
            let t = self.parse_type()?;
            return Ok(Type::Ptr(Box::new(t)));
        }
        if self.eat_punct("[") {
            if self.eat_punct("]") {
                let t = self.parse_type()?;
                return Ok(Type::Slice(Box::new(t)));
            }
            let n = match self.bump().tok {
                Tok::Int(v) if v >= 0 => v as usize,
                _ => return Err(self.err_at(line, col, "expected an array length")),
            };
            self.expect_punct("]")?;
            let t = self.parse_type()?;
            return Ok(Type::Array(Box::new(t), n));
        }
        if self.is_ident("map") {
            self.bump();
            self.expect_punct("[")?;
            let k = self.parse_type()?;
            self.expect_punct("]")?;
            let v = self.parse_type()?;
            return Ok(Type::Map(Box::new(k), Box::new(v)));
        }
        if self.is_ident("interface") {
            return Err(self.err_at(
                line,
                col,
                "interface types are not supported in the Go subset",
            ));
        }
        if self.is_ident("chan") {
            return Err(self.err_at(
                line,
                col,
                "channel types are not supported in the Go subset",
            ));
        }
        if self.is_ident("func") || self.is_ident("struct") {
            return Err(self.err_at(line, col, "unsupported type in this Go subset"));
        }
        match self.peek().clone() {
            Tok::Ident(name) => {
                self.bump();
                match name.as_str() {
                    "int" | "int64" | "int32" | "int16" | "int8" | "uint" | "uint64" | "uint32"
                    | "uint16" | "uint8" | "uintptr" | "byte" => Ok(Type::Int),
                    "float64" | "float32" => Ok(Type::Float),
                    "string" => Ok(Type::Str),
                    "bool" => Ok(Type::Bool),
                    "rune" => Ok(Type::Rune),
                    "error" => Ok(Type::Error),
                    "any" => Err(self.err_at(line, col, "type 'any' is not supported")),
                    _ => {
                        let mut found: Option<Type> = None;
                        for (n, t) in &self.aliases {
                            if *n == name {
                                found = Some(t.clone());
                            }
                        }
                        match found {
                            Some(t) => Ok(t),
                            None => Ok(Type::Struct(name)),
                        }
                    }
                }
            }
            _ => Err(self.err_at(line, col, "expected a type")),
        }
    }

    pub(crate) fn parse_param_list(&mut self) -> Result<Vec<Param>, String> {
        // Current token is the one after '('.
        let mut segs: Vec<(String, Option<Type>, usize, usize)> = Vec::new();
        if self.eat_punct(")") {
            return Ok(Vec::new());
        }
        loop {
            if self.is_punct(")") {
                break;
            }
            let (line, col) = (self.line(), self.col());
            let name = self.expect_ident()?;
            let ty = if self.is_punct(",") || self.is_punct(")") {
                None
            } else {
                Some(self.parse_type()?)
            };
            segs.push((name, ty, line, col));
            if self.eat_punct(",") {
                continue;
            }
            break;
        }
        self.expect_punct(")")?;
        let mut out: Vec<Param> = Vec::new();
        let mut last: Option<Type> = None;
        let mut built: Vec<Option<Param>> = Vec::new();
        for _ in 0..segs.len() {
            built.push(None);
        }
        for idx in (0..segs.len()).rev() {
            let (name, ty_opt, line, col) = segs[idx].clone();
            match ty_opt {
                Some(t) => {
                    last = Some(t.clone());
                    built[idx] = Some(Param { name, ty: t });
                }
                None => match &last {
                    Some(t) => built[idx] = Some(Param { name, ty: t.clone() }),
                    None => {
                        return Err(self.err_at(
                            line,
                            col,
                            &format!("missing type for parameter '{}'", name),
                        ))
                    }
                },
            }
        }
        for b in built {
            if let Some(p) = b {
                out.push(p);
            }
        }
        Ok(out)
    }

    pub(crate) fn parse_func(&mut self) -> Result<FuncDecl, String> {
        let (line, col) = (self.line(), self.col());
        self.bump();
        let mut receiver: Option<(String, Type)> = None;
        if self.eat_punct("(") {
            let rname = self.expect_ident()?;
            let rty = self.parse_type()?;
            self.expect_punct(")")?;
            receiver = Some((rname, rty));
        }
        let name = self.expect_ident()?;
        self.expect_punct("(")?;
        let params = self.parse_param_list()?;
        let mut rets: Vec<Type> = Vec::new();
        if self.is_punct("(") {
            self.bump();
            loop {
                if self.eat_punct(")") {
                    break;
                }
                rets.push(self.parse_type()?);
                if !self.eat_punct(",") {
                    self.expect_punct(")")?;
                    break;
                }
            }
        } else if !self.is_punct("{") {
            rets.push(self.parse_type()?);
        }
        if !self.is_punct("{") {
            return Err(self.err("expected a function body (declaration-only functions are not supported)"));
        }
        let body = self.parse_block(line, col)?;
        Ok(FuncDecl {
            name,
            receiver,
            params,
            rets,
            body,
            line,
            col,
        })
    }

    pub(crate) fn parse_block(&mut self, open_line: usize, open_col: usize) -> Result<Vec<Stmt>, String> {
        self.expect_punct("{")?;
        let mut stmts: Vec<Stmt> = Vec::new();
        loop {
            self.skip_semis();
            if self.is_punct("}") {
                self.bump();
                break;
            }
            if self.is_eof() {
                return Err(self.err_at(open_line, open_col, "unclosed block: expected '}'"));
            }
            let st = self.parse_stmt()?;
            stmts.push(st);
            if self.is_punct(";") {
                self.bump();
                continue;
            }
            if self.is_punct("}") {
                continue;
            }
            if self.is_eof() {
                continue;
            }
            return Err(self.err("expected ';' or '}' after statement"));
        }
        Ok(stmts)
    }

    pub(crate) fn parse_stmt(&mut self) -> Result<Stmt, String> {
        let (line, col) = (self.line(), self.col());
        if let Tok::Ident(word) = self.peek().clone() {
            match word.as_str() {
                "var" => return self.parse_var_stmt(false),
                "const" => return self.parse_var_stmt(true),
                "if" => return self.parse_if(),
                "for" => return self.parse_for(),
                "switch" => return self.parse_switch(),
                "return" => {
                    self.bump();
                    if self.is_punct(";") || self.is_punct("}") {
                        return Ok(Stmt {
                            kind: StmtKind::Return(Vec::new()),
                            line,
                            col,
                        });
                    }
                    let vals = self.parse_expr_list()?;
                    return Ok(Stmt {
                        kind: StmtKind::Return(vals),
                        line,
                        col,
                    });
                }
                "defer" => {
                    self.bump();
                    let e = self.parse_expr()?;
                    match &e.kind {
                        ExprKind::Call(_, _) | ExprKind::MethodCall(_, _, _) => {}
                        _ => {
                            return Err(self.err_at(line, col, "defer needs a function call"));
                        }
                    }
                    return Ok(Stmt {
                        kind: StmtKind::Defer(e),
                        line,
                        col,
                    });
                }
                "break" => {
                    self.bump();
                    return Ok(Stmt {
                        kind: StmtKind::Break,
                        line,
                        col,
                    });
                }
                "continue" => {
                    self.bump();
                    return Ok(Stmt {
                        kind: StmtKind::Continue,
                        line,
                        col,
                    });
                }
                "go" | "goto" | "fallthrough" | "select" => {
                    return Err(self.err_at(
                        line,
                        col,
                        &format!("'{}' is not supported in the Go subset", word),
                    ))
                }
                "type" => {
                    return Err(self.err("type declarations are only supported at package level"))
                }
                _ => {}
            }
        }
        if self.is_punct("{") {
            let body = self.parse_block(line, col)?;
            return Ok(Stmt {
                kind: StmtKind::Block(body),
                line,
                col,
            });
        }
        self.parse_simple_stmt()
    }

    pub(crate) fn parse_var_stmt(&mut self, is_const: bool) -> Result<Stmt, String> {
        let (line, col) = (self.line(), self.col());
        self.bump();
        if self.is_punct("(") {
            return Err(self.err("grouped var/const declarations are only supported at package level"));
        }
        let mut names = vec![self.expect_ident()?];
        while self.eat_punct(",") {
            names.push(self.expect_ident()?);
        }
        let mut ty: Option<Type> = None;
        if !self.is_punct("=") && !self.is_punct(";") && !self.is_punct("}") {
            ty = Some(self.parse_type()?);
        }
        let mut values: Vec<Expr> = Vec::new();
        if self.eat_punct("=") {
            values = self.parse_expr_list()?;
        }
        if !values.is_empty() && values.len() != names.len() {
            return Err(self.err_at(
                line,
                col,
                "wrong number of values in var declaration",
            ));
        }
        Ok(Stmt {
            kind: StmtKind::VarDecl {
                names,
                ty,
                values,
                is_const,
            },
            line,
            col,
        })
    }

    pub(crate) fn parse_assign_op(&mut self) -> Option<String> {
        match self.peek() {
            Tok::Punct(p) => {
                if p == "=" || p == "+=" || p == "-=" || p == "*=" || p == "/=" || p == "%=" {
                    Some(p.clone())
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    pub(crate) fn parse_expr_list(&mut self) -> Result<Vec<Expr>, String> {
        let mut out = vec![self.parse_expr()?];
        while self.eat_punct(",") {
            out.push(self.parse_expr()?);
        }
        Ok(out)
    }

    pub(crate) fn parse_simple_stmt(&mut self) -> Result<Stmt, String> {
        let (line, col) = (self.line(), self.col());
        let first = self.parse_expr()?;
        if self.is_punct("++") || self.is_punct("--") {
            let inc = self.is_punct("++");
            self.bump();
            return Ok(Stmt {
                kind: StmtKind::IncDec {
                    target: first,
                    inc,
                },
                line,
                col,
            });
        }
        let mut lhs = vec![first];
        while self.is_punct(",") {
            self.bump();
            lhs.push(self.parse_expr()?);
        }
        if self.is_punct(":=") {
            self.bump();
            let mut names: Vec<String> = Vec::new();
            for e in &lhs {
                match &e.kind {
                    ExprKind::Ident(n) => names.push(n.clone()),
                    _ => {
                        return Err(self.err_at(
                            e.line,
                            e.col,
                            "left side of ':=' must be variable names",
                        ))
                    }
                }
            }
            let values = self.parse_expr_list()?;
            return Ok(Stmt {
                kind: StmtKind::ShortDecl { names, values },
                line,
                col,
            });
        }
        if let Some(op) = self.parse_assign_op() {
            self.bump();
            let values = self.parse_expr_list()?;
            return Ok(Stmt {
                kind: StmtKind::Assign {
                    targets: lhs,
                    values,
                    op,
                },
                line,
                col,
            });
        }
        if lhs.len() > 1 {
            return Err(self.err_at(line, col, "unexpected expression list"));
        }
        let mut it = lhs.into_iter();
        let e = match it.next() {
            Some(e) => e,
            None => return Err(self.err_at(line, col, "expected an expression")),
        };
        Ok(Stmt {
            kind: StmtKind::ExprStmt(e),
            line,
            col,
        })
    }

    pub(crate) fn parse_if(&mut self) -> Result<Stmt, String> {
        let (line, col) = (self.line(), self.col());
        self.bump();
        let saved = self.no_struct;
        self.no_struct = true;
        let first = self.parse_simple_stmt()?;
        let mut init: Option<Box<Stmt>> = None;
        let cond: Expr;
        if self.is_punct(";") {
            self.bump();
            init = Some(Box::new(first));
            cond = self.parse_expr()?;
        } else {
            match first.kind {
                StmtKind::ExprStmt(e) => cond = e,
                _ => {
                    self.no_struct = saved;
                    return Err(self.err_at(line, col, "expected a condition in if statement"));
                }
            }
        }
        self.no_struct = saved;
        let then_body = self.parse_block(line, col)?;
        let save_pos = self.pos;
        self.skip_semis();
        if !self.is_ident("else") {
            self.pos = save_pos;
        }
        let mut else_branch: Option<Box<Stmt>> = None;
        if self.is_ident("else") {
            self.bump();
            if self.is_ident("if") {
                let nested = self.parse_if()?;
                else_branch = Some(Box::new(nested));
            } else {
                let (el, ec) = (self.line(), self.col());
                let body = self.parse_block(el, ec)?;
                else_branch = Some(Box::new(Stmt {
                    kind: StmtKind::Block(body),
                    line: el,
                    col: ec,
                }));
            }
        }
        Ok(Stmt {
            kind: StmtKind::If {
                init,
                cond,
                then_body,
                else_branch,
            },
            line,
            col,
        })
    }

    pub(crate) fn range_from_simple(&self, st: Stmt) -> Result<ForSpec, String> {
        let (sline, scol) = (st.line, st.col);
        match st.kind {
            StmtKind::ShortDecl { names, values } => {
                if values.len() == 1 {
                    if let ExprKind::Range(inner) = values[0].kind.clone() {
                        let key = names.get(0).cloned();
                        let value = names.get(1).cloned();
                        return Ok(ForSpec::Range {
                            key,
                            value,
                            expr: *inner,
                        });
                    }
                }
                Err(self.err_at(sline, scol, "invalid for range clause"))
            }
            StmtKind::Assign { targets, values, op } => {
                if op == "=" && values.len() == 1 {
                    if let ExprKind::Range(inner) = values[0].kind.clone() {
                        let mut names: Vec<String> = Vec::new();
                        for t in &targets {
                            match &t.kind {
                                ExprKind::Ident(n) => names.push(n.clone()),
                                _ => {
                                    return Err(self.err_at(
                                        sline,
                                        scol,
                                        "invalid for range clause",
                                    ))
                                }
                            }
                        }
                        let key = names.get(0).cloned();
                        let value = names.get(1).cloned();
                        return Ok(ForSpec::Range {
                            key,
                            value,
                            expr: *inner,
                        });
                    }
                }
                Err(self.err_at(sline, scol, "invalid for range clause"))
            }
            StmtKind::ExprStmt(e) => match e.kind {
                ExprKind::Range(inner) => Ok(ForSpec::Range {
                    key: None,
                    value: None,
                    expr: *inner,
                }),
                _ => Ok(ForSpec::Cond(Some(e))),
            },
            _ => Err(self.err_at(sline, scol, "invalid for clause")),
        }
    }

    pub(crate) fn parse_for(&mut self) -> Result<Stmt, String> {
        let (line, col) = (self.line(), self.col());
        self.bump();
        if self.is_punct("{") {
            let body = self.parse_block(line, col)?;
            return Ok(Stmt {
                kind: StmtKind::For {
                    spec: ForSpec::Cond(None),
                    body,
                },
                line,
                col,
            });
        }
        let saved = self.no_struct;
        self.no_struct = true;
        let first = self.parse_simple_stmt()?;
        let spec: ForSpec;
        if self.is_punct(";") {
            self.bump();
            let init = Some(Box::new(first));
            let cond = if self.is_punct(";") {
                None
            } else {
                Some(self.parse_expr()?)
            };
            self.expect_punct(";")?;
            let post = if self.is_punct("{") {
                None
            } else {
                Some(Box::new(self.parse_simple_stmt()?))
            };
            spec = ForSpec::Three(init, cond, post);
        } else {
            spec = self.range_from_simple(first)?;
        }
        self.no_struct = saved;
        let body = self.parse_block(line, col)?;
        Ok(Stmt {
            kind: StmtKind::For { spec, body },
            line,
            col,
        })
    }

    pub(crate) fn parse_case_body(&mut self, out: &mut Vec<Stmt>) -> Result<(), String> {
        loop {
            self.skip_semis();
            if self.is_punct("}") || self.is_ident("case") || self.is_ident("default") || self.is_eof()
            {
                break;
            }
            let st = self.parse_stmt()?;
            out.push(st);
            if self.is_punct(";") {
                self.bump();
                continue;
            }
            if self.is_punct("}")
                || self.is_ident("case")
                || self.is_ident("default")
                || self.is_eof()
            {
                continue;
            }
            return Err(self.err("expected ';' after statement in case"));
        }
        Ok(())
    }

    pub(crate) fn parse_switch(&mut self) -> Result<Stmt, String> {
        let (line, col) = (self.line(), self.col());
        self.bump();
        let saved = self.no_struct;
        self.no_struct = true;
        let mut init: Option<Box<Stmt>> = None;
        let mut tag: Option<Expr> = None;
        if !self.is_punct("{") {
            let first = self.parse_simple_stmt()?;
            if self.is_punct(";") {
                self.bump();
                init = Some(Box::new(first));
                if !self.is_punct("{") {
                    tag = Some(self.parse_expr()?);
                }
            } else {
                match first.kind {
                    StmtKind::ExprStmt(e) => tag = Some(e),
                    _ => {
                        self.no_struct = saved;
                        return Err(self.err_at(line, col, "invalid switch header"));
                    }
                }
            }
        }
        self.no_struct = saved;
        self.expect_punct("{")?;
        let mut cases: Vec<SwitchCase> = Vec::new();
        let mut default: Option<Vec<Stmt>> = None;
        loop {
            self.skip_semis();
            if self.eat_punct("}") {
                break;
            }
            if self.is_eof() {
                return Err(self.err_at(line, col, "unclosed switch statement"));
            }
            if self.is_ident("case") {
                self.bump();
                let mut exprs = vec![self.parse_expr()?];
                while self.eat_punct(",") {
                    exprs.push(self.parse_expr()?);
                }
                self.expect_punct(":")?;
                let mut body: Vec<Stmt> = Vec::new();
                self.parse_case_body(&mut body)?;
                cases.push(SwitchCase { exprs, body });
            } else if self.is_ident("default") {
                self.bump();
                self.expect_punct(":")?;
                let mut body: Vec<Stmt> = Vec::new();
                self.parse_case_body(&mut body)?;
                default = Some(body);
            } else {
                return Err(self.err("expected 'case' or 'default'"));
            }
        }
        Ok(Stmt {
            kind: StmtKind::Switch {
                init,
                tag,
                cases,
                default,
            },
            line,
            col,
        })
    }

    pub(crate) fn parse_call_args(&mut self) -> Result<Vec<Expr>, String> {
        self.expect_punct("(")?;
        let saved = self.no_struct;
        self.no_struct = false;
        let mut args: Vec<Expr> = Vec::new();
        if self.eat_punct(")") {
            self.no_struct = saved;
            return Ok(args);
        }
        loop {
            if self.is_punct(")") {
                break;
            }
            let mut e = self.parse_expr()?;
            if self.is_punct("...") {
                let (line, col) = (e.line, e.col);
                self.bump();
                e = Expr {
                    kind: ExprKind::Spread(Box::new(e)),
                    line,
                    col,
                };
            }
            args.push(e);
            if self.eat_punct(",") {
                continue;
            }
            break;
        }
        self.expect_punct(")")?;
        self.no_struct = saved;
        Ok(args)
    }
}
