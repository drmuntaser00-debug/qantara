use crate::ast::*;
use crate::lexer::Token;

pub struct Parser {
    toks: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub fn new(toks: Vec<Token>) -> Self {
        Parser { toks, pos: 0 }
    }

    pub fn parse_module(&mut self) -> Result<Vec<Stmt>, String> {
        let mut stmts = Vec::new();
        while !self.at(&Token::Eof) {
            stmts.push(self.parse_stmt()?);
        }
        Ok(stmts)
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
            Err(format!("expected {:?}, found {:?}", t, self.peek()))
        }
    }

    fn expect_name(&mut self) -> Result<String, String> {
        match self.peek().clone() {
            Token::Name(n) => {
                self.next();
                Ok(n)
            }
            other => Err(format!("expected a name, found {:?}", other)),
        }
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, String> {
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

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        match self.peek().clone() {
            Token::KwDef => {
                self.next();
                let name = self.expect_name()?;
                self.expect(&Token::LParen)?;
                let mut params = Vec::new();
                while !self.at(&Token::RParen) {
                    params.push(self.expect_name()?);
                    if self.at(&Token::Comma) {
                        self.next();
                    } else {
                        break;
                    }
                }
                self.expect(&Token::RParen)?;
                self.expect(&Token::Colon)?;
                let body = self.parse_block()?;
                Ok(Stmt::FuncDef { name, params, body })
            }
            Token::KwIf => {
                self.next();
                let cond = self.parse_expr()?;
                self.expect(&Token::Colon)?;
                let body = self.parse_block()?;
                let orelse = self.parse_elif_else()?;
                Ok(Stmt::If { cond, body, orelse })
            }
            Token::KwWhile => {
                self.next();
                let cond = self.parse_expr()?;
                self.expect(&Token::Colon)?;
                let body = self.parse_block()?;
                Ok(Stmt::While { cond, body })
            }
            Token::KwFor => {
                self.next();
                let var = self.expect_name()?;
                if self.at(&Token::Comma) {
                    return Err(
                        "tuple unpacking in for loops is not supported (enumerate is not supported yet)"
                            .to_string(),
                    );
                }
                self.expect(&Token::KwIn)?;
                let iter = self.parse_expr()?;
                self.expect(&Token::Colon)?;
                let body = self.parse_block()?;
                if let Expr::Call { name, args } = iter.clone() {
                    if name == "range" {
                        if args.is_empty() || args.len() > 3 {
                            return Err("range() takes 1 to 3 arguments".to_string());
                        }
                        let (start, end, step) = match args.len() {
                            1 => (Expr::Int(0), args[0].clone(), None),
                            2 => (args[0].clone(), args[1].clone(), None),
                            _ => (args[0].clone(), args[1].clone(), Some(args[2].clone())),
                        };
                        return Ok(Stmt::ForRange { var, start, end, step, body });
                    }
                }
                Ok(Stmt::ForIn { var, iter, body })
            }
            Token::KwReturn => {
                self.next();
                if self.at(&Token::Newline) {
                    self.next();
                    Ok(Stmt::Return(None))
                } else {
                    let e = self.parse_expr()?;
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
            Token::Name(_) => {
                let is_assign = matches!(
                    self.peek_at(1),
                    Token::Assign
                        | Token::PlusAssign
                        | Token::MinusAssign
                        | Token::StarAssign
                        | Token::SlashAssign
                        | Token::FloorDivAssign
                        | Token::PowAssign
                );
                if is_assign {
                    let name = self.expect_name()?;
                    let op = self.next();
                    let value = self.parse_expr()?;
                    self.expect(&Token::Newline)?;
                    match op {
                        Token::Assign => Ok(Stmt::Assign { name, value }),
                        Token::PlusAssign => Ok(Stmt::AugAssign { name, op: BinOp::Add, value }),
                        Token::MinusAssign => Ok(Stmt::AugAssign { name, op: BinOp::Sub, value }),
                        Token::StarAssign => Ok(Stmt::AugAssign { name, op: BinOp::Mul, value }),
                        Token::SlashAssign => Ok(Stmt::AugAssign { name, op: BinOp::Div, value }),
                        Token::FloorDivAssign => {
                            Ok(Stmt::AugAssign { name, op: BinOp::FloorDiv, value })
                        }
                        Token::PowAssign => Ok(Stmt::AugAssign { name, op: BinOp::Pow, value }),
                        _ => Err("unexpected assignment operator".to_string()),
                    }
                } else {
                    let e = self.parse_expr()?;
                    if self.at(&Token::Assign) {
                        self.next();
                        let value = self.parse_expr()?;
                        self.expect(&Token::Newline)?;
                        match e {
                            Expr::Index { obj, idx } => Ok(Stmt::IndexAssign {
                                obj: *obj,
                                idx: *idx,
                                value,
                            }),
                            _ => Err("unsupported assignment target".to_string()),
                        }
                    } else if matches!(
                        self.peek(),
                        Token::PlusAssign
                            | Token::MinusAssign
                            | Token::StarAssign
                            | Token::SlashAssign
                            | Token::FloorDivAssign
                            | Token::PowAssign
                    ) {
                        Err("augmented assignment to an element is not supported yet".to_string())
                    } else {
                        self.expect(&Token::Newline)?;
                        Ok(Stmt::ExprStmt(e))
                    }
                }
            }
            other => Err(format!("unsupported statement starting with {:?}", other)),
        }
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_or()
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
            Token::Eq => Some(CmpOp::Eq),
            Token::Ne => Some(CmpOp::Ne),
            Token::Lt => Some(CmpOp::Lt),
            Token::Le => Some(CmpOp::Le),
            Token::Gt => Some(CmpOp::Gt),
            Token::Ge => Some(CmpOp::Ge),
            Token::KwIn => Some(CmpOp::In),
            Token::KwNot if self.peek_at(1) == &Token::KwIn => Some(CmpOp::NotIn),
            _ => None,
        }
    }

    fn parse_cmp(&mut self) -> Result<Expr, String> {
        let l = self.parse_add()?;
        let op = match self.peek_cmp_op() {
            Some(op) => op,
            None => return Ok(l),
        };
        match op {
            CmpOp::NotIn => {
                self.next();
                self.expect(&Token::KwIn)?;
            }
            _ => {
                self.next();
            }
        }
        let r = self.parse_add()?;
        if self.peek_cmp_op().is_some() {
            return Err(
                "chained comparisons are not supported; split them into separate comparisons with 'and'"
                    .to_string(),
            );
        }
        Ok(Expr::Compare {
            op,
            l: Box::new(l),
            r: Box::new(r),
        })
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

    fn parse_postfix(&mut self) -> Result<Expr, String> {
        let mut e = self.parse_atom()?;
        loop {
            if self.at(&Token::LBracket) {
                self.next();
                let idx = self.parse_expr()?;
                self.expect(&Token::RBracket)?;
                e = Expr::Index {
                    obj: Box::new(e),
                    idx: Box::new(idx),
                };
            } else if self.at(&Token::Dot) {
                self.next();
                let name = self.expect_name()?;
                self.expect(&Token::LParen)?;
                let mut args = Vec::new();
                while !self.at(&Token::RParen) {
                    args.push(self.parse_expr()?);
                    if self.at(&Token::Comma) {
                        self.next();
                    } else {
                        break;
                    }
                }
                self.expect(&Token::RParen)?;
                e = Expr::MethodCall {
                    obj: Box::new(e),
                    name,
                    args,
                };
            } else {
                break;
            }
        }
        Ok(e)
    }

    fn parse_atom(&mut self) -> Result<Expr, String> {
        match self.peek().clone() {
            Token::Int(n) => {
                self.next();
                Ok(Expr::Int(n))
            }
            Token::Float(f) => {
                self.next();
                Ok(Expr::Float(f))
            }
            Token::Str(s) => {
                self.next();
                Ok(Expr::Str(s))
            }
            Token::KwTrue => {
                self.next();
                Ok(Expr::Bool(true))
            }
            Token::KwFalse => {
                self.next();
                Ok(Expr::Bool(false))
            }
            Token::Name(n) => {
                self.next();
                if self.at(&Token::LParen) {
                    self.next();
                    let mut args = Vec::new();
                    while !self.at(&Token::RParen) {
                        args.push(self.parse_expr()?);
                        if self.at(&Token::Comma) {
                            self.next();
                        } else {
                            break;
                        }
                    }
                    self.expect(&Token::RParen)?;
                    Ok(Expr::Call { name: n, args })
                } else {
                    Ok(Expr::Name(n))
                }
            }
            Token::LParen => {
                self.next();
                let e = self.parse_expr()?;
                self.expect(&Token::RParen)?;
                Ok(e)
            }
            Token::LBracket => {
                self.next();
                let mut items = Vec::new();
                while !self.at(&Token::RBracket) {
                    items.push(self.parse_expr()?);
                    if self.at(&Token::Comma) {
                        self.next();
                    } else {
                        break;
                    }
                }
                self.expect(&Token::RBracket)?;
                Ok(Expr::List(items))
            }
            Token::LBrace => {
                self.next();
                let mut pairs = Vec::new();
                while !self.at(&Token::RBrace) {
                    let k = self.parse_expr()?;
                    self.expect(&Token::Colon)?;
                    let v = self.parse_expr()?;
                    pairs.push((k, v));
                    if self.at(&Token::Comma) {
                        self.next();
                    } else {
                        break;
                    }
                }
                self.expect(&Token::RBrace)?;
                Ok(Expr::Dict(pairs))
            }
            other => Err(format!("unsupported expression starting with {:?}", other)),
        }
    }
}
