use std::collections::{HashMap, HashSet};

use crate::ast::{BinOp, BoolOp, CmpOp, Expr, FStrPart, Pattern, Stmt, UnOp};
use crate::types::{
    types_compatible,
    bind_call, collect_program, BoundArg, BoundCall, elem_type_of_iter, infer_ty, module_attr_ty, path_name,
    stmts_have_yield, is_builtin_exception, ArgDefault, ClassInfo, FuncSig, MethodInfo, ModuleEnv, Ty,
    SUPPORTED_MODULES,
};

mod builtins;
mod expr;
mod func;
mod helpers;
mod shared;
mod ir_emit;
mod lib_std;
pub(crate) mod qval;
mod runtime;
mod runtime2;
mod runtime3;
pub(crate) mod stmt;
mod stdlib2;

pub(crate) fn is_rust_keyword_ident(s: &str) -> bool {
    matches!(
        s,
        "as"|"break"|"const"|"continue"|"crate"|"else"|"enum"|"extern"|"false"|"fn"|"for"
            | "if"|"impl"|"in"|"let"|"loop"|"match"|"mod"|"move"|"mut"|"pub"|"ref"|"return"
            | "self"|"Self"|"static"|"struct"|"super"|"trait"|"true"|"type"|"unsafe"|"use"
            | "where"|"while"|"async"|"await"|"dyn"|"abstract"|"become"|"box"|"do"|"final"
            | "macro"|"override"|"priv"|"typeof"|"unsized"|"virtual"|"yield"|"try"|"gen"
    )
}

pub(crate) fn safe_param_name(n: &str) -> String {
    if is_rust_keyword_ident(n) {
        format!("{}_q", n)
    } else {
        n.to_string()
    }
}

pub(crate) fn rust_ident(n: &str) -> String {
    if is_rust_keyword_ident(n)
        && !matches!(n, "self" | "Self" | "super" | "crate" | "true" | "false")
    {
        format!("r#{}", n)
    } else {
        n.to_string()
    }
}


/// Identifier for a generated class, field, method or enum variant. Rust
/// keywords become raw identifiers (`r#fn`); words that cannot be raw
/// identifiers get a `_q` suffix instead.
pub(crate) fn member_ident(n: &str) -> String {
    if n == "HashMap" {
        return "HashMap__q".to_string();
    }
    if matches!(n, "self" | "Self" | "super" | "crate" | "true" | "false") {
        format!("{}_q", n)
    } else {
        rust_ident(n)
    }
}

fn kw_rename(n: &str) -> String {
    if is_rust_keyword_ident(n)
        && !matches!(n, "self" | "Self" | "super" | "crate" | "true" | "false")
    {
        format!("{}_q", n)
    } else {
        n.to_string()
    }
}

fn rename_kw_expr(e: &mut Expr) {
    match e {
        Expr::Name(n) => { *n = kw_rename(n); }
        Expr::Bin { l, r, .. } | Expr::BoolOp { l, r, .. } | Expr::Compare { l, r, .. } => {
            rename_kw_expr(l); rename_kw_expr(r);
        }
        Expr::Unary { e, .. } => rename_kw_expr(e),
        Expr::Call { args, kwargs, .. } => {
            for a in args { rename_kw_expr(a); }
            for (_, v) in kwargs { rename_kw_expr(v); }
        }
        Expr::MethodCall { obj, args, kwargs, .. } => {
            rename_kw_expr(obj);
            for a in args { rename_kw_expr(a); }
            for (_, v) in kwargs { rename_kw_expr(v); }
        }
        Expr::Attr { obj, .. } => {
            rename_kw_expr(obj);
        }
        Expr::List(items) | Expr::Tuple(items) | Expr::Set(items) => {
            for it in items { rename_kw_expr(it); }
        }
        Expr::Dict(pairs) => {
            for (k, v) in pairs { rename_kw_expr(k); rename_kw_expr(v); }
        }
        Expr::ListComp { elem, var, iter, cond } => {
            rename_kw_expr(elem);
            *var = kw_rename(var);
            rename_kw_expr(iter);
            if let Some(c) = cond { rename_kw_expr(c); }
        }
        Expr::Lambda { params, body } => {
            for p in params { *p = kw_rename(p); }
            rename_kw_expr(body);
        }
        Expr::FStr(parts) => {
            for p in parts {
                if let FStrPart::Expr { expr, .. } = p { rename_kw_expr(expr); }
            }
        }
        Expr::Index { obj, idx } => { rename_kw_expr(obj); rename_kw_expr(idx); }
        Expr::Slice { obj, start, stop, step } => {
            rename_kw_expr(obj);
            if let Some(s) = start { rename_kw_expr(s); }
            if let Some(s) = stop { rename_kw_expr(s); }
            if let Some(s) = step { rename_kw_expr(s); }
        }
        _ => {}
    }
}

fn rename_kw_stmts(stmts: &mut [Stmt]) {
    for s in stmts.iter_mut() {
        match s {
            Stmt::Assign { name, value } => {
                *name = kw_rename(name);
                rename_kw_expr(value);
            }
            Stmt::TupleAssign { targets, value } => {
                for t in targets.iter_mut() { *t = kw_rename(t); }
                rename_kw_expr(value);
            }
            Stmt::AttrAssign { obj, value, .. } => {
                rename_kw_expr(obj);
                rename_kw_expr(value);
            }
            Stmt::IndexAssign { obj, idx, value } => {
                rename_kw_expr(obj); rename_kw_expr(idx); rename_kw_expr(value);
            }
            Stmt::AugAssign { target, value, .. } => {
                rename_kw_expr(target); rename_kw_expr(value);
            }
            Stmt::If { cond, body, orelse } => {
                rename_kw_expr(cond); rename_kw_stmts(body); rename_kw_stmts(orelse);
            }
            Stmt::While { cond, body } => {
                rename_kw_expr(cond); rename_kw_stmts(body);
            }
            Stmt::ForRange { var, start, end, step, body } => {
                *var = kw_rename(var);
                rename_kw_expr(start); rename_kw_expr(end);
                if let Some(st) = step { rename_kw_expr(st); }
                rename_kw_stmts(body);
            }
            Stmt::ForIn { vars, iter, body } => {
                for v in vars.iter_mut() { *v = kw_rename(v); }
                rename_kw_expr(iter);
                rename_kw_stmts(body);
            }
            Stmt::FuncDef { params, body, .. } => {
                for p in params.iter_mut() {
                    p.name = kw_rename(&p.name);
                    if let Some(d) = &mut p.default { rename_kw_expr(d); }
                }
                rename_kw_stmts(body);
            }
            Stmt::ClassDef { body, .. } => {
                // rename method names inside classes (attr calls are renamed too)
                for m in body.iter_mut() {
                    if let Stmt::FuncDef { params, body, .. } = m {
                        for p in params.iter_mut() { p.name = kw_rename(&p.name); }
                        rename_kw_stmts(body);
                    } else {
                        rename_kw_stmts(std::slice::from_mut(m));
                    }
                }
            }
            Stmt::AnnAssign { name, default, .. } => {
                *name = kw_rename(name);
                if let Some(d) = default { rename_kw_expr(d); }
            }
            Stmt::Return(Some(e)) => rename_kw_expr(e),
            Stmt::ExprStmt(e) => rename_kw_expr(e),
            Stmt::Try { body, handlers, orelse, finally } => {
                rename_kw_stmts(body);
                for h in handlers {
                    if let Some(n) = &mut h.name { *n = kw_rename(n); }
                    rename_kw_stmts(&mut h.body);
                }
                rename_kw_stmts(orelse);
                rename_kw_stmts(finally);
            }
            Stmt::Match { subject, cases } => {
                rename_kw_expr(subject);
                for c in cases {
                    for p in c.patterns.iter_mut() {
                        if let Pattern::Capture(n) = p { *n = kw_rename(n); }
                    }
                    if let Some(g) = &mut c.guard { rename_kw_expr(g); }
                    rename_kw_stmts(&mut c.body);
                }
            }
            Stmt::Raise { msg, .. } => {
                if let Some(m) = msg { rename_kw_expr(m); }
            }
            Stmt::Yield(e) => rename_kw_expr(e),
            Stmt::With { path, mode, as_name, body } => {
                rename_kw_expr(path);
                if let Some(m) = mode { rename_kw_expr(m); }
                *as_name = kw_rename(as_name);
                rename_kw_stmts(body);
            }
            Stmt::Assert(e) => rename_kw_expr(e),
            _ => {}
        }
    }
}

fn strip_unsupported_defaults(stmts: &mut [Stmt]) {
    fn fix_params(params: &mut [crate::ast::Param]) {
        for p in params.iter_mut() {
            if let Some(d) = &p.default {
                if crate::types::def_val_of(d).is_err() {
                    p.default = None;
                }
            }
        }
    }
    for s in stmts.iter_mut() {
        match s {
            Stmt::FuncDef { params, .. } => fix_params(params),
            Stmt::ClassDef { body, .. } => {
                for m in body.iter_mut() {
                    if let Stmt::FuncDef { params, .. } = m {
                        fix_params(params);
                    }
                }
            }
            _ => {}
        }
    }
}

#[derive(Clone)]
pub(crate) struct PartialDef {
    pub(crate) fname: String,
    pub(crate) bound: Vec<String>,
    pub(crate) params: Vec<Ty>,
}

pub(crate) struct Gen {
    pub(crate) env: HashMap<String, Ty>,
    pub(crate) declared: HashSet<String>,
    pub(crate) funcs: HashMap<String, FuncSig>,
    pub(crate) classes: HashMap<String, ClassInfo>,
    pub(crate) class_order: Vec<String>,
    pub(crate) modules: ModuleEnv,
    pub(crate) out: String,
    pub(crate) indent: usize,
    pub(crate) tmp: usize,
    pub(crate) cur_ret: Ty,
    pub(crate) cur_class: Option<String>,
    pub(crate) init_field_values: Option<HashMap<String, String>>,
    pub(crate) uses_try: bool,
    pub(crate) partials: HashMap<String, PartialDef>,
    pub(crate) cur_def_class: Option<String>,
    pub(crate) gen_buf: Option<String>,
    pub(crate) gen_elem: Option<Ty>,
    pub(crate) exc_stack: Vec<String>,
    pub(crate) optimize: bool,
    pub(crate) errors: Vec<String>,
    pub(crate) max_errors: usize,
    pub(crate) lenient: bool,
    pub(crate) warnings: Vec<String>,
    pub(crate) qval: HashSet<String>,
    pub(crate) skipped_classes: HashSet<String>,
    pub(crate) module_consts: HashMap<String, (Ty, String)>,
    /// Current function's parameters that are Rust `&mut T` references.
    pub(crate) ref_params: HashSet<String>,
    /// Source path label for `__file__` and diagnostics.
    pub(crate) source_label: String,
}

#[derive(Clone, Default)]
pub(crate) struct HoistVar {
    pub first_non_none_depth: Option<i32>,
    pub ty: Option<Ty>,
    pub saw_none: bool,
}

fn hoist_record(
    map: &mut std::collections::BTreeMap<String, HoistVar>,
    name: &str,
    depth: i32,
    ty: Option<Ty>,
) {
    let ty = ty.filter(|t| *t != Ty::Unit);
    let e = map.entry(name.to_string()).or_default();
    if e.first_non_none_depth.is_none() {
        e.first_non_none_depth = Some(depth);
        e.ty = ty;
    } else if let Some(t) = ty {
        match e.ty.clone() {
            None => e.ty = Some(t),
            Some(prev) if prev != t => {
                if crate::types::is_prim_or_qval(&prev) && crate::types::is_prim_or_qval(&t) {
                    e.ty = Some(Ty::QVal);
                } else if prev == Ty::QVal || t == Ty::QVal {
                    e.ty = Some(Ty::QVal);
                }
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn scan_hoist_ast(
    stmts: &[Stmt],
    depth: i32,
    env: &mut HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
    map: &mut std::collections::BTreeMap<String, HoistVar>,
) {
    for s in stmts {
        match s {
            Stmt::Assign { name, value } => {
                if matches!(value, Expr::None) {
                    map.entry(name.clone()).or_default().saw_none = true;
                    continue;
                }
                let t = infer_ty(value, env, funcs, classes, modules).ok();
                hoist_record(map, name, depth, t.clone());
                if let Some(t) = t {
                    env.insert(name.clone(), t);
                }
            }
            Stmt::AnnAssign { name, default, annot } => {
                if let Some(d) = default {
                    if matches!(d, Expr::None) {
                        map.entry(name.clone()).or_default().saw_none = true;
                        if let Some(t) = crate::types::annot_ty_for(annot, classes) {
                            hoist_record(map, name, depth, Some(t));
                        }
                        continue;
                    }
                    let inf = infer_ty(d, env, funcs, classes, modules).ok();
                    let t = crate::types::merge_decl_ty(annot, inf, classes);
                    hoist_record(map, name, depth, t.clone());
                    if let Some(t) = t {
                        env.insert(name.clone(), t);
                    }
                } else if let Some(t) = crate::types::merge_decl_ty(annot, None, classes) {
                    env.insert(name.clone(), t);
                }
            }
            Stmt::TupleAssign { targets, value } => {
                if matches!(value, Expr::None) {
                    continue;
                }
                if let Ok(Ty::Tuple(ts)) = infer_ty(value, env, funcs, classes, modules) {
                    if ts.len() == targets.len() {
                        for (n, t) in targets.iter().zip(ts.iter()) {
                            if n != "_" {
                                hoist_record(map, n, depth, Some(t.clone()));
                                env.insert(n.clone(), t.clone());
                            }
                        }
                    }
                }
            }
            Stmt::AugAssign { target, .. } => {
                if let Expr::Name(name) = target {
                    let t = env.get(name).cloned();
                    hoist_record(map, name, depth, t.clone());
                }
            }
            Stmt::If { body, orelse, .. } => {
                let mut e1 = env.clone();
                scan_hoist_ast(body, depth + 1, &mut e1, funcs, classes, modules, map);
                let mut e2 = env.clone();
                scan_hoist_ast(orelse, depth + 1, &mut e2, funcs, classes, modules, map);
                for (k, v) in e1.into_iter().chain(e2.into_iter()) {
                    env.entry(k).or_insert(v);
                }
            }
            Stmt::While { body, .. } => {
                let mut e1 = env.clone();
                scan_hoist_ast(body, depth + 1, &mut e1, funcs, classes, modules, map);
                for (k, v) in e1 {
                    env.entry(k).or_insert(v);
                }
            }
            Stmt::ForRange { var, body, .. } => {
                let mut e1 = env.clone();
                e1.insert(var.clone(), Ty::Int);
                scan_hoist_ast(body, depth + 1, &mut e1, funcs, classes, modules, map);
                for (k, v) in e1 {
                    env.entry(k).or_insert(v);
                }
            }
            Stmt::ForIn { vars, iter, body } => {
                let mut e1 = env.clone();
                if let Ok(it) = infer_ty(iter, env, funcs, classes, modules) {
                    if let Some(el) = elem_type_of_iter(&it) {
                        if vars.len() == 1 {
                            e1.insert(vars[0].clone(), el);
                        } else if let Ty::Tuple(ts) = el {
                            if ts.len() == vars.len() {
                                for (n, t) in vars.iter().zip(ts.iter()) {
                                    e1.insert(n.clone(), t.clone());
                                }
                            }
                        }
                    }
                }
                scan_hoist_ast(body, depth + 1, &mut e1, funcs, classes, modules, map);
                for (k, v) in e1 {
                    env.entry(k).or_insert(v);
                }
            }
            Stmt::Try { body, handlers, orelse, finally } => {
                let mut e1 = env.clone();
                scan_hoist_ast(body, depth + 1, &mut e1, funcs, classes, modules, map);
                for h in handlers {
                    let mut e2 = env.clone();
                    if let Some(n) = &h.name {
                        e2.insert(n.clone(), Ty::Str);
                    }
                    scan_hoist_ast(&h.body, depth + 1, &mut e2, funcs, classes, modules, map);
                    for (k, v) in e2 {
                        env.entry(k).or_insert(v);
                    }
                }
                let mut e4 = env.clone();
                scan_hoist_ast(orelse, depth + 1, &mut e4, funcs, classes, modules, map);
                let mut e3 = env.clone();
                scan_hoist_ast(finally, depth + 1, &mut e3, funcs, classes, modules, map);
                for (k, v) in e1.into_iter().chain(e4.into_iter()).chain(e3.into_iter()) {
                    env.entry(k).or_insert(v);
                }
            }
            Stmt::Match { cases, .. } => {
                for c in cases {
                    let mut e2 = env.clone();
                    scan_hoist_ast(&c.body, depth + 1, &mut e2, funcs, classes, modules, map);
                    for (k, v) in e2 {
                        env.entry(k).or_insert(v);
                    }
                }
            }
            Stmt::With { as_name, body, .. } => {
                let mut e1 = env.clone();
                e1.insert(as_name.clone(), Ty::File);
                scan_hoist_ast(body, depth, &mut e1, funcs, classes, modules, map);
                for (k, v) in e1 {
                    env.entry(k).or_insert(v);
                }
            }
            Stmt::FuncDef { .. } | Stmt::ClassDef { .. } => {}
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn scan_hoist_ir(
    stmts: &[crate::ir::IrStmt],
    depth: i32,
    env: &mut HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
    map: &mut std::collections::BTreeMap<String, HoistVar>,
) {
    use crate::ir::{IrExprKind, IrStmt};
    for s in stmts {
        match s {
            IrStmt::Assign { name, value } => {
                if let IrExprKind::Legacy(ast) = &value.kind {
                    if matches!(&**ast, Expr::None) {
                        map.entry(name.clone()).or_default().saw_none = true;
                        continue;
                    }
                }
                let ty = if value.ty != Ty::Unit {
                    Some(value.ty.clone())
                } else {
                    value
                        .to_ast()
                        .and_then(|a| infer_ty(&a, env, funcs, classes, modules).ok())
                };
                hoist_record(map, name, depth, ty.clone());
                if let Some(t) = ty {
                    env.insert(name.clone(), t);
                }
            }
            IrStmt::AugAssign { target, .. } => {
                if let IrExprKind::Name(name) = &target.kind {
                    let t = env.get(name).cloned();
                    hoist_record(map, name, depth, t);
                }
            }
            IrStmt::If { body, orelse, .. } => {
                let mut e1 = env.clone();
                scan_hoist_ir(body, depth + 1, &mut e1, funcs, classes, modules, map);
                let mut e2 = env.clone();
                scan_hoist_ir(orelse, depth + 1, &mut e2, funcs, classes, modules, map);
                for (k, v) in e1.into_iter().chain(e2.into_iter()) {
                    env.entry(k).or_insert(v);
                }
            }
            IrStmt::While { body, .. } => {
                let mut e1 = env.clone();
                scan_hoist_ir(body, depth + 1, &mut e1, funcs, classes, modules, map);
                for (k, v) in e1 {
                    env.entry(k).or_insert(v);
                }
            }
            IrStmt::ForRange { var, body, .. } => {
                let mut e1 = env.clone();
                e1.insert(var.clone(), Ty::Int);
                scan_hoist_ir(body, depth + 1, &mut e1, funcs, classes, modules, map);
                for (k, v) in e1 {
                    env.entry(k).or_insert(v);
                }
            }
            IrStmt::ForIn { vars, iter, body } => {
                let mut e1 = env.clone();
                if let Some(el) = elem_type_of_iter(&iter.ty) {
                    if vars.len() == 1 {
                        e1.insert(vars[0].clone(), el);
                    } else if let Ty::Tuple(ts) = el {
                        if ts.len() == vars.len() {
                            for (n, t) in vars.iter().zip(ts.iter()) {
                                e1.insert(n.clone(), t.clone());
                            }
                        }
                    }
                }
                scan_hoist_ir(body, depth + 1, &mut e1, funcs, classes, modules, map);
                for (k, v) in e1 {
                    env.entry(k).or_insert(v);
                }
            }
            IrStmt::Try { body, handlers, orelse, finally } => {
                let mut e1 = env.clone();
                scan_hoist_ir(body, depth + 1, &mut e1, funcs, classes, modules, map);
                for h in handlers {
                    let mut e2 = env.clone();
                    if let Some(n) = &h.name {
                        e2.insert(n.clone(), Ty::Str);
                    }
                    scan_hoist_ir(&h.body, depth + 1, &mut e2, funcs, classes, modules, map);
                    for (k, v) in e2 {
                        env.entry(k).or_insert(v);
                    }
                }
                let mut e4 = env.clone();
                scan_hoist_ir(orelse, depth + 1, &mut e4, funcs, classes, modules, map);
                let mut e3 = env.clone();
                scan_hoist_ir(finally, depth + 1, &mut e3, funcs, classes, modules, map);
                for (k, v) in e1.into_iter().chain(e4.into_iter()).chain(e3.into_iter()) {
                    env.entry(k).or_insert(v);
                }
            }
            IrStmt::Match { cases, .. } => {
                for c in cases {
                    let mut e2 = env.clone();
                    scan_hoist_ir(&c.body, depth + 1, &mut e2, funcs, classes, modules, map);
                    for (k, v) in e2 {
                        env.entry(k).or_insert(v);
                    }
                }
            }
            IrStmt::With { as_name, body, .. } => {
                let mut e1 = env.clone();
                e1.insert(as_name.clone(), Ty::File);
                scan_hoist_ir(body, depth, &mut e1, funcs, classes, modules, map);
                for (k, v) in e1 {
                    env.entry(k).or_insert(v);
                }
            }
            IrStmt::Legacy(st) => {
                scan_hoist_ast(
                    std::slice::from_ref(st),
                    depth,
                    env,
                    funcs,
                    classes,
                    modules,
                    map,
                );
            }
            IrStmt::FuncDef(_) | IrStmt::ClassDef(_) => {}
            _ => {}
        }
    }
}

pub(crate) fn stmt_has_try(s: &Stmt) -> bool {
    match s {
        Stmt::Try { .. } => true,
        Stmt::Match { cases, .. } => cases.iter().any(|c| c.body.iter().any(stmt_has_try)),
        Stmt::If { body, orelse, .. } => {
            body.iter().any(stmt_has_try) || orelse.iter().any(stmt_has_try)
        }
        Stmt::While { body, .. } => body.iter().any(stmt_has_try),
        Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => body.iter().any(stmt_has_try),
        Stmt::With { body, .. } => body.iter().any(stmt_has_try),
        _ => false,
    }
}

pub(crate) fn is_num_arith(t: &Ty) -> bool {
    matches!(t, Ty::Int | Ty::Float | Ty::Bool)
}

pub(crate) fn as_f64_code(ty: &Ty, code: &str) -> String {
    match ty {
        Ty::Float => format!("(({}) as f64)", code),
        Ty::Bool => format!("((({}) as i64) as f64)", code),
        _ => format!("(({}) as f64)", code),
    }
}

pub(crate) fn arith_kind_int(t: &Ty) -> bool {
    matches!(t, Ty::Int | Ty::Bool)
}

pub(crate) fn as_i64_code(ty: &Ty, code: &str) -> String {
    match ty {
        Ty::Bool => format!("(({}) as i64)", code),
        _ => format!("({})", code),
    }
}

pub(crate) fn bin_sym(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::FloorDiv => "//",
        BinOp::Mod => "%",
        BinOp::Pow => "**",
        BinOp::BitOr => "|",
        BinOp::BitAnd => "&",
        BinOp::BitXor => "^",
        BinOp::MatMul => "@",
    }
}

pub(crate) fn has_yield(stmts: &[Stmt]) -> bool {
    stmts_have_yield(stmts)
}

pub(crate) fn always_returns(stmts: &[Stmt]) -> bool {
    for s in stmts {
        match s {
            Stmt::Return(_) => return true,
            Stmt::If { body, orelse, .. } => {
                if !orelse.is_empty() && always_returns(body) && always_returns(orelse) {
                    return true;
                }
            }
            Stmt::Try { body, handlers, .. } => {
                if !handlers.is_empty()
                    && always_returns(body)
                    && handlers.iter().all(|h| always_returns(&h.body))
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// هل الجملة بتنتهي حتمًا (return/raise/break/continue)؟ اللي بعدها في نفس
/// البلوك كود ميت.
pub(crate) fn is_dead_after(s: &Stmt) -> bool {
    matches!(
        s,
        Stmt::Return(_) | Stmt::Break | Stmt::Continue | Stmt::Raise { .. }
    )
}

pub fn generate(stmts: &[Stmt]) -> Result<String, String> {
    generate_with_options(stmts, true)
}

pub fn generate_with_options(stmts: &[Stmt], optimize: bool) -> Result<String, String> {
    generate_collect(stmts, optimize, 20).map_err(|es| es.join("\n"))
}

/// Generate Rust while collecting semantic errors across statements (up to
/// `max_errors`) instead of stopping at the first one.
pub fn generate_collect(
    stmts: &[Stmt],
    optimize: bool,
    max_errors: usize,
) -> Result<String, Vec<String>> {
    generate_collect_full(stmts, optimize, max_errors, false, &[], &[], "main.py")
}

/// Full codegen entry point used by `convert_file_opts`: adds lenient-stub
/// mode, verbatim raw-rust blocks and functions marked `# qantara: rust-fn`.
pub(crate) struct GeneratedParts {
    pub body: String,
    pub helpers: String,
    pub uses_external_http: bool,
}

#[allow(clippy::too_many_arguments)]
fn generate_full_parts(
    stmts: &[Stmt],
    optimize: bool,
    max_errors: usize,
    lenient: bool,
    raw_blocks: &[String],
    rust_fns: &[String],
    label: &str,
) -> Result<GeneratedParts, Vec<String>> {
    let max_errors = max_errors.max(1);
    let hoisted = match crate::hoist::hoist_local_functions_opt(stmts, lenient) {
        Ok(v) => v,
        Err(e) => return Err(vec![e]),
    };
    let remapped = crate::stdlib2::remap_imports(&hoisted);
    let mut expanded = match crate::stdlib2::expand_namedtuples(&remapped) {
        Ok(v) => v,
        Err(e) => return Err(vec![e]),
    };
    rename_kw_stmts(&mut expanded);
    let filtered_storage: Vec<Stmt>;
    let stmts: &[Stmt] = if lenient {
        let mut v = expanded.clone();
        strip_unsupported_defaults(&mut v);
        v.retain(|s| match s {
            Stmt::Import { module, .. } => {
                if let Some(msg) = crate::types::module_refusal(module) {
                    eprintln!("{}: warning[E010]: {}", label, msg);
                    false
                } else if SUPPORTED_MODULES.contains(&module.as_str()) {
                    true
                } else {
                    eprintln!(
                        "{}: warning[E010]: unsupported import '{}' skipped",
                        label, module
                    );
                    false
                }
            }
            Stmt::FromImport { module, .. } => {
                if let Some(msg) = crate::types::module_refusal(module) {
                    eprintln!("{}: warning[E010]: {}", label, msg);
                    false
                } else if module == "__future__" || SUPPORTED_MODULES.contains(&module.as_str()) {
                    true
                } else {
                    eprintln!(
                        "{}: warning[E010]: unsupported import '{}' skipped",
                        label, module
                    );
                    false
                }
            }
            _ => true,
        });
        let class_names: HashSet<String> = v
            .iter()
            .filter_map(|s| match s {
                Stmt::ClassDef { name, .. } => Some(name.clone()),
                _ => None,
            })
            .collect();
        for s in &mut v {
            let mut clear_base = false;
            if let Stmt::ClassDef { name, base, .. } = &*s {
                if let Some(b) = base.clone() {
                    if !class_names.contains(&b) && !is_builtin_exception(&b) {
                        eprintln!(
                            "{}: warning[E010]: class '{}' base '{}' is not available; treated as no base",
                            label, name, b
                        );
                        clear_base = true;
                    }
                }
            }
            if clear_base {
                if let Stmt::ClassDef { base, .. } = s {
                    *base = None;
                }
            }
        }
        filtered_storage = v;
        &filtered_storage
    } else {
        &expanded
    };
    let info = match crate::types::collect_program_with_lenient(stmts, lenient) {
        Ok(i) => i,
        Err(e) => return Err(vec![e]),
    };
    let mut g = Gen {
        env: HashMap::new(),
        declared: HashSet::new(),
        funcs: info.funcs,
        classes: info.classes,
        class_order: info.class_order,
        modules: info.modules,
        out: String::new(),
        indent: 0,
        tmp: 0,
        cur_ret: Ty::Unit,
        cur_class: None,
        init_field_values: None,
        uses_try: false,
        partials: HashMap::new(),
        cur_def_class: None,
        gen_buf: None,
        gen_elem: None,
        exc_stack: Vec::new(),
        optimize,
        errors: Vec::new(),
        max_errors,
        lenient,
        warnings: Vec::new(),
        qval: HashSet::new(),
        skipped_classes: HashSet::new(),
        module_consts: HashMap::new(),
        ref_params: HashSet::new(),
        source_label: label.to_string(),
    };
    g.uses_try = stmts.iter().any(stmt_has_try) || {
        fn func_has_try(s: &Stmt) -> bool {
            match s {
                Stmt::FuncDef { body, .. } => body.iter().any(stmt_has_try),
                Stmt::ClassDef { body, .. } => body.iter().any(func_has_try),
                _ => false,
            }
        }
        stmts.iter().any(func_has_try)
    };
    {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for st in stmts {
            match st {
                Stmt::Assign { name, .. } | Stmt::AnnAssign { name, .. } => {
                    *counts.entry(name.clone()).or_insert(0) += 1;
                }
                _ => {}
            }
        }
        fn lit(item: &Expr) -> Option<(Ty, String)> {
            match item {
                Expr::Int(n) => Some((Ty::Int, format!("{}i64", n))),
                Expr::Float(f) => Some((Ty::Float, format!("{:?}f64", f))),
                Expr::Bool(b) => Some((Ty::Bool, if *b { "true".to_string() } else { "false".to_string() })),
                Expr::Unary { op: crate::ast::UnOp::Neg, e } => {
                    let (t, c) = lit(e)?;
                    Some((t, format!("-({})", c)))
                }
                _ => None,
            }
        }
        for st in stmts {
            match st {
                Stmt::Assign { name, value } | Stmt::AnnAssign { name, default: Some(value), .. } => {
                    if counts.get(name).copied().unwrap_or(0) == 1 {
                        if let Some((t, c)) = lit(value) {
                            g.module_consts.insert(name.clone(), (t, c));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let order = g.class_order.clone();
    for cname in &order {
        if !lenient && g.errors.len() >= g.max_errors {
            break;
        }
        let cls_stmt = stmts.iter().find(|s| {
            matches!(s, Stmt::ClassDef { name, .. } if name == cname)
        });
        if lenient {
            let saved_out = g.out.len();
            let saved_env = g.env.clone();
            let saved_decl = g.declared.clone();
            let saved_class = g.cur_class.clone();
            let saved_def = g.cur_def_class.clone();
            let saved_exc = g.exc_stack.clone();
            let saved_err = g.errors.len();
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                match cls_stmt {
                    Some(stmt) => {
                        g.try_stmt(stmt);
                    }
                    None => {
                        let info = g.classes.get(cname).cloned().unwrap();
                        g.try_class(&info);
                    }
                }
            }));
            let failed = match res {
                Ok(()) => {
                    if g.errors.len() > saved_err {
                        Some(g.errors[saved_err].clone())
                    } else {
                        None
                    }
                }
                Err(_) => Some("internal codegen error while translating class".to_string()),
            };
            if let Some(e) = failed {
                g.errors.truncate(saved_err);
                g.out.truncate(saved_out);
                g.env = saved_env;
                g.declared = saved_decl;
                g.cur_class = saved_class;
                g.cur_def_class = saved_def;
                g.exc_stack = saved_exc;
                g.skipped_classes.insert(cname.clone());
                g.warnings.push(format!("skipped class '{}': {}", cname, e));
                let info_stub = g.classes.get(cname).cloned();
                if let Some(info_stub) = info_stub {
                    g.emit_stub_class(cname, &info_stub);
                }
            }
        } else {
            match cls_stmt {
                Some(stmt) => {
                    g.try_stmt(stmt);
                }
                None => {
                    let info = g.classes.get(cname).cloned().unwrap();
                    g.try_class(&info);
                }
            }
        }
    }
    for s in stmts {
        if let Stmt::FuncDef { name, params, body, .. } = s {
            if rust_fns.iter().any(|n| n == name) {
                continue;
            }
            let pnames: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
            let mut penv: HashMap<String, Ty> = HashMap::new();
            for (k, (t, _)) in &g.module_consts {
                penv.insert(k.clone(), t.clone());
            }
            if let Some(sig) = g.funcs.get(name) {
                for (p, t) in params.iter().zip(sig.params.iter()) {
                    let pt = if p.vararg {
                        Ty::List(Box::new(t.clone()))
                    } else if p.varkw {
                        Ty::Dict(Box::new(Ty::Str), Box::new(t.clone()))
                    } else {
                        t.clone()
                    };
                    penv.insert(p.name.clone(), pt);
                }
            }
            let qv = qval::scan_qval_vars(body, &pnames, &penv, &g.funcs, &g.classes, &g.modules);
            g.qval = qv;
            if g.lenient {
                g.lenient_top_func(s);
                g.qval.clear();
                continue;
            }
        }
        if g.errors.len() >= g.max_errors {
            break;
        }
        if let Stmt::FuncDef { .. } = s {
            g.try_stmt(s);
            g.qval.clear();
        }
    }
    let main_body: Vec<Stmt> = stmts
        .iter()
        .filter(|s| {
            !matches!(
                s,
                Stmt::FuncDef { .. } | Stmt::ClassDef { .. } | Stmt::Import { .. } | Stmt::FromImport { .. }
            )
        })
        .cloned()
        .collect();
    let mq = qval::scan_qval_vars(&main_body, &[], &HashMap::new(), &g.funcs, &g.classes, &g.modules);
    g.qval = mq;
    g.out.push_str("fn main() {\n");
    g.indent = 1;
    g.declared.clear();
    g.env.clear();
    if g.uses_try {
        g.line("std::panic::set_hook(std::boxed::Box::new(|_| {}));");
    }
    g.hoist_ast_locals(&main_body);
    for s in stmts {
        if !lenient && g.errors.len() >= g.max_errors {
            break;
        }
        match s {
            Stmt::FuncDef { .. } | Stmt::ClassDef { .. } | Stmt::Import { .. }
            | Stmt::FromImport { .. } => {}
            _ => {
                if lenient {
                    let saved_out = g.out.len();
                    let saved_env = g.env.clone();
                    let saved_decl = g.declared.clone();
                    let saved_exc = g.exc_stack.clone();
                    let saved_qv = g.qval.clone();
                    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        g.gen_stmt(s)
                    }));
                    let failed = match res {
                        Ok(Ok(())) => None,
                        Ok(Err(e)) => Some(e),
                        Err(_) => Some(
                            "internal codegen error while translating this statement".to_string(),
                        ),
                    };
                    if let Some(e) = failed {
                        g.out.truncate(saved_out);
                        g.env = saved_env;
                        g.declared = saved_decl;
                        g.exc_stack = saved_exc;
                        g.qval = saved_qv;
                        g.warnings.push(format!("skipped top-level statement: {}", e));
                    }
                } else {
                    g.try_stmt(s);
                }
            }
        }
    }
    if !lenient && !g.errors.is_empty() {
        return Err(std::mem::take(&mut g.errors));
    }
    g.out.push_str("}\n");
    if !g.module_consts.is_empty() {
        let mut decls = String::new();
        let mut keys: Vec<&String> = g.module_consts.keys().collect();
        keys.sort();
        for k in keys {
            let (t, c) = &g.module_consts[k];
            decls.push_str(&format!("const __QCONST_{}: {} = {};\n", k, t.rust(), c));
        }
        let main_pos = g.out.find("\nfn main() {").map(|i| i + 1).unwrap_or(g.out.len());
        let tail = g.out.split_off(main_pos);
        g.out.push_str(&decls);
        g.out.push_str(&tail);
    }
    let body = std::mem::take(&mut g.out);
    if lenient {
        for w in &g.warnings {
            eprintln!("{}: warning[E010]: {}", label, w);
        }
    }
    let body = {
        let mut b = body;
        if !raw_blocks.is_empty() {
            let main_pos = match b.find("\nfn main() {") {
                Some(i) => i + 1,
                None if b.starts_with("fn main() {") => 0,
                None => b.len(),
            };
            let mut combined = String::new();
            combined.push_str(&b[..main_pos]);
            for blk in raw_blocks {
                combined.push_str("// raw-rust block (from '# qantara: raw-rust')\n");
                combined.push_str(blk);
                combined.push('\n');
            }
            combined.push_str(&b[main_pos..]);
            b = combined;
        }
        b
    };
    let helpers = shared::parts_helpers(&body);
    let uses_external_http = shared::body_uses_external_http(&body);
    Ok(GeneratedParts {
        body,
        helpers,
        uses_external_http,
    })
}

fn single_file_header(out: &mut String, uses_external_http: bool) {
    if uses_external_http {
        out.push_str("// Requires Cargo dependency: ureq = { version = \"2\", default-features = false, features = [\"tls\"] }\n");
        out.push_str("// Qantara itself is std-only; this generated crate carries the ureq dependency for HTTPS.\n");
    }
    out.push_str("#![allow(unused_mut, unused_variables, dead_code, unused_imports, non_snake_case, unreachable_patterns, unused_parens)]\n\n");
    out.push_str("use std::collections::{HashMap, BTreeSet, VecDeque};\n");
    out.push_str("use std::rc::Rc;\nuse std::cell::RefCell;\n");
    out.push_str("use std::io::Write;\n\n");
}

/// Single-file output: header + selected runtime helpers + program body.
fn assemble_single(parts: &GeneratedParts) -> String {
    let mut out = String::new();
    single_file_header(&mut out, parts.uses_external_http);
    out.push_str(&parts.helpers);
    out.push('\n');
    out.push_str(&parts.body);
    out
}

/// Project-mode module output (v0.52.0): the runtime helpers live once in
/// `crate::__qrt`, so the module only imports them and keeps its own body.
fn assemble_module(parts: &GeneratedParts) -> String {
    let mut out = String::new();
    out.push_str("#![allow(unused_mut, unused_variables, dead_code, unused_imports, non_snake_case, unreachable_patterns, unused_parens)]\n\n");
    out.push_str("use crate::__qrt::*;\n");
    out.push_str("use std::collections::{HashMap, BTreeSet, VecDeque};\n");
    out.push_str("use std::rc::Rc;\nuse std::cell::RefCell;\n");
    out.push_str("use std::io::Write;\n\n");
    out.push_str(&parts.body);
    out
}

/// Full codegen entry point used by `convert_file_opts`: adds lenient-stub
/// mode, verbatim raw-rust blocks and functions marked `# qantara: rust-fn`.
#[allow(clippy::too_many_arguments)]
pub fn generate_collect_full(
    stmts: &[Stmt],
    optimize: bool,
    max_errors: usize,
    lenient: bool,
    raw_blocks: &[String],
    rust_fns: &[String],
    label: &str,
) -> Result<String, Vec<String>> {
    let parts = generate_full_parts(
        stmts, optimize, max_errors, lenient, raw_blocks, rust_fns, label,
    )?;
    Ok(assemble_single(&parts))
}

/// Project-mode module codegen (v0.52.0): emits the program body only and
/// imports the shared runtime module `crate::__qrt`.
#[allow(clippy::too_many_arguments)]
pub fn generate_module_only(
    stmts: &[Stmt],
    optimize: bool,
    max_errors: usize,
    lenient: bool,
    raw_blocks: &[String],
    rust_fns: &[String],
    label: &str,
) -> Result<String, Vec<String>> {
    let parts = generate_full_parts(
        stmts, optimize, max_errors, lenient, raw_blocks, rust_fns, label,
    )?;
    Ok(assemble_module(&parts))
}

/// Union of the runtime helpers needed by every Python module in a project
/// (v0.52.0), emitted once as `src/__qrt.rs` with all items public.
pub fn shared_runtime_for_bodies(bodies: &[String]) -> String {
    shared::shared_runtime(bodies)
}

pub(crate) fn escape_str_lit(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

pub(crate) fn escape_fmt(s: &str) -> String {
    s.replace('{', "{{").replace('}', "}}")
}

pub(crate) fn pattern_captures(p: &Pattern, out: &mut Vec<String>) {
    match p {
        Pattern::Capture(n) => out.push(n.clone()),
        Pattern::Seq(items) => {
            for it in items {
                pattern_captures(it, out);
            }
        }
        Pattern::Class { fields, .. } => {
            for (_, q) in fields {
                pattern_captures(q, out);
            }
        }
        _ => {}
    }
}

impl Gen {
    pub(crate) fn param_decl(
        &self,
        name: &str,
        elem: &Ty,
        vararg: bool,
        varkw: bool,
        mut_ref: bool,
    ) -> String {
        if vararg {
            format!("mut {}: Vec<{}>", name, self.sig_rust(elem))
        } else if varkw {
            format!("mut {}: HashMap<String, {}>", name, self.sig_rust(elem))
        } else if mut_ref {
            format!("mut {}: &mut {}", name, self.sig_rust(elem))
        } else {
            format!("mut {}: {}", name, self.sig_rust(elem))
        }
    }

    pub(crate) fn sig_rust(&self, t: &Ty) -> String {
        match t {
            Ty::Class(c) if !self.classes.contains_key(c) => "QVal".to_string(),
            Ty::List(i) => format!("Vec<{}>", self.sig_rust(i)),
            Ty::Set(i) => format!("BTreeSet<{}>", self.sig_rust(i)),
            Ty::Deque(i) => format!("VecDeque<{}>", self.sig_rust(i)),
            Ty::Dict(k, v) | Ty::DefaultDict(k, v) => {
                format!("HashMap<{}, {}>", self.sig_rust(k), self.sig_rust(v))
            }
            Ty::Counter(k) => format!("HashMap<{}, i64>", self.sig_rust(k)),
            Ty::Tuple(ts) => {
                if ts.is_empty() {
                    "()".to_string()
                } else if ts.len() == 1 {
                    format!("({},)", self.sig_rust(&ts[0]))
                } else {
                    let inner: Vec<String> = ts.iter().map(|x| self.sig_rust(x)).collect();
                    format!("({})", inner.join(", "))
                }
            }
            _ => t.rust(),
        }
    }

    pub(crate) fn fresh(&mut self, base: &str) -> String {
        self.tmp += 1;
        format!("{}_{}", base, self.tmp)
    }

    pub(crate) fn line(&mut self, s: &str) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
        self.out.push_str(s);
        self.out.push('\n');
    }

    pub(crate) fn record_err(&mut self, e: String) -> bool {
        if self.errors.len() < self.max_errors {
            self.errors.push(e);
        }
        self.errors.len() < self.max_errors
    }

    pub(crate) fn try_stmt(&mut self, s: &Stmt) -> bool {
        if self.errors.len() >= self.max_errors {
            return false;
        }
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.gen_stmt(s)));
        match res {
            Ok(Ok(())) => true,
            Ok(Err(e)) => self.record_err(e),
            Err(_) => self.record_err(
                "internal codegen error while translating this statement".to_string(),
            ),
        }
    }

    pub(crate) fn try_class(&mut self, info: &ClassInfo) -> bool {
        if self.errors.len() >= self.max_errors {
            return false;
        }
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.gen_class(info)
        }));
        match res {
            Ok(Ok(())) => true,
            Ok(Err(e)) => self.record_err(e),
            Err(_) => self.record_err(
                "internal codegen error while translating this class".to_string(),
            ),
        }
    }

    pub(crate) fn block(&mut self, body: &[Stmt]) -> Result<(), String> {
        self.indent += 1;
        let mut first_err: Option<String> = None;
        for s in body {
            if let Err(e) = self.gen_stmt(s) {
                first_err = Some(e);
                break;
            }
            if self.optimize && is_dead_after(s) {
                break;
            }
        }
        self.indent -= 1;
        match first_err {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    pub(crate) fn expr_ty(&self, e: &Expr) -> Result<Ty, String> {
        infer_ty(e, &self.env, &self.funcs, &self.classes, &self.modules)
    }

    pub(crate) fn copy_val(&self, ty: &Ty, code: String) -> String {
        if ty.needs_clone() {
            format!("({}).clone()", code)
        } else {
            code
        }
    }

    pub(crate) fn gen_cond(&mut self, e: &Expr) -> Result<String, String> {
        let t = self.expr_ty(e)?;
        if t == Ty::Unit {
            return Err("condition has no value".to_string());
        }
        match e {
            Expr::List(items) if items.is_empty() => return Ok("false".to_string()),
            Expr::Tuple(items) if items.is_empty() => return Ok("false".to_string()),
            Expr::Set(items) if items.is_empty() => return Ok("false".to_string()),
            Expr::Dict(pairs) if pairs.is_empty() => return Ok("false".to_string()),
            _ => {}
        }
        let code = self.gen_expr(e)?;
        if t == Ty::Bool {
            Ok(code)
        } else {
            Ok(format!("__qtruthy(&({}))", code))
        }
    }

    fn apply_hoist(&mut self, map: std::collections::BTreeMap<String, HoistVar>) {
        for (name, info) in map {
            if self.declared.contains(&name) {
                continue;
            }
            let should = info.first_non_none_depth.map(|d| d > 0).unwrap_or(false) || info.saw_none;
            if !should {
                continue;
            }
            let ty = info.ty.unwrap_or(Ty::QVal);
            let default = if ty == Ty::QVal {
                Some("qbool(false)".to_string())
            } else {
                ty.default_rust()
            };
            if ty == Ty::QVal {
                self.qval.insert(name.clone());
            }
            self.env.insert(name.clone(), ty.clone());
            self.declared.insert(name.clone());
            match default {
                Some(d) => self.line(&format!("let mut {}: {} = {};", name, ty.rust(), d)),
                None => self.line(&format!("let mut {}: {};", name, ty.rust())),
            }
        }
    }

    pub(crate) fn hoist_ast_locals(&mut self, body: &[Stmt]) {
        let mut map = std::collections::BTreeMap::new();
        let mut env = self.env.clone();
        let funcs = self.funcs.clone();
        let classes = self.classes.clone();
        let modules = self.modules.clone();
        scan_hoist_ast(body, 0, &mut env, &funcs, &classes, &modules, &mut map);
        self.apply_hoist(map);
    }

    pub(crate) fn hoist_ir_locals(&mut self, body: &[crate::ir::IrStmt]) {
        let mut map = std::collections::BTreeMap::new();
        let mut env = self.env.clone();
        let funcs = self.funcs.clone();
        let classes = self.classes.clone();
        let modules = self.modules.clone();
        scan_hoist_ir(body, 0, &mut env, &funcs, &classes, &modules, &mut map);
        self.apply_hoist(map);
    }

    pub(crate) fn gen_exit_code(&self, t: &Ty, c: String) -> Result<String, String> {
        let flush = "let _ = std::io::stdout().flush();";
        match t {
            Ty::Int => Ok(format!(
                "{{ let __code: i32 = (({}) as i32); {} std::process::exit(__code) }}",
                c, flush
            )),
            Ty::Bool => Ok(format!(
                "{{ let __code: i32 = if ({}) {{ 1 }} else {{ 0 }}; {} std::process::exit(__code) }}",
                c, flush
            )),
            Ty::Str => Ok(format!(
                "{{ let __msg: String = ({}).clone(); {} eprintln!(\"{{}}\", __msg); std::process::exit(1) }}",
                c, flush
            )),
            Ty::Float => Ok(format!(
                "{{ let __msg = ({}).to_string(); {} eprintln!(\"{{}}\", __msg); std::process::exit(1) }}",
                c, flush
            )),
            Ty::QVal => Ok(format!(
                "{{ let __v: QVal = ({}).clone(); {} match __v {{ QVal::Int(__i) => {{ std::process::exit(__i as i32) }} QVal::Bool(__b) => {{ std::process::exit(if __b {{ 1 }} else {{ 0 }}) }} QVal::Str(__s) => {{ eprintln!(\"{{}}\", __s); std::process::exit(1) }} QVal::Float(__f) => {{ eprintln!(\"{{}}\", __f); std::process::exit(1) }} _ => {{ std::process::exit(1) }} }} }}",
                c, flush
            )),
            Ty::Unit => Ok(format!("{{ {} std::process::exit(0) }}", flush)),
            _ => Ok(format!("{{ let __msg = format!(\"{{:?}}\", ({})); {} eprintln!(\"{{}}\", __msg); std::process::exit(1) }}", c, flush)),
        }
    }

    pub(crate) fn bind_var_line(&mut self, nm: &str, t: &Ty, val: String) -> Result<String, String> {
        if self.declared.contains(nm) {
            let old = self.env.get(nm).cloned().unwrap_or(Ty::Int);
            if old != *t {
                return Err(format!(
                    "variable '{}' changes type ({:?} -> {:?}); needs manual review",
                    nm, old, t
                ));
            }
            Ok(format!("{} = {};", nm, val))
        } else {
            self.env.insert(nm.to_string(), t.clone());
            self.declared.insert(nm.to_string());
            Ok(format!("let mut {}: {} = {};", nm, t.rust(), val))
        }
    }

    pub(crate) fn gen_pattern(
        &mut self,
        p: &Pattern,
        sty: &Ty,
        acc: &str,
    ) -> Result<(String, Vec<String>), String> {
        match p {
            Pattern::Wildcard => Ok(("true".to_string(), Vec::new())),
            Pattern::Capture(nm) => {
                let line = self.bind_var_line(nm, sty, format!("({}).clone()", acc))?;
                Ok(("true".to_string(), vec![line]))
            }
            Pattern::Int(v) => {
                if *sty != Ty::Int {
                    return Err(format!(
                        "match pattern type mismatch: subject is {:?}, pattern is int",
                        sty
                    ));
                }
                Ok((format!("(({}) == {}i64)", acc, v), Vec::new()))
            }
            Pattern::Float(v) => {
                if *sty != Ty::Float && *sty != Ty::Int {
                    return Err(format!(
                        "match pattern type mismatch: subject is {:?}, pattern is float",
                        sty
                    ));
                }
                Ok((
                    format!("((({}) as f64) == {:?}f64)", acc, v),
                    Vec::new(),
                ))
            }
            Pattern::Str(s) => {
                if *sty != Ty::Str {
                    return Err(format!(
                        "match pattern type mismatch: subject is {:?}, pattern is str",
                        sty
                    ));
                }
                Ok((
                    format!("(({}).as_str() == \"{}\")", acc, escape_str_lit(s)),
                    Vec::new(),
                ))
            }
            Pattern::Bool(b) => {
                if *sty != Ty::Bool {
                    return Err(format!(
                        "match pattern type mismatch: subject is {:?}, pattern is bool",
                        sty
                    ));
                }
                Ok((
                    format!("(({}) == {})", acc, if *b { "true" } else { "false" }),
                    Vec::new(),
                ))
            }
            Pattern::None => Ok((format!("__qis_none(&({}))", acc), Vec::new())),
            Pattern::Value(p) => {
                let path_expr: Expr = {
                    let parts: Vec<&str> = p.split('.').collect();
                    let mut e = Expr::Name(parts[0].to_string());
                    for seg in &parts[1..] {
                        e = Expr::Attr { obj: Box::new(e), name: seg.to_string() };
                    }
                    e
                };
                let rhs = self.gen_expr(&path_expr)?;
                let rt = self.expr_ty(&path_expr)?;
                let eq = if *sty == Ty::QVal || rt == Ty::QVal {
                    format!("__qval_eq({}, {})", self.qval_ref(sty, acc), self.qval_ref(&rt, &rhs))
                } else {
                    format!("(({}) == ({}))", acc, rhs)
                };
                Ok((eq, Vec::new()))
            }
            Pattern::TypeCapture { name, inner, .. } => {
                let ok_ty = match name.as_str() {
                    "int" => *sty == Ty::Int,
                    "float" => *sty == Ty::Float || *sty == Ty::Int,
                    "str" => *sty == Ty::Str,
                    "bool" => *sty == Ty::Bool,
                    _ => true,
                };
                let (c, b) = self.gen_pattern(inner, sty, acc)?;
                if ok_ty { Ok((c, b)) } else { Ok((format!("false && ({})", c), b)) }
            }
            Pattern::Seq(items) => match sty {
                Ty::List(inner) => {
                    let mut conds: Vec<String> = vec![format!("(({}).len() == {})", acc, items.len())];
                    let mut binds: Vec<String> = Vec::new();
                    for (i, p2) in items.iter().enumerate() {
                        let (c, b) =
                            self.gen_pattern(p2, inner, &format!("({})[{}].clone()", acc, i))?;
                        conds.push(c);
                        binds.extend(b);
                    }
                    Ok((format!("({})", conds.join(" && ")), binds))
                }
                Ty::Tuple(ts) => {
                    if ts.len() != items.len() {
                        return Err(format!(
                            "match pattern has {} element(s) but subject tuple has {}; tuple patterns must have the same length",
                            items.len(),
                            ts.len()
                        ));
                    }
                    let mut conds: Vec<String> = Vec::new();
                    let mut binds: Vec<String> = Vec::new();
                    for (i, p2) in items.iter().enumerate() {
                        let (c, b) =
                            self.gen_pattern(p2, &ts[i], &format!("({}).{}.clone()", acc, i))?;
                        conds.push(c);
                        binds.extend(b);
                    }
                    let cond = if conds.is_empty() {
                        "true".to_string()
                    } else {
                        format!("({})", conds.join(" && "))
                    };
                    Ok((cond, binds))
                }
                _ => Err(format!(
                    "match pattern type mismatch: subject is {:?}, pattern is a sequence",
                    sty
                )),
            },
            Pattern::Class { name, fields } => match sty {
                Ty::Class(cname) => {
                    let mut ok = cname == name;
                    if !ok {
                        let mut cur = self
                            .classes
                            .get(cname)
                            .and_then(|i| i.base.clone());
                        while let Some(b) = cur {
                            if &b == name {
                                ok = true;
                                break;
                            }
                            cur = self.classes.get(&b).and_then(|i| i.base.clone());
                        }
                    }
                    if !ok {
                        return Err(format!(
                            "match pattern class '{}' does not match subject class '{}'",
                            name, cname
                        ));
                    }
                    let info = self
                        .classes
                        .get(cname)
                        .cloned()
                        .ok_or_else(|| format!("unknown class '{}'", cname))?;
                    let mut conds: Vec<String> = Vec::new();
                    let mut binds: Vec<String> = Vec::new();
                    for (fname, p2) in fields {
                        let fty = info
                            .fields
                            .iter()
                            .find(|(n, _)| n == fname)
                            .map(|(_, t)| t.clone())
                            .ok_or_else(|| {
                                format!(
                                    "class '{}' has no field '{}' for class pattern",
                                    cname, fname
                                )
                            })?;
                        let (c, b) = self.gen_pattern(
                            p2,
                            &fty,
                            &format!("({}).borrow().{}.clone()", acc, member_ident(fname)),
                        )?;
                        conds.push(c);
                        binds.extend(b);
                    }
                    let cond = if conds.is_empty() {
                        "true".to_string()
                    } else {
                        format!("({})", conds.join(" && "))
                    };
                    Ok((cond, binds))
                }
                _ => Err(format!(
                    "match pattern type mismatch: subject is {:?}, pattern is class '{}'",
                    sty, name
                )),
            },
        }
    }

    pub(crate) fn gen_bound(&mut self, params: &[Ty], bound: &BoundCall) -> Result<Vec<String>, String> {
        Ok(self.gen_bound_muts(params, &[], bound)?.0)
    }

    pub(crate) fn gen_bound_muts(
        &mut self,
        params: &[Ty],
        mut_flags: &[bool],
        bound: &BoundCall,
    ) -> Result<(Vec<String>, Vec<String>), String> {
        let mut parts: Vec<String> = Vec::new();
        let mut pre: Vec<String> = Vec::new();
        for (i, slot) in bound.slots.iter().enumerate() {
            match slot {
                BoundArg::One(e) => {
                    let t = params[i].clone();
                    let at = self.expr_ty(e)?;
                    let want_mut = mut_flags.get(i).copied().unwrap_or(false);
                    if want_mut {
                        if let Expr::Name(n) = e {
                            if self.env.contains_key(n) && at == t {
                                if self.ref_params.contains(n) {
                                    parts.push(n.clone());
                                } else {
                                    parts.push(format!("&mut {}", n));
                                }
                                continue;
                            }
                        }
                        let code = self.gen_expr(e)?;
                        let conv = self.coerce_value(&t, &at, code, "argument")?;
                        let tmp = self.fresh("__qarg");
                        pre.push(format!("let mut {}: {} = {};", tmp, t.rust(), conv));
                        parts.push(format!("&mut {}", tmp));
                        continue;
                    }
                    let code = self.gen_expr(e)?;
                    parts.push(self.coerce_value(&t, &at, code, "argument")?);
                }
                BoundArg::Many(es) => {
                    let et = params[i].clone();
                    let mut items: Vec<String> = Vec::new();
                    for e in es {
                        let at = self.expr_ty(e)?;
                        let code = self.gen_expr(e)?;
                        items.push(self.coerce_value(&et, &at, code, "argument")?);
                    }
                    parts.push(format!("vec![{}]", items.join(", ")));
                }
                BoundArg::DefaultNone => {
                    let t = params[i].clone();
                    let v = if t == Ty::QVal {
                        "QVal::None".to_string()
                    } else {
                        t.default_rust().unwrap_or_else(|| "QVal::None".to_string())
                    };
                    parts.push(v);
                }
                BoundArg::KwMap(splat) => {
                    let at = self.expr_ty(splat)?;
                    let code = self.gen_expr(splat)?;
                    let target = params[i].clone();
                    let val_t = match &at {
                        Ty::Dict(_, v) => (**v).clone(),
                        _ => Ty::QVal,
                    };
                    if val_t == target {
                        parts.push(self.copy_val(&target, code));
                    } else {
                        let conv = self.coerce_value(&target, &val_t, "v".to_string(), "kwarg")?;
                        parts.push(format!(
                            "(({}).into_iter().map(|(k, v)| (k, {})).collect::<HashMap<String, {}>>())",
                            code, conv, target.rust()
                        ));
                    }
                }
                BoundArg::Kw(pairs, kt) => {
                    let mut body = format!(
                        "{{ let mut __qkw: HashMap<String, {}> = HashMap::new();",
                        kt.rust()
                    );
                    for (k, v) in pairs {
                        let code = self.gen_expr(v)?;
                        let at = self.expr_ty(v)?;
                        let val = self.coerce_value(kt, &at, code, "kwarg")?;
                        body.push_str(&format!(
                            " __qkw.insert(\"{}\".to_string(), {});",
                            escape_str_lit(k),
                            val
                        ));
                    }
                    body.push_str(" __qkw }");
                    parts.push(body);
                }
            }
        }
        Ok((parts, pre))
    }

    pub(crate) fn gen_args_typed(&mut self, args: &[Expr], tys: &[Ty]) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let target = if i < tys.len() {
                tys[i].clone()
            } else {
                self.expr_ty(a)?
            };
            let actual = self.expr_ty(a)?;
            let code = self.gen_expr(a)?;
            out.push(self.coerce_value(&target, &actual, code, "argument")?);
        }
        Ok(out)
    }

    pub(crate) fn to_vec_expr(&mut self, e: &Expr, t: &Ty) -> Result<String, String> {
        let code = self.gen_expr(e)?;
        match t {
            Ty::List(inner) => Ok(format!("({}).clone()", code)),
            Ty::Set(inner) => Ok(format!(
                "({}).iter().cloned().collect::<Vec<{}>>()",
                code,
                inner.rust()
            )),
            Ty::Deque(inner) => Ok(format!(
                "({}).iter().cloned().collect::<Vec<{}>>()",
                code,
                inner.rust()
            )),
            Ty::Str => Ok(format!(
                "({}).chars().map(|__c| __c.to_string()).collect::<Vec<String>>()",
                code
            )),
            Ty::Dict(k, _) | Ty::DefaultDict(k, _) | Ty::Counter(k) => Ok(format!(
                "{{ let mut __ks: Vec<{}> = ({}.clone()).keys().cloned().collect(); __ks.sort(); __ks }}",
                k.rust(),
                code
            )),
            Ty::File => Ok(format!("({}).__lines()", code)),
            Ty::Tuple(ts) => {
                if ts.is_empty() {
                    return Err("for loop over an empty tuple has no element type".to_string());
                }
                let first = &ts[0];
                if !ts.iter().all(|x| x == first) {
                    return Err("for loop over a mixed tuple is not supported".to_string());
                }
                let mut parts = Vec::new();
                for i in 0..ts.len() {
                    parts.push(format!("({}).{}.clone()", code, i));
                }
                Ok(format!("vec![{}]", parts.join(", ")))
            }
            _ => Err(format!("for loop over this type is not supported: {:?}", t)),
        }
    }

}
