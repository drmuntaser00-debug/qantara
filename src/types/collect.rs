use std::collections::HashMap;

use super::{compute_mut_params, merge_decl_ty};

use crate::ast::{BinOp, CmpOp, Expr, FStrPart, Param, Pattern, Stmt, UnOp};

use super::*;

fn merge_prim_or_qval(a: &Ty, b: &Ty) -> Option<Ty> {
    if a == b {
        Some(a.clone())
    } else if is_prim_or_qval(a) && is_prim_or_qval(b) {
        Some(Ty::QVal)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Program-wide collection: function signatures, class info, imports.
// ---------------------------------------------------------------------------
fn merge_env_types(dst: &mut HashMap<String, Ty>, other: &HashMap<String, Ty>) {
    for (k, v) in other.iter() {
        match dst.get(k).cloned() {
            None => {
                dst.insert(k.clone(), v.clone());
            }
            Some(prev) => {
                if prev != *v {
                    if is_prim_or_qval(&prev) && is_prim_or_qval(v) {
                        dst.insert(k.clone(), Ty::QVal);
                    } else if prev == Ty::QVal || *v == Ty::QVal {
                        dst.insert(k.clone(), Ty::QVal);
                    }
                }
            }
        }
    }
}

fn scan_self_assigns(
    stmts: &[Stmt],
    top: bool,
    top_out: &mut Vec<(String, Expr)>,
    names: &mut Vec<String>,
) {
    for st in stmts {
        match st {
            Stmt::AttrAssign {
                obj: Expr::Name(n),
                attr,
                value,
            } if n == "self" => {
                if !names.iter().any(|x| x == attr) {
                    names.push(attr.clone());
                }
                if top {
                    top_out.push((attr.clone(), value.clone()));
                }
            }
            Stmt::If { body, orelse, .. } => {
                scan_self_assigns(body, false, top_out, names);
                scan_self_assigns(orelse, false, top_out, names);
            }
            Stmt::While { body, .. } => scan_self_assigns(body, false, top_out, names),
            Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => {
                scan_self_assigns(body, false, top_out, names)
            }
            Stmt::Try {
                body,
                handlers,
                orelse,
                finally,
            } => {
                scan_self_assigns(body, false, top_out, names);
                for h in handlers {
                    scan_self_assigns(&h.body, false, top_out, names);
                }
                scan_self_assigns(orelse, false, top_out, names);
                scan_self_assigns(finally, false, top_out, names);
            }
            Stmt::Match { cases, .. } => {
                for c in cases {
                    scan_self_assigns(&c.body, false, top_out, names);
                }
            }
            Stmt::With { body, .. } => scan_self_assigns(body, false, top_out, names),
            _ => {}
        }
    }
}

pub(crate) struct RawClass {
    is_dataclass: bool,
    name: String,
    base: Option<String>,
    init_params: Vec<String>,
    init_annots: Vec<Option<String>>,
    init_defaults: Vec<Option<DefVal>>,
    init_vararg: Option<usize>,
    init_varkw: Option<usize>,
    init_kwonly: Vec<bool>,
    init_inits: Vec<(String, Expr)>,
    super_call: Option<Vec<Expr>>,
    init_own: bool,
    init_body: Option<Vec<Stmt>>,
    methods: Vec<MethodDef>,
    static_methods: Vec<MethodDef>,
    consts: Vec<(String, Expr)>,
}

fn param_hint_from_body(body: &[Stmt], pname: &str) -> Option<Ty> {
    fn check_expr(e: &Expr, pname: &str) -> Option<Ty> {
        match e {
            Expr::MethodCall { obj, name, args, kwargs } => {
                if matches!(&**obj, Expr::Name(n) if n == pname)
                    && matches!(name.as_str(), "route" | "get" | "post" | "run" | "app_context")
                {
                    return Some(Ty::Shim("QFlask".to_string()));
                }
                if let Some(t) = check_expr(obj, pname) { return Some(t); }
                for a in args {
                    if let Some(t) = check_expr(a, pname) { return Some(t); }
                }
                for (_, v) in kwargs {
                    if let Some(t) = check_expr(v, pname) { return Some(t); }
                }
                None
            }
            Expr::Attr { obj, name } => {
                if matches!(&**obj, Expr::Name(n) if n == pname)
                    && matches!(name.as_str(), "config" | "cli")
                {
                    return Some(Ty::Shim("QFlask".to_string()));
                }
                check_expr(obj, pname)
            }
            Expr::Call { args, kwargs, .. } => {
                for a in args {
                    if let Some(t) = check_expr(a, pname) { return Some(t); }
                }
                for (_, v) in kwargs {
                    if let Some(t) = check_expr(v, pname) { return Some(t); }
                }
                None
            }
            Expr::Bin { l, r, .. } | Expr::BoolOp { l, r, .. } | Expr::Compare { l, r, .. } => {
                check_expr(l, pname).or_else(|| check_expr(r, pname))
            }
            Expr::Unary { e, .. } => check_expr(e, pname),
            Expr::List(items) | Expr::Tuple(items) | Expr::Set(items) => {
                items.iter().find_map(|x| check_expr(x, pname))
            }
            Expr::Dict(pairs) => pairs.iter().find_map(|(k, v)| check_expr(k, pname).or_else(|| check_expr(v, pname))),
            Expr::Index { obj, idx } => check_expr(obj, pname).or_else(|| check_expr(idx, pname)),
            Expr::Slice { obj, start, stop, step } => check_expr(obj, pname)
                .or_else(|| start.as_ref().and_then(|x| check_expr(x, pname)))
                .or_else(|| stop.as_ref().and_then(|x| check_expr(x, pname)))
                .or_else(|| step.as_ref().and_then(|x| check_expr(x, pname))),
            Expr::FStr(parts) => parts.iter().find_map(|p| match p {
                FStrPart::Expr { expr, .. } => check_expr(expr, pname),
                _ => None,
            }),
            Expr::Lambda { body, .. } => check_expr(body, pname),
            _ => None,
        }
    }
    fn check_stmts(stmts: &[Stmt], pname: &str) -> Option<Ty> {
        for s in stmts {
            let found = match s {
                Stmt::Assign { value, .. } | Stmt::TupleAssign { value, .. } => check_expr(value, pname),
                Stmt::AnnAssign { default: Some(e), .. } => check_expr(e, pname),
                Stmt::AttrAssign { obj, value, .. } => check_expr(obj, pname).or_else(|| check_expr(value, pname)),
                Stmt::IndexAssign { obj, idx, value } => check_expr(obj, pname).or_else(|| check_expr(idx, pname)).or_else(|| check_expr(value, pname)),
                Stmt::AugAssign { target, value, .. } => check_expr(target, pname).or_else(|| check_expr(value, pname)),
                Stmt::ExprStmt(e) | Stmt::Assert(e) | Stmt::Yield(e) => check_expr(e, pname),
                Stmt::Return(Some(e)) => check_expr(e, pname),
                Stmt::Raise { msg: Some(e), .. } => check_expr(e, pname),
                Stmt::If { cond, body, orelse } => check_expr(cond, pname)
                    .or_else(|| check_stmts(body, pname))
                    .or_else(|| check_stmts(orelse, pname)),
                Stmt::While { cond, body } => check_expr(cond, pname).or_else(|| check_stmts(body, pname)),
                Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => check_stmts(body, pname),
                Stmt::With { path, body, .. } => check_expr(path, pname).or_else(|| check_stmts(body, pname)),
                Stmt::Try { body, handlers, orelse, finally } => check_stmts(body, pname)
                    .or_else(|| handlers.iter().find_map(|h| check_stmts(&h.body, pname)))
                    .or_else(|| check_stmts(orelse, pname))
                    .or_else(|| check_stmts(finally, pname)),
                _ => None,
            };
            if found.is_some() { return found; }
        }
        None
    }
    check_stmts(body, pname)
}

pub(crate) fn collect_pattern_captures(
    p: &Pattern,
    t: &Ty,
    classes: &HashMap<String, ClassInfo>,
    env: &mut HashMap<String, Ty>,
) {
    match p {
        Pattern::Capture(n) => {
            env.insert(n.clone(), t.clone());
        }
        Pattern::Seq(items) => match t {
            Ty::List(inner) => {
                for it in items {
                    collect_pattern_captures(it, inner, classes, env);
                }
            }
            Ty::Tuple(ts) => {
                for (i, it) in items.iter().enumerate() {
                    if let Some(et) = ts.get(i) {
                        collect_pattern_captures(it, et, classes, env);
                    }
                }
            }
            _ => {}
        },
        Pattern::TypeCapture { inner, .. } => {
            collect_pattern_captures(inner, t, classes, env);
        }
        Pattern::Class { name, fields } => {
            if let Ty::Class(cname) = t {
                if let Some(info) = classes.get(cname).or_else(|| classes.get(name)) {
                    for (f, q) in fields {
                        if let Some((_, ft)) = info.fields.iter().find(|(n, _)| n == f) {
                            collect_pattern_captures(q, ft, classes, env);
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

fn merge_call_ty(a: &Ty, b: &Ty) -> Ty {
    if a == b {
        return a.clone();
    }
    if let Some(m) = merge_prim_or_qval(a, b) {
        return m;
    }
    match (a, b) {
        (Ty::Int, other) | (other, Ty::Int) => other.clone(),
        (Ty::List(x), Ty::List(y)) => Ty::List(Box::new(merge_call_ty(x, y))),
        (Ty::List(inner), other) if **inner == Ty::QVal => other.clone(),
        (other, Ty::List(inner)) if **inner == Ty::QVal => other.clone(),
        _ => a.clone(),
    }
}

pub(crate) struct Scan<'a> {
    funcs: &'a HashMap<String, FuncSig>,
    classes: &'a HashMap<String, ClassInfo>,
    modules: &'a ModuleEnv,
    func_calls: HashMap<String, Vec<Option<Ty>>>,
    ctor_calls: HashMap<String, Vec<Option<Ty>>>,
    method_calls: HashMap<(String, String), Vec<Option<Ty>>>,
    func_kws: HashMap<String, Vec<Option<Ty>>>,
    ctor_kws: HashMap<String, Vec<Option<Ty>>>,
    method_kws: HashMap<(String, String), Vec<Option<Ty>>>,
}

impl<'a> Scan<'a> {
    fn ty(&self, e: &Expr, env: &HashMap<String, Ty>) -> Option<Ty> {
        infer_ty(e, env, self.funcs, self.classes, self.modules).ok()
    }

    fn walk_expr(&mut self, e: &Expr, env: &HashMap<String, Ty>) {
        match e {
            Expr::Call { name, args, kwargs } => {
                let tys: Vec<Option<Ty>> = args.iter().map(|a| self.ty(a, env)).collect();
                let kwtys: Vec<Option<Ty>> = kwargs.iter().map(|(_, v)| self.ty(v, env)).collect();
                if self.classes.contains_key(name) {
                    if let Some(info) = self.classes.get(name).cloned() {
                        let n = info.init_args.len();
                        let mut slots: Vec<Option<Ty>> = vec![None; n];
                        let mut i_arg = 0usize;
                        for t in &tys {
                            while i_arg < n
                                && (Some(i_arg) == info.init_vararg
                                    || Some(i_arg) == info.init_varkw
                                    || info.init_kwonly.get(i_arg).copied().unwrap_or(false))
                            {
                                i_arg += 1;
                            }
                            if i_arg < n {
                                slots[i_arg] = t.clone();
                                i_arg += 1;
                            } else if let Some(vi) = info.init_vararg {
                                slots[vi] = t.clone();
                            }
                        }
                        let mut kw_left: Vec<Option<Ty>> = Vec::new();
                        for ((k, _), t) in kwargs.iter().zip(kwtys.iter()) {
                            let j = (0..n).find(|i| {
                                Some(*i) != info.init_vararg
                                    && Some(*i) != info.init_varkw
                                    && info.init_params.get(*i).map(|x| x == k).unwrap_or(false)
                            });
                            if let Some(j) = j {
                                slots[j] = t.clone();
                            } else if info.init_varkw.is_some() {
                                kw_left.push(t.clone());
                            }
                        }
                        let entry = self
                            .ctor_calls
                            .entry(name.clone())
                            .or_insert_with(|| vec![None; n]);
                        if entry.len() < n {
                            entry.resize(n, None);
                        }
                        for i in 0..n {
                            if entry[i].is_none() {
                                entry[i] = slots[i].clone();
                            }
                        }
                        if info.init_varkw.is_some() {
                            self.ctor_kws.entry(name.clone()).or_default().extend(kw_left);
                        }
                    }
                } else if let Some(sig) = self.funcs.get(name).cloned() {
                    let n = sig.params.len();
                    let mut slots: Vec<Option<Ty>> = vec![None; n];
                    let mut i_arg = 0usize;
                    for t in &tys {
                        while i_arg < n
                            && (Some(i_arg) == sig.vararg
                                || Some(i_arg) == sig.varkw
                                || sig.kwonly.get(i_arg).copied().unwrap_or(false))
                        {
                            i_arg += 1;
                        }
                        if i_arg < n {
                            slots[i_arg] = t.clone();
                            i_arg += 1;
                        } else if let Some(vi) = sig.vararg {
                            slots[vi] = t.clone();
                        }
                    }
                    let mut kw_left: Vec<Option<Ty>> = Vec::new();
                    for ((k, _), t) in kwargs.iter().zip(kwtys.iter()) {
                        let j = (0..n).find(|i| {
                            Some(*i) != sig.vararg
                                && Some(*i) != sig.varkw
                                && sig.param_names.get(*i).map(|x| x == k).unwrap_or(false)
                        });
                        if let Some(j) = j {
                            slots[j] = t.clone();
                        } else if sig.varkw.is_some() {
                            kw_left.push(t.clone());
                        }
                    }
                    let merged: Vec<Option<Ty>> = (0..n)
                        .map(|i| {
                            let prev = self
                                .func_calls
                                .get(name)
                                .and_then(|v| v.get(i))
                                .cloned()
                                .flatten();
                            let cur = slots.get(i).cloned().flatten();
                            match (prev, cur) {
                                (None, x) => x,
                                (Some(a), None) => Some(a),
                                (Some(a), Some(b)) => {
                                    Some(merge_call_ty(&a, &b))
                                }
                            }
                        })
                        .collect();
                    self.func_calls.insert(name.clone(), merged);
                    if sig.varkw.is_some() {
                        self.func_kws.entry(name.clone()).or_default().extend(kw_left);
                    }
                }
                for a in args {
                    self.walk_expr(a, env);
                }
                for (_, v) in kwargs {
                    self.walk_expr(v, env);
                }
            }
            Expr::MethodCall { obj, name, args, kwargs } => {
                let recv_class: Option<String> = if let Some(Ty::Class(cname)) = self.ty(obj, env) {
                    Some(cname)
                } else if let Expr::Name(cn) = &**obj {
                    if !env.contains_key(cn) {
                        Some(cn.clone())
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(cname) = recv_class {
                    let mi = self
                        .classes
                        .get(&cname)
                        .and_then(|info| info.methods.get(name))
                        .cloned();
                    if let Some(mi) = mi {
                        let tys: Vec<Option<Ty>> = args.iter().map(|a| self.ty(a, env)).collect();
                        let kwtys: Vec<Option<Ty>> =
                            kwargs.iter().map(|(_, v)| self.ty(v, env)).collect();
                        let n = mi.params.len();
                        let mut slots: Vec<Option<Ty>> = vec![None; n];
                        let mut i_arg = 0usize;
                        for t in &tys {
                            while i_arg < n
                                && (Some(i_arg) == mi.def.vararg
                                    || Some(i_arg) == mi.def.varkw
                                    || mi.def.kwonly.get(i_arg).copied().unwrap_or(false))
                            {
                                i_arg += 1;
                            }
                            if i_arg < n {
                                slots[i_arg] = t.clone();
                                i_arg += 1;
                            } else if let Some(vi) = mi.def.vararg {
                                slots[vi] = t.clone();
                            }
                        }
                        let mut kw_left: Vec<Option<Ty>> = Vec::new();
                        for ((k, _), t) in kwargs.iter().zip(kwtys.iter()) {
                            let j = (0..n).find(|i| {
                                Some(*i) != mi.def.vararg
                                    && Some(*i) != mi.def.varkw
                                    && mi.def.params.get(*i).map(|x| x == k).unwrap_or(false)
                            });
                            if let Some(j) = j {
                                slots[j] = t.clone();
                            } else if mi.def.varkw.is_some() {
                                kw_left.push(t.clone());
                            }
                        }
                        let key = (cname.clone(), name.clone());
                        let entry = self
                            .method_calls
                            .entry(key.clone())
                            .or_insert_with(|| vec![None; n]);
                        if entry.len() < n {
                            entry.resize(n, None);
                        }
                        for i in 0..n {
                            if let Some(t) = slots[i].clone() {
                                entry[i] = match entry[i].clone() {
                                    None => Some(t),
                                    Some(prev) => Some(
                                        merge_call_ty(&prev, &t),
                                    ),
                                };
                            }
                        }
                        if mi.def.varkw.is_some() {
                            self.method_kws.entry(key).or_default().extend(kw_left);
                        }
                    }
                }
                self.walk_expr(obj, env);
                for a in args {
                    self.walk_expr(a, env);
                }
                for (_, v) in kwargs {
                    self.walk_expr(v, env);
                }
            }
            Expr::Bin { l, r, .. } | Expr::BoolOp { l, r, .. } | Expr::Compare { l, r, .. } => {
                self.walk_expr(l, env);
                self.walk_expr(r, env);
            }
            Expr::Unary { e, .. } => self.walk_expr(e, env),
            Expr::Attr { obj, .. } => self.walk_expr(obj, env),
            Expr::List(items) | Expr::Tuple(items) | Expr::Set(items) => {
                for it in items {
                    self.walk_expr(it, env);
                }
            }
            Expr::Dict(pairs) => {
                for (k, v) in pairs {
                    self.walk_expr(k, env);
                    self.walk_expr(v, env);
                }
            }
            Expr::Index { obj, idx } => {
                self.walk_expr(obj, env);
                self.walk_expr(idx, env);
            }
            Expr::Slice { obj, start, stop, step } => {
                self.walk_expr(obj, env);
                if let Some(x) = start {
                    self.walk_expr(x, env);
                }
                if let Some(x) = stop {
                    self.walk_expr(x, env);
                }
                if let Some(x) = step {
                    self.walk_expr(x, env);
                }
            }
            Expr::ListComp { elem, var, iter, cond } => {
                let is_range = matches!(&**iter, Expr::Call { name, kwargs, .. } if name == "range" && kwargs.is_empty());
                if is_range {
                    if let Expr::Call { args, .. } = &**iter {
                        for a in args { self.walk_expr(a, env); }
                    }
                } else {
                    self.walk_expr(iter, env);
                }
                let mut lenv = env.clone();
                let et = if is_range {
                    Some(Ty::Int)
                } else {
                    self.ty(iter, env).and_then(|x| elem_type_of_iter(&x))
                };
                if let Some(t) = et {
                    let vars: Vec<&str> = var
                        .split(',')
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                        .collect();
                    if vars.len() == 1 {
                        lenv.insert(vars[0].to_string(), t);
                    } else if let Ty::Tuple(ts) = &t {
                        for (v, ty) in vars.iter().zip(ts.iter()) {
                            lenv.insert((*v).to_string(), ty.clone());
                        }
                    }
                }
                self.walk_expr(elem, &lenv);
                if let Some(c) = cond {
                    self.walk_expr(c, &lenv);
                }
            }
            Expr::FStr(parts) => {
                for p in parts {
                    if let FStrPart::Expr { expr, .. } = p {
                        self.walk_expr(expr, env);
                    }
                }
            }
            Expr::Lambda { .. } | Expr::Int(_) | Expr::Float(_) | Expr::Str(_)
            | Expr::Bool(_) | Expr::None | Expr::Name(_) => {}
        }
    }

    fn walk_stmts(
        &mut self,
        stmts: &[Stmt],
        env: &mut HashMap<String, Ty>,
        class: Option<&str>,
    ) {
        for s in stmts {
            match s {
                Stmt::Assign { name, value } => {
                    if matches!(value, Expr::None) {
                        continue;
                    }
                    self.walk_expr(value, env);
                    if let Some(t) = self.ty(value, env) {
                        env.insert(name.clone(), t);
                    }
                }
                Stmt::TupleAssign { targets, value } => {
                    self.walk_expr(value, env);
                    if let Some(Ty::Tuple(ts)) = self.ty(value, env) {
                        if ts.len() == targets.len() {
                            for (n, t) in targets.iter().zip(ts.iter()) {
                                env.insert(n.clone(), t.clone());
                            }
                        }
                    }
                }
                Stmt::AttrAssign { obj, value, .. } => {
                    self.walk_expr(obj, env);
                    self.walk_expr(value, env);
                }
                Stmt::IndexAssign { obj, idx, value } => {
                    self.walk_expr(obj, env);
                    self.walk_expr(idx, env);
                    self.walk_expr(value, env);
                }
                Stmt::AugAssign { target, value, .. } => {
                    self.walk_expr(target, env);
                    self.walk_expr(value, env);
                    if let Expr::Name(n) = target {
                        if !env.contains_key(n) {
                            if let Some(t) = self.ty(value, env) {
                                env.insert(n.clone(), t);
                            }
                        }
                    }
                }
                Stmt::If { cond, body, orelse } => {
                    self.walk_expr(cond, env);
                    let mut e1 = env.clone();
                    self.walk_stmts(body, &mut e1, class);
                    let mut e2 = env.clone();
                    self.walk_stmts(orelse, &mut e2, class);
                    merge_env_types(env, &e1);
                    merge_env_types(env, &e2);
                }
                Stmt::While { cond, body } => {
                    self.walk_expr(cond, env);
                    let mut e1 = env.clone();
                    self.walk_stmts(body, &mut e1, class);
                    merge_env_types(env, &e1);
                }
                Stmt::ForRange { var, start, end, step, body } => {
                    self.walk_expr(start, env);
                    self.walk_expr(end, env);
                    if let Some(st) = step {
                        self.walk_expr(st, env);
                    }
                    let mut e1 = env.clone();
                    e1.insert(var.clone(), Ty::Int);
                    self.walk_stmts(body, &mut e1, class);
                    merge_env_types(env, &e1);
                }
                Stmt::ForIn { vars, iter, body } => {
                    self.walk_expr(iter, env);
                    let iter_ty = self.ty(iter, env);
                    let elem = iter_ty.as_ref().and_then(elem_type_of_iter);
                    let mut e1 = env.clone();
                    if vars.len() == 1 {
                        if let Some(t) = elem {
                            e1.insert(vars[0].clone(), t);
                        }
                    } else if let Some(Ty::Tuple(ts)) = elem {
                        if ts.len() == vars.len() {
                            for (n, t) in vars.iter().zip(ts.iter()) {
                                e1.insert(n.clone(), t.clone());
                            }
                        }
                    }
                    self.walk_stmts(body, &mut e1, class);
                    merge_env_types(env, &e1);
                }
                Stmt::FuncDef { name, params, body, .. } => {
                    let mut fenv: HashMap<String, Ty> = HashMap::new();
                    if let Some(sig) = self.funcs.get(name) {
                        for (p, t) in params.iter().zip(sig.params.iter()) {
                            let pt = if p.vararg {
                                Ty::List(Box::new(t.clone()))
                            } else if p.varkw {
                                Ty::Dict(Box::new(Ty::Str), Box::new(t.clone()))
                            } else {
                                t.clone()
                            };
                            fenv.insert(p.name.clone(), pt);
                        }
                    }
                    self.walk_stmts(body, &mut fenv, None);
                }
                Stmt::ClassDef { name, body, .. } => {
                    let mut cenv: HashMap<String, Ty> = HashMap::new();
                    cenv.insert("self".to_string(), Ty::Class(name.clone()));
                    let info_opt = self.classes.get(name).cloned();
                    if let Some(info) = info_opt {
                        for m in body {
                            if let Stmt::FuncDef { name: mname, params, body: mbody, .. } = m {
                                let mut menv = cenv.clone();
                                if mname == "__init__" {
                                    for (p, t) in params.iter().skip(1).zip(info.init_args.iter()) {
                                        let pt = if p.vararg {
                                            Ty::List(Box::new(t.clone()))
                                        } else {
                                            t.clone()
                                        };
                                        menv.insert(p.name.clone(), pt);
                                    }
                                } else if let Some(mi) = info.methods.get(mname) {
                                    let skip = if mi.is_static { 0 } else { 1 };
                                    for (p, t) in params.iter().skip(skip).zip(mi.params.iter()) {
                                        let pt = if p.vararg {
                                            Ty::List(Box::new(t.clone()))
                                        } else {
                                            t.clone()
                                        };
                                        menv.insert(p.name.clone(), pt);
                                    }
                                }
                                self.walk_stmts(mbody, &mut menv, Some(name.as_str()));
                            }
                        }
                    }
                }
                Stmt::Match { subject, cases } => {
                    self.walk_expr(subject, env);
                    let st = self.ty(subject, env);
                    for c in cases {
                        let mut e2 = env.clone();
                        if let Some(t) = &st {
                            for p in &c.patterns {
                                collect_pattern_captures(p, t, self.classes, &mut e2);
                            }
                        }
                        if let Some(g) = &c.guard {
                            self.walk_expr(g, &e2);
                        }
                        self.walk_stmts(&c.body, &mut e2, class);
                        merge_env_types(env, &e2);
                    }
                }
                Stmt::Return(Some(e)) => self.walk_expr(e, env),
                Stmt::Return(None) | Stmt::Break | Stmt::Continue | Stmt::Pass => {}
                Stmt::ExprStmt(e) => {
                    if let Expr::MethodCall { obj, name, args, kwargs } = e {
                        if name == "add_argument" {
                            if let Expr::Name(pvar) = &**obj {
                                if let Some(Ty::ArgParser(info)) = env.get(pvar).cloned() {
                                    if let Ok(sp) = parse_arg_spec(args, kwargs) {
                                        let mut ni = info.clone();
                                        ni.specs.push(sp);
                                        env.insert(pvar.clone(), Ty::ArgParser(ni));
                                    }
                                }
                            }
                        }
                    }
                    self.walk_expr(e, env);
                }
                Stmt::Import { .. } | Stmt::FromImport { .. } => {}
                Stmt::Try { body, handlers, orelse, finally } => {
                    let mut e1 = env.clone();
                    self.walk_stmts(body, &mut e1, class);
                    merge_env_types(env, &e1);
                    for h in handlers {
                        let mut e2 = env.clone();
                        if let Some(n) = &h.name {
                            e2.insert(n.clone(), Ty::Str);
                        }
                        self.walk_stmts(&h.body, &mut e2, class);
                        merge_env_types(env, &e2);
                    }
                    let mut e4 = env.clone();
                    self.walk_stmts(orelse, &mut e4, class);
                    merge_env_types(env, &e4);
                    let mut e3 = env.clone();
                    self.walk_stmts(finally, &mut e3, class);
                    merge_env_types(env, &e3);
                }
                Stmt::Raise { msg, .. } => {
                    if let Some(m) = msg {
                        self.walk_expr(m, env);
                    }
                }
                Stmt::Yield(e) => self.walk_expr(e, env),
                Stmt::AnnAssign { name, annot, default } => {
                    let mut inf: Option<Ty> = None;
                    if let Some(d) = default {
                        self.walk_expr(d, env);
                        inf = self.ty(d, env);
                    }
                    if let Some(t) = merge_decl_ty(annot, inf, self.classes) {
                        env.insert(name.clone(), t);
                    }
                }
                Stmt::With { path, mode, as_name, body } => {
                    self.walk_expr(path, env);
                    if let Some(m) = mode {
                        self.walk_expr(m, env);
                    }
                    let mut e1 = env.clone();
                    e1.insert(as_name.clone(), Ty::File);
                    self.walk_stmts(body, &mut e1, class);
                    merge_env_types(env, &e1);
                }
                Stmt::Assert(e) => self.walk_expr(e, env),
            }
        }
    }
}

pub fn stmts_have_value_return(stmts: &[Stmt]) -> bool {
    for s in stmts {
        match s {
            Stmt::Return(Some(Expr::None)) => {}
            Stmt::Return(Some(_)) => return true,
            Stmt::Return(None) => {}
            Stmt::If { body, orelse, .. } => {
                if stmts_have_value_return(body) || stmts_have_value_return(orelse) {
                    return true;
                }
            }
            Stmt::While { body, .. } => {
                if stmts_have_value_return(body) {
                    return true;
                }
            }
            Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => {
                if stmts_have_value_return(body) {
                    return true;
                }
            }
            Stmt::Try {
                body,
                handlers,
                orelse,
                finally,
            } => {
                if stmts_have_value_return(body)
                    || stmts_have_value_return(orelse)
                    || stmts_have_value_return(finally)
                {
                    return true;
                }
                for h in handlers {
                    if stmts_have_value_return(&h.body) {
                        return true;
                    }
                }
            }
            Stmt::Match { cases, .. } => {
                for c in cases {
                    if stmts_have_value_return(&c.body) {
                        return true;
                    }
                }
            }
            Stmt::With { body, .. } => {
                if stmts_have_value_return(body) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

pub fn stmts_have_yield(stmts: &[Stmt]) -> bool {
    for s in stmts {
        match s {
            Stmt::Yield(_) => return true,
            Stmt::If { body, orelse, .. } => {
                if stmts_have_yield(body) || stmts_have_yield(orelse) {
                    return true;
                }
            }
            Stmt::While { body, .. } => {
                if stmts_have_yield(body) { return true; }
            }
            Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => {
                if stmts_have_yield(body) { return true; }
            }
            Stmt::Try { body, handlers, orelse, finally } => {
                if stmts_have_yield(body)
                    || stmts_have_yield(orelse)
                    || stmts_have_yield(finally)
                {
                    return true;
                }
                for h in handlers {
                    if stmts_have_yield(&h.body) { return true; }
                }
            }
            Stmt::Match { cases, .. } => {
                for c in cases {
                    if stmts_have_yield(&c.body) { return true; }
                }
            }
            Stmt::With { body, .. } => {
                if stmts_have_yield(body) { return true; }
            }
            _ => {}
        }
    }
    false
}

pub fn stmts_have_return(stmts: &[Stmt]) -> bool {
    for s in stmts {
        match s {
            Stmt::Return(_) => return true,
            Stmt::If { body, orelse, .. } => {
                if stmts_have_return(body) || stmts_have_return(orelse) {
                    return true;
                }
            }
            Stmt::While { body, .. } => {
                if stmts_have_return(body) { return true; }
            }
            Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => {
                if stmts_have_return(body) { return true; }
            }
            Stmt::Try { body, handlers, orelse, finally } => {
                if stmts_have_return(body)
                    || stmts_have_return(orelse)
                    || stmts_have_return(finally)
                {
                    return true;
                }
                for h in handlers {
                    if stmts_have_return(&h.body) { return true; }
                }
            }
            Stmt::Match { cases, .. } => {
                for c in cases {
                    if stmts_have_return(&c.body) { return true; }
                }
            }
            Stmt::With { body, .. } => {
                if stmts_have_return(body) { return true; }
            }
            _ => {}
        }
    }
    false
}

pub(crate) fn first_yield_ty(
    stmts: &[Stmt],
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> Option<Ty> {
    let mut e = env.clone();
    for s in stmts {
        match s {
            Stmt::Yield(x) => {
                if let Expr::Call { name, args, kwargs } = x {
                    if name == "__qantara_yield_from" && args.len() == 1 && kwargs.is_empty() {
                        if let Ok(t) = infer_ty(&args[0], &e, funcs, classes, modules) {
                            if let Some(el) = elem_type_of_iter(&t) {
                                return Some(el);
                            }
                        }
                    }
                }
                if let Ok(t) = infer_ty(x, &e, funcs, classes, modules) {
                    return Some(t);
                }
            }
            Stmt::Assign { name, value } => {
                if let Ok(t) = infer_ty(value, &e, funcs, classes, modules) {
                    e.insert(name.clone(), t);
                }
            }
            Stmt::TupleAssign { targets, value } => {
                if let Ok(Ty::Tuple(ts)) = infer_ty(value, &e, funcs, classes, modules) {
                    if ts.len() == targets.len() {
                        for (n, t) in targets.iter().zip(ts.iter()) {
                            e.insert(n.clone(), t.clone());
                        }
                    }
                }
            }
            Stmt::AnnAssign { name, annot, default } => {
                let inf = default
                    .as_ref()
                    .and_then(|d| infer_ty(d, &e, funcs, classes, modules).ok());
                if let Some(t) = merge_decl_ty(annot, inf, classes) {
                    e.insert(name.clone(), t);
                }
            }
            Stmt::If { body, orelse, .. } => {
                if let Some(t) = first_yield_ty(body, &e, funcs, classes, modules) {
                    return Some(t);
                }
                if let Some(t) = first_yield_ty(orelse, &e, funcs, classes, modules) {
                    return Some(t);
                }
            }
            Stmt::While { body, .. } => {
                if let Some(t) = first_yield_ty(body, &e, funcs, classes, modules) {
                    return Some(t);
                }
            }
            Stmt::ForRange { var, body, .. } => {
                let mut e1 = e.clone();
                e1.insert(var.clone(), Ty::Int);
                if let Some(t) = first_yield_ty(body, &e1, funcs, classes, modules) {
                    return Some(t);
                }
            }
            Stmt::ForIn { vars, iter, body } => {
                let mut e1 = e.clone();
                if let Ok(it) = infer_ty(iter, &e, funcs, classes, modules) {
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
                if let Some(t) = first_yield_ty(body, &e1, funcs, classes, modules) {
                    return Some(t);
                }
            }
            Stmt::Try { body, handlers, orelse, finally } => {
                if let Some(t) = first_yield_ty(body, &e, funcs, classes, modules) {
                    return Some(t);
                }
                for h in handlers {
                    let mut e2 = e.clone();
                    if let Some(n) = &h.name {
                        e2.insert(n.clone(), Ty::Str);
                    }
                    if let Some(t) = first_yield_ty(&h.body, &e2, funcs, classes, modules) {
                        return Some(t);
                    }
                }
                if let Some(t) = first_yield_ty(orelse, &e, funcs, classes, modules) {
                    return Some(t);
                }
                if let Some(t) = first_yield_ty(finally, &e, funcs, classes, modules) {
                    return Some(t);
                }
            }
            Stmt::Match { cases, .. } => {
                for c in cases {
                    if let Some(t) = first_yield_ty(&c.body, &e, funcs, classes, modules) {
                        return Some(t);
                    }
                }
            }
            Stmt::With { as_name, body, .. } => {
                let mut e1 = e.clone();
                e1.insert(as_name.clone(), Ty::File);
                if let Some(t) = first_yield_ty(body, &e1, funcs, classes, modules) {
                    return Some(t);
                }
            }
            _ => {}
        }
    }
    None
}

/// Infer a function's return type. When the body returns nothing because its
/// only return expression calls the function itself (e.g.
/// `return 1 if n in {0, 1} else n * fact(n - 1)`), retry with each primitive
/// type assumed as this function's own return type; the assumption only
/// affects recursive self-calls, so the first candidate that type-checks the
/// body is the function's real return type.
pub(crate) fn infer_return_recursive(
    name: &str,
    body: &[Stmt],
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> Ty {
    let first = infer_return(body, env, funcs, classes, modules);
    if first != Ty::Unit {
        return first;
    }
    for cand in [Ty::Int, Ty::Float, Ty::Str, Ty::Bool] {
        let mut f2 = funcs.clone();
        match f2.get_mut(name) {
            Some(sig) => sig.ret = cand,
            None => continue,
        }
        let r = infer_return(body, env, &f2, classes, modules);
        if r != Ty::Unit {
            return r;
        }
    }
    first
}

pub(crate) fn infer_return(
    body: &[Stmt],
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> Ty {
    if stmts_have_yield(body) {
        let yt = first_yield_ty(body, env, funcs, classes, modules).unwrap_or(Ty::Int);
        return Ty::List(Box::new(yt));
    }
    let mut env2 = env.clone();
    let mut found: Option<Ty> = None;
    scan_return_stmts(body, &mut env2, funcs, classes, modules, &mut found);
    found.unwrap_or(Ty::Unit)
}

pub(crate) fn scan_return_stmts(
    stmts: &[Stmt],
    env: &mut HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
    found: &mut Option<Ty>,
) {
    for s in stmts {
        match s {
            Stmt::Assign { name, value } => {
                if matches!(value, Expr::None) {
                    continue;
                }
                if let Ok(t) = infer_ty(value, env, funcs, classes, modules) {
                    env.insert(name.clone(), t);
                }
            }
            Stmt::TupleAssign { targets, value } => {
                if let Ok(Ty::Tuple(ts)) = infer_ty(value, env, funcs, classes, modules) {
                    if ts.len() == targets.len() {
                        for (n, t) in targets.iter().zip(ts.iter()) {
                            env.insert(n.clone(), t.clone());
                        }
                    }
                }
            }
            Stmt::If { body, orelse, .. } => {
                let mut e1 = env.clone();
                scan_return_stmts(body, &mut e1, funcs, classes, modules, found);
                let mut e2 = env.clone();
                scan_return_stmts(orelse, &mut e2, funcs, classes, modules, found);
                merge_env_types(env, &e1);
                merge_env_types(env, &e2);
            }
            Stmt::While { body, .. } => {
                let mut e1 = env.clone();
                scan_return_stmts(body, &mut e1, funcs, classes, modules, found);
                merge_env_types(env, &e1);
            }
            Stmt::ForRange { var, body, .. } => {
                let mut e1 = env.clone();
                e1.insert(var.clone(), Ty::Int);
                scan_return_stmts(body, &mut e1, funcs, classes, modules, found);
                merge_env_types(env, &e1);
            }
            Stmt::ForIn { vars, iter, body } => {
                let iter_ty = infer_ty(iter, env, funcs, classes, modules).ok();
                let elem = iter_ty.as_ref().and_then(elem_type_of_iter);
                let mut e1 = env.clone();
                if vars.len() == 1 {
                    if let Some(t) = elem {
                        e1.insert(vars[0].clone(), t);
                    }
                } else if let Some(Ty::Tuple(ts)) = elem {
                    if ts.len() == vars.len() {
                        for (n, t) in vars.iter().zip(ts.iter()) {
                            e1.insert(n.clone(), t.clone());
                        }
                    }
                }
                scan_return_stmts(body, &mut e1, funcs, classes, modules, found);
                merge_env_types(env, &e1);
            }
            Stmt::Return(Some(e)) => {
                if let Ok(t) = infer_ty(e, env, funcs, classes, modules) {
                    match found.clone() {
                        None => *found = Some(t),
                        Some(prev) => {
                            if prev != t {
                                if is_prim_or_qval(&prev) && is_prim_or_qval(&t) {
                                    *found = Some(Ty::QVal);
                                } else if matches!(&prev, Ty::List(inner) if **inner == Ty::QVal)
                                    && matches!(&t, Ty::List(inner) if **inner != Ty::QVal)
                                {
                                    *found = Some(t);
                                }
                            }
                        }
                    }
                }
            }
            Stmt::Try { body, handlers, orelse, finally } => {
                let mut e1 = env.clone();
                scan_return_stmts(body, &mut e1, funcs, classes, modules, found);
                merge_env_types(env, &e1);
                for h in handlers {
                    let mut e2 = env.clone();
                    if let Some(n) = &h.name {
                        e2.insert(n.clone(), Ty::Str);
                    }
                    scan_return_stmts(&h.body, &mut e2, funcs, classes, modules, found);
                    merge_env_types(env, &e2);
                }
                let mut e4 = env.clone();
                scan_return_stmts(orelse, &mut e4, funcs, classes, modules, found);
                merge_env_types(env, &e4);
                let mut e3 = env.clone();
                scan_return_stmts(finally, &mut e3, funcs, classes, modules, found);
                merge_env_types(env, &e3);
            }
            Stmt::Match { subject, cases } => {
                let st = infer_ty(subject, env, funcs, classes, modules).ok();
                for c in cases {
                    let mut e2 = env.clone();
                    if let Some(t) = &st {
                        for p in &c.patterns {
                            if let Pattern::Capture(n) = p {
                                e2.insert(n.clone(), t.clone());
                            }
                        }
                    }
                    scan_return_stmts(&c.body, &mut e2, funcs, classes, modules, found);
                    merge_env_types(env, &e2);
                }
            }
            Stmt::AnnAssign { name, annot, default } => {
                let inf = default
                    .as_ref()
                    .and_then(|d| infer_ty(d, env, funcs, classes, modules).ok());
                if let Some(t) = merge_decl_ty(annot, inf, classes) {
                    env.insert(name.clone(), t);
                }
            }
            Stmt::Yield(_) => {}
            Stmt::With { as_name, body, .. } => {
                let mut e1 = env.clone();
                e1.insert(as_name.clone(), Ty::File);
                scan_return_stmts(body, &mut e1, funcs, classes, modules, found);
                merge_env_types(env, &e1);
            }
            _ => {}
        }
    }
}

pub fn collect_program(stmts: &[Stmt]) -> Result<ProgramInfo, String> {
    collect_program_with_lenient(stmts, false)
}

pub fn collect_program_with_lenient(stmts: &[Stmt], lenient: bool) -> Result<ProgramInfo, String> {
    // 1. Imports
    let mut modules = ModuleEnv::default();
    for s in stmts {
        match s {
            Stmt::Import { module, alias } => {
                modules.add_import(module, alias.as_deref())?;
            }
            Stmt::FromImport { module, names } => {
                modules.add_from(module, names)?;
            }
            _ => {}
        }
    }

    // 1b. Module-level simple literal constants
    let mut top_consts: HashMap<String, Ty> = HashMap::new();
    for s in stmts {
        match s {
            Stmt::Assign { name, value } | Stmt::AnnAssign { name, default: Some(value), .. } => {
                let t = match value {
                    Expr::Int(_) => Some(Ty::Int),
                    Expr::Float(_) => Some(Ty::Float),
                    Expr::Str(_) => Some(Ty::Str),
                    Expr::Bool(_) => Some(Ty::Bool),
                    Expr::Unary { op: crate::ast::UnOp::Neg, e } => match &**e {
                        Expr::Int(_) => Some(Ty::Int),
                        Expr::Float(_) => Some(Ty::Float),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(t) = t {
                    top_consts.insert(name.clone(), t);
                }
            }
            _ => {}
        }
    }

    // 2. Raw function defs and class defs
    let mut raw_funcs: Vec<(String, Vec<Param>, Vec<Stmt>)> = Vec::new();
    let mut raw_classes: Vec<(String, Option<String>, Vec<Stmt>, bool)> = Vec::new();
    for s in stmts {
        match s {
            Stmt::FuncDef { name, params, body, is_static, is_property, .. } => {
                if *is_static {
                    return Err(format!(
                        "@staticmethod is only supported inside a class (found on '{}')",
                        name
                    ));
                }
                if *is_property {
                    return Err(format!(
                        "@property is only supported on class methods (found on '{}')",
                        name
                    ));
                }
                if stmts_have_yield(body) && stmts_have_value_return(body) && !lenient {
                    return Err(format!(
                        "function '{}': return inside a generator is not supported",
                        name
                    ));
                }
                raw_funcs.push((name.clone(), params.clone(), body.clone()));
            }
            Stmt::ClassDef { name, base, body, is_dataclass } => {
                raw_classes.push((name.clone(), base.clone(), body.clone(), *is_dataclass));
            }
            _ => {}
        }
    }

    // 3. Parse raw classes
    let mut parsed: HashMap<String, RawClass> = HashMap::new();
    let mut class_names: Vec<String> = Vec::new();
    for (cname, base, body, is_dc) in &raw_classes {
        let mut rc = RawClass {
            is_dataclass: *is_dc,
            name: cname.clone(),
            base: base.clone(),
            init_params: Vec::new(),
            init_annots: Vec::new(),
            init_defaults: Vec::new(),
            init_vararg: None,
            init_varkw: None,
            init_kwonly: Vec::new(),
            init_inits: Vec::new(),
            super_call: None,
            init_own: false,
            init_body: None,
            methods: Vec::new(),
            static_methods: Vec::new(),
            consts: Vec::new(),
        };
        let has_manual_init = body.iter().any(|st| matches!(st, Stmt::FuncDef { name, .. } if name == "__init__"));
        for st in body {
            match st {
                Stmt::FuncDef { name, params, body, is_static, is_property, is_lru_cache } => {
                    if name == "__new__" && lenient {
                        continue;
                    }
                    if *is_lru_cache {
                        return Err(format!(
                            "class '{}': @lru_cache is only supported on top-level functions (found on '{}')",
                            cname, name
                        ));
                    }
                    if name == "__init__" && *is_property {
                        return Err(format!("class '{}': __init__ cannot be a property", cname));
                    }
                    if *is_property {
                        if params.len() != 1 || params[0].name != "self" {
                            return Err(format!(
                                "property '{}.{}' must take only self (no extra parameters)",
                                cname, name
                            ));
                        }
                        rc.methods.push(MethodDef {
                            name: name.clone(),
                            params: Vec::new(),
                            param_annots: Vec::new(),
                            defaults: Vec::new(),
                            vararg: None,
                            varkw: None,
                            kwonly: Vec::new(),
                            body: body.clone(),
                            is_property: true,
                        });
                        continue;
                    }
                    if *is_static {
                        if stmts_have_yield(body) && stmts_have_value_return(body) && !lenient {
                            return Err(format!(
                                "method '{}.{}': return inside a generator is not supported",
                                cname, name
                            ));
                        }
                        let (snames, sdefaults, svararg, svarkw, skwonly) =
                            method_param_spec(cname, name, params)?;
                        rc.static_methods.push(MethodDef {
                            name: name.clone(),
                            params: snames,
                            param_annots: params.iter().map(|p| p.annot.clone()).collect(),
                            defaults: sdefaults,
                            vararg: svararg,
                            varkw: svarkw,
                            kwonly: skwonly,
                            body: body.clone(),
                            is_property: false,
                        });
                        continue;
                    }
                    if name != "__init__" {
                        if name.starts_with("__") && name.ends_with("__") {
                            let allowed = name == "__str__"
                                || name == "__repr__"
                                || name == "__eq__"
                                || name == "__enter__"
                                || name == "__exit__"
                                || name == "__call__"
                                || name == "__getitem__"
                                || name == "__setitem__"
                                || name == "__len__"
                                || name == "__contains__"
                                || name == "__hash__"
                                || name == "__lt__"
                                || name == "__le__"
                                || name == "__gt__"
                                || name == "__ge__"
                                || name == "__ne__"
                                || name == "__post_init__"
                                || name == "__getattr__"
                                || name == "__del__"
                                || name == "__or__"
                                || name == "__and__"
                                || name == "__add__"
                                || name == "__sub__"
                                || name == "__mul__"
                                || name == "__iter__"
                                || name == "__next__"
                                || name == "__bool__"
                                || name == "__neg__"
                                || name == "__truediv__"
                                || name == "__delitem__"
                                || name == "__floordiv__"
                                || name == "__mod__"
                                || name == "__pow__"
                                || name == "__matmul__";
                            if !allowed {
                                return Err(format!(
                                    "class '{}': special method '{}' is not supported (supported: __init__, __str__, __repr__, __eq__)",
                                    cname, name
                                ));
                            }
                        }
                        if name == "__eq__" && params.len() != 2 {
                            return Err(format!(
                                "class '{}': __eq__ must take (self, other)",
                                cname
                            ));
                        }
                    }
                    if name == "__init__" {
                        if params.is_empty() || params[0].name != "self" {
                            return Err(format!(
                                "class '{}': __init__ must take self as its first parameter",
                                cname
                            ));
                        }
                        rc.init_own = true;
                        let (inames, idefaults, ivararg, ivarkw, ikwonly) =
                            method_param_spec(cname, name, &params[1..])?;
                        rc.init_annots = params[1..].iter().map(|p| p.annot.clone()).collect();
                        rc.init_params = inames;
                        rc.init_defaults = idefaults;
                        rc.init_vararg = ivararg;
                        rc.init_varkw = ivarkw;
                        rc.init_kwonly = ikwonly;
                        let mut complex_init = false;
                        for st2 in body {
                            match st2 {
                                Stmt::AttrAssign { obj, attr, value } => {
                                    if matches!(obj, Expr::Name(n) if n == "self") {
                                        rc.init_inits.push((attr.clone(), value.clone()));
                                    } else {
                                        complex_init = true;
                                    }
                                }
                                Stmt::ExprStmt(Expr::MethodCall { obj, name, args, kwargs }) => {
                                    let is_super = name == "__init__"
                                        && kwargs.is_empty()
                                        && matches!(&**obj, Expr::Call { name, args, kwargs } if name == "super" && args.is_empty() && kwargs.is_empty());
                                    if is_super {
                                        rc.super_call = Some(args.clone());
                                    } else {
                                        complex_init = true;
                                    }
                                }
                                Stmt::Pass => {}
                                _ => complex_init = true,
                            }
                        }
                        if complex_init {
                            rc.init_body = Some(body.clone());
                        }
                    } else {
                        if params.is_empty() || params[0].name != "self" {
                            return Err(format!(
                                "method '{}.{}' must take self as its first parameter",
                                cname, name
                            ));
                        }
                        if stmts_have_yield(body) && stmts_have_value_return(body) && !lenient {
                            return Err(format!(
                                "method '{}.{}': return inside a generator is not supported",
                                cname, name
                            ));
                        }
                        let (mnames, mdefaults, mvararg, mvarkw, mkwonly) =
                            method_param_spec(cname, name, &params[1..])?;
                        rc.methods.push(MethodDef {
                            name: name.clone(),
                            params: mnames,
                            param_annots: params[1..].iter().map(|p| p.annot.clone()).collect(),
                            defaults: mdefaults,
                            vararg: mvararg,
                            varkw: mvarkw,
                            kwonly: mkwonly,
                            body: body.clone(),
                            is_property: false,
                        });
                    }
                }
                Stmt::Pass => {}
                Stmt::If { body: cbody, orelse, .. } => {
                    for st2 in cbody.iter().chain(orelse.iter()) {
                        if let Stmt::AnnAssign { name: fname, default: Some(d), .. } = st2 {
                            rc.consts.push((fname.clone(), d.clone()));
                        } else if let Stmt::Assign { name: kname, value } = st2 {
                            rc.consts.push((kname.clone(), value.clone()));
                        }
                    }
                }
                Stmt::Try { .. } | Stmt::ExprStmt(_) | Stmt::Import { .. } | Stmt::FromImport { .. } => {}
                Stmt::Assign { name: kname, value } => {
                    rc.consts.push((kname.clone(), value.clone()));
                }
                Stmt::AnnAssign { name: fname, annot, default } => {
                    if !*is_dc {
                        if let Some(d) = default {
                            rc.consts.push((fname.clone(), d.clone()));
                        }
                        continue;
                    }
                    let _ = annotation_ty(annot);
                    if *is_dc && has_manual_init {
                        continue;
                    }
                    if rc.init_own {
                        return Err(format!(
                            "class '{}': @dataclass cannot combine automatic fields with a manual __init__",
                            cname
                        ));
                    }
                    let dv = default.as_ref().and_then(|d| def_val_of(d).ok());
                    rc.init_params.push(fname.clone());
                    rc.init_defaults.push(dv);
                    rc.init_kwonly.push(false);
                    rc.init_inits.push((fname.clone(), Expr::Name(fname.clone())));
                }
                _ => {
                    return Err(format!(
                        "class '{}' body only supports methods, class constants (NAME = value) and pass",
                        cname
                    ))
                }
            }
        }
        if *is_dc && !rc.init_own {
            rc.init_own = true;
        }
        parsed.insert(cname.clone(), rc);
        class_names.push(cname.clone());
    }

    // Validate bases and build flattened skeletons (fields names, init, methods placeholders)
    let mut classes: HashMap<String, ClassInfo> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut visiting: Vec<String> = Vec::new();

    fn build_class(
        name: &str,
        parsed: &HashMap<String, RawClass>,
        classes: &mut HashMap<String, ClassInfo>,
        order: &mut Vec<String>,
        visiting: &mut Vec<String>,
        class_names: &[String],
    ) -> Result<(), String> {
        if classes.contains_key(name) {
            return Ok(());
        }
        if visiting.iter().any(|x| x == name) {
            return Err(format!("cyclic class inheritance involving '{}'", name));
        }
        let raw = parsed
            .get(name)
            .ok_or_else(|| format!("unknown class '{}'", name))?;
        if let Some(b) = &raw.base {
            if !parsed.contains_key(b) {
                if !is_builtin_exception(b) {
                    return Err(format!("class '{}' inherits from unknown class '{}'", name, b));
                }
            } else {
                visiting.push(name.to_string());
                build_class(b, parsed, classes, order, visiting, class_names)?;
                visiting.pop();
            }
        }
        let base_info = raw.base.as_ref().and_then(|b| classes.get(b).cloned());
        // fields & inits
        let mut field_order: Vec<String> = Vec::new();
        let mut field_inits: Vec<(String, Expr)> = Vec::new();
        if let Some(bi) = &base_info {
            field_order.extend(bi.field_order.iter().cloned());
            field_inits.extend(bi.field_inits.iter().cloned());
        }
        if raw.init_own {
            if raw.init_body.is_none() {
            if let Some(super_args) = &raw.super_call {
                let base_raw_opt = raw.base.as_ref().and_then(|b| classes.get(b));
                if base_raw_opt.is_none() {
                    let is_exc = raw
                        .base
                        .as_ref()
                        .map(|b| is_builtin_exception(b))
                        .unwrap_or(false);
                    let _ = is_exc;
                }
                if let Some(base_raw) = base_raw_opt {
                let has_splat = super_args.iter().any(|a| {
                    matches!(
                        a,
                        Expr::Call { name, .. }
                            if name == "__qantara_kwargs_splat" || name == "__qantara_args_splat"
                    )
                });
                let base_fixed = base_raw
                    .init_params
                    .len()
                    .saturating_sub(if base_raw.init_vararg.is_some() { 1 } else { 0 })
                    .saturating_sub(if base_raw.init_varkw.is_some() { 1 } else { 0 });
                if !has_splat && super_args.len() > base_fixed {
                    return Err(format!(
                        "class '{}': super().__init__() takes at most {} argument(s), got {}",
                        name,
                        base_fixed,
                        super_args.len()
                    ));
                }
                let kwargs_name: Option<String> = raw
                    .init_varkw
                    .and_then(|vi| raw.init_params.get(vi).cloned());
                let mut map: HashMap<String, Expr> = HashMap::new();
                for (i, pn) in base_raw.init_params.iter().enumerate() {
                    if Some(i) == base_raw.init_vararg || Some(i) == base_raw.init_varkw {
                        continue;
                    }
                    if !has_splat {
                        if let Some(a) = super_args.get(i) {
                            map.insert(pn.clone(), substitute_expr(a, &HashMap::new()));
                        } else if let Some(Some(d)) = base_raw.init_defaults.get(i) {
                            map.insert(pn.clone(), def_val_to_expr(d));
                        } else if base_raw.init_kwonly.get(i).copied().unwrap_or(false) {
                            break;
                        } else {
                            return Err(format!(
                                "class '{}': super().__init__() is missing required argument '{}'",
                                name, pn
                            ));
                        }
                    } else {
                        if let Some(kw) = &kwargs_name {
                            map.insert(
                                pn.clone(),
                                Expr::Call {
                                    name: "__qantara_kwget".to_string(),
                                    args: vec![
                                        Expr::Name(kw.clone()),
                                        Expr::Str(pn.clone()),
                                    ],
                                    kwargs: Vec::new(),
                                },
                            );
                        } else if let Some(Some(d)) = base_raw.init_defaults.get(i) {
                            map.insert(pn.clone(), def_val_to_expr(d));
                        } else {
                            return Err(format!(
                                "class '{}': super().__init__() is missing required argument '{}'",
                                name, pn
                            ));
                        }
                    }
                }
                for (f, init_e) in &base_raw.field_inits {
                    let sub = substitute_expr(init_e, &map);
                    if let Some(pos) = field_inits.iter().position(|(n, _)| n == f) {
                        field_inits[pos].1 = sub;
                    } else {
                        field_inits.push((f.clone(), sub));
                    }
                }
                }
            } else if let Some(bi) = &base_info {
                if !raw.is_dataclass
                    && !bi.field_order.is_empty()
                    && bi
                        .field_order
                        .iter()
                        .any(|f| !raw.init_inits.iter().any(|(n, _)| n == f))
                {
                    return Err(format!(
                        "class '{}': subclass __init__ must call super().__init__(...) to initialize base fields",
                        name
                    ));
                }
            }
            }
            let mut nested_fields: Vec<String> = Vec::new();
            if let Some(b) = &raw.init_body {
                let mut dummy: Vec<(String, Expr)> = Vec::new();
                scan_self_assigns(b, false, &mut dummy, &mut nested_fields);
            }
            for (f, e) in &raw.init_inits {
                if let Some(pos) = field_inits.iter().position(|(n, _)| n == f) {
                    field_inits[pos].1 = e.clone();
                } else {
                    field_inits.push((f.clone(), e.clone()));
                }
                if !field_order.iter().any(|n| n == f) {
                    field_order.push(f.clone());
                }
            }
            for f in &nested_fields {
                if !field_order.iter().any(|n| n == f) {
                    field_order.push(f.clone());
                }
            }
        }
        let mut consts: Vec<(String, Ty, Expr)> = base_info
            .as_ref()
            .map(|bi| bi.consts.clone())
            .unwrap_or_default();
        for (kname, kexpr) in &raw.consts {
            let empty_funcs: HashMap<String, FuncSig> = HashMap::new();
            let empty_mods = ModuleEnv::default();
            let kty = match infer_ty(kexpr, &HashMap::new(), &empty_funcs, classes, &empty_mods)
            {
                Ok(t) if t != Ty::Unit => t,
                _ => Ty::QVal,
            };
            if let Some(pos) = consts.iter().position(|(cn, _, _)| cn == kname) {
                consts[pos] = (kname.clone(), kty, kexpr.clone());
            } else {
                consts.push((kname.clone(), kty, kexpr.clone()));
            }
        }
        let init_params = if raw.init_own && raw.is_dataclass {
            if let Some(bi) = &base_info {
                let mut ps = bi.init_params.clone();
                for p in &raw.init_params {
                    if !ps.contains(p) {
                        ps.push(p.clone());
                    }
                }
                ps
            } else {
                raw.init_params.clone()
            }
        } else if raw.init_own {
            raw.init_params.clone()
        } else if let Some(bi) = &base_info {
            bi.init_params.clone()
        } else {
            Vec::new()
        };
        let init_defaults = if raw.init_own && raw.is_dataclass {
            if let Some(bi) = &base_info {
                let mut ds = bi.init_defaults.clone();
                for p in &raw.init_params {
                    if !bi.init_params.contains(p) {
                        let idx = raw.init_params.iter().position(|x| x == p).unwrap_or(0);
                        ds.push(raw.init_defaults.get(idx).cloned().flatten());
                    }
                }
                ds
            } else {
                raw.init_defaults.clone()
            }
        } else if raw.init_own {
            raw.init_defaults.clone()
        } else if let Some(bi) = &base_info {
            bi.init_defaults.clone()
        } else {
            Vec::new()
        };
        let init_vararg = if raw.init_own {
            raw.init_vararg.or_else(|| base_info.as_ref().and_then(|bi| bi.init_vararg.map(|v| v + base_info.as_ref().map(|b| b.init_params.len()).unwrap_or(0))))
        } else if let Some(bi) = &base_info {
            bi.init_vararg
        } else {
            None
        };
        let init_varkw = if raw.init_own {
            raw.init_varkw
        } else if let Some(bi) = &base_info {
            bi.init_varkw
        } else {
            None
        };
        let init_kwonly = if raw.init_own && raw.is_dataclass {
            if let Some(bi) = &base_info {
                let mut ks = bi.init_kwonly.clone();
                for p in &raw.init_params {
                    if !bi.init_params.contains(p) {
                        let idx = raw.init_params.iter().position(|x| x == p).unwrap_or(0);
                        ks.push(raw.init_kwonly.get(idx).copied().unwrap_or(false));
                    }
                }
                ks
            } else {
                raw.init_kwonly.clone()
            }
        } else if raw.init_own {
            raw.init_kwonly.clone()
        } else if let Some(bi) = &base_info {
            bi.init_kwonly.clone()
        } else {
            Vec::new()
        };
        // methods
        let mut methods: HashMap<String, MethodInfo> = HashMap::new();
        if let Some(bi) = &base_info {
            for (mname, mi) in &bi.methods {
                methods.insert(mname.clone(), mi.clone());
            }
        }
        let mut own_methods = Vec::new();
        for m in &raw.methods {
            let mut ptypes: Vec<Ty> = Vec::new();
            let mut annotated: Vec<bool> = Vec::new();
            for i in 0..m.params.len() {
                let ann_ty = m
                    .param_annots
                    .get(i)
                    .and_then(|a| a.as_ref())
                    .and_then(|a| parse_annot_ty(a, class_names));
                let has_annot = m.param_annots.get(i).and_then(|a| a.as_ref()).is_some();
                let unknown_annot = has_annot && ann_ty.is_none();
                let flag = ann_ty.is_some() || unknown_annot;
                let t = if Some(i) == m.vararg {
                    ann_ty.unwrap_or(Ty::QVal)
                } else if Some(i) == m.varkw {
                    ann_ty.unwrap_or(Ty::QVal)
                } else if let Some(t) = ann_ty {
                    t
                } else if unknown_annot {
                    Ty::QVal
                } else if let Some(Some(d)) = m.defaults.get(i) {
                    def_val_ty(d)
                } else {
                    Ty::Int
                };
                ptypes.push(t);
                annotated.push(flag);
            }
            methods.insert(
                m.name.clone(),
                MethodInfo {
                    params: ptypes,
                    annotated,
                    ret: Ty::Unit,
                    mutates: false,
                    is_static: false,
                    is_property: m.is_property,
                    def: m.clone(),
                    mut_params: Vec::new(),
                },
            );
            own_methods.push(m.name.clone());
        }
        for m in &raw.static_methods {
            let mut ptypes: Vec<Ty> = Vec::new();
            let mut annotated: Vec<bool> = Vec::new();
            for i in 0..m.params.len() {
                let ann_ty = m
                    .param_annots
                    .get(i)
                    .and_then(|a| a.as_ref())
                    .and_then(|a| parse_annot_ty(a, class_names));
                let has_annot = m.param_annots.get(i).and_then(|a| a.as_ref()).is_some();
                let unknown_annot = has_annot && ann_ty.is_none();
                let flag = ann_ty.is_some() || unknown_annot;
                let t = if Some(i) == m.vararg {
                    ann_ty.unwrap_or(Ty::QVal)
                } else if Some(i) == m.varkw {
                    ann_ty.unwrap_or(Ty::QVal)
                } else if let Some(t) = ann_ty {
                    t
                } else if unknown_annot {
                    Ty::QVal
                } else if let Some(Some(d)) = m.defaults.get(i) {
                    def_val_ty(d)
                } else {
                    Ty::Int
                };
                ptypes.push(t);
                annotated.push(flag);
            }
            methods.insert(
                m.name.clone(),
                MethodInfo {
                    params: ptypes,
                    annotated,
                    ret: Ty::Unit,
                    mutates: false,
                    is_static: true,
                    is_property: false,
                    def: m.clone(),
                    mut_params: Vec::new(),
                },
            );
            own_methods.push(m.name.clone());
        }
        let fields: Vec<(String, Ty)> = field_order
            .iter()
            .map(|f| (f.clone(), Ty::Int))
            .collect();
        let mut init_args: Vec<Ty> = Vec::new();
        let mut init_annot: Vec<bool> = Vec::new();
        for i in 0..init_params.len() {
            let ann_ty = raw
                .init_annots
                .get(i)
                .and_then(|a| a.as_ref())
                .and_then(|a| parse_annot_ty(a, class_names));
            let has_annot = raw.init_annots.get(i).and_then(|a| a.as_ref()).is_some();
            let unknown_annot = has_annot && ann_ty.is_none();
            let flag = ann_ty.is_some() || unknown_annot;
            if Some(i) == init_vararg {
                init_args.push(ann_ty.unwrap_or(Ty::QVal));
            } else if Some(i) == init_varkw {
                init_args.push(ann_ty.unwrap_or(Ty::QVal));
            } else if let Some(t) = ann_ty {
                init_args.push(t);
            } else if unknown_annot {
                init_args.push(Ty::QVal);
            } else if let Some(Some(d)) = init_defaults.get(i) {
                init_args.push(def_val_ty(d));
            } else {
                init_args.push(Ty::Int);
            }
            init_annot.push(flag);
        }
        let info = ClassInfo {
            name: name.to_string(),
            base: raw.base.clone(),
            field_order,
            fields,
            methods,
            init_params,
            init_args,
            init_annot,
            init_defaults,
            init_vararg,
            init_varkw,
            init_kwonly,
            field_inits,
            own_methods,
            consts,
            init_body: raw.init_body.clone(),
        };
        classes.insert(name.to_string(), info);
        order.push(name.to_string());
        Ok(())
    }

    for n in &class_names {
        build_class(n, &parsed, &mut classes, &mut order, &mut visiting, &class_names)?;
    }

    // 4. Initial function signatures
    let mut funcs: HashMap<String, FuncSig> = HashMap::new();
    for (name, params, body) in &raw_funcs {
        let mut vararg: Option<usize> = None;
        let mut varkw: Option<usize> = None;
        for (i, p) in params.iter().enumerate() {
            if p.vararg {
                if vararg.is_some() {
                    return Err(format!(
                        "function '{}': only one *args parameter is allowed",
                        name
                    ));
                }
                if params[i + 1..]
                    .iter()
                    .any(|q| !(q.kwonly || q.varkw || q.vararg))
                {
                    return Err(format!(
                        "function '{}': *args must come after positional parameters",
                        name
                    ));
                }
                vararg = Some(i);
            }
            if p.varkw {
                if varkw.is_some() {
                    return Err(format!(
                        "function '{}': only one **kwargs parameter is allowed",
                        name
                    ));
                }
                if i + 1 != params.len() {
                    return Err(format!(
                        "function '{}': **kwargs must be the last parameter",
                        name
                    ));
                }
                varkw = Some(i);
            }
        }
        let mut ptypes: Vec<Ty> = Vec::new();
        let mut defaults: Vec<Option<DefVal>> = Vec::new();
        let mut param_names: Vec<String> = Vec::new();
        let mut kwonly: Vec<bool> = Vec::new();
        for p in params.iter() {
            param_names.push(p.name.clone());
            kwonly.push(p.kwonly);
            let annot_ty = p
                .annot
                .as_ref()
                .and_then(|a| parse_annot_ty(a, &class_names));
            let unknown_annot = p.annot.is_some() && annot_ty.is_none();
            if p.varkw {
                ptypes.push(annot_ty.unwrap_or(Ty::QVal));
                defaults.push(None);
            } else if p.vararg {
                ptypes.push(annot_ty.unwrap_or(Ty::QVal));
                defaults.push(None);
            } else if let Some(d) = &p.default {
                let dv = def_val_of(d)?;
                if unknown_annot {
                    ptypes.push(Ty::QVal);
                } else {
                    ptypes.push(annot_ty.unwrap_or_else(|| def_val_ty(&dv)));
                }
                defaults.push(Some(dv));
            } else if unknown_annot {
                ptypes.push(Ty::QVal);
                defaults.push(None);
            } else {
                let hinted = annot_ty.or_else(|| param_hint_from_body(body, &p.name));
                ptypes.push(hinted.unwrap_or(Ty::Int));
                defaults.push(None);
            }
        }
        funcs.insert(
            name.clone(),
            FuncSig {
                params: ptypes,
                ret: Ty::Unit,
                param_names,
                defaults,
                vararg,
                varkw,
                kwonly,
                mut_params: Vec::new(),
            },
        );
        let _ = body;
    }

    // 5. Iterative inference passes
    for _pass in 0..4 {
        let funcs_prev = funcs.clone();
        let classes_prev = classes.clone();
        let mut scan = Scan {
            funcs: &funcs_prev,
            classes: &classes_prev,
            modules: &modules,
            func_calls: HashMap::new(),
            ctor_calls: HashMap::new(),
            method_calls: HashMap::new(),
            func_kws: HashMap::new(),
            ctor_kws: HashMap::new(),
            method_kws: HashMap::new(),
        };
        let mut top_env: HashMap<String, Ty> = HashMap::new();
        scan.walk_stmts(stmts, &mut top_env, None);

        // update funcs
        for (name, params, body) in &raw_funcs {
            let mut sig = funcs.get(name).cloned().unwrap_or(FuncSig {
                params: vec![Ty::Int; params.len()],
                ret: Ty::Unit,
                param_names: params.iter().map(|p| p.name.clone()).collect(),
                defaults: vec![None; params.len()],
                vararg: params.iter().position(|p| p.vararg),
                varkw: params.iter().position(|p| p.varkw),
                kwonly: params.iter().map(|p| p.kwonly).collect(),
                mut_params: Vec::new(),
            });
            let mut ptypes = sig.params.clone();
            let annot_flags: Vec<bool> = params
                .iter()
                .map(|p| {
                    p.annot
                        .as_ref()
                        .and_then(|a| parse_annot_ty(a, &class_names))
                        .is_some()
                })
                .collect();
            if let Some(tys) = scan.func_calls.get(name) {
                for (i, t) in tys.iter().enumerate() {
                    if i < ptypes.len() && !annot_flags.get(i).copied().unwrap_or(false) {
                        if let Some(tt) = t {
                            ptypes[i] = tt.clone();
                        }
                    }
                }
            }
            if let Some(vi) = sig.varkw {
                let mut unif: Option<Ty> = None;
                if let Some(ts) = scan.func_kws.get(name) {
                    for t in ts.iter().flatten() {
                        match &unif {
                            Some(prev) if prev != t => {
                                if is_prim_or_qval(prev) && is_prim_or_qval(t) {
                                    unif = Some(Ty::QVal);
                                } else {
                                    unif = Some(prev.clone());
                                }
                            }
                            _ => unif = Some(t.clone()),
                        }
                    }
                }
                if let Some(t) = unif {
                    if vi < ptypes.len() {
                        ptypes[vi] = t;
                    }
                }
            }
            sig.params = ptypes.clone();
            let mut env: HashMap<String, Ty> = top_consts.clone();
            for (i, p) in params.iter().enumerate() {
                if i >= ptypes.len() {
                    break;
                }
                let pt = if p.vararg {
                    Ty::List(Box::new(ptypes[i].clone()))
                } else if p.varkw {
                    Ty::Dict(Box::new(Ty::Str), Box::new(ptypes[i].clone()))
                } else {
                    ptypes[i].clone()
                };
                env.insert(p.name.clone(), pt);
            }
            let ret = infer_return_recursive(
                name,
                body,
                &env,
                &funcs_prev,
                &classes_prev,
                &modules,
            );
            sig.ret = ret;
            funcs.insert(name.clone(), sig);
        }

        // update classes
        let mut working = classes_prev.clone();
        for cname in &order {
            let mut info = working.get(cname).cloned().unwrap();
            // refresh inherited methods from the (possibly updated) base so methods in a
            // subclass that call inherited methods see their real return types
            if let Some(bname) = info.base.clone() {
                if let Some(bi) = working.get(&bname).cloned() {
                    for (mname, mi) in &bi.methods {
                        if !info.own_methods.iter().any(|x| x == mname) {
                            info.methods.insert(mname.clone(), mi.clone());
                        }
                    }
                }
            }
            // init args from constructor call sites
            if let Some(tys) = scan.ctor_calls.get(cname) {
                for (i, t) in tys.iter().enumerate() {
                    if i < info.init_args.len() && !info.init_annot.get(i).copied().unwrap_or(false) {
                        if let Some(tt) = t {
                            info.init_args[i] = tt.clone();
                        }
                    }
                }
            }
            if let Some(vi) = info.init_varkw {
                let mut unif: Option<Ty> = None;
                if let Some(ts) = scan.ctor_kws.get(cname) {
                    for t in ts.iter().flatten() {
                        match &unif {
                            Some(prev) if prev != t => {
                                if is_prim_or_qval(prev) && is_prim_or_qval(t) {
                                    unif = Some(Ty::QVal);
                                } else {
                                    unif = Some(prev.clone());
                                }
                            }
                            _ => unif = Some(t.clone()),
                        }
                    }
                }
                if let Some(t) = unif {
                    if vi < info.init_args.len() {
                        info.init_args[vi] = t;
                    }
                }
            }
            // fields from init expressions
            let mut env: HashMap<String, Ty> = HashMap::new();
            for (i, (n, t)) in info.init_params.iter().zip(info.init_args.iter()).enumerate() {
                let pt = if Some(i) == info.init_vararg {
                    Ty::List(Box::new(t.clone()))
                } else if Some(i) == info.init_varkw {
                    Ty::Dict(Box::new(Ty::Str), Box::new(t.clone()))
                } else {
                    t.clone()
                };
                env.insert(n.clone(), pt);
            }
            let init_inits = info.field_inits.clone();
            for (f, init_e) in &init_inits {
                if matches!(init_e, Expr::None) {
                    continue;
                }
                let ft = infer_ty(init_e, &env, &funcs_prev, &working, &modules)
                    .unwrap_or(Ty::Int);
                if let Some(slot) = info.fields.iter_mut().find(|(n, _)| n == f) {
                    slot.1 = ft;
                }
            }
            // propagate inherited field types (and matching base init args) to the base class
            // so base methods are inferred even when only the subclass is constructed
            if let Some(bname) = info.base.clone() {
                if let Some(mut binfo) = working.get(&bname).cloned() {
                    for (f, t) in &info.fields {
                        if let Some(slot) = binfo.fields.iter_mut().find(|(n, _)| n == f) {
                            slot.1 = t.clone();
                        }
                    }
                    let base_inits = binfo.field_inits.clone();
                    for (f, init_e) in &base_inits {
                        if let Expr::Name(p) = init_e {
                            if let Some(pi) = binfo.init_params.iter().position(|x| x == p) {
                                if let Some((_, t)) = info.fields.iter().find(|(n, _)| n == f) {
                                    if pi < binfo.init_args.len() {
                                        binfo.init_args[pi] = t.clone();
                                    }
                                }
                            }
                        }
                    }
                    working.insert(bname, binfo);
                }
            }
            // put field types into working for self.field references in method bodies
            working.insert(cname.clone(), info.clone());
            // methods
            let own = info.own_methods.clone();
            for mname in &own {
                let def = info.methods.get(mname).unwrap().def.clone();
                let mut ptypes = info.methods.get(mname).unwrap().params.clone();
                let annotated_flags = info
                    .methods
                    .get(mname)
                    .map(|m| m.annotated.clone())
                    .unwrap_or_default();
                if let Some(tys) = scan.method_calls.get(&(cname.clone(), mname.clone())) {
                    for (i, t) in tys.iter().enumerate() {
                        if i < ptypes.len()
                            && !annotated_flags.get(i).copied().unwrap_or(false)
                        {
                            if let Some(tt) = t {
                                ptypes[i] = tt.clone();
                            }
                        }
                    }
                }
                let is_static = info
                    .methods
                    .get(mname)
                    .map(|m| m.is_static)
                    .unwrap_or(false);
                if matches!(
                    mname.as_str(),
                    "__eq__" | "__ne__" | "__lt__" | "__le__" | "__gt__" | "__ge__" | "__or__"
                ) && ptypes.len() == 1
                {
                    ptypes[0] = Ty::Class(cname.clone());
                }
                if let Some(vi) = def.varkw {
                    let mut unif: Option<Ty> = None;
                    if let Some(ts) = scan.method_kws.get(&(cname.clone(), mname.clone())) {
                        for t in ts.iter().flatten() {
                            match &unif {
                                Some(prev) if prev != t => {
                                    if is_prim_or_qval(prev) && is_prim_or_qval(t) {
                                        unif = Some(Ty::QVal);
                                    } else {
                                        unif = Some(prev.clone());
                                    }
                                }
                                _ => unif = Some(t.clone()),
                            }
                        }
                    }
                    if let Some(t) = unif {
                        if vi < ptypes.len() {
                            ptypes[vi] = t;
                        }
                    }
                }
                let mut menv: HashMap<String, Ty> = HashMap::new();
                if !is_static {
                    menv.insert("self".to_string(), Ty::Class(cname.clone()));
                }
                for (i, (n, t)) in def.params.iter().zip(ptypes.iter()).enumerate() {
                    let pt = if Some(i) == def.vararg {
                        Ty::List(Box::new(t.clone()))
                    } else if Some(i) == def.varkw {
                        Ty::Dict(Box::new(Ty::Str), Box::new(t.clone()))
                    } else {
                        t.clone()
                    };
                    menv.insert(n.clone(), pt);
                }
                let mut ret = infer_return(&def.body, &menv, &funcs_prev, &working, &modules);
                if matches!(
                    mname.as_str(),
                    "__eq__" | "__ne__" | "__lt__" | "__le__" | "__gt__" | "__ge__"
                ) {
                    ret = Ty::Bool;
                }
                let mutates = method_mutates(&def.body, cname, &working);
                if let Some(mi) = info.methods.get_mut(mname) {
                    mi.params = ptypes;
                    mi.ret = ret;
                    mi.mutates = mutates;
                }
            }
            working.insert(cname.clone(), info);
        }
        classes = working;
    }

    // Final inherited method info refresh (base methods already updated in place by passes because
    // base entries were updated before/after copies; keep both in sync)
    for cname in &order {
        let info = classes.get(cname).cloned().unwrap();
        if let Some(b) = &info.base {
            if let Some(bi) = classes.get(b).cloned() {
                let mut updated = info.clone();
                for (mname, mi) in &bi.methods {
                    if !updated.own_methods.iter().any(|x| x == mname) {
                        updated.methods.insert(mname.clone(), mi.clone());
                    }
                }
                classes.insert(cname.clone(), updated);
            }
        }
    }

    {
        let mut bodies: HashMap<String, Vec<Stmt>> = HashMap::new();
        for (name, _params, body) in &raw_funcs {
            bodies.insert(name.clone(), body.clone());
        }
        compute_mut_params(&mut funcs, &mut classes, &bodies);
    }

    Ok(ProgramInfo {
        funcs,
        classes,
        modules,
        class_order: order,
    })
}

pub fn annotation_ty(annot: &str) -> Result<Ty, String> {
    match annot {
        "int" => Ok(Ty::Int),
        "float" => Ok(Ty::Float),
        "str" => Ok(Ty::Str),
        "bool" => Ok(Ty::Bool),
        other => Err(format!(
            "unsupported type annotation '{}' (supported: int, float, str, bool)",
            other
        )),
    }
}

pub fn parse_annot_ty(annot: &str, class_names: &[String]) -> Option<Ty> {
    let a0 = annot.trim();
    if a0.is_empty() {
        return None;
    }
    // Top-level union: A | B (also Optional[A]); pick the first usable non-None type.
    {
        let mut depth = 0i32;
        let mut parts: Vec<&str> = Vec::new();
        let mut start = 0usize;
        let bytes = a0.as_bytes();
        let mut i = 0usize;
        while i < a0.len() {
            let c = a0[i..].chars().next().unwrap();
            match c {
                '[' | '(' => depth += 1,
                ']' | ')' => depth -= 1,
                '|' if depth == 0 => {
                    parts.push(&a0[start..i]);
                    start = i + c.len_utf8();
                }
                _ => {}
            }
            i += c.len_utf8();
        }
        let _ = bytes;
        parts.push(&a0[start..]);
        if parts.len() > 1 {
            let mut parsed: Vec<Ty> = Vec::new();
            for p in parts.iter().map(|x| x.trim()) {
                if p == "None" || p.is_empty() {
                    continue;
                }
                if let Some(t) = parse_annot_ty(p, class_names) {
                    parsed.push(t);
                }
            }
            if parsed.is_empty() {
                return None;
            }
            let has_float = parsed.iter().any(|t| *t == Ty::Float);
            let all_num = parsed.iter().all(|t| matches!(t, Ty::Int | Ty::Float | Ty::Bool));
            if all_num && has_float {
                return Some(Ty::Float);
            }
            let first = parsed.remove(0);
            if parsed.iter().all(|t| *t == first) {
                return Some(first);
            }
            if crate::types::is_prim_or_qval(&first)
                && parsed.iter().all(crate::types::is_prim_or_qval)
            {
                return Some(Ty::QVal);
            }
            return Some(first);
        }
    }
    let a = a0;
    for pfx in ["MutableSequence[", "Sequence[", "Iterable[", "Collection[", "list[", "List["] {
        if let Some(inner) = a.strip_prefix(pfx) {
            if let Some(x) = inner.strip_suffix(']') {
                let t = parse_annot_ty(x, class_names).unwrap_or(Ty::QVal);
                return Some(Ty::List(Box::new(t)));
            }
        }
    }
    if let Some(inner) = a.strip_prefix("list[").or_else(|| a.strip_prefix("List[")) {
        if let Some(x) = inner.strip_suffix(']') {
            let t = parse_annot_ty(x, class_names).unwrap_or(Ty::QVal);
            return Some(Ty::List(Box::new(t)));
        }
    }
    if a == "list" || a == "List" || a == "MutableSequence" || a == "Sequence" || a == "Iterable" {
        return Some(Ty::List(Box::new(Ty::QVal)));
    }
    if let Some(inner) = a.strip_prefix("set[").or_else(|| a.strip_prefix("Set[")) {
        if let Some(x) = inner.strip_suffix(']') {
            if let Some(t) = parse_annot_ty(x, class_names) {
                if !matches!(t, Ty::QVal) {
                    return Some(Ty::Set(Box::new(t)));
                }
            }
        }
        return None;
    }
    if let Some(inner) = a.strip_prefix("dict[").or_else(|| a.strip_prefix("Dict[")) {
        if let Some(x) = inner.strip_suffix(']') {
            let mut depth = 0i32;
            let mut split = None;
            for (i, ch) in x.char_indices() {
                match ch {
                    '[' | '(' => depth += 1,
                    ']' | ')' => depth -= 1,
                    ',' if depth == 0 => {
                        split = Some(i);
                        break;
                    }
                    _ => {}
                }
            }
            if let Some(i) = split {
                let k = parse_annot_ty(&x[..i], class_names).unwrap_or(Ty::QVal);
                let v = parse_annot_ty(&x[i + 1..], class_names).unwrap_or(Ty::QVal);
                let k = if matches!(k, Ty::QVal) { Ty::Str } else { k };
                return Some(Ty::Dict(Box::new(k), Box::new(v)));
            }
        }
        return None;
    }
    if a == "dict" || a == "Dict" {
        return None;
    }
    if let Some(inner) = a.strip_prefix("tuple[").or_else(|| a.strip_prefix("Tuple[")) {
        if let Some(x) = inner.strip_suffix(']') {
            let mut parts: Vec<&str> = Vec::new();
            let mut depth = 0i32;
            let mut start = 0usize;
            for (i, ch) in x.char_indices() {
                match ch {
                    '[' | '(' => depth += 1,
                    ']' | ')' => depth -= 1,
                    ',' if depth == 0 => {
                        parts.push(&x[start..i]);
                        start = i + 1;
                    }
                    _ => {}
                }
            }
            parts.push(&x[start..]);
            let mut ts = Vec::new();
            for p in parts {
                if p.trim().is_empty() {
                    continue;
                }
                ts.push(parse_annot_ty(p, class_names)?);
            }
            if !ts.is_empty() {
                return Some(Ty::Tuple(ts));
            }
        }
        return None;
    }
    match a {
        "int" => Some(Ty::Int),
        "float" => Some(Ty::Float),
        "str" => Some(Ty::Str),
        "bool" => Some(Ty::Bool),
        "Any" | "object" => Some(Ty::QVal),
        "QFlask" | "QFlaskConfig" | "QFlaskCli" | "QFlaskRequest" | "QSqlConn" | "QSqlCursor" | "QUrlResp" | "QUrlParse" => Some(Ty::Shim(a.to_string())),
        "QFile" => Some(Ty::File),
        "QJson" => Some(Ty::Json),
        "QDate" => Some(Ty::Date),
        "QDateTime" => Some(Ty::DateTime),
        "QTimeDelta" => Some(Ty::TimeDelta),
        "QMatch" => Some(Ty::Match),
        "QStderr" => Some(Ty::Stderr),
        "QStringIO" => Some(Ty::StringIO),
        "QResp" => Some(Ty::ReqResponse),
        "Path" => Some(Ty::Path),
        other => {
            if class_names.iter().any(|c| c == other) {
                Some(Ty::Class(other.to_string()))
            } else {
                None
            }
        }
    }
}

pub fn parse_arg_spec(args: &[Expr], kwargs: &[(String, Expr)]) -> Result<ArgSpec, String> {
    if args.is_empty() {
        return Err("add_argument() needs an argument name".to_string());
    }
    let raw_name = match &args[0] {
        Expr::Str(s) => s.clone(),
        _ => return Err("add_argument() name must be a string literal".to_string()),
    };
    let positional = !raw_name.starts_with('-');
    let mut name = raw_name.trim_start_matches('-').to_string();
    if name.is_empty() || name.contains('-') {
        return Err(format!("unsupported argument name '{}'", raw_name));
    }
    let mut ty: Option<Ty> = None;
    let mut default: Option<ArgDefault> = None;
    let mut flag = false;
    let mut dest: Option<String> = None;
    for (k, v) in kwargs {
        match k.as_str() {
            "type" => {
                let tname = match v {
                    Expr::Name(n) => n.clone(),
                    _ => return Err("add_argument(type=...) must be int, str, float or bool".to_string()),
                };
                ty = Some(match tname.as_str() {
                    "int" => Ty::Int,
                    "str" => Ty::Str,
                    "float" => Ty::Float,
                    "bool" => Ty::Bool,
                    _ => return Err(format!("unsupported add_argument type '{}'", tname)),
                });
            }
            "default" => {
                default = Some(match v {
                    Expr::Str(x) => ArgDefault::Str(x.clone()),
                    Expr::Int(n) => ArgDefault::Int(*n),
                    Expr::Float(f) => ArgDefault::Float(*f),
                    Expr::Bool(b) => ArgDefault::Bool(*b),
                    _ => return Err("add_argument(default=...) must be a literal".to_string()),
                });
            }
            "action" => {
                match v {
                    Expr::Str(s) if s == "store_true" => flag = true,
                    _ => return Err("add_argument(action=...) only supports store_true".to_string()),
                }
            }
            "help" | "metavar" | "choices" | "required" => {}
            "dest" => {
                match v {
                    Expr::Str(s) if !s.is_empty() => dest = Some(s.clone()),
                    _ => return Err("add_argument(dest=...) must be a string literal".to_string()),
                }
            }
            other => return Err(format!("add_argument() keyword '{}' is not supported", other)),
        }
    }
    if let Some(d) = dest {
        name = d;
    }
    if flag && ty.is_none() {
        ty = Some(Ty::Bool);
    }
    if ty.is_none() {
        if let Some(d) = &default {
            ty = Some(match d {
                ArgDefault::Str(_) => Ty::Str,
                ArgDefault::Int(_) => Ty::Int,
                ArgDefault::Float(_) => Ty::Float,
                ArgDefault::Bool(_) => Ty::Bool,
            });
        } else {
            ty = Some(Ty::Str);
        }
    }
    let t = ty.unwrap();
    if let Some(d) = &default {
        let ok = matches!(
            (&t, d),
            (Ty::Str, ArgDefault::Str(_))
                | (Ty::Int, ArgDefault::Int(_))
                | (Ty::Float, ArgDefault::Float(_))
                | (Ty::Bool, ArgDefault::Bool(_))
        );
        if !ok {
            return Err(format!("add_argument default does not match type for '{}'", name));
        }
    }
    Ok(ArgSpec { name, ty: t, default, flag, positional })
}

