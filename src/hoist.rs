//! Pre-pass that lifts nested `def` statements inside functions and methods to
//! top-level definitions before type collection. Local functions in this
//! subset are plain functions without closures: their names must be unique and
//! they cannot read outer locals. Lifting keeps the existing top-level function
//! codegen unchanged and puts local functions on the typed IR path.

use crate::ast::{Expr, Stmt};
use std::collections::{HashMap, HashSet};

fn reserved(name: &str) -> bool {
    matches!(
        name,
        "print" | "len" | "str" | "int" | "float" | "bool" | "abs" | "sum" | "min" | "max"
            | "sorted" | "map" | "filter" | "enumerate" | "zip" | "any" | "all" | "round"
            | "isinstance" | "chr" | "ord" | "repr" | "range" | "list" | "set" | "dict"
            | "open" | "input" | "type" | "pow" | "divmod" | "reversed" | "slice" | "bin"
            | "oct" | "hex"
    )
}

fn reject_any_def(body: &[Stmt], owner: &str) -> Result<(), String> {
    for s in body {
        match s {
            Stmt::FuncDef { name, .. } => {
                return Err(format!(
                    "local function '{}' inside control flow in '{}' is not supported (define it directly in the function body)",
                    name, owner
                ));
            }
            Stmt::If { body, orelse, .. } => {
                reject_any_def(body, owner)?;
                reject_any_def(orelse, owner)?;
            }
            Stmt::While { body, .. } => reject_any_def(body, owner)?,
            Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => reject_any_def(body, owner)?,
            Stmt::Try { body, handlers, orelse, finally } => {
                reject_any_def(body, owner)?;
                for h in handlers {
                    reject_any_def(&h.body, owner)?;
                }
                reject_any_def(orelse, owner)?;
                reject_any_def(finally, owner)?;
            }
            Stmt::Match { cases, .. } => {
                for c in cases {
                    reject_any_def(&c.body, owner)?;
                }
            }
            Stmt::With { body, .. } => reject_any_def(body, owner)?,
            _ => {}
        }
    }
    Ok(())
}

fn check_no_def_in_control(body: &[Stmt], fname: &str) -> Result<(), String> {
    for s in body {
        match s {
            Stmt::If { body: b, orelse, .. } => {
                reject_any_def(b, fname)?;
                reject_any_def(orelse, fname)?;
            }
            Stmt::While { body: b, .. } => reject_any_def(b, fname)?,
            Stmt::ForRange { body: b, .. } | Stmt::ForIn { body: b, .. } => {
                reject_any_def(b, fname)?
            }
            Stmt::Try { body: b, handlers, orelse, finally } => {
                reject_any_def(b, fname)?;
                for h in handlers {
                    reject_any_def(&h.body, fname)?;
                }
                reject_any_def(orelse, fname)?;
                reject_any_def(finally, fname)?;
            }
            Stmt::Match { cases, .. } => {
                for c in cases {
                    reject_any_def(&c.body, fname)?;
                }
            }
            Stmt::With { body: b, .. } => reject_any_def(b, fname)?,
            _ => {}
        }
    }
    Ok(())
}

fn strip_nested_defs(stmts: &mut Vec<Stmt>) {
    stmts.retain(|s| {
        if let Stmt::FuncDef { name, .. } = s {
            eprintln!(
                "warning[E010]: local function '{}' inside control flow skipped in lenient mode",
                name
            );
            false
        } else {
            true
        }
    });
    for s in stmts.iter_mut() {
        match s {
            Stmt::If { body, orelse, .. } => {
                strip_nested_defs(body);
                strip_nested_defs(orelse);
            }
            Stmt::While { body, .. } => strip_nested_defs(body),
            Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => strip_nested_defs(body),
            Stmt::Try {
                body,
                handlers,
                orelse,
                finally,
            } => {
                strip_nested_defs(body);
                for h in handlers.iter_mut() {
                    strip_nested_defs(&mut h.body);
                }
                strip_nested_defs(orelse);
                strip_nested_defs(finally);
            }
            Stmt::Match { cases, .. } => {
                for c in cases.iter_mut() {
                    strip_nested_defs(&mut c.body);
                }
            }
            Stmt::With { body, .. } => strip_nested_defs(body),
            _ => {}
        }
    }
}

fn strip_defs_inside_control(stmts: &mut Vec<Stmt>) {
    for s in stmts.iter_mut() {
        match s {
            Stmt::If { body, orelse, .. } => {
                strip_nested_defs(body);
                strip_nested_defs(orelse);
            }
            Stmt::While { body, .. } => strip_nested_defs(body),
            Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => strip_nested_defs(body),
            Stmt::Try {
                body,
                handlers,
                orelse,
                finally,
            } => {
                strip_nested_defs(body);
                for h in handlers.iter_mut() {
                    strip_nested_defs(&mut h.body);
                }
                strip_nested_defs(orelse);
                strip_nested_defs(finally);
            }
            Stmt::Match { cases, .. } => {
                for c in cases.iter_mut() {
                    strip_nested_defs(&mut c.body);
                }
            }
            Stmt::With { body, .. } => strip_nested_defs(body),
            _ => {}
        }
    }
}


fn collect_assigned_stmts(stmts: &[Stmt], out: &mut HashSet<String>) {
    for s in stmts {
        match s {
            Stmt::Assign { name, .. } | Stmt::AnnAssign { name, .. } => { out.insert(name.clone()); }
            Stmt::TupleAssign { targets, .. } => { for t in targets { out.insert(t.clone()); } }
            Stmt::If { body, orelse, .. } => { collect_assigned_stmts(body, out); collect_assigned_stmts(orelse, out); }
            Stmt::While { body, .. } => collect_assigned_stmts(body, out),
            Stmt::ForRange { var, body, .. } => { out.insert(var.clone()); collect_assigned_stmts(body, out); }
            Stmt::ForIn { vars, body, .. } => { for v in vars { out.insert(v.strip_prefix("__star_").unwrap_or(v).to_string()); } collect_assigned_stmts(body, out); }
            Stmt::Try { body, handlers, orelse, finally } => {
                collect_assigned_stmts(body, out);
                for h in handlers { if let Some(n) = &h.name { out.insert(n.clone()); } collect_assigned_stmts(&h.body, out); }
                collect_assigned_stmts(orelse, out); collect_assigned_stmts(finally, out);
            }
            Stmt::With { as_name, body, .. } => { out.insert(as_name.clone()); collect_assigned_stmts(body, out); }
            Stmt::Match { cases, .. } => { for c in cases { collect_assigned_stmts(&c.body, out); } }
            _ => {}
        }
    }
}
fn collect_used_expr(e: &Expr, out: &mut HashSet<String>) {
    match e {
        Expr::Name(n) => { out.insert(n.clone()); }
        Expr::Bin { l, r, .. } | Expr::BoolOp { l, r, .. } | Expr::Compare { l, r, .. } => { collect_used_expr(l, out); collect_used_expr(r, out); }
        Expr::Unary { e, .. } => collect_used_expr(e, out),
        Expr::Call { args, kwargs, .. } => { for a in args { collect_used_expr(a, out); } for (_, v) in kwargs { collect_used_expr(v, out); } }
        Expr::MethodCall { obj, args, kwargs, .. } => { collect_used_expr(obj, out); for a in args { collect_used_expr(a, out); } for (_, v) in kwargs { collect_used_expr(v, out); } }
        Expr::Attr { obj, .. } => collect_used_expr(obj, out),
        Expr::List(v) | Expr::Tuple(v) | Expr::Set(v) => { for x in v { collect_used_expr(x, out); } }
        Expr::Dict(pairs) => { for (k, v) in pairs { collect_used_expr(k, out); collect_used_expr(v, out); } }
        Expr::ListComp { elem, iter, cond, .. } => { collect_used_expr(elem, out); collect_used_expr(iter, out); if let Some(c) = cond { collect_used_expr(c, out); } }
        Expr::Lambda { body, .. } => collect_used_expr(body, out),
        Expr::FStr(parts) => { for p in parts { if let crate::ast::FStrPart::Expr { expr, .. } = p { collect_used_expr(expr, out); } } }
        Expr::Index { obj, idx } => { collect_used_expr(obj, out); collect_used_expr(idx, out); }
        Expr::Slice { obj, start, stop, step } => { collect_used_expr(obj, out); if let Some(x) = start { collect_used_expr(x, out); } if let Some(x) = stop { collect_used_expr(x, out); } if let Some(x) = step { collect_used_expr(x, out); } }
        _ => {}
    }
}
fn collect_used_stmts(stmts: &[Stmt], out: &mut HashSet<String>) {
    for s in stmts {
        match s {
            Stmt::Assign { value, .. } | Stmt::AnnAssign { default: Some(value), .. } => collect_used_expr(value, out),
            Stmt::TupleAssign { value, .. } => collect_used_expr(value, out),
            Stmt::AttrAssign { obj, value, .. } => { collect_used_expr(obj, out); collect_used_expr(value, out); }
            Stmt::IndexAssign { obj, idx, value } => { collect_used_expr(obj, out); collect_used_expr(idx, out); collect_used_expr(value, out); }
            Stmt::AugAssign { target, value, .. } => { collect_used_expr(target, out); collect_used_expr(value, out); }
            Stmt::If { cond, body, orelse } => { collect_used_expr(cond, out); collect_used_stmts(body, out); collect_used_stmts(orelse, out); }
            Stmt::While { cond, body } => { collect_used_expr(cond, out); collect_used_stmts(body, out); }
            Stmt::ForRange { start, end, step, body, .. } => { collect_used_expr(start, out); collect_used_expr(end, out); if let Some(st) = step { collect_used_expr(st, out); } collect_used_stmts(body, out); }
            Stmt::ForIn { iter, body, .. } => { collect_used_expr(iter, out); collect_used_stmts(body, out); }
            Stmt::Return(Some(e)) | Stmt::ExprStmt(e) | Stmt::Assert(e) | Stmt::Yield(e) => collect_used_expr(e, out),
            Stmt::Raise { msg: Some(e), .. } => collect_used_expr(e, out),
            Stmt::Try { body, handlers, orelse, finally } => { collect_used_stmts(body, out); for h in handlers { collect_used_stmts(&h.body, out); } collect_used_stmts(orelse, out); collect_used_stmts(finally, out); }
            Stmt::With { path, mode, body, .. } => { collect_used_expr(path, out); if let Some(m) = mode { collect_used_expr(m, out); } collect_used_stmts(body, out); }
            Stmt::Match { subject, cases } => { collect_used_expr(subject, out); for c in cases { if let Some(g) = &c.guard { collect_used_expr(g, out); } collect_used_stmts(&c.body, out); } }
            _ => {}
        }
    }
}
fn rename_expr(e: &mut Expr, map: &HashMap<String, String>, call_target: Option<(&str, &[String])>) {
    match e {
        Expr::Name(n) => { if let Some(r) = map.get(n) { *n = r.clone(); } }
        Expr::Bin { l, r, .. } | Expr::BoolOp { l, r, .. } | Expr::Compare { l, r, .. } => { rename_expr(l, map, call_target); rename_expr(r, map, call_target); }
        Expr::Unary { e, .. } => rename_expr(e, map, call_target),
        Expr::Call { name, args, kwargs } => {
            if let Some((target, caps)) = call_target { if name == target { for c in caps.iter().rev() { args.insert(0, Expr::Name(c.clone())); } } }
            for a in args.iter_mut() { rename_expr(a, map, call_target); }
            for (_, v) in kwargs.iter_mut() { rename_expr(v, map, call_target); }
        }
        Expr::MethodCall { obj, args, kwargs, .. } => { rename_expr(obj, map, call_target); for a in args.iter_mut() { rename_expr(a, map, call_target); } for (_, v) in kwargs.iter_mut() { rename_expr(v, map, call_target); } }
        Expr::Attr { obj, .. } => rename_expr(obj, map, call_target),
        Expr::List(v) | Expr::Tuple(v) | Expr::Set(v) => { for x in v.iter_mut() { rename_expr(x, map, call_target); } }
        Expr::Dict(pairs) => { for (k, v) in pairs.iter_mut() { rename_expr(k, map, call_target); rename_expr(v, map, call_target); } }
        Expr::ListComp { elem, iter, cond, .. } => { rename_expr(elem, map, call_target); rename_expr(iter, map, call_target); if let Some(c) = cond { rename_expr(c, map, call_target); } }
        Expr::Lambda { body, .. } => rename_expr(body, map, call_target),
        Expr::FStr(parts) => { for p in parts.iter_mut() { if let crate::ast::FStrPart::Expr { expr, .. } = p { rename_expr(expr, map, call_target); } } }
        Expr::Index { obj, idx } => { rename_expr(obj, map, call_target); rename_expr(idx, map, call_target); }
        Expr::Slice { obj, start, stop, step } => { rename_expr(obj, map, call_target); if let Some(x) = start { rename_expr(x, map, call_target); } if let Some(x) = stop { rename_expr(x, map, call_target); } if let Some(x) = step { rename_expr(x, map, call_target); } }
        _ => {}
    }
}
fn rename_stmts(stmts: &mut Vec<Stmt>, map: &HashMap<String, String>, call_target: Option<(&str, &[String])>) {
    for s in stmts.iter_mut() {
        match s {
            Stmt::Assign { name, value } => { rename_expr(value, map, call_target); if let Some(r) = map.get(name) { *name = r.clone(); } }
            Stmt::TupleAssign { targets, value } => { rename_expr(value, map, call_target); for t in targets.iter_mut() { if let Some(r) = map.get(t) { *t = r.clone(); } } }
            Stmt::AnnAssign { name, default, .. } => { if let Some(v) = default { rename_expr(v, map, call_target); } if let Some(r) = map.get(name) { *name = r.clone(); } }
            Stmt::AttrAssign { obj, value, .. } => { rename_expr(obj, map, call_target); rename_expr(value, map, call_target); }
            Stmt::IndexAssign { obj, idx, value } => { rename_expr(obj, map, call_target); rename_expr(idx, map, call_target); rename_expr(value, map, call_target); }
            Stmt::AugAssign { target, value, .. } => { rename_expr(target, map, call_target); rename_expr(value, map, call_target); }
            Stmt::If { cond, body, orelse } => { rename_expr(cond, map, call_target); rename_stmts(body, map, call_target); rename_stmts(orelse, map, call_target); }
            Stmt::While { cond, body } => { rename_expr(cond, map, call_target); rename_stmts(body, map, call_target); }
            Stmt::ForRange { start, end, step, body, .. } => { rename_expr(start, map, call_target); rename_expr(end, map, call_target); if let Some(st) = step { rename_expr(st, map, call_target); } rename_stmts(body, map, call_target); }
            Stmt::ForIn { iter, body, .. } => { rename_expr(iter, map, call_target); rename_stmts(body, map, call_target); }
            Stmt::Return(Some(e)) | Stmt::ExprStmt(e) | Stmt::Assert(e) | Stmt::Yield(e) => rename_expr(e, map, call_target),
            Stmt::Raise { msg: Some(e), .. } => rename_expr(e, map, call_target),
            Stmt::Try { body, handlers, orelse, finally } => { rename_stmts(body, map, call_target); for h in handlers.iter_mut() { rename_stmts(&mut h.body, map, call_target); } rename_stmts(orelse, map, call_target); rename_stmts(finally, map, call_target); }
            Stmt::With { path, mode, body, .. } => { rename_expr(path, map, call_target); if let Some(m) = mode { rename_expr(m, map, call_target); } rename_stmts(body, map, call_target); }
            Stmt::Match { subject, cases } => { rename_expr(subject, map, call_target); for c in cases.iter_mut() { if let Some(g) = &mut c.guard { rename_expr(g, map, call_target); } rename_stmts(&mut c.body, map, call_target); } }
            _ => {}
        }
    }
}

fn lift_body(body_in: &[Stmt], owner: &str, names: &mut Vec<String>, lenient: bool) -> Result<(Vec<Stmt>, Vec<Stmt>), String> {
    let mut outer_locals: HashSet<String> = HashSet::new();
    collect_assigned_stmts(body_in, &mut outer_locals);
    lift_body_with_outer(body_in, owner, names, lenient, &outer_locals)
}
fn lift_body_with_outer(
    body_in: &[Stmt],
    owner: &str,
    names: &mut Vec<String>,
    lenient: bool,
    outer_locals: &HashSet<String>,
) -> Result<(Vec<Stmt>, Vec<Stmt>), String> {
    let stripped: Vec<Stmt>;
    let body: &[Stmt] = if lenient {
        let mut v = body_in.to_vec();
        strip_defs_inside_control(&mut v);
        stripped = v;
        &stripped
    } else { body_in };
    check_no_def_in_control(body, owner)?;
    let mut kept: Vec<Stmt> = Vec::new();
    let mut lifted: Vec<Stmt> = Vec::new();
    let mut capture_calls: HashMap<String, Vec<String>> = HashMap::new();
    for s in body {
        if let Stmt::FuncDef { name, params, body: fbody, is_static, is_property, is_lru_cache } = s {
            if *is_static || *is_property { if lenient { continue; } return Err(format!("local function '{}' cannot use @staticmethod or @property", name)); }
            if reserved(name) { if lenient { continue; } return Err(format!("local function '{}' uses a builtin name; choose another name", name)); }
            if names.iter().any(|n| n == name) { if lenient { continue; } return Err(format!("function '{}' is defined more than once; local and top-level function names must be unique", name)); }
            names.push(name.clone());
            let mut nested_names: HashSet<String> = HashSet::new();
            for p in params { nested_names.insert(p.name.clone()); }
            collect_assigned_stmts(fbody, &mut nested_names);
            let mut used: HashSet<String> = HashSet::new();
            collect_used_stmts(fbody, &mut used);
            let mut caps: Vec<String> = Vec::new();
            for u in used.iter() { if outer_locals.contains(u) && !nested_names.contains(u) { caps.push(u.clone()); } }
            caps.sort();
            let mut cap_params: Vec<crate::ast::Param> = Vec::new();
            let mut rename_map: HashMap<String, String> = HashMap::new();
            for c in &caps {
                let cname = format!("__cap_{}", c);
                rename_map.insert(c.clone(), cname.clone());
                cap_params.push(crate::ast::Param { name: cname.clone(), default: None, vararg: false, varkw: false, kwonly: false, annot: None });
            }
            let mut new_fbody = fbody.clone();
            if !caps.is_empty() {
                let cap_param_names: Vec<String> = cap_params.iter().map(|p| p.name.clone()).collect();
                rename_stmts(&mut new_fbody, &rename_map, Some((name.as_str(), cap_param_names.as_slice())));
            }
            let mut all_params = cap_params.clone();
            all_params.extend(params.clone());
            let mut nested_outer: HashSet<String> = all_params.iter().map(|p| p.name.clone()).collect();
            let mut assigned_nested: HashSet<String> = HashSet::new();
            collect_assigned_stmts(&new_fbody, &mut assigned_nested);
            nested_outer.extend(assigned_nested);
            let (inner, mut deeper) = lift_body_with_outer(&new_fbody, name, names, lenient, &nested_outer)?;
            lifted.append(&mut deeper);
            lifted.push(Stmt::FuncDef { name: name.clone(), params: all_params, body: inner, is_static: false, is_property: false, is_lru_cache: *is_lru_cache });
            if !caps.is_empty() { capture_calls.insert(name.clone(), caps); }
        } else { kept.push(s.clone()); }
    }
    if !capture_calls.is_empty() {
        for (fname, caps) in &capture_calls {
            let cap_names: Vec<String> = caps.iter().map(|c| c.clone()).collect();
            rename_stmts(&mut kept, &HashMap::new(), Some((fname.as_str(), cap_names.as_slice())));
        }
    }
    Ok((kept, lifted))
}

pub fn hoist_local_functions(stmts: &[Stmt]) -> Result<Vec<Stmt>, String> {
    hoist_local_functions_opt(stmts, false)
}

pub fn hoist_local_functions_opt(stmts: &[Stmt], lenient: bool) -> Result<Vec<Stmt>, String> {
    let mut names: Vec<String> = Vec::new();
    for s in stmts {
        match s {
            Stmt::FuncDef { name, .. } | Stmt::ClassDef { name, .. } => names.push(name.clone()),
            _ => {}
        }
    }
    let mut out: Vec<Stmt> = Vec::new();
    let mut lifted: Vec<Stmt> = Vec::new();
    for s in stmts {
        match s {
            Stmt::FuncDef { name, params, body, is_static, is_property, is_lru_cache } => {
                let mut outer: HashSet<String> = params.iter().map(|p| p.name.clone()).collect();
                collect_assigned_stmts(body, &mut outer);
                let (b2, mut l2) = lift_body_with_outer(body, name, &mut names, lenient, &outer)?;
                lifted.append(&mut l2);
                out.push(Stmt::FuncDef { name: name.clone(), params: params.clone(), body: b2, is_static: *is_static, is_property: *is_property, is_lru_cache: *is_lru_cache });
            }
            Stmt::ClassDef { name, base, body, is_dataclass } => {
                let mut nb: Vec<Stmt> = Vec::new();
                for st in body {
                    match st {
                        Stmt::FuncDef { name: mname, params, body: mbody, is_static, is_lru_cache, is_property } => {
                            let mut outer: HashSet<String> = params.iter().map(|p| p.name.clone()).collect();
                            outer.insert("self".to_string());
                            collect_assigned_stmts(mbody, &mut outer);
                            let (b2, mut l2) = lift_body_with_outer(mbody, &format!("{}.{}", name, mname), &mut names, lenient, &outer)?;
                            lifted.append(&mut l2);
                            nb.push(Stmt::FuncDef { name: mname.clone(), params: params.clone(), body: b2, is_static: *is_static, is_property: *is_property, is_lru_cache: *is_lru_cache });
                        }
                        other => nb.push(other.clone()),
                    }
                }
                out.push(Stmt::ClassDef { name: name.clone(), base: base.clone(), body: nb, is_dataclass: *is_dataclass });
            }
            other => out.push(other.clone()),
        }
    }
    out.extend(lifted);
    Ok(out)
}
