use std::collections::HashMap;

use crate::ast::{BinOp, CmpOp, Expr, FStrPart, Param, Pattern, Stmt, UnOp};

use super::*;

pub(crate) fn find_super_method(
    classes: &HashMap<String, ClassInfo>,
    cname: &str,
    mname: &str,
) -> Result<(String, MethodInfo), String> {
    let mut cur = classes
        .get(cname)
        .and_then(|i| i.base.clone())
        .ok_or_else(|| "super() is only valid in a class that has a base class".to_string())?;
    let mut guard = 0usize;
    loop {
        guard += 1;
        if guard > 64 {
            return Err("cyclic class inheritance".to_string());
        }
        let info = classes
            .get(&cur)
            .ok_or_else(|| format!("unknown class '{}'", cur))?;
        if info.own_methods.iter().any(|x| x == mname) {
            if let Some(m) = info.methods.get(mname) {
                return Ok((cur, m.clone()));
            }
        }
        match &info.base {
            Some(b) => cur = b.clone(),
            None => {
                return Err(format!(
                    "super().{}() was not found in any base class of '{}'",
                    mname, cname
                ))
            }
        }
    }
}

pub(crate) fn method_mutates(
    body: &[Stmt],
    self_class: &str,
    known: &HashMap<String, ClassInfo>,
) -> bool {
    fn expr_mutates(
        e: &Expr,
        self_class: &str,
        known: &HashMap<String, ClassInfo>,
    ) -> bool {
        match e {
            Expr::MethodCall { obj, name, args, kwargs } => {
                if let Expr::Name(n) = &**obj {
                    if n == "self" {
                        if let Some(info) = known.get(self_class) {
                            if let Some(m) = info.methods.get(name) {
                                if m.mutates {
                                    return true;
                                }
                            }
                        }
                    }
                }
                expr_mutates(obj, self_class, known)
                    || args.iter().any(|a| expr_mutates(a, self_class, known))
                    || kwargs.iter().any(|(_, v)| expr_mutates(v, self_class, known))
            }
            Expr::Bin { l, r, .. } | Expr::BoolOp { l, r, .. } | Expr::Compare { l, r, .. } => {
                expr_mutates(l, self_class, known) || expr_mutates(r, self_class, known)
            }
            Expr::Unary { e, .. } => expr_mutates(e, self_class, known),
            Expr::Call { args, kwargs, .. } => {
                args.iter().any(|a| expr_mutates(a, self_class, known))
                    || kwargs.iter().any(|(_, v)| expr_mutates(v, self_class, known))
            }
            Expr::Attr { obj, .. } => expr_mutates(obj, self_class, known),
            Expr::List(items) | Expr::Tuple(items) | Expr::Set(items) => {
                items.iter().any(|a| expr_mutates(a, self_class, known))
            }
            Expr::Dict(pairs) => pairs
                .iter()
                .any(|(k, v)| expr_mutates(k, self_class, known) || expr_mutates(v, self_class, known)),
            Expr::Index { obj, idx } => {
                expr_mutates(obj, self_class, known) || expr_mutates(idx, self_class, known)
            }
            Expr::Slice { obj, start, stop, step } => {
                expr_mutates(obj, self_class, known)
                    || start.as_ref().map(|x| expr_mutates(x, self_class, known)).unwrap_or(false)
                    || stop.as_ref().map(|x| expr_mutates(x, self_class, known)).unwrap_or(false)
                    || step.as_ref().map(|x| expr_mutates(x, self_class, known)).unwrap_or(false)
            }
            Expr::ListComp { elem, iter, cond, .. } => {
                expr_mutates(elem, self_class, known)
                    || expr_mutates(iter, self_class, known)
                    || cond
                        .as_ref()
                        .map(|x| expr_mutates(x, self_class, known))
                        .unwrap_or(false)
            }
            Expr::FStr(parts) => parts.iter().any(|p| match p {
                FStrPart::Lit(_) => false,
                FStrPart::Expr { expr, .. } => expr_mutates(expr, self_class, known),
            }),
            _ => false,
        }
    }
    fn stmt_mutates(
        s: &Stmt,
        self_class: &str,
        known: &HashMap<String, ClassInfo>,
    ) -> bool {
        match s {
            Stmt::AttrAssign { obj, .. } => matches!(obj, Expr::Name(n) if n == "self"),
            Stmt::AugAssign { target, .. } => matches!(target, Expr::Attr { obj, .. } if matches!(&**obj, Expr::Name(n) if n == "self")),
            Stmt::Assign { value, .. } => expr_mutates(value, self_class, known),
            Stmt::TupleAssign { value, .. } => expr_mutates(value, self_class, known),
            Stmt::IndexAssign { obj, idx, value } => {
                (matches!(obj, Expr::Name(n) if n == "self"))
                    || expr_mutates(obj, self_class, known)
                    || expr_mutates(idx, self_class, known)
                    || expr_mutates(value, self_class, known)
            }
            Stmt::If { cond, body, orelse } => {
                expr_mutates(cond, self_class, known)
                    || body.iter().any(|x| stmt_mutates(x, self_class, known))
                    || orelse.iter().any(|x| stmt_mutates(x, self_class, known))
            }
            Stmt::While { cond, body } => {
                expr_mutates(cond, self_class, known)
                    || body.iter().any(|x| stmt_mutates(x, self_class, known))
            }
            Stmt::ForRange { start, end, step, body, .. } => {
                expr_mutates(start, self_class, known)
                    || expr_mutates(end, self_class, known)
                    || step.as_ref().map(|x| expr_mutates(x, self_class, known)).unwrap_or(false)
                    || body.iter().any(|x| stmt_mutates(x, self_class, known))
            }
            Stmt::ForIn { iter, body, .. } => {
                expr_mutates(iter, self_class, known)
                    || body.iter().any(|x| stmt_mutates(x, self_class, known))
            }
            Stmt::Return(Some(e)) => expr_mutates(e, self_class, known),
            Stmt::ExprStmt(e) => expr_mutates(e, self_class, known),
            Stmt::Try { body, handlers, orelse, finally } => {
                body.iter().any(|x| stmt_mutates(x, self_class, known))
                    || handlers.iter().any(|h| {
                        h.body.iter().any(|x| stmt_mutates(x, self_class, known))
                    })
                    || orelse.iter().any(|x| stmt_mutates(x, self_class, known))
                    || finally.iter().any(|x| stmt_mutates(x, self_class, known))
            }
            Stmt::Match { cases, .. } => cases.iter().any(|c| {
                c.body.iter().any(|x| stmt_mutates(x, self_class, known))
            }),
            Stmt::AnnAssign { default: Some(e), .. } => expr_mutates(e, self_class, known),
            Stmt::Yield(e) => expr_mutates(e, self_class, known),
            Stmt::With { body, .. } => body.iter().any(|x| stmt_mutates(x, self_class, known)),
            Stmt::Assert(e) => expr_mutates(e, self_class, known),
            _ => false,
        }
    }
    body.iter().any(|s| stmt_mutates(s, self_class, known))
}

pub(crate) fn substitute_expr(e: &Expr, map: &HashMap<String, Expr>) -> Expr {
    match e {
        Expr::Name(n) => map.get(n).cloned().unwrap_or_else(|| e.clone()),
        Expr::Bin { op, l, r } => Expr::Bin {
            op: *op,
            l: Box::new(substitute_expr(l, map)),
            r: Box::new(substitute_expr(r, map)),
        },
        Expr::BoolOp { op, l, r } => Expr::BoolOp {
            op: *op,
            l: Box::new(substitute_expr(l, map)),
            r: Box::new(substitute_expr(r, map)),
        },
        Expr::Unary { op, e } => Expr::Unary {
            op: *op,
            e: Box::new(substitute_expr(e, map)),
        },
        Expr::Compare { op, l, r } => Expr::Compare {
            op: *op,
            l: Box::new(substitute_expr(l, map)),
            r: Box::new(substitute_expr(r, map)),
        },
        Expr::Call { name, args, kwargs } => Expr::Call {
            name: name.clone(),
            args: args.iter().map(|a| substitute_expr(a, map)).collect(),
            kwargs: kwargs
                .iter()
                .map(|(k, v)| (k.clone(), substitute_expr(v, map)))
                .collect(),
        },
        Expr::MethodCall { obj, name, args, kwargs } => Expr::MethodCall {
            obj: Box::new(substitute_expr(obj, map)),
            name: name.clone(),
            args: args.iter().map(|a| substitute_expr(a, map)).collect(),
            kwargs: kwargs
                .iter()
                .map(|(k, v)| (k.clone(), substitute_expr(v, map)))
                .collect(),
        },
        Expr::Attr { obj, name } => Expr::Attr {
            obj: Box::new(substitute_expr(obj, map)),
            name: name.clone(),
        },
        Expr::List(items) => Expr::List(items.iter().map(|a| substitute_expr(a, map)).collect()),
        Expr::Tuple(items) => Expr::Tuple(items.iter().map(|a| substitute_expr(a, map)).collect()),
        Expr::Set(items) => Expr::Set(items.iter().map(|a| substitute_expr(a, map)).collect()),
        Expr::Dict(pairs) => Expr::Dict(
            pairs
                .iter()
                .map(|(k, v)| (substitute_expr(k, map), substitute_expr(v, map)))
                .collect(),
        ),
        Expr::Index { obj, idx } => Expr::Index {
            obj: Box::new(substitute_expr(obj, map)),
            idx: Box::new(substitute_expr(idx, map)),
        },
        Expr::Slice { obj, start, stop, step } => Expr::Slice {
            obj: Box::new(substitute_expr(obj, map)),
            start: start.as_ref().map(|x| Box::new(substitute_expr(x, map))),
            stop: stop.as_ref().map(|x| Box::new(substitute_expr(x, map))),
            step: step.as_ref().map(|x| Box::new(substitute_expr(x, map))),
        },
        _ => e.clone(),
    }
}

pub(crate) fn method_param_spec(
    cname: &str,
    mname: &str,
    params: &[Param],
) -> Result<(Vec<String>, Vec<Option<DefVal>>, Option<usize>, Option<usize>, Vec<bool>), String> {
    let mut names: Vec<String> = Vec::new();
    let mut defaults: Vec<Option<DefVal>> = Vec::new();
    let mut vararg: Option<usize> = None;
    let mut varkw: Option<usize> = None;
    let mut kwonly: Vec<bool> = Vec::new();
    for (i, p) in params.iter().enumerate() {
        if p.vararg {
            if vararg.is_some() {
                return Err(format!(
                    "class '{}': method '{}': only one *args parameter is allowed",
                    cname, mname
                ));
            }
            if p.default.is_some() {
                return Err(format!(
                    "class '{}': method '{}': *args cannot have a default value",
                    cname, mname
                ));
            }
            vararg = Some(i);
        }
        if p.varkw {
            if varkw.is_some() {
                return Err(format!(
                    "class '{}': method '{}': only one **kwargs parameter is allowed",
                    cname, mname
                ));
            }
            varkw = Some(i);
        }
        if let Some(vi) = varkw {
            if i != vi {
                return Err(format!(
                    "class '{}': method '{}': **kwargs must be the last parameter",
                    cname, mname
                ));
            }
        }
        names.push(p.name.clone());
        if p.varkw {
            defaults.push(None);
        } else if let Some(e) = &p.default {
            defaults.push(Some(def_val_of(e)?));
        } else {
            defaults.push(None);
        }
        kwonly.push(p.kwonly);
    }
    Ok((names, defaults, vararg, varkw, kwonly))
}

