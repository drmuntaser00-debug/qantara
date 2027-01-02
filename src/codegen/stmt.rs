use std::collections::{HashMap, HashSet};

use crate::ast::{BinOp, BoolOp, CmpOp, Expr, FStrPart, Pattern, Stmt, UnOp};
use crate::types::{
    bind_call, collect_program, BoundArg, BoundCall, elem_type_of_iter, infer_ty, module_attr_ty, path_name,
    stmts_have_yield, ArgDefault, ClassInfo, FuncSig, MethodInfo, ModuleEnv, Ty,
};

use super::*;


pub(crate) fn stmt_ast_reassigns(st: &Stmt, var: &str) -> bool {
    body_reassigns(std::slice::from_ref(st), var)
}

fn body_reassigns(stmts: &[Stmt], var: &str) -> bool {
    fn expr_assigns(e: &Expr, var: &str) -> bool {
        match e {
            Expr::Call { name, args, kwargs } => {
                name == var
                    || args.iter().any(|a| expr_assigns(a, var))
                    || kwargs.iter().any(|(_, v)| expr_assigns(v, var))
            }
            Expr::MethodCall { obj, name, args, kwargs } => {
                (name == "append" || name == "extend" || name == "insert" || name == "pop" || name == "remove")
                    && expr_assigns(obj, var)
                    || matches!(&**obj, Expr::Name(n) if n == var)
                        && matches!(name.as_str(), "append" | "extend" | "insert" | "pop" | "remove" | "sort" | "reverse")
                    || args.iter().any(|a| expr_assigns(a, var))
                    || kwargs.iter().any(|(_, v)| expr_assigns(v, var))
                    || expr_assigns(obj, var)
            }
            Expr::Bin { l, r, .. } | Expr::BoolOp { l, r, .. } | Expr::Compare { l, r, .. } => {
                expr_assigns(l, var) || expr_assigns(r, var)
            }
            Expr::Unary { e, .. } => expr_assigns(e, var),
            Expr::Attr { obj, .. } => expr_assigns(obj, var),
            Expr::Index { obj, idx } => expr_assigns(obj, var) || expr_assigns(idx, var),
            Expr::List(items) | Expr::Tuple(items) | Expr::Set(items) => {
                items.iter().any(|a| expr_assigns(a, var))
            }
            Expr::Dict(pairs) => pairs
                .iter()
                .any(|(k, v)| expr_assigns(k, var) || expr_assigns(v, var)),
            Expr::FStr(parts) => parts.iter().any(|p| match p {
                crate::ast::FStrPart::Lit(_) => false,
                crate::ast::FStrPart::Expr { expr, .. } => expr_assigns(expr, var),
            }),
            _ => false,
        }
    }
    fn stmt_assigns(s: &Stmt, var: &str) -> bool {
        match s {
            Stmt::Assign { name, .. } => name == var,
            Stmt::AnnAssign { name, .. } => name == var,
            Stmt::AugAssign { target, .. } => {
                matches!(target, Expr::Name(n) if n == var)
                    || matches!(target, Expr::Index { obj, .. } if matches!(&**obj, Expr::Name(n) if n == var))
                    || matches!(target, Expr::Attr { obj, .. } if matches!(&**obj, Expr::Name(n) if n == var))
            }
            Stmt::TupleAssign { targets, .. } => targets.iter().any(|t| t == var),
            Stmt::IndexAssign { obj, .. } => matches!(obj, Expr::Name(n) if n == var),
            Stmt::AttrAssign { obj, .. } => matches!(obj, Expr::Name(n) if n == var),
            Stmt::ExprStmt(e) => expr_assigns(e, var),
            Stmt::If { cond, body, orelse } => {
                expr_assigns(cond, var)
                    || body.iter().any(|x| stmt_assigns(x, var))
                    || orelse.iter().any(|x| stmt_assigns(x, var))
            }
            Stmt::While { cond, body } => {
                expr_assigns(cond, var) || body.iter().any(|x| stmt_assigns(x, var))
            }
            Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => {
                body.iter().any(|x| stmt_assigns(x, var))
            }
            Stmt::Try { body, handlers, orelse, finally } => {
                body.iter().any(|x| stmt_assigns(x, var))
                    || handlers.iter().any(|h| h.body.iter().any(|x| stmt_assigns(x, var)))
                    || orelse.iter().any(|x| stmt_assigns(x, var))
                    || finally.iter().any(|x| stmt_assigns(x, var))
            }
            Stmt::Match { cases, .. } => {
                cases.iter().any(|c| c.body.iter().any(|x| stmt_assigns(x, var)))
            }
            Stmt::With { body, .. } => body.iter().any(|x| stmt_assigns(x, var)),
            _ => false,
        }
    }
    stmts.iter().any(|s| stmt_assigns(s, var))
}

impl Gen {
    pub(crate) fn gen_stmt_legacy(&mut self, s: &Stmt) -> Result<(), String> {
        match s {
            Stmt::Assign { name, value } => {
                if matches!(value, Expr::None) {
                    return Ok(());
                }
                if self.try_gen_partial(name, value)? {
                    return Ok(());
                }
                let ty = self.expr_ty(value)?;
                if ty == Ty::Unit {
                    return Err(format!("assignment to '{}' has no value", name));
                }
                let raw = if ty == Ty::Lambda { "()".to_string() } else { self.gen_expr(value)? };
                if self.is_qval_target(name) {
                    return self.qval_bind(name, &ty, raw);
                }
                let inf_ty = self.expr_ty(value)?;
                let val = if ty != inf_ty && !matches!(ty, Ty::Lambda) {
                    self.coerce_value(&ty, &inf_ty, raw, "assignment")?
                } else {
                    self.copy_val(&ty, raw)
                };
                if self.declared.contains(name) {
                    let old = self.env.get(name).cloned().unwrap_or(Ty::Int);
                    if old != ty {
                        return Err(format!(
                            "variable '{}' changes type ({:?} -> {:?}); needs manual review",
                            name, old, ty
                        ));
                    }
                    if self.ref_params.contains(name) {
                        self.line(&format!("*{} = {};", name, val));
                    } else {
                        let l = format!("{} = {};", name, val);
                        self.line(&l);
                    }
                } else {
                    self.env.insert(name.clone(), ty.clone());
                    self.declared.insert(name.clone());
                    let l = format!("let mut {}: {} = {};", name, ty.rust(), val);
                    self.line(&l);
                }
                Ok(())
            }
            Stmt::TupleAssign { targets, value } => {
                let ty = self.expr_ty(value)?;
                let ts = match ty {
                    Ty::Tuple(ts) => ts,
                    _ => return Err("tuple unpacking needs a tuple value".to_string()),
                };
                if ts.len() != targets.len() {
                    return Err(format!(
                        "cannot unpack {} values into {} targets",
                        ts.len(),
                        targets.len()
                    ));
                }
                let raw = self.gen_expr(value)?;
                let tmp = self.fresh("__unpack");
                self.line(&format!("let {} = {};", tmp, raw));
                for (i, (tgt, t)) in targets.iter().zip(ts.iter()).enumerate() {
                    if tgt == "_" {
                        self.line(&format!("let _ = {}.{};", tmp, i));
                        continue;
                    }
                    if self.declared.contains(tgt) {
                        let old = self.env.get(tgt).cloned().unwrap_or(Ty::Int);
                        if old != *t {
                            return Err(format!(
                                "variable '{}' changes type ({:?} -> {:?}); needs manual review",
                                tgt, old, t
                            ));
                        }
                        self.line(&format!("{} = {}.{};", tgt, tmp, i));
                    } else {
                        self.env.insert(tgt.clone(), t.clone());
                        self.declared.insert(tgt.clone());
                        self.line(&format!(
                            "let mut {}: {} = {}.{};",
                            tgt,
                            t.rust(),
                            tmp,
                            i
                        ));
                    }
                }
                Ok(())
            }
            Stmt::AttrAssign { obj, attr, value } => {
                let vty = self.expr_ty(value)?;
                if vty == Ty::Unit {
                    return Err("assignment value has no value".to_string());
                }
                let raw = self.gen_expr(value)?;
                let val = self.copy_val(&vty, raw);
                if attr.as_str() == "headers" {
                    if let Ok(Ty::ReqSession) = self.expr_ty(obj) {
                        if vty != Ty::Dict(Box::new(Ty::Str), Box::new(Ty::Str)) {
                            return Err("session.headers must be a dict of str to str".to_string());
                        }
                        let ocode = self.gen_expr(obj)?;
                        self.line(&format!("({}).borrow_mut().headers = {};", ocode, val));
                        return Ok(());
                    }
                }
                if matches!(obj, Expr::Name(n) if n == "self") {
                    let cname = self
                        .cur_class
                        .clone()
                        .ok_or_else(|| "'self' can only be used inside a class method".to_string())?;
                    let info = self
                        .classes
                        .get(&cname)
                        .cloned()
                        .ok_or_else(|| format!("unknown class '{}'", cname))?;
                    if info.methods.get(attr).map(|m| m.is_property).unwrap_or(false) {
                        return Err(format!("property '{}.{}' is read-only", cname, attr));
                    }
                    let fty = info
                        .fields
                        .iter()
                        .find(|(n, _)| n == attr)
                        .map(|(_, t)| t.clone())
                        .ok_or_else(|| format!("class '{}' has no attribute '{}'", cname, attr))?;
                    if fty != vty {
                        return Err(format!(
                            "attribute '{}' expects {:?}, got {:?}",
                            attr, fty, vty
                        ));
                    }
                    self.line(&format!("self.{} = {};", member_ident(attr), val));
                    return Ok(());
                }
                let oty = self.expr_ty(obj)?;
                let cname = match oty {
                    Ty::Class(c) => c,
                    _ => return Err("attribute assignment is only supported on class objects".to_string()),
                };
                let info = self
                    .classes
                    .get(&cname)
                    .cloned()
                    .ok_or_else(|| format!("unknown class '{}'", cname))?;
                if info.methods.get(attr).map(|m| m.is_property).unwrap_or(false) {
                    return Err(format!("property '{}.{}' is read-only", cname, attr));
                }
                let fty = info
                    .fields
                    .iter()
                    .find(|(n, _)| n == attr)
                    .map(|(_, t)| t.clone())
                    .ok_or_else(|| format!("class '{}' has no attribute '{}'", cname, attr))?;
                if fty != vty {
                    return Err(format!(
                        "attribute '{}' expects {:?}, got {:?}",
                        attr, fty, vty
                    ));
                }
                let ocode = self.gen_expr(obj)?;
                let l = format!(
                    "({}).borrow_mut().{} = {};",
                    ocode,
                    member_ident(attr),
                    val
                );
                self.line(&l);
                Ok(())
            }
            Stmt::IndexAssign { obj, idx, value } => {
                if let Ok(Ty::Shim(ref shim)) = self.expr_ty(obj) {
                    if shim == "QFlaskConfig" {
                        let kt = self.expr_ty(idx)?;
                        let vt = self.expr_ty(value)?;
                        let ocode = self.gen_expr(obj)?;
                        let kc = self.gen_expr(idx)?;
                        let kk = if kt == Ty::QVal { format!("__qval_str(&({}))", kc) } else { kc };
                        let vc = self.gen_expr(value)?;
                        let q = self.qval_wrap_value("config value", &vt, vc)?;
                        self.line(&format!("__qfc_set(&({}), &({}), {});", ocode, kk, q));
                        return Ok(());
                    }
                }
                if let Expr::Attr { obj: base, name: attr } = obj {
                    if attr.as_str() == "headers" {
                        if let Ok(Ty::ReqSession) = self.expr_ty(base) {
                            let k_ty = self.expr_ty(idx)?;
                            let v_ty = self.expr_ty(value)?;
                            if k_ty != Ty::Str || v_ty != Ty::Str {
                                return Err("session.headers key and value must be strings".to_string());
                            }
                            let b = self.gen_expr(base)?;
                            let k = self.gen_expr(idx)?;
                            let v = self.gen_expr(value)?;
                            self.line(&format!("({}).borrow_mut().headers.insert(({}).clone(), ({}).clone());", b, k, v));
                            return Ok(());
                        }
                    }
                }
                if !matches!(obj, Expr::Name(_)) {
                    fn chain(e: &Expr, out: &mut Vec<Expr>) -> Option<String> {
                        match e {
                            Expr::Name(n) => Some(n.clone()),
                            Expr::Index { obj: o, idx } => {
                                let base = chain(o, out)?;
                                out.push((**idx).clone());
                                Some(base)
                            }
                            _ => None,
                        }
                    }
                    let mut idxs: Vec<Expr> = Vec::new();
                    if let Some(base) = chain(obj, &mut idxs) {
                        idxs.push(idx.clone());
                        let mut cur_ty = self
                            .env
                            .get(&base)
                            .cloned()
                            .ok_or_else(|| format!("unknown variable '{}'", base))?;
                        let v_ty = self.expr_ty(value)?;
                        let mut path = base.clone();
                        let mut guards: Vec<String> = Vec::new();
                        for (n, ix) in idxs.iter().enumerate() {
                            let k_ty = self.expr_ty(ix)?;
                            match &cur_ty {
                                Ty::List(inner) => {
                                    if k_ty != Ty::Int {
                                        return Err("list index must be an integer".to_string());
                                    }
                                    let raw_i = self.gen_expr(ix)?;
                                    let iname = self.fresh("__i");
                                    guards.push(format!("let {}: usize = __qidx(({}).len(), {});", iname, path, raw_i));
                                    path = format!("{}[{}]", path, iname);
                                    cur_ty = (**inner).clone();
                                }
                                Ty::Dict(k, v) => {
                                    if !crate::types::types_compatible(k, &k_ty) {
                                        return Err("dict key type mismatch".to_string());
                                    }
                                    let raw_k = self.gen_expr(ix)?;
                                    let kne = format!("__qnd_{}", self.fresh("k"));
                                    guards.push(format!("let {} = {};", kne, self.copy_val(k, raw_k)));
                                    path = format!("({}).get_mut(&{}).expect(\"KeyError\")", path, kne);
                                    cur_ty = (**v).clone();
                                }
                                _ => return Err("index assignment is only supported for dicts and lists".to_string()),
                            }
                        }
                        if !crate::types::types_compatible(&cur_ty, &v_ty) {
                            return Err("list element type mismatch".to_string());
                        }
                        let raw_v = self.gen_expr(value)?;
                        let v_code = self.coerce_value(&cur_ty, &v_ty, raw_v, "index value")?;
                        let stmt = format!("{} = {};", path, v_code);
                        self.line(&format!("{{ {} {} }}", guards.join(" "), stmt));
                        return Ok(());
                    }
                    return Err("index assignment needs a variable on the left".to_string());
                }
                let name = match obj {
                    Expr::Name(n) => n.clone(),
                    _ => return Err("index assignment needs a variable on the left".to_string()),
                };
                let obj_ty = self
                    .env
                    .get(&name)
                    .cloned()
                    .ok_or_else(|| format!("unknown variable '{}'", name))?;
                let k_ty = self.expr_ty(idx)?;
                let v_ty = self.expr_ty(value)?;
                let raw_v = self.gen_expr(value)?;
                let v_code = self.copy_val(&v_ty, raw_v.clone());
                match obj_ty {
                    Ty::Dict(k, v) | Ty::DefaultDict(k, v) => {
                        if !crate::types::types_compatible(&k, &k_ty) {
                            return Err("dict key type mismatch".to_string());
                        }
                        if !crate::types::types_compatible(&v, &v_ty) {
                            return Err("dict value type mismatch".to_string());
                        }
                        let raw_k = self.gen_expr(idx)?;
                        let k_code = self.coerce_value(&k, &k_ty, raw_k, "dict key")?;
                        let val_code = self.coerce_value(&v, &v_ty, raw_v.clone(), "dict value")?;
                        let l = format!("{}.insert({}, {});", name, k_code, val_code);
                        self.line(&l);
                        Ok(())
                    }
                    Ty::Counter(k) => {
                        if k_ty != *k {
                            return Err("counter key type mismatch".to_string());
                        }
                        if v_ty != Ty::Int {
                            return Err("counter values must be ints".to_string());
                        }
                        let raw_k = self.gen_expr(idx)?;
                        let k_code = self.copy_val(&k_ty, raw_k);
                        let l = format!("{}.insert({}, {});", name, k_code, v_code);
                        self.line(&l);
                        Ok(())
                    }
                    Ty::List(inner) => {
                        if k_ty != Ty::Int {
                            return Err("list index must be an integer".to_string());
                        }
                        if !crate::types::types_compatible(&inner, &v_ty) {
                            return Err("list element type mismatch".to_string());
                        }
                        let raw_i = self.gen_expr(idx)?;
                        let i_name = self.fresh("__i");
                        let val_code = self.coerce_value(&inner, &v_ty, raw_v.clone(), "list item")?;
                        self.line(&format!(
                            "{{ let {}: usize = __qidx({}.len(), {}); {}[{}] = {}; }}",
                            i_name, name, raw_i, name, i_name, val_code
                        ));
                        Ok(())
                    }
                    Ty::Json => {
                        if k_ty != Ty::Str {
                            return Err("json index assignment needs a string key".to_string());
                        }
                        let raw_k = self.gen_expr(idx)?;
                        self.line(&format!("{}.__set(&({}), {});", name, raw_k, v_code));
                        Ok(())
                    }
                    _ => Err("index assignment is only supported for dicts and lists".to_string()),
                }
            }
            Stmt::AugAssign { target, op, value } => self.gen_aug_assign(target, *op, value),
            Stmt::If { cond, body, orelse } => {
                let c = self.gen_cond(cond)?;
                self.line(&format!("if {} {{", c));
                self.block(body)?;
                if !orelse.is_empty() {
                    self.line("} else {");
                    self.block(orelse)?;
                }
                self.line("}");
                Ok(())
            }
            Stmt::While { cond, body } => {
                let c = self.gen_cond(cond)?;
                self.line(&format!("while {} {{", c));
                self.block(body)?;
                self.line("}");
                Ok(())
            }
            Stmt::ForRange {
                var,
                start,
                end,
                step,
                body,
            } => {
                let aty = self.expr_ty(start)?;
                let bty = self.expr_ty(end)?;
                if aty != Ty::Int || bty != Ty::Int {
                    return Err("range() bounds must be integers".to_string());
                }
                let old_var = self.env.get(var).cloned();
                if let Some(st) = step {
                    let sty = self.expr_ty(st)?;
                    if sty != Ty::Int {
                        return Err("range() step must be an integer".to_string());
                    }
                    let a = self.gen_expr(start)?;
                    let b = self.gen_expr(end)?;
                    if let Expr::Int(n) = st {
                        let n = *n;
                        if n == 0 {
                            return Err("range() step cannot be zero".to_string());
                        }
                        self.env.insert(var.clone(), Ty::Int);
                        let mv = if var == "_" { "" } else { "mut " };
                        if n == 1 {
                            self.line(&format!("for {}{} in ({})..({}) {{", mv, var, a, b));
                        } else if n > 0 {
                            self.line(&format!(
                                "for {}{} in (({})..({})).step_by({}usize) {{",
                                mv, var, a, b, n as usize
                            ));
                        } else {
                            let mag = (-n) as usize;
                            if mag == 1 {
                                self.line(&format!("for {}{} in ((({}) + 1)..=({})).rev() {{", mv, var, b, a));
                            } else {
                                self.line(&format!(
                                    "for {}{} in ((({}) + 1)..=({})).rev().step_by({}usize) {{",
                                    mv, var, b, a, mag
                                ));
                            }
                        }
                        self.block(body)?;
                        self.line("}");
                    } else {
                        let s_expr = self.gen_expr(st)?;
                        let i_name = self.fresh("__i");
                        let e_name = self.fresh("__end");
                        let s_name = self.fresh("__step");
                        self.line(&format!("let mut {}: i64 = {};", i_name, a));
                        self.line(&format!("let {}: i64 = {};", e_name, b));
                        self.line(&format!("let {}: i64 = {};", s_name, s_expr));
                        self.line(&format!(
                            "if {} == 0 {{ panic!(\"range() step cannot be zero\"); }}",
                            s_name
                        ));
                        self.line(&format!(
                            "while (({} > 0 && {} < {}) || ({} < 0 && {} > {})) {{",
                            s_name, i_name, e_name, s_name, i_name, e_name
                        ));
                        self.indent += 1;
                        self.env.insert(var.clone(), Ty::Int);
                        self.line(&format!("let {}: i64 = {};", var, i_name));
                        self.line(&format!("{} += {};", i_name, s_name));
                        for b_stmt in body {
                            self.gen_stmt(b_stmt)?;
                        }
                        self.indent -= 1;
                        self.line("}");
                    }
                } else {
                    let a = self.gen_expr(start)?;
                    let b = self.gen_expr(end)?;
                    self.env.insert(var.clone(), Ty::Int);
                    let mv = if var == "_" { "" } else { "mut " };
                    self.line(&format!("for {}{} in ({})..({}) {{", mv, var, a, b));
                    self.block(body)?;
                    self.line("}");
                }
                match old_var {
                    Some(t) => {
                        self.env.insert(var.clone(), t);
                    }
                    None => {
                        self.env.remove(var);
                    }
                }
                Ok(())
            }
            Stmt::ForIn { vars, iter, body } => {
                let ity = self.expr_ty(iter)?;
                let vec_code = self.to_vec_expr(iter, &ity)?;
                let elem = elem_type_of_iter(&ity)
                    .ok_or_else(|| "for loop: unsupported iterable type".to_string())?;
                let old_vars: Vec<(String, Option<Ty>)> = vars
                    .iter()
                    .map(|v| (v.clone(), self.env.get(v).cloned()))
                    .collect();
                if vars.len() == 1 {
                    self.env.insert(vars[0].clone(), elem);
                    let mv = if vars[0] == "_" { "" } else { "mut " };
                    self.line(&format!("for {}{} in {} {{", mv, vars[0], vec_code));
                    self.block(body)?;
                    self.line("}");
                } else {
                    let ts = match &elem {
                        Ty::Tuple(ts) if ts.len() == vars.len() => ts.clone(),
                        _ => {
                            return Err(
                                "tuple unpacking in a for loop needs a list of tuples with the same length"
                                    .to_string(),
                            )
                        }
                    };
                    for (v, t) in vars.iter().zip(ts.iter()) {
                        self.env.insert(v.clone(), t.clone());
                    }
                    let pat: Vec<String> = vars
                        .iter()
                        .map(|v| if v == "_" { "_".to_string() } else { format!("mut {}", v) })
                        .collect();
                    self.line(&format!(
                        "for ({}) in {} {{",
                        pat.join(", "),
                        vec_code
                    ));
                    self.block(body)?;
                    self.line("}");
                }
                for (v, old) in old_vars {
                    match old {
                        Some(t) => {
                            self.env.insert(v, t);
                        }
                        None => {
                            self.env.remove(&v);
                        }
                    }
                }
                Ok(())
            }
            Stmt::FuncDef { name, params, body, is_lru_cache, .. } => {
                for p in params {
                    if is_rust_keyword_ident(&p.name) {
                        return Err(format!("parameter '{}' is a Rust keyword", p.name));
                    }
                }
                let sig = self
                    .funcs
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("missing signature for '{}'", name))?;
                let is_gen = has_yield(body);
                if *is_lru_cache {
                    if is_gen {
                        return Err(format!(
                            "@lru_cache is not supported on generator function '{}'",
                            name
                        ));
                    }
                    if sig.vararg.is_some() || sig.varkw.is_some() {
                        return Err(format!(
                            "@lru_cache on '{}' does not support *args or **kwargs",
                            name
                        ));
                    }
                    for (i, t) in sig.params.iter().enumerate() {
                        if !matches!(t, Ty::Int | Ty::Str | Ty::Bool) {
                            let pname = params
                                .get(i)
                                .map(|p| p.name.as_str())
                                .unwrap_or("?");
                            return Err(format!(
                                "@lru_cache on '{}' supports int, str or bool parameters (parameter '{}' has type {:?})",
                                name, pname, t
                            ));
                        }
                    }
                }
                if !is_gen && sig.ret != Ty::Unit && !always_returns(body) {
                    return Err(format!(
                        "function '{}' may finish without returning a value; add a return on every path",
                        name
                    ));
                }
                if params.len() != sig.params.len() {
                    return Err(format!("function '{}': parameter count mismatch", name));
                }
                let ps: Vec<String> = params
                    .iter()
                    .zip(sig.params.iter())
                    .map(|(p, t)| {
                        if p.vararg {
                            format!("mut {}: Vec<{}>", p.name, self.sig_rust(t))
                        } else if p.varkw {
                            format!("mut {}: HashMap<String, {}>", p.name, self.sig_rust(t))
                        } else {
                            format!("mut {}: {}", p.name, self.sig_rust(t))
                        }
                    })
                    .collect();
                let emit_name = if *is_lru_cache {
                    format!("{}__impl", name)
                } else {
                    name.clone()
                };
                self.line(&format!("fn {}({}) -> {} {{", rust_ident(&emit_name), ps.join(", "), self.sig_rust(&sig.ret)));
                let saved_env = std::mem::take(&mut self.env);
                let saved_decl = std::mem::take(&mut self.declared);
                let old_ret = self.cur_ret.clone();
                let old_class = self.cur_class.clone();
                let old_def = self.cur_def_class.clone();
                let saved_gen_buf = self.gen_buf.clone();
                let saved_gen_elem = self.gen_elem.clone();
                let saved_exc = std::mem::take(&mut self.exc_stack);
                self.cur_ret = sig.ret.clone();
                self.cur_class = None;
                self.cur_def_class = None;
                for (p, t) in params.iter().zip(sig.params.iter()) {
                    let pt = if p.vararg {
                        Ty::List(Box::new(t.clone()))
                    } else if p.varkw {
                        Ty::Dict(Box::new(Ty::Str), Box::new(t.clone()))
                    } else {
                        t.clone()
                    };
                    self.env.insert(p.name.clone(), pt);
                    self.declared.insert(p.name.clone());
                }
                for (k, (t, _)) in &self.module_consts {
                    self.env.entry(k.clone()).or_insert(t.clone());
                }
                self.indent += 1;
                self.hoist_ast_locals(body);
                if is_gen {
                    let elem = match &sig.ret {
                        Ty::List(inner) => (**inner).clone(),
                        _ => Ty::Int,
                    };
                    let buf = self.fresh("__gen");
                    self.line(&format!("let mut {}: Vec<{}> = Vec::new();", buf, elem.rust()));
                    self.gen_buf = Some(buf);
                    self.gen_elem = Some(elem);
                }
                for st in body {
                    self.gen_stmt(st)?;
                }
                if is_gen {
                    let buf = self.gen_buf.clone().unwrap_or_else(|| "__gen".to_string());
                    self.line(&format!("return {};", buf));
                }
                self.indent -= 1;
                self.env = saved_env;
                self.declared = saved_decl;
                self.cur_ret = old_ret;
                self.cur_class = old_class;
                self.cur_def_class = old_def;
                self.gen_buf = saved_gen_buf;
                self.gen_elem = saved_gen_elem;
                self.exc_stack = saved_exc;
                self.line("}");
                if *is_lru_cache {
                    let ps_plain: Vec<String> = params
                        .iter()
                        .zip(sig.params.iter())
                        .map(|(p, t)| format!("{}: {}", p.name, t.rust()))
                        .collect();
                    let key_ty = if sig.params.is_empty() {
                        "()".to_string()
                    } else if sig.params.len() == 1 {
                        sig.params[0].rust()
                    } else {
                        let parts: Vec<String> =
                            sig.params.iter().map(|t| t.rust()).collect();
                        format!("({})", parts.join(", "))
                    };
                    let key_expr = if params.is_empty() {
                        "()".to_string()
                    } else if params.len() == 1 {
                        format!("{}.clone()", params[0].name)
                    } else {
                        let parts: Vec<String> = params
                            .iter()
                            .map(|p| format!("{}.clone()", p.name))
                            .collect();
                        format!("({})", parts.join(", "))
                    };
                    let call_args: Vec<String> =
                        params.iter().map(|p| p.name.clone()).collect();
                    let cache_name = format!("__QCACHE_{}", name);
                    self.line(&format!(
                        "fn {}({}) -> {} {{",
                        rust_ident(name),
                        ps_plain.join(", "),
                        sig.ret.rust()
                    ));
                    self.indent += 1;
                    self.line(&format!(
                        "thread_local! {{ static {}: std::cell::RefCell<std::collections::HashMap<{}, {}>> = std::cell::RefCell::new(std::collections::HashMap::new()); }}",
                        cache_name,
                        key_ty,
                        sig.ret.rust()
                    ));
                    self.line(&format!("let __key: {} = {};", key_ty, key_expr));
                    self.line(&format!(
                        "if let Some(__hit) = {}.with(|__c| __c.borrow().get(&__key).cloned()) {{ return __hit; }}",
                        cache_name
                    ));
                    self.line(&format!(
                        "let __res: {} = {}({});",
                        sig.ret.rust(),
                        emit_name,
                        call_args.join(", ")
                    ));
                    self.line(&format!(
                        "{}.with(|__c| {{ __c.borrow_mut().insert(__key, __res.clone()); }});",
                        cache_name
                    ));
                    self.line("__res");
                    self.indent -= 1;
                    self.line("}");
                }
                Ok(())
            }
            Stmt::Yield(e) => {
                let buf = self
                    .gen_buf
                    .clone()
                    .ok_or_else(|| "yield is only supported inside a function".to_string())?;
                let elem = self
                    .gen_elem
                    .clone()
                    .ok_or_else(|| "yield is only supported inside a generator function".to_string())?;
                if let Expr::Call { name, args, kwargs } = e {
                    if name == "__qantara_yield_from" && args.len() == 1 && kwargs.is_empty() {
                        let t = self.expr_ty(&args[0])?;
                        let inner = elem_type_of_iter(&t)
                            .ok_or_else(|| "yield from needs an iterable".to_string())?;
                        if inner != elem {
                            return Err(format!(
                                "yield from element type {:?} does not match generator element {:?}",
                                inner, elem
                            ));
                        }
                        let raw = self.gen_expr(&args[0])?;
                        let tmp = self.fresh("__yf");
                        self.line(&format!("let {} = ({}).clone();", tmp, raw));
                        self.line(&format!("for __yv in {} {{ {}.push(__yv); }}", tmp, buf));
                        return Ok(());
                    }
                }
                let t = self.expr_ty(e)?;
                if t != elem {
                    return Err(format!(
                        "yield value has type {:?}, expected {:?}",
                        t, elem
                    ));
                }
                let raw = self.gen_expr(e)?;
                let val = self.copy_val(&t, raw);
                self.line(&format!("{}.push({});", buf, val));
                Ok(())
            }
            Stmt::AnnAssign { name, default, annot } => {
                let Some(value) = default else { return Ok(()); };
                if matches!(value, Expr::None) {
                    return Ok(());
                }
                if self.try_gen_partial(name, value)? {
                    return Ok(());
                }
                let empty_dict = matches!(value, Expr::Dict(p) if p.is_empty());
                let annot_dict = if empty_dict {
                    match crate::types::annot_ty_for(annot, &self.classes) {
                        Some(t @ Ty::Dict(_, _)) => Some(t),
                        _ => None,
                    }
                } else {
                    None
                };
                let inf = match &annot_dict {
                    Some(t) => t.clone(),
                    None => self.expr_ty(value)?,
                };
                if inf == Ty::Unit {
                    return Err(format!("assignment to '{}' has no value", name));
                }
                let ty = crate::types::merge_decl_ty(annot, Some(inf.clone()), &self.classes)
                    .unwrap_or(Ty::QVal);
                let raw = if ty == Ty::Lambda {
                    "()".to_string()
                } else if annot_dict.is_some() {
                    "HashMap::new()".to_string()
                } else {
                    self.gen_expr(value)?
                };
                if self.is_qval_target(name) {
                    return self.qval_bind(name, &ty, raw);
                }
                let val = if ty != inf && !matches!(ty, Ty::Lambda) {
                    self.coerce_value(&ty, &inf, raw, "assignment")?
                } else {
                    self.copy_val(&ty, raw)
                };
                if self.declared.contains(name) {
                    let old = self.env.get(name).cloned().unwrap_or(Ty::Int);
                    if old != ty {
                        return Err(format!(
                            "variable '{}' changes type ({:?} -> {:?}); needs manual review",
                            name, old, ty
                        ));
                    }
                    if self.ref_params.contains(name) {
                        self.line(&format!("*{} = {};", name, val));
                    } else {
                        let l = format!("{} = {};", name, val);
                        self.line(&l);
                    }
                } else {
                    self.env.insert(name.clone(), ty.clone());
                    self.declared.insert(name.clone());
                    let l = format!("let mut {}: {} = {};", name, ty.rust(), val);
                    self.line(&l);
                }
                Ok(())
            }
            Stmt::ClassDef { .. } => Err("classes can only be defined at module top level".to_string()),
            Stmt::Import { .. } | Stmt::FromImport { .. } => {
                if self.lenient {
                    Ok(())
                } else {
                    Err("imports are only supported at module top level".to_string())
                }
            }
            Stmt::Return(opt) => match opt {
                Some(e) => {
                    if let Some(buf) = self.gen_buf.clone() {
                        self.line(&format!("return {};", buf));
                        return Ok(());
                    }
                    let t = self.expr_ty(e)?;
                    if t == Ty::Lambda && matches!(self.cur_ret, Ty::Unit | Ty::Lambda) {
                        self.line("return ();");
                        return Ok(());
                    }
                    let empty_list = matches!(e, Expr::List(items) if items.is_empty());
                    let ok = crate::types::types_compatible(&self.cur_ret, &t)
                        || (empty_list && matches!(self.cur_ret, Ty::List(_)));
                    if !ok {
                        return Err(format!(
                            "return type {:?} does not match function return type {:?}",
                            t, self.cur_ret
                        ));
                    }
                    let v = self.gen_expr(e)?;
                    let v = if self.cur_ret != t {
                        self.coerce_value(&self.cur_ret, &t, v, "return value")?
                    } else if self.cur_ret.needs_clone() {
                        format!("({}).clone()", v)
                    } else {
                        v
                    };
                    self.line(&format!("return {};", v));
                    Ok(())
                }
                None => {
                    if let Some(buf) = self.gen_buf.clone() {
                        self.line(&format!("return {};", buf));
                        return Ok(());
                    }
                    if self.cur_ret != Ty::Unit {
                        return Err(
                            "return without a value in a function that returns a value".to_string()
                        );
                    }
                    self.line("return;");
                    Ok(())
                }
            },
            Stmt::ExprStmt(e) => self.gen_expr_stmt(e),
            Stmt::Break => {
                self.line("break;");
                Ok(())
            }
            Stmt::Continue => {
                self.line("continue;");
                Ok(())
            }
            Stmt::Pass => {
                self.line("// pass");
                Ok(())
            }
            Stmt::Try { body, handlers, orelse, finally } => {
                self.check_try_body(body, &HashSet::new())?;
                for h in handlers {
                    self.check_try_body(&h.body, &HashSet::new())?;
                }
                self.check_try_body(orelse, &HashSet::new())?;
                self.check_try_body(finally, &HashSet::new())?;
                let tmp = self.fresh("__try");
                self.line(&format!(
                    "let {} = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {{",
                    tmp
                ));
                self.indent += 1;
                for st in body {
                    self.gen_stmt(st)?;
                }
                self.indent -= 1;
                self.line("}));");
                let needs_finally = !finally.is_empty();
                let perr = self.fresh("__perr");
                let pend = self.fresh("__pending");
                if needs_finally {
                    self.line(&format!(
                        "let mut {}: Option<std::boxed::Box<dyn std::any::Any + Send>> = None;",
                        pend
                    ));
                }
                self.line(&format!("if let Err({}) = {} {{", perr, tmp));
                self.indent += 1;
                let qerr = self.fresh("__qerr");
                self.line(&format!("let {} = __qerror_of(&{});", qerr, perr));
                let mut first = true;
                for h in handlers {
                    let cond = if h.kinds.is_empty() {
                        "true".to_string()
                    } else {
                        let parts: Vec<String> = h
                            .kinds
                            .iter()
                            .map(|k| format!("__qmatch(&{}, \"{}\")", qerr, escape_str_lit(k)))
                            .collect();
                        format!("({})", parts.join(" || "))
                    };
                    if first {
                        self.line(&format!("if {} {{", cond));
                        first = false;
                    } else {
                        self.line(&format!("}} else if {} {{", cond));
                    }
                    self.indent += 1;
                    self.exc_stack.push(qerr.clone());
                    if let Some(nm) = &h.name {
                        self.env.insert(nm.clone(), Ty::Str);
                        self.declared.insert(nm.clone());
                        self.line(&format!("let mut {}: String = {}.msg.clone();", nm, qerr));
                    }
                    for st in &h.body {
                        self.gen_stmt(st)?;
                    }
                    self.exc_stack.pop();
                    self.indent -= 1;
                }
                if !first {
                    self.line("} else {");
                    self.indent += 1;
                    if needs_finally {
                        self.line(&format!("{} = Some({});", pend, perr));
                    } else {
                        self.line(&format!("std::panic::resume_unwind({});", perr));
                    }
                    self.indent -= 1;
                    self.line("}");
                } else {
                    if needs_finally {
                        self.line(&format!("{} = Some({});", pend, perr));
                    } else {
                        self.line(&format!("std::panic::resume_unwind({});", perr));
                    }
                }
                self.indent -= 1;
                self.line("} else {");
                self.indent += 1;
                for st in orelse {
                    self.gen_stmt(st)?;
                }
                self.indent -= 1;
                self.line("}");
                if needs_finally {
                    for st in finally {
                        self.gen_stmt(st)?;
                    }
                    let pp = self.fresh("__pend");
                    self.line(&format!("if let Some({}) = {} {{", pp, pend));
                    self.indent += 1;
                    self.line(&format!("std::panic::resume_unwind({});", pp));
                    self.indent -= 1;
                    self.line("}");
                }
                Ok(())
            }
            Stmt::Match { subject, cases } => {
                let sty = self.expr_ty(subject)?;
                if sty == Ty::Unit {
                    return Err("match subject has no value".to_string());
                }
                let scode = self.gen_expr(subject)?;
                let tmp = self.fresh("__match");
                let init = self.copy_val(&sty, scode);
                self.line(&format!("let {}: {} = {};", tmp, sty.rust(), init));
                for (ci, c) in cases.iter().enumerate() {
                    let is_plain_capture =
                        c.patterns.len() == 1 && matches!(c.patterns[0], Pattern::Capture(_));
                    if is_plain_capture && ci + 1 != cases.len() {
                        return Err(
                            "capture pattern 'case name:' must be the last case".to_string()
                        );
                    }
                    let mut captured: Vec<String> = Vec::new();
                    for p in &c.patterns {
                        pattern_captures(p, &mut captured);
                    }
                    let saved: Vec<(String, Option<Ty>, bool)> = captured
                        .iter()
                        .map(|n| {
                            (
                                n.clone(),
                                self.env.get(n).cloned(),
                                self.declared.contains(n),
                            )
                        })
                        .collect();
                    let mut cond_parts: Vec<String> = Vec::new();
                    let mut bind_lines: Vec<String> = Vec::new();
                    for p in &c.patterns {
                        let (cond, binds) = self.gen_pattern(p, &sty, &tmp)?;
                        cond_parts.push(cond);
                        if c.patterns.len() > 1 && !binds.is_empty() {
                            return Err("OR patterns cannot bind variables".to_string());
                        }
                        bind_lines.extend(binds);
                    }
                    let mut base = format!("({})", cond_parts.join(" || "));
                    let guard_code = match &c.guard {
                        Some(g) => Some(self.gen_cond(g)?),
                        None => None,
                    };
                    if let Some(gc) = &guard_code {
                        if bind_lines.is_empty() {
                            base = format!("({}) && ({})", base, gc);
                        }
                    }
                    if ci == 0 {
                        self.line(&format!("if {} {{", base));
                    } else {
                        self.line(&format!("}} else if {} {{", base));
                    }
                    self.indent += 1;
                    for b in &bind_lines {
                        self.line(b);
                    }
                    if let Some(gc) = guard_code.as_ref().filter(|_| !bind_lines.is_empty()) {
                        self.line(&format!("if {} {{", gc));
                        self.indent += 1;
                        for st in &c.body {
                            self.gen_stmt(st)?;
                        }
                        self.indent -= 1;
                        self.line("}");
                    } else {
                        for st in &c.body {
                            self.gen_stmt(st)?;
                        }
                    }
                    self.indent -= 1;
                    for (n, old_env, old_decl) in saved {
                        match old_env {
                            Some(t) => {
                                self.env.insert(n.clone(), t);
                            }
                            None => {
                                self.env.remove(&n);
                            }
                        }
                        if old_decl {
                            self.declared.insert(n);
                        } else {
                            self.declared.remove(&n);
                        }
                    }
                }
                self.line("}");
                Ok(())
            }
            Stmt::Raise { kind, msg } => {
                match kind {
                    None => {
                        let qerr = self
                            .exc_stack
                            .last()
                            .cloned()
                            .ok_or_else(|| "bare raise is only valid inside an except block".to_string())?;
                        self.line(&format!("__qraise(&{}.kind, {}.msg.clone());", qerr, qerr));
                    }
                    Some(k) => {
                        if k == "SystemExit" {
                            let code = match msg {
                                Some(e) => {
                                    let t = self.expr_ty(e)?;
                                    let c = self.gen_expr(e)?;
                                    self.gen_exit_code(&t, c)?
                                }
                                None => "{ std::process::exit(0) }".to_string(),
                            };
                            self.line(&code);
                            return Ok(());
                        }
                        let mcode = match msg {
                            Some(e) => {
                                let t = self.expr_ty(e)?;
                                if t != Ty::Str {
                                    return Err("raise message must be a string".to_string());
                                }
                                self.gen_expr(e)?
                            }
                            None => "String::new()".to_string(),
                        };
                        self.line(&format!("__qraise(\"{}\", {});", escape_str_lit(k), mcode));
                    }
                }
                Ok(())
            }
            Stmt::With { path, mode, as_name, body } => {
                let mode_str = match mode {
                    None => "r".to_string(),
                    Some(Expr::Str(s)) => s.clone(),
                    Some(_) => return Err("open() mode must be a string literal".to_string()),
                };
                if !matches!(mode_str.as_str(), "r" | "w" | "a") {
                    return Err(format!(
                        "file mode '{}' is not supported (use \"r\", \"w\" or \"a\")",
                        mode_str
                    ));
                }
                let pt = self.expr_ty(path)?;
                if pt != Ty::Str {
                    return Err("open() path must be a string".to_string());
                }
                let pcode = self.gen_expr(path)?;
                self.env.insert(as_name.clone(), Ty::File);
                self.declared.insert(as_name.clone());
                self.line(&format!(
                    "let mut {}: QFile = QFile::open(({}).as_str(), \"{}\");",
                    as_name, pcode, mode_str
                ));
                self.block(body)?;
                Ok(())
            }
            Stmt::Assert(e) => {
                let (cond_e, msg_e) = match e {
                    Expr::Tuple(items) if items.len() == 2 => (&items[0], Some(&items[1])),
                    _ => (e, None),
                };
                let c = self.gen_cond(cond_e)?;
                let mcode = match msg_e {
                    Some(me) => {
                        let t = self.expr_ty(me)?;
                        if t != Ty::Str {
                            return Err("assert message must be a string".to_string());
                        }
                        self.gen_expr(me)?
                    }
                    None => "String::new()".to_string(),
                };
                self.line(&format!(
                    "if !({}) {{ __qraise(\"AssertionError\", {}); }}",
                    c, mcode
                ));
                Ok(())
            }
        }
    }

    pub(crate) fn check_try_body(
        &self,
        stmts: &[Stmt],
        local_vars: &HashSet<String>,
    ) -> Result<(), String> {
        for s in stmts {
            match s {
                Stmt::Assign { name, .. } => {
                    if !local_vars.contains(name)
                        && !(self.declared.contains(name) && self.env.contains_key(name))
                    {
                        return Err(format!(
                            "try block assigns '{}' which must be assigned before the try block",
                            name
                        ));
                    }
                }
                Stmt::TupleAssign { targets, .. } => {
                    for name in targets {
                        if !local_vars.contains(name)
                            && !(self.declared.contains(name) && self.env.contains_key(name))
                        {
                            return Err(format!(
                                "try block assigns '{}' which must be assigned before the try block",
                                name
                            ));
                        }
                    }
                }
                Stmt::AugAssign { target, .. } => {
                    if let Expr::Name(name) = target {
                        if !local_vars.contains(name)
                            && !(self.declared.contains(name) && self.env.contains_key(name))
                        {
                            return Err(format!(
                                "try block assigns '{}' which must be assigned before the try block",
                                name
                            ));
                        }
                    }
                }
                Stmt::Return(_) | Stmt::Break | Stmt::Continue => {
                    return Err("return/break/continue inside try is not supported yet".to_string())
                }
                Stmt::FuncDef { .. } | Stmt::ClassDef { .. } => {
                    return Err("functions/classes inside try are not supported".to_string())
                }
                Stmt::If { body, orelse, .. } => {
                    self.check_try_body(body, local_vars)?;
                    self.check_try_body(orelse, local_vars)?;
                }
                Stmt::While { body, .. } => self.check_try_body(body, local_vars)?,
                Stmt::ForRange { var, body, .. } => {
                    let mut lv = local_vars.clone();
                    lv.insert(var.clone());
                    self.check_try_body(body, &lv)?;
                }
                Stmt::ForIn { vars, body, .. } => {
                    let mut lv = local_vars.clone();
                    for v in vars {
                        lv.insert(v.clone());
                    }
                    self.check_try_body(body, &lv)?;
                }
                Stmt::Try { body, handlers, orelse, finally } => {
                    self.check_try_body(body, local_vars)?;
                    for h in handlers {
                        self.check_try_body(&h.body, local_vars)?;
                    }
                    self.check_try_body(orelse, local_vars)?;
                    self.check_try_body(finally, local_vars)?;
                }
                Stmt::Match { cases, .. } => {
                    for c in cases {
                        self.check_try_body(&c.body, local_vars)?;
                    }
                }
                Stmt::Yield(_) | Stmt::AnnAssign { .. } => {}
                Stmt::With { as_name, body, .. } => {
                    let mut lv = local_vars.clone();
                    lv.insert(as_name.clone());
                    self.check_try_body(body, &lv)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub(crate) fn gen_aug_assign(&mut self, target: &Expr, op: BinOp, value: &Expr) -> Result<(), String> {
        let vty = self.expr_ty(value)?;
        let raw_rhs = self.gen_expr(value)?;
        match target {
            Expr::Name(name) => {
                let cur_ty = self
                    .env
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("unknown variable '{}'", name))?;
                let combined = self.aug_combine(op, &cur_ty, name, value, &vty, &raw_rhs)?;
                let l = format!("{} = {};", name, combined);
                self.line(&l);
                Ok(())
            }
            Expr::Index { obj, idx } => {
                let name = match &**obj {
                    Expr::Name(n) => n.clone(),
                    _ => return Err("augmented assignment to an index needs a variable".to_string()),
                };
                let obj_ty = self
                    .env
                    .get(&name)
                    .cloned()
                    .ok_or_else(|| format!("unknown variable '{}'", name))?;
                let k_ty = self.expr_ty(idx)?;
                let raw_idx = self.gen_expr(idx)?;
                match obj_ty {
                    Ty::Dict(k, v) => {
                        if k_ty != *k {
                            return Err("dict key type mismatch".to_string());
                        }
                        if vty != *v {
                            return Err("dict value type mismatch".to_string());
                        }
                        let k_code = self.copy_val(&k_ty, raw_idx);
                        let combined =
                            self.aug_combine(op, &v, "__old", value, &vty, &raw_rhs)?;
                        let l = format!(
                            "{{ let __k = {}; let __old = {}.get(&__k).cloned().unwrap_or_else(|| panic!(\"key not found\")); {}.insert(__k, {}); }}",
                            k_code, name, name, combined
                        );
                        self.line(&l);
                        Ok(())
                    }
                    Ty::DefaultDict(k, v) => {
                        if k_ty != *k {
                            return Err("defaultdict key type mismatch".to_string());
                        }
                        if vty != *v {
                            return Err("defaultdict value type mismatch".to_string());
                        }
                        let k_code = self.copy_val(&k_ty, raw_idx);
                        let default = v
                            .default_rust()
                            .ok_or_else(|| "defaultdict value has no default".to_string())?;
                        let combined =
                            self.aug_combine(op, &v, "__old", value, &vty, &raw_rhs)?;
                        let l = format!(
                            "{{ let __k = {}; let __old = {{ {}.entry(__k.clone()).or_insert({}) }}.clone(); {}.insert(__k, {}); }}",
                            k_code, name, default, name, combined
                        );
                        self.line(&l);
                        Ok(())
                    }
                    Ty::Counter(k) => {
                        if k_ty != *k {
                            return Err("counter key type mismatch".to_string());
                        }
                        if vty != Ty::Int {
                            return Err("counter value type mismatch".to_string());
                        }
                        let k_code = self.copy_val(&k_ty, raw_idx);
                        let combined =
                            self.aug_combine(op, &Ty::Int, "__old", value, &vty, &raw_rhs)?;
                        let l = format!(
                            "{{ let __k = {}; let __old: i64 = *{}.entry(__k.clone()).or_insert(0i64); {}.insert(__k, {}); }}",
                            k_code, name, name, combined
                        );
                        self.line(&l);
                        Ok(())
                    }
                    Ty::List(inner) => {
                        if k_ty != Ty::Int {
                            return Err("list index must be an integer".to_string());
                        }
                        if vty != *inner {
                            return Err("list element type mismatch".to_string());
                        }
                        let combined =
                            self.aug_combine(op, &inner, "__old", value, &vty, &raw_rhs)?;
                        let l = format!(
                            "{{ let __i = __qidx({}.len(), {}); let __old = {}[__i].clone(); {}[__i] = {}; }}",
                            name, raw_idx, name, name, combined
                        );
                        self.line(&l);
                        Ok(())
                    }
                    _ => Err("augmented assignment to this index type is not supported".to_string()),
                }
            }
            Expr::Attr { obj, name: attr } => {
                if matches!(&**obj, Expr::Name(n) if n == "self") {
                    let cname = self
                        .cur_class
                        .clone()
                        .ok_or_else(|| "'self' can only be used inside a class method".to_string())?;
                    let info = self
                        .classes
                        .get(&cname)
                        .cloned()
                        .ok_or_else(|| format!("unknown class '{}'", cname))?;
                    let fty = info
                        .fields
                        .iter()
                        .find(|(n, _)| n == attr)
                        .map(|(_, t)| t.clone())
                        .ok_or_else(|| format!("class '{}' has no attribute '{}'", cname, attr))?;
                    if vty != fty {
                        return Err(format!(
                            "attribute '{}' expects {:?}, got {:?}",
                            attr, fty, vty
                        ));
                    }
                    let cur_code = format!("self.{}", member_ident(attr));
                    let combined = self.aug_combine(op, &fty, &cur_code, value, &vty, &raw_rhs)?;
                    self.line(&format!("self.{} = {};", member_ident(attr), combined));
                    return Ok(());
                }
                let oty = self.expr_ty(obj)?;
                let cname = match oty {
                    Ty::Class(c) => c,
                    _ => return Err("augmented attribute assignment needs a class object".to_string()),
                };
                let info = self
                    .classes
                    .get(&cname)
                    .cloned()
                    .ok_or_else(|| format!("unknown class '{}'", cname))?;
                let fty = info
                    .fields
                    .iter()
                    .find(|(n, _)| n == attr)
                    .map(|(_, t)| t.clone())
                    .ok_or_else(|| format!("class '{}' has no attribute '{}'", cname, attr))?;
                if vty != fty {
                    return Err(format!(
                        "attribute '{}' expects {:?}, got {:?}",
                        attr, fty, vty
                    ));
                }
                let ocode = self.gen_expr(obj)?;
                let combined = self.aug_combine(op, &fty, "__cur", value, &vty, &raw_rhs)?;
                let l = format!(
                    "{{ let __cur = ({o}).borrow().{a}.clone(); ({o}).borrow_mut().{a} = {v}; }}",
                    o = ocode,
                    a = member_ident(attr),
                    v = combined
                );
                self.line(&l);
                Ok(())
            }
            _ => Err("unsupported augmented assignment target".to_string()),
        }
    }

    pub(crate) fn aug_combine(
        &mut self,
        op: BinOp,
        cur_ty: &Ty,
        cur_code: &str,
        value: &Expr,
        vty: &Ty,
        raw_rhs: &str,
    ) -> Result<String, String> {
        if *cur_ty == Ty::QVal || *vty == Ty::QVal {
            let helper = match op {
                BinOp::Add => "__qval_add",
                BinOp::Sub => "__qval_sub",
                BinOp::Mul => "__qval_mul",
                BinOp::Div => "__qval_div",
                BinOp::FloorDiv => "__qval_floordiv",
                BinOp::Mod => "__qval_mod",
                BinOp::Pow => "__qval_pow",
                _ => {
                    return Err(
                        "augmented assignment operator is not supported on dynamic values (QVal)"
                            .to_string(),
                    )
                }
            };
            let a = self.qval_ref(cur_ty, cur_code);
            let b = self.qval_ref(vty, raw_rhs);
            let res = format!("{}({}, {})", helper, a, b);
            if *cur_ty == Ty::QVal {
                return Ok(res);
            }
            return match cur_ty {
                Ty::Int => Ok(format!("__qval_to_int(&({}))", res)),
                Ty::Float => Ok(format!("__qval_to_float(&({}))", res)),
                Ty::Bool => Ok(format!("__qval_truthy(&({}))", res)),
                Ty::Str => Ok(format!("__qval_str(&({}))", res)),
                _ => Ok(res),
            };
        }
        let rhs = if *vty != *cur_ty
            && (cur_ty.numeric() || vty.numeric())
            && !(cur_ty.numeric() && vty.numeric())
        {
            return Err(format!("augmented assignment type mismatch {:?} {:?}", cur_ty, vty));
        } else {
            raw_rhs.to_string()
        };
        match (cur_ty, op) {
            (Ty::Int, BinOp::Add) | (Ty::Int, BinOp::Sub) | (Ty::Int, BinOp::Mul) => {
                if *vty != Ty::Int {
                    return Err("integer augmented assignment needs an int".to_string());
                }
                let helper = match op {
                    BinOp::Add => "__qadd",
                    BinOp::Sub => "__qsub",
                    _ => "__qmul",
                };
                Ok(format!("{}({}, {})", helper, cur_code, rhs))
            }
            (Ty::Int, BinOp::FloorDiv) => {
                if *vty != Ty::Int {
                    return Err("integer //= needs an int".to_string());
                }
                Ok(format!("__qfloordiv({}, {})", cur_code, rhs))
            }
            (Ty::Int, BinOp::Mod) => {
                if *vty != Ty::Int {
                    return Err("integer %= needs an int".to_string());
                }
                Ok(format!("__qmod({}, {})", cur_code, rhs))
            }
            (Ty::Int, BinOp::Pow) => {
                if *vty != Ty::Int {
                    return Err("integer **= needs an int".to_string());
                }
                Ok(format!("__qpow({}, {})", cur_code, rhs))
            }
            (Ty::Int, BinOp::Div) => {
                if !vty.numeric() {
                    return Err("/= needs a number".to_string());
                }
                Err("augmented division on an int variable would change its type".to_string())
            }
            (Ty::Float, BinOp::Add)
            | (Ty::Float, BinOp::Sub)
            | (Ty::Float, BinOp::Mul)
            | (Ty::Float, BinOp::Div) => {
                if !vty.numeric() {
                    return Err("float augmented assignment needs a number".to_string());
                }
                let r = if *vty == Ty::Int {
                    format!("({} as f64)", rhs)
                } else {
                    format!("({})", rhs)
                };
                if op == BinOp::Div {
                    Ok(format!("__qdiv({}, {})", cur_code, r))
                } else {
                    Ok(format!("({} {} {})", cur_code, bin_sym(op), r))
                }
            }
            (Ty::Float, BinOp::Pow) => {
                if !vty.numeric() {
                    return Err("float **= needs a number".to_string());
                }
                let r = if *vty == Ty::Int {
                    format!("({} as f64)", rhs)
                } else {
                    rhs
                };
                Ok(format!("(({}).powf({}))", cur_code, r))
            }
            (Ty::Float, BinOp::Mod) => {
                if !vty.numeric() {
                    return Err("float %= needs a number".to_string());
                }
                let r = if *vty == Ty::Int {
                    format!("({} as f64)", rhs)
                } else {
                    rhs
                };
                Ok(format!("__qmodf({}, {})", cur_code, r))
            }
            (Ty::Set(inner), BinOp::Sub) => {
                let other = match vty {
                    Ty::Set(x) => x,
                    _ => return Err("set -= needs a set".to_string()),
                };
                if other != inner {
                    return Err("set -= needs a set of the same type".to_string());
                }
                Ok(format!(
                    "{{ let __soth = ({}).clone(); let mut __scur = ({}).clone(); __scur.retain(|__x| !__soth.contains(__x)); __scur }}",
                    rhs, cur_code
                ))
            }
            (Ty::Set(inner), BinOp::BitOr)
            | (Ty::Set(inner), BinOp::BitAnd)
            | (Ty::Set(inner), BinOp::BitXor) => {
                let other = match vty {
                    Ty::Set(x) => x,
                    _ => return Err("set augmented assignment needs a set".to_string()),
                };
                if other != inner {
                    return Err("set augmented assignment needs a set of the same type".to_string());
                }
                let svar = "__scur";
                let bvar = "__soth";
                let body = match op {
                    BinOp::BitOr => format!("__scur.extend({}.iter().cloned());", bvar),
                    BinOp::BitAnd => format!("{}.retain(|__x| {}.contains(__x));", svar, bvar),
                    _ => format!(
                        "let mut __sdiff = __scur.clone(); __sdiff.retain(|__x| !{}.contains(__x)); __scur.retain(|__x| {}.contains(__x)); __scur.extend(__sdiff.into_iter());",
                        bvar, bvar
                    ),
                };
                Ok(format!(
                    "{{ let {} = ({}).clone(); let mut {} = ({}).clone(); {} {} }}",
                    bvar, rhs, svar, cur_code, body, svar
                ))
            }
            (Ty::Str, BinOp::Add) => {
                if *vty != Ty::Str {
                    return Err("string += needs a string".to_string());
                }
                Ok(format!("format!(\"{{}}{{}}\", {}, {})", cur_code, rhs))
            }
            (Ty::List(inner), BinOp::Add) => {
                let other = match vty {
                    Ty::List(x) => x,
                    _ => return Err("list += needs a list".to_string()),
                };
                if other != inner {
                    return Err("list += needs a list of the same element type".to_string());
                }
                Ok(format!(
                    "{{ let mut __l = ({}).clone(); __l.extend(({}).clone()); __l }}",
                    cur_code, rhs
                ))
            }
            (Ty::Date, BinOp::Add) | (Ty::DateTime, BinOp::Add) => {
                if *vty != Ty::TimeDelta {
                    return Err("date += needs a timedelta".to_string());
                }
                let f = if *cur_ty == Ty::Date { "__qdate_add" } else { "__qdt_add" };
                Ok(format!("{}({}, {})", f, cur_code, rhs))
            }
            (Ty::Date, BinOp::Sub) | (Ty::DateTime, BinOp::Sub) => {
                if *vty != Ty::TimeDelta {
                    return Err("date -= needs a timedelta".to_string());
                }
                let f = if *cur_ty == Ty::Date { "__qdate_sub_td" } else { "__qdt_sub_td" };
                Ok(format!("{}({}, {})", f, cur_code, rhs))
            }
            (Ty::TimeDelta, BinOp::Add) => {
                if *vty != Ty::TimeDelta {
                    return Err("timedelta += needs a timedelta".to_string());
                }
                Ok(format!("__qtd_add({}, {})", cur_code, rhs))
            }
            (Ty::TimeDelta, BinOp::Sub) => {
                if *vty != Ty::TimeDelta {
                    return Err("timedelta -= needs a timedelta".to_string());
                }
                Ok(format!("__qtd_sub({}, {})", cur_code, rhs))
            }
            _ => Err(format!(
                "unsupported augmented assignment ({:?} {:?})",
                cur_ty, op
            )),
        }
    }
}
