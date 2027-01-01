//! Mutable-parameter analysis: Python lists/dicts/sets have reference
//! semantics, so a function that mutates a container parameter is translated
//! with a `&mut` parameter and callers pass the variable by reference.
//!
//! For each top-level function and class method we record, per parameter,
//! whether it is mutated in the body (directly, or transitively by passing it
//! to another function/method whose matching parameter is mutated).

use std::collections::HashMap;

use crate::ast::{Expr, FStrPart, Stmt};

use super::{ClassInfo, FuncSig, Ty};

fn is_mutable_container(t: &Ty) -> bool {
    matches!(
        t,
        Ty::List(_)
            | Ty::Dict(_, _)
            | Ty::Set(_)
            | Ty::Deque(_)
            | Ty::DefaultDict(_, _)
            | Ty::Counter(_)
    )
}

fn is_mutating_method(m: &str) -> bool {
    matches!(
        m,
        "append"
            | "extend"
            | "insert"
            | "pop"
            | "remove"
            | "clear"
            | "sort"
            | "reverse"
            | "update"
            | "setdefault"
            | "popitem"
            | "add"
            | "discard"
            | "difference_update"
            | "intersection_update"
            | "symmetric_difference_update"
            | "appendleft"
            | "popleft"
            | "rotate"
            | "extendleft"
            | "__setitem__"
            | "__delitem__"
            | "__iadd__"
            | "__ior__"
    )
}

fn rooted_at(e: &Expr, pname: &str) -> bool {
    match e {
        Expr::Name(n) => n == pname,
        Expr::Index { obj, .. } => rooted_at(obj, pname),
        Expr::Slice { obj, .. } => rooted_at(obj, pname),
        Expr::Attr { obj, .. } => rooted_at(obj, pname),
        _ => false,
    }
}

fn expr_mutates(e: &Expr, pname: &str) -> bool {
    match e {
        Expr::MethodCall { obj, name, args, kwargs } => {
            if rooted_at(obj, pname) && is_mutating_method(name) {
                return true;
            }
            expr_mutates(obj, pname)
                || args.iter().any(|a| expr_mutates(a, pname))
                || kwargs.iter().any(|(_, v)| expr_mutates(v, pname))
        }
        Expr::Call { name, args, kwargs } => {
            if name == "__qantara_del"
                && args.iter().any(|a| matches!(a, Expr::Index { obj, .. } if rooted_at(obj, pname)))
            {
                return true;
            }
            if name == "__qantara_slice_assign"
                && args.first().map(|a| rooted_at(a, pname)).unwrap_or(false)
            {
                return true;
            }
            args.iter().any(|a| expr_mutates(a, pname))
                || kwargs.iter().any(|(_, v)| expr_mutates(v, pname))
        }
        Expr::Bin { l, r, .. } | Expr::BoolOp { l, r, .. } | Expr::Compare { l, r, .. } => {
            expr_mutates(l, pname) || expr_mutates(r, pname)
        }
        Expr::Unary { e, .. } => expr_mutates(e, pname),
        Expr::Attr { obj, .. } => expr_mutates(obj, pname),
        Expr::List(items) | Expr::Tuple(items) | Expr::Set(items) => {
            items.iter().any(|a| expr_mutates(a, pname))
        }
        Expr::Dict(pairs) => pairs
            .iter()
            .any(|(k, v)| expr_mutates(k, pname) || expr_mutates(v, pname)),
        Expr::Index { obj, idx } => expr_mutates(obj, pname) || expr_mutates(idx, pname),
        Expr::Slice { obj, start, stop, step } => {
            expr_mutates(obj, pname)
                || start.as_ref().map(|x| expr_mutates(x, pname)).unwrap_or(false)
                || stop.as_ref().map(|x| expr_mutates(x, pname)).unwrap_or(false)
                || step.as_ref().map(|x| expr_mutates(x, pname)).unwrap_or(false)
        }
        Expr::ListComp { elem, var, iter, cond } => {
            if var == pname {
                return expr_mutates(iter, pname);
            }
            expr_mutates(elem, pname)
                || expr_mutates(iter, pname)
                || cond.as_ref().map(|x| expr_mutates(x, pname)).unwrap_or(false)
        }
        Expr::FStr(parts) => parts.iter().any(|p| match p {
            FStrPart::Lit(_) => false,
            FStrPart::Expr { expr, .. } => expr_mutates(expr, pname),
        }),
        Expr::Lambda { params, body } => {
            if params.iter().any(|p| p == pname) {
                false
            } else {
                expr_mutates(body, pname)
            }
        }
        _ => false,
    }
}

fn stmt_mutates(s: &Stmt, pname: &str) -> bool {
    match s {
        Stmt::IndexAssign { obj, idx, value } => {
            rooted_at(obj, pname)
                || expr_mutates(obj, pname)
                || expr_mutates(idx, pname)
                || expr_mutates(value, pname)
        }
        Stmt::AttrAssign { obj, value, .. } => {
            expr_mutates(obj, pname) || expr_mutates(value, pname)
        }
        Stmt::AugAssign { target, value, .. } => {
            rooted_at(target, pname)
                || expr_mutates(target, pname)
                || expr_mutates(value, pname)
        }
        Stmt::Assign { value, .. } => expr_mutates(value, pname),
        Stmt::TupleAssign { value, .. } => expr_mutates(value, pname),
        Stmt::AnnAssign { default, .. } => {
            default.as_ref().map(|e| expr_mutates(e, pname)).unwrap_or(false)
        }
        Stmt::ExprStmt(e) => expr_mutates(e, pname),
        Stmt::Return(Some(e)) => expr_mutates(e, pname),
        Stmt::Return(None) => false,
        Stmt::Yield(e) => expr_mutates(e, pname),
        Stmt::Assert(e) => expr_mutates(e, pname),
        Stmt::Raise { msg, .. } => msg.as_ref().map(|e| expr_mutates(e, pname)).unwrap_or(false),
        Stmt::If { cond, body, orelse } => {
            expr_mutates(cond, pname)
                || body.iter().any(|x| stmt_mutates(x, pname))
                || orelse.iter().any(|x| stmt_mutates(x, pname))
        }
        Stmt::While { cond, body } => {
            expr_mutates(cond, pname) || body.iter().any(|x| stmt_mutates(x, pname))
        }
        Stmt::ForRange { start, end, step, body, .. } => {
            expr_mutates(start, pname)
                || expr_mutates(end, pname)
                || step.as_ref().map(|x| expr_mutates(x, pname)).unwrap_or(false)
                || body.iter().any(|x| stmt_mutates(x, pname))
        }
        Stmt::ForIn { iter, body, .. } => {
            expr_mutates(iter, pname) || body.iter().any(|x| stmt_mutates(x, pname))
        }
        Stmt::Try { body, handlers, orelse, finally } => {
            body.iter().any(|x| stmt_mutates(x, pname))
                || handlers.iter().any(|h| h.body.iter().any(|x| stmt_mutates(x, pname)))
                || orelse.iter().any(|x| stmt_mutates(x, pname))
                || finally.iter().any(|x| stmt_mutates(x, pname))
        }
        Stmt::Match { subject, cases } => {
            expr_mutates(subject, pname)
                || cases.iter().any(|c| {
                    c.guard.as_ref().map(|g| expr_mutates(g, pname)).unwrap_or(false)
                        || c.body.iter().any(|x| stmt_mutates(x, pname))
                })
        }
        Stmt::With { path, mode, body, .. } => {
            expr_mutates(path, pname)
                || mode.as_ref().map(|m| expr_mutates(m, pname)).unwrap_or(false)
                || body.iter().any(|x| stmt_mutates(x, pname))
        }
        Stmt::FuncDef { body, .. } => body.iter().any(|x| stmt_mutates(x, pname)),
        Stmt::ClassDef { body, .. } => body.iter().any(|x| stmt_mutates(x, pname)),
        Stmt::Break | Stmt::Continue | Stmt::Pass | Stmt::Import { .. } | Stmt::FromImport { .. } => {
            false
        }
    }
}

/// Whether `pname` is mutated in place anywhere in `body`.
pub(crate) fn param_mutated(body: &[Stmt], pname: &str) -> bool {
    body.iter().any(|s| stmt_mutates(s, pname))
}

struct CallSite<'a> {
    callee: &'a str,
    args: &'a [Expr],
    on_self: bool,
}

fn walk_expr_calls<'a>(e: &'a Expr, out: &mut Vec<CallSite<'a>>) {
    match e {
        Expr::Call { name, args, kwargs } => {
            out.push(CallSite { callee: name, args, on_self: false });
            for a in args {
                walk_expr_calls(a, out);
            }
            for (_, v) in kwargs {
                walk_expr_calls(v, out);
            }
        }
        Expr::MethodCall { obj, name, args, kwargs } => {
            if matches!(&**obj, Expr::Name(n) if n == "self") {
                out.push(CallSite { callee: name, args, on_self: true });
            }
            walk_expr_calls(obj, out);
            for a in args {
                walk_expr_calls(a, out);
            }
            for (_, v) in kwargs {
                walk_expr_calls(v, out);
            }
        }
        Expr::Bin { l, r, .. } | Expr::BoolOp { l, r, .. } | Expr::Compare { l, r, .. } => {
            walk_expr_calls(l, out);
            walk_expr_calls(r, out);
        }
        Expr::Unary { e, .. } => walk_expr_calls(e, out),
        Expr::Attr { obj, .. } => walk_expr_calls(obj, out),
        Expr::List(items) | Expr::Tuple(items) | Expr::Set(items) => {
            for a in items {
                walk_expr_calls(a, out);
            }
        }
        Expr::Dict(pairs) => {
            for (k, v) in pairs {
                walk_expr_calls(k, out);
                walk_expr_calls(v, out);
            }
        }
        Expr::Index { obj, idx } => {
            walk_expr_calls(obj, out);
            walk_expr_calls(idx, out);
        }
        Expr::Slice { obj, start, stop, step } => {
            walk_expr_calls(obj, out);
            if let Some(x) = start {
                walk_expr_calls(x, out);
            }
            if let Some(x) = stop {
                walk_expr_calls(x, out);
            }
            if let Some(x) = step {
                walk_expr_calls(x, out);
            }
        }
        Expr::ListComp { elem, iter, cond, .. } => {
            walk_expr_calls(elem, out);
            walk_expr_calls(iter, out);
            if let Some(c) = cond {
                walk_expr_calls(c, out);
            }
        }
        Expr::FStr(parts) => {
            for p in parts {
                if let FStrPart::Expr { expr, .. } = p {
                    walk_expr_calls(expr, out);
                }
            }
        }
        Expr::Lambda { body, .. } => walk_expr_calls(body, out),
        _ => {}
    }
}

fn walk_stmt_calls<'a>(s: &'a Stmt, out: &mut Vec<CallSite<'a>>) {
    match s {
        Stmt::Assign { value, .. } | Stmt::TupleAssign { value, .. } => walk_expr_calls(value, out),
        Stmt::AnnAssign { default: Some(e), .. } => walk_expr_calls(e, out),
        Stmt::AttrAssign { obj, value, .. } => {
            walk_expr_calls(obj, out);
            walk_expr_calls(value, out);
        }
        Stmt::IndexAssign { obj, idx, value } => {
            walk_expr_calls(obj, out);
            walk_expr_calls(idx, out);
            walk_expr_calls(value, out);
        }
        Stmt::AugAssign { target, value, .. } => {
            walk_expr_calls(target, out);
            walk_expr_calls(value, out);
        }
        Stmt::ExprStmt(e) | Stmt::Assert(e) | Stmt::Yield(e) => walk_expr_calls(e, out),
        Stmt::Return(Some(e)) => walk_expr_calls(e, out),
        Stmt::Raise { msg: Some(e), .. } => walk_expr_calls(e, out),
        Stmt::If { cond, body, orelse } => {
            walk_expr_calls(cond, out);
            for x in body {
                walk_stmt_calls(x, out);
            }
            for x in orelse {
                walk_stmt_calls(x, out);
            }
        }
        Stmt::While { cond, body } => {
            walk_expr_calls(cond, out);
            for x in body {
                walk_stmt_calls(x, out);
            }
        }
        Stmt::ForRange { start, end, step, body, .. } => {
            walk_expr_calls(start, out);
            walk_expr_calls(end, out);
            if let Some(x) = step {
                walk_expr_calls(x, out);
            }
            for x in body {
                walk_stmt_calls(x, out);
            }
        }
        Stmt::ForIn { iter, body, .. } => {
            walk_expr_calls(iter, out);
            for x in body {
                walk_stmt_calls(x, out);
            }
        }
        Stmt::Try { body, handlers, orelse, finally } => {
            for x in body {
                walk_stmt_calls(x, out);
            }
            for h in handlers {
                for x in &h.body {
                    walk_stmt_calls(x, out);
                }
            }
            for x in orelse {
                walk_stmt_calls(x, out);
            }
            for x in finally {
                walk_stmt_calls(x, out);
            }
        }
        Stmt::Match { subject, cases } => {
            walk_expr_calls(subject, out);
            for c in cases {
                if let Some(g) = &c.guard {
                    walk_expr_calls(g, out);
                }
                for x in &c.body {
                    walk_stmt_calls(x, out);
                }
            }
        }
        Stmt::With { path, mode, body, .. } => {
            walk_expr_calls(path, out);
            if let Some(m) = mode {
                walk_expr_calls(m, out);
            }
            for x in body {
                walk_stmt_calls(x, out);
            }
        }
        _ => {}
    }
}

fn method_flags_in_hierarchy(
    classes: &HashMap<String, ClassInfo>,
    flags: &HashMap<(String, String), Vec<bool>>,
    cname: &str,
    mname: &str,
) -> Option<Vec<bool>> {
    let mut cur = Some(cname.to_string());
    let mut guard = 0;
    while let Some(c) = cur {
        guard += 1;
        if guard > 64 {
            break;
        }
        let info = match classes.get(&c) {
            Some(i) => i,
            None => break,
        };
        if info.own_methods.iter().any(|x| x == mname) {
            return flags.get(&(c.clone(), mname.to_string())).cloned();
        }
        if let Some(f) = flags.get(&(c.clone(), mname.to_string())) {
            return Some(f.clone());
        }
        cur = info.base.clone();
    }
    None
}

/// Fill `mut_params` for every function and method.
pub(crate) fn compute_mut_params(
    funcs: &mut HashMap<String, FuncSig>,
    classes: &mut HashMap<String, ClassInfo>,
    bodies: &HashMap<String, Vec<Stmt>>,
) {
    let mut fflags: HashMap<String, Vec<bool>> = HashMap::new();
    for (name, sig) in funcs.iter() {
        let body = match bodies.get(name) {
            Some(b) => b,
            None => continue,
        };
        let mut flags = vec![false; sig.params.len()];
        for i in 0..sig.params.len() {
            if !is_mutable_container(&sig.params[i]) {
                continue;
            }
            if sig.vararg == Some(i) || sig.varkw == Some(i) {
                continue;
            }
            if let Some(pname) = sig.param_names.get(i) {
                if param_mutated(body, pname) {
                    flags[i] = true;
                }
            }
        }
        fflags.insert(name.clone(), flags);
    }

    let mut mflags: HashMap<(String, String), Vec<bool>> = HashMap::new();
    for (cname, info) in classes.iter() {
        for (mname, mi) in info.methods.iter() {
            let mut flags = vec![false; mi.params.len()];
            for i in 0..mi.params.len() {
                if !is_mutable_container(&mi.params[i]) {
                    continue;
                }
                if mi.def.vararg == Some(i) || mi.def.varkw == Some(i) {
                    continue;
                }
                if let Some(pname) = mi.def.params.get(i) {
                    if param_mutated(&mi.def.body, pname) {
                        flags[i] = true;
                    }
                }
            }
            mflags.insert((cname.clone(), mname.clone()), flags);
        }
    }

    for _round in 0..4 {
        let mut changed = false;

        for (name, sig) in funcs.iter() {
            let body = match bodies.get(name) {
                Some(b) => b,
                None => continue,
            };
            let mut flags = fflags.get(name).cloned().unwrap_or_default();
            let pos: HashMap<&str, usize> = sig
                .param_names
                .iter()
                .enumerate()
                .map(|(i, n)| (n.as_str(), i))
                .collect();
            let mut sites: Vec<CallSite> = Vec::new();
            for s in body {
                walk_stmt_calls(s, &mut sites);
            }
            for site in sites {
                if site.on_self {
                    continue;
                }
                let cf = match fflags.get(site.callee) {
                    Some(c) => c.clone(),
                    None => continue,
                };
                for (i, a) in site.args.iter().enumerate() {
                    if !cf.get(i).copied().unwrap_or(false) {
                        continue;
                    }
                    if let Expr::Name(an) = a {
                        if let Some(&pi) = pos.get(an.as_str()) {
                            if pi < flags.len()
                                && is_mutable_container(&sig.params[pi])
                                && !flags[pi]
                            {
                                flags[pi] = true;
                                changed = true;
                            }
                        }
                    }
                }
            }
            fflags.insert(name.clone(), flags);
        }

        for (cname, info) in classes.iter() {
            for mname in info.own_methods.iter() {
                let mi = match info.methods.get(mname) {
                    Some(m) => m,
                    None => continue,
                };
                let mut flags = mflags
                    .get(&(cname.clone(), mname.clone()))
                    .cloned()
                    .unwrap_or_else(|| vec![false; mi.params.len()]);
                let pos: HashMap<&str, usize> = mi
                    .def
                    .params
                    .iter()
                    .enumerate()
                    .map(|(i, n)| (n.as_str(), i))
                    .collect();
                let mut sites: Vec<CallSite> = Vec::new();
                for s in &mi.def.body {
                    walk_stmt_calls(s, &mut sites);
                }
                for site in sites {
                    let cf = if site.on_self {
                        method_flags_in_hierarchy(classes, &mflags, cname, site.callee)
                    } else {
                        fflags.get(site.callee).cloned()
                    };
                    let cf = match cf {
                        Some(c) => c,
                        None => continue,
                    };
                    for (i, a) in site.args.iter().enumerate() {
                        if !cf.get(i).copied().unwrap_or(false) {
                            continue;
                        }
                        if let Expr::Name(an) = a {
                            if let Some(&pi) = pos.get(an.as_str()) {
                                if pi < flags.len()
                                    && is_mutable_container(&mi.params[pi])
                                    && !flags[pi]
                                {
                                    flags[pi] = true;
                                    changed = true;
                                }
                            }
                        }
                    }
                }
                mflags.insert((cname.clone(), mname.clone()), flags);
            }
        }

        if !changed {
            break;
        }
    }

    for (name, flags) in fflags {
        if let Some(sig) = funcs.get_mut(&name) {
            sig.mut_params = flags;
        }
    }
    for ((cname, mname), flags) in mflags {
        if let Some(info) = classes.get_mut(&cname) {
            if let Some(mi) = info.methods.get_mut(&mname) {
                mi.mut_params = flags;
            }
        }
    }
}
