use std::collections::HashMap;

use crate::ast::{BinOp, Expr, Stmt, UnOp};

#[derive(Debug, Clone, PartialEq)]
pub enum Ty {
    Int,
    Float,
    Str,
    Bool,
    Unit,
    List(Box<Ty>),
}

impl Ty {
    pub fn rust(&self) -> String {
        match self {
            Ty::Int => "i64".to_string(),
            Ty::Float => "f64".to_string(),
            Ty::Str => "String".to_string(),
            Ty::Bool => "bool".to_string(),
            Ty::Unit => "()".to_string(),
            Ty::List(t) => format!("Vec<{}>", t.rust()),
        }
    }

    pub fn numeric(&self) -> bool {
        matches!(self, Ty::Int | Ty::Float)
    }
}

#[derive(Clone)]
pub struct FuncSig {
    pub params: Vec<Ty>,
    pub ret: Ty,
}

pub fn literal_ty(e: &Expr) -> Option<Ty> {
    match e {
        Expr::Int(_) => Some(Ty::Int),
        Expr::Float(_) => Some(Ty::Float),
        Expr::Str(_) => Some(Ty::Str),
        Expr::Bool(_) => Some(Ty::Bool),
        Expr::Compare { .. } => Some(Ty::Bool),
        Expr::Unary { op: UnOp::Not, .. } => Some(Ty::Bool),
        Expr::Bin { op: BinOp::Div, .. } => Some(Ty::Float),
        Expr::Bin { l, r, .. } => match (literal_ty(l), literal_ty(r)) {
            (Some(Ty::Float), _) | (_, Some(Ty::Float)) => Some(Ty::Float),
            (Some(Ty::Str), Some(Ty::Str)) => Some(Ty::Str),
            (Some(Ty::Int), Some(Ty::Int)) => Some(Ty::Int),
            _ => None,
        },
        Expr::List(items) => items.first().and_then(literal_ty).map(|t| Ty::List(Box::new(t))),
        _ => None,
    }
}

pub fn collect_funcs(stmts: &[Stmt]) -> HashMap<String, FuncSig> {
    let mut defs: Vec<(String, Vec<String>, Vec<Stmt>)> = Vec::new();
    collect_defs(stmts, &mut defs);
    let mut calls: Vec<(String, Vec<Expr>)> = Vec::new();
    collect_calls_in_stmts(stmts, &mut calls);
    let mut out = HashMap::new();
    for (name, params, body) in defs {
        let mut ptypes = vec![Ty::Int; params.len()];
        let mut seen = vec![false; params.len()];
        for (cname, args) in &calls {
            if cname == &name {
                for (i, a) in args.iter().enumerate() {
                    if i < params.len() && !seen[i] {
                        if let Some(t) = literal_ty(a) {
                            ptypes[i] = t;
                            seen[i] = true;
                        }
                    }
                }
            }
        }
        let ret = infer_ret(&body);
        out.insert(name, FuncSig { params: ptypes, ret });
    }
    out
}

fn collect_defs(stmts: &[Stmt], out: &mut Vec<(String, Vec<String>, Vec<Stmt>)>) {
    for s in stmts {
        match s {
            Stmt::FuncDef { name, params, body } => {
                out.push((name.clone(), params.clone(), body.clone()));
                collect_defs(body, out);
            }
            Stmt::If { body, orelse, .. } => {
                collect_defs(body, out);
                collect_defs(orelse, out);
            }
            Stmt::While { body, .. } => collect_defs(body, out),
            Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => collect_defs(body, out),
            _ => {}
        }
    }
}

fn collect_calls_in_stmts(stmts: &[Stmt], out: &mut Vec<(String, Vec<Expr>)>) {
    for s in stmts {
        collect_calls_in_stmt(s, out);
    }
}

fn collect_calls_in_stmt(s: &Stmt, out: &mut Vec<(String, Vec<Expr>)>) {
    match s {
        Stmt::Assign { value, .. } => collect_calls_in_expr(value, out),
        Stmt::AugAssign { value, .. } => collect_calls_in_expr(value, out),
        Stmt::If { cond, body, orelse } => {
            collect_calls_in_expr(cond, out);
            collect_calls_in_stmts(body, out);
            collect_calls_in_stmts(orelse, out);
        }
        Stmt::While { cond, body } => {
            collect_calls_in_expr(cond, out);
            collect_calls_in_stmts(body, out);
        }
        Stmt::ForRange { start, end, body, .. } => {
            collect_calls_in_expr(start, out);
            collect_calls_in_expr(end, out);
            collect_calls_in_stmts(body, out);
        }
        Stmt::ForIn { iter, body, .. } => {
            collect_calls_in_expr(iter, out);
            collect_calls_in_stmts(body, out);
        }
        Stmt::FuncDef { body, .. } => collect_calls_in_stmts(body, out),
        Stmt::Return(Some(e)) => collect_calls_in_expr(e, out),
        Stmt::ExprStmt(e) => collect_calls_in_expr(e, out),
        _ => {}
    }
}

fn collect_calls_in_expr(e: &Expr, out: &mut Vec<(String, Vec<Expr>)>) {
    match e {
        Expr::Bin { l, r, .. } => {
            collect_calls_in_expr(l, out);
            collect_calls_in_expr(r, out);
        }
        Expr::Unary { e, .. } => collect_calls_in_expr(e, out),
        Expr::Compare { l, r, .. } => {
            collect_calls_in_expr(l, out);
            collect_calls_in_expr(r, out);
        }
        Expr::Call { name, args } => {
            out.push((name.clone(), args.clone()));
            for a in args {
                collect_calls_in_expr(a, out);
            }
        }
        Expr::MethodCall { obj, args, .. } => {
            collect_calls_in_expr(obj, out);
            for a in args {
                collect_calls_in_expr(a, out);
            }
        }
        Expr::List(items) => {
            for it in items {
                collect_calls_in_expr(it, out);
            }
        }
        Expr::Index { obj, idx } => {
            collect_calls_in_expr(obj, out);
            collect_calls_in_expr(idx, out);
        }
        _ => {}
    }
}

fn infer_ret(body: &[Stmt]) -> Ty {
    let mut found: Option<Ty> = None;
    scan_ret(body, &mut found);
    found.unwrap_or(Ty::Unit)
}

fn scan_ret(stmts: &[Stmt], found: &mut Option<Ty>) {
    if found.is_some() {
        return;
    }
    for s in stmts {
        match s {
            Stmt::Return(Some(e)) => {
                *found = Some(literal_ty(e).unwrap_or(Ty::Int));
                return;
            }
            Stmt::If { body, orelse, .. } => {
                scan_ret(body, found);
                scan_ret(orelse, found);
            }
            Stmt::While { body, .. } => scan_ret(body, found),
            Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => scan_ret(body, found),
            _ => {}
        }
    }
}
