//! Expression, statement-literal and postfix parsing for the Go subset (v0.29.0).

use crate::go::ast::*;
use crate::go::lexer::Tok;
use crate::go::parser::Parser;

impl Parser {
    pub(crate) fn parse_struct_lit_fields(&mut self) -> Result<Vec<(String, Expr)>, String> {
        self.expect_punct("{")?;
        let saved = self.no_struct;
        self.no_struct = false;
        let mut fields: Vec<(String, Expr)> = Vec::new();
        loop {
            self.skip_semis();
            if self.eat_punct("}") {
                break;
            }
            if self.is_eof() {
                self.no_struct = saved;
                return Err(self.err("unclosed struct literal"));
            }
            let fname = self.expect_ident()?;
            self.expect_punct(":")?;
            let value = self.parse_expr()?;
            fields.push((fname, value));
            if self.eat_punct(",") {
                continue;
            }
            self.skip_semis();
            if self.eat_punct("}") {
                break;
            }
            self.no_struct = saved;
            return Err(self.err("expected ',' or '}' in struct literal"));
        }
        self.no_struct = saved;
        Ok(fields)
    }

    pub(crate) fn parse_primary(&mut self) -> Result<Expr, String> {
        let (line, col) = (self.line(), self.col());
        let tok = self.peek().clone();
        match tok {
            Tok::Int(n) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::Int(n),
                    line,
                    col,
                })
            }
            Tok::Float(f) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::Float(f),
                    line,
                    col,
                })
            }
            Tok::Str(s) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::Str(s),
                    line,
                    col,
                })
            }
            Tok::Rune(c) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::Rune(c),
                    line,
                    col,
                })
            }
            Tok::Punct(p) if p == "(" => {
                self.bump();
                let saved = self.no_struct;
                self.no_struct = false;
                let e = self.parse_expr()?;
                self.no_struct = saved;
                self.expect_punct(")")?;
                Ok(e)
            }
            Tok::Punct(p) if p == "[" => {
                let ty = self.parse_type()?;
                if self.eat_punct("(") {
                    let saved = self.no_struct;
                    self.no_struct = false;
                    let inner = self.parse_expr()?;
                    self.no_struct = saved;
                    self.expect_punct(")")?;
                    if let Type::Slice(_) = &ty {
                        return Ok(Expr {
                            kind: ExprKind::Call("__go_byte_slice".to_string(), vec![inner]),
                            line,
                            col,
                        });
                    }
                    return Err(self.err_at(line, col, "unsupported conversion in this Go subset"));
                }
                self.expect_punct("{")?;
                let mut elems: Vec<Expr> = Vec::new();
                loop {
                    self.skip_semis();
                    if self.eat_punct("}") {
                        break;
                    }
                    if self.is_eof() {
                        return Err(self.err_at(line, col, "unclosed composite literal"));
                    }
                    let e = self.parse_expr()?;
                    elems.push(e);
                    if self.eat_punct(",") {
                        continue;
                    }
                    self.skip_semis();
                    if self.eat_punct("}") {
                        break;
                    }
                    return Err(self.err("expected ',' or '}' in composite literal"));
                }
                Ok(Expr {
                    kind: ExprKind::SliceLit(ty, elems),
                    line,
                    col,
                })
            }
            Tok::Ident(name) => match name.as_str() {
                "true" => {
                    self.bump();
                    Ok(Expr {
                        kind: ExprKind::Bool(true),
                        line,
                        col,
                    })
                }
                "false" => {
                    self.bump();
                    Ok(Expr {
                        kind: ExprKind::Bool(false),
                        line,
                        col,
                    })
                }
                "nil" => {
                    self.bump();
                    Ok(Expr {
                        kind: ExprKind::Call("__go_nil".to_string(), Vec::new()),
                        line,
                        col,
                    })
                }
                "iota" => Err(self.err_at(line, col, "iota is not supported in const blocks")),
                "func" => Err(self.err_at(line, col, "function literals are not supported")),
                "range" => {
                    self.bump();
                    let inner = self.parse_expr()?;
                    Ok(Expr {
                        kind: ExprKind::Range(Box::new(inner)),
                        line,
                        col,
                    })
                }
                "map" => {
                    let ty = self.parse_type()?;
                    let (kty, vty) = match ty {
                        Type::Map(k, v) => (*k, *v),
                        _ => return Err(self.err_at(line, col, "expected a map type")),
                    };
                    self.expect_punct("{")?;
                    let saved = self.no_struct;
                    self.no_struct = false;
                    let mut entries: Vec<(Expr, Expr)> = Vec::new();
                    loop {
                        self.skip_semis();
                        if self.eat_punct("}") {
                            break;
                        }
                        if self.is_eof() {
                            self.no_struct = saved;
                            return Err(self.err_at(line, col, "unclosed map literal"));
                        }
                        let k = self.parse_expr()?;
                        self.expect_punct(":")?;
                        let v = self.parse_expr()?;
                        entries.push((k, v));
                        if self.eat_punct(",") {
                            continue;
                        }
                        self.skip_semis();
                        if self.eat_punct("}") {
                            break;
                        }
                        self.no_struct = saved;
                        return Err(self.err("expected ',' or '}' in map literal"));
                    }
                    self.no_struct = saved;
                    Ok(Expr {
                        kind: ExprKind::MapLit(kty, vty, entries),
                        line,
                        col,
                    })
                }
                _ => {
                    self.bump();
                    Ok(Expr {
                        kind: ExprKind::Ident(name),
                        line,
                        col,
                    })
                }
            },
            _ => Err(self.err_at(line, col, "expected an expression")),
        }
    }

    pub(crate) fn parse_postfix(&mut self) -> Result<Expr, String> {
        let mut e = self.parse_primary()?;
        loop {
            if self.is_punct("(") {
                let (line, col) = (self.line(), self.col());
                let kind = e.kind.clone();
                let mut is_make = false;
                if let ExprKind::Ident(name) = &kind {
                    if name == "make" {
                        is_make = true;
                    }
                }
                if is_make {
                    self.bump();
                    let ty = self.parse_type()?;
                    let mut margs: Vec<Expr> = Vec::new();
                    while self.eat_punct(",") {
                        margs.push(self.parse_expr()?);
                    }
                    self.expect_punct(")")?;
                    e = Expr {
                        kind: ExprKind::Make(ty, margs),
                        line,
                        col,
                    };
                    continue;
                }
                let args = self.parse_call_args()?;
                match kind {
                    ExprKind::Ident(name) => {
                        e = Expr {
                            kind: ExprKind::Call(name, args),
                            line,
                            col,
                        };
                    }
                    ExprKind::Field(base, name) => {
                        let mut pkg_call: Option<String> = None;
                        if let ExprKind::Ident(pkg) = &base.kind {
                            if pkg == "fmt"
                                || pkg == "strings"
                                || pkg == "strconv"
                                || pkg == "math"
                                || pkg == "sort"
                                || pkg == "slices"
                                || pkg == "os"
                                || pkg == "errors"
                            {
                                pkg_call = Some(format!("{}.{}", pkg, name));
                            }
                        }
                        match pkg_call {
                            Some(full) => {
                                e = Expr {
                                    kind: ExprKind::Call(full, args),
                                    line,
                                    col,
                                };
                            }
                            None => {
                                e = Expr {
                                    kind: ExprKind::MethodCall(base, name, args),
                                    line,
                                    col,
                                };
                            }
                        }
                    }
                    _ => {
                        return Err(self.err_at(
                            line,
                            col,
                            "only direct function and method calls are supported",
                        ))
                    }
                }
                continue;
            }
            if self.is_punct("[") {
                let (line, col) = (self.line(), self.col());
                self.bump();
                if self.is_punct(":") {
                    self.bump();
                    let hi = if self.is_punct("]") {
                        None
                    } else {
                        Some(Box::new(self.parse_expr()?))
                    };
                    self.expect_punct("]")?;
                    e = Expr {
                        kind: ExprKind::SliceExpr(Box::new(e), None, hi),
                        line,
                        col,
                    };
                } else {
                    let idx = self.parse_expr()?;
                    if self.is_punct(":") {
                        self.bump();
                        let hi = if self.is_punct("]") {
                            None
                        } else {
                            Some(Box::new(self.parse_expr()?))
                        };
                        self.expect_punct("]")?;
                        e = Expr {
                            kind: ExprKind::SliceExpr(
                                Box::new(e),
                                Some(Box::new(idx)),
                                hi,
                            ),
                            line,
                            col,
                        };
                    } else {
                        self.expect_punct("]")?;
                        e = Expr {
                            kind: ExprKind::Index(Box::new(e), Box::new(idx)),
                            line,
                            col,
                        };
                    }
                }
                continue;
            }
            if self.is_punct(".") {
                let (line, col) = (self.line(), self.col());
                self.bump();
                let field = match self.bump().tok {
                    Tok::Ident(n) => n,
                    _ => {
                        return Err(self.err_at(line, col, "expected a field or method name after '.'"))
                    }
                };
                e = Expr {
                    kind: ExprKind::Field(Box::new(e), field),
                    line,
                    col,
                };
                continue;
            }
            if self.is_punct("{") && !self.no_struct {
                let is_name = match &e.kind {
                    ExprKind::Ident(_) => true,
                    _ => false,
                };
                if is_name {
                    let nm = match &e.kind {
                        ExprKind::Ident(n) => n.clone(),
                        _ => String::new(),
                    };
                    let (line, col) = (e.line, e.col);
                    let fields = self.parse_struct_lit_fields()?;
                    e = Expr {
                        kind: ExprKind::StructLit(nm, fields),
                        line,
                        col,
                    };
                    continue;
                }
            }
            break;
        }
        Ok(e)
    }

    pub(crate) fn parse_unary(&mut self) -> Result<Expr, String> {
        let (line, col) = (self.line(), self.col());
        match self.peek().clone() {
            Tok::Punct(p) if p == "-" || p == "!" || p == "+" => {
                self.bump();
                let e = self.parse_unary()?;
                if p == "+" {
                    return Ok(e);
                }
                Ok(Expr {
                    kind: ExprKind::Unary(p, Box::new(e)),
                    line,
                    col,
                })
            }
            Tok::Punct(p) if p == "&" => {
                self.bump();
                let e = self.parse_unary()?;
                Ok(Expr {
                    kind: ExprKind::Addr(Box::new(e)),
                    line,
                    col,
                })
            }
            Tok::Punct(p) if p == "*" => {
                self.bump();
                let e = self.parse_unary()?;
                Ok(Expr {
                    kind: ExprKind::Deref(Box::new(e)),
                    line,
                    col,
                })
            }
            Tok::Punct(p) if p == "^" || p == "<-" => Err(self.err_at(
                line,
                col,
                &format!("operator '{}' is not supported", p),
            )),
            _ => self.parse_postfix(),
        }
    }

    pub(crate) fn parse_binary(&mut self, min_prec: u8) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Tok::Punct(p) => {
                    if bin_prec(p) >= min_prec {
                        p.clone()
                    } else {
                        break;
                    }
                }
                _ => break,
            };
            let prec = bin_prec(&op);
            let (line, col) = (self.line(), self.col());
            self.bump();
            let right = self.parse_binary(prec + 1)?;
            left = Expr {
                kind: ExprKind::Binary(op, Box::new(left), Box::new(right)),
                line,
                col,
            };
        }
        Ok(left)
    }

    pub(crate) fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_binary(1)
    }
}

fn bin_prec(op: &str) -> u8 {
    match op {
        "||" => 1,
        "&&" => 2,
        "==" | "!=" | "<" | "<=" | ">" | ">=" => 3,
        "+" | "-" | "|" | "^" => 4,
        "*" | "/" | "%" | "<<" | ">>" | "&" | "&^" => 5,
        _ => 0,
    }
}
