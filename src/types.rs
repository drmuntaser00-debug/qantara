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
    Dict(Box<Ty>, Box<Ty>),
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
            Ty::Dict(k, v) => format!("HashMap<{}, {}>", k.rust(), v.rust()),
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
    known_ty(e, &HashMap::new())
}

pub fn known_ty(e: &Expr, env: &HashMap<String, Ty>) -> Option<Ty> {
    match e {
        Expr::Int(_) => Some(Ty::Int),
        Expr::Float(_) => Some(Ty::Float),
        Expr::Str(_) => Some(Ty::Str),
        Expr::Bool(_) => Some(Ty::Bool),
        Expr::Name(n) => env.get(n).cloned(),
        Expr::Bin { op, l, r } => {
            let a = known_ty(l, env)?;
            let b = known_ty(r, env)?;
            match op {
                BinOp::Div => {
                    if a.numeric() && b.numeric() {
                        Some(Ty::Float)
                    } else {
                        None
                    }
                }
                BinOp::FloorDiv => {
                    if a == Ty::Int && b == Ty::Int {
                        Some(Ty::Int)
                    } else {
                        None
                    }
                }
                BinOp::Pow => {
                    if a.numeric() && b.numeric() {
                        if a == Ty::Float || b == Ty::Float {
                            Some(Ty::Float)
                        } else {
                            Some(Ty::Int)
                        }
                    } else {
                        None
                    }
                }
                BinOp::Add if a == Ty::Str && b == Ty::Str => Some(Ty::Str),
                _ => {
                    if a.numeric() && b.numeric() {
                        if a == Ty::Float || b == Ty::Float {
                            Some(Ty::Float)
                        } else {
                            Some(Ty::Int)
                        }
                    } else {
                        None
                    }
                }
            }
        }
        Expr::Unary { op, e } => match op {
            UnOp::Not => Some(Ty::Bool),
            UnOp::Neg => known_ty(e, env),
        },
        Expr::Compare { .. } => Some(Ty::Bool),
        Expr::BoolOp { .. } => Some(Ty::Bool),
        Expr::List(items) => {
            let first = known_ty(items.first()?, env)?;
            for it in &items[1..] {
                if known_ty(it, env)? != first {
                    return None;
                }
            }
            Some(Ty::List(Box::new(first)))
        }
        Expr::Dict(pairs) => {
            let (k0, v0) = pairs.first()?;
            if known_ty(k0, env)? != Ty::Str {
                return None;
            }
            let vt = known_ty(v0, env)?;
            for (k, v) in &pairs[1..] {
                if known_ty(k, env)? != Ty::Str || known_ty(v, env)? != vt {
                    return None;
                }
            }
            Some(Ty::Dict(Box::new(Ty::Str), Box::new(vt)))
        }
        Expr::Index { obj, .. } => match known_ty(obj, env)? {
            Ty::List(t) => Some(*t),
            Ty::Dict(_, v) => Some(*v),
            _ => None,
        },
        Expr::MethodCall { obj, name, .. } => {
            let t = known_ty(obj, env)?;
            match (name.as_str(), &t) {
                ("append", Ty::List(_))
                | ("remove", Ty::List(_))
                | ("extend", Ty::List(_))
                | ("sort", Ty::List(_)) => Some(Ty::Unit),
                ("pop", Ty::List(inner)) => Some((**inner).clone()),
                ("upper", Ty::Str) | ("lower", Ty::Str) | ("replace", Ty::Str) => Some(Ty::Str),
                ("split", Ty::Str) => Some(Ty::List(Box::new(Ty::Str))),
                _ => None,
            }
        }
        Expr::Call { name, .. } => match name.as_str() {
            "len" => Some(Ty::Int),
            "str" => Some(Ty::Str),
            "int" => Some(Ty::Int),
            "float" => Some(Ty::Float),
            "print" => Some(Ty::Unit),
            _ => None,
        },
    }
}

pub fn collect_funcs(stmts: &[Stmt]) -> HashMap<String, FuncSig> {
    let mut defs: Vec<(String, Vec<String>, Vec<Stmt>)> = Vec::new();
    collect_defs(stmts, &mut defs);
    let mut env: HashMap<String, Ty> = HashMap::new();
    let mut calls: Vec<(String, Vec<Option<Ty>>)> = Vec::new();
    collect_calls_in_stmts(stmts, &mut env, &mut calls);
    let mut out = HashMap::new();
    for (name, params, body) in defs {
        let mut ptypes = vec![Ty::Int; params.len()];
        let mut seen = vec![false; params.len()];
        for (cname, args) in &calls {
            if cname != &name {
                continue;
            }
            for (i, at) in args.iter().enumerate() {
                if i < params.len() && !seen[i] {
                    if let Some(t) = at {
                        ptypes[i] = t.clone();
                        seen[i] = true;
                    }
                }
            }
        }
        let ret = infer_ret(&body, &params, &ptypes);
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

fn collect_calls_in_stmts(
    stmts: &[Stmt],
    env: &mut HashMap<String, Ty>,
    out: &mut Vec<(String, Vec<Option<Ty>>)>,
) {
    for s in stmts {
        collect_calls_in_stmt(s, env, out);
    }
}

fn collect_calls_in_stmt(
    s: &Stmt,
    env: &mut HashMap<String, Ty>,
    out: &mut Vec<(String, Vec<Option<Ty>>)>,
) {
    match s {
        Stmt::Assign { name, value } => {
            collect_calls_in_expr(value, env, out);
            if let Some(t) = known_ty(value, env) {
                env.insert(name.clone(), t);
            }
        }
        Stmt::IndexAssign { obj, idx, value } => {
            collect_calls_in_expr(obj, env, out);
            collect_calls_in_expr(idx, env, out);
            collect_calls_in_expr(value, env, out);
        }
        Stmt::AugAssign { value, .. } => collect_calls_in_expr(value, env, out),
        Stmt::If { cond, body, orelse } => {
            collect_calls_in_expr(cond, env, out);
            collect_calls_in_stmts(body, env, out);
            collect_calls_in_stmts(orelse, env, out);
        }
        Stmt::While { cond, body } => {
            collect_calls_in_expr(cond, env, out);
            collect_calls_in_stmts(body, env, out);
        }
        Stmt::ForRange {
            var,
            start,
            end,
            step,
            body,
        } => {
            collect_calls_in_expr(start, env, out);
            collect_calls_in_expr(end, env, out);
            if let Some(st) = step {
                collect_calls_in_expr(st, env, out);
            }
            env.insert(var.clone(), Ty::Int);
            collect_calls_in_stmts(body, env, out);
        }
        Stmt::ForIn { var, iter, body } => {
            collect_calls_in_expr(iter, env, out);
            if let Some(Ty::List(inner)) = known_ty(iter, env) {
                env.insert(var.clone(), *inner);
            }
            collect_calls_in_stmts(body, env, out);
        }
        Stmt::FuncDef { body, .. } => collect_calls_in_stmts(body, env, out),
        Stmt::Return(Some(e)) => collect_calls_in_expr(e, env, out),
        Stmt::ExprStmt(e) => collect_calls_in_expr(e, env, out),
        _ => {}
    }
}

fn collect_calls_in_expr(
    e: &Expr,
    env: &HashMap<String, Ty>,
    out: &mut Vec<(String, Vec<Option<Ty>>)>,
) {
    match e {
        Expr::Bin { l, r, .. } => {
            collect_calls_in_expr(l, env, out);
            collect_calls_in_expr(r, env, out);
        }
        Expr::BoolOp { l, r, .. } => {
            collect_calls_in_expr(l, env, out);
            collect_calls_in_expr(r, env, out);
        }
        Expr::Unary { e, .. } => collect_calls_in_expr(e, env, out),
        Expr::Compare { l, r, .. } => {
            collect_calls_in_expr(l, env, out);
            collect_calls_in_expr(r, env, out);
        }
        Expr::Call { name, args } => {
            let tys: Vec<Option<Ty>> = args.iter().map(|a| known_ty(a, env)).collect();
            out.push((name.clone(), tys));
            for a in args {
                collect_calls_in_expr(a, env, out);
            }
        }
        Expr::MethodCall { obj, args, .. } => {
            collect_calls_in_expr(obj, env, out);
            for a in args {
                collect_calls_in_expr(a, env, out);
            }
        }
        Expr::List(items) => {
            for it in items {
                collect_calls_in_expr(it, env, out);
            }
        }
        Expr::Dict(pairs) => {
            for (k, v) in pairs {
                collect_calls_in_expr(k, env, out);
                collect_calls_in_expr(v, env, out);
            }
        }
        Expr::Index { obj, idx } => {
            collect_calls_in_expr(obj, env, out);
            collect_calls_in_expr(idx, env, out);
        }
        _ => {}
    }
}

fn infer_ret(body: &[Stmt], params: &[String], ptypes: &[Ty]) -> Ty {
    let mut env: HashMap<String, Ty> = HashMap::new();
    for (n, t) in params.iter().zip(ptypes.iter()) {
        env.insert(n.clone(), t.clone());
    }
    let mut found: Option<Ty> = None;
    scan_ret(body, &mut env, &mut found);
    found.unwrap_or(Ty::Unit)
}

fn scan_ret(stmts: &[Stmt], env: &mut HashMap<String, Ty>, found: &mut Option<Ty>) {
    if found.is_some() {
        return;
    }
    for s in stmts {
        match s {
            Stmt::Assign { name, value } => {
                if let Some(t) = known_ty(value, env) {
                    env.insert(name.clone(), t);
                }
            }
            Stmt::If { body, orelse, .. } => {
                scan_ret(body, env, found);
                scan_ret(orelse, env, found);
            }
            Stmt::While { body, .. } => scan_ret(body, env, found),
            Stmt::ForRange { var, body, .. } => {
                env.insert(var.clone(), Ty::Int);
                scan_ret(body, env, found);
            }
            Stmt::ForIn { var, iter, body } => {
                if let Some(Ty::List(inner)) = known_ty(iter, env) {
                    env.insert(var.clone(), *inner);
                }
                scan_ret(body, env, found);
            }
            Stmt::Return(Some(e)) => {
                *found = Some(known_ty(e, env).unwrap_or(Ty::Int));
                return;
            }
            _ => {}
        }
    }
}
