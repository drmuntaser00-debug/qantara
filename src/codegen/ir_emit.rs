use std::collections::HashSet;

use crate::ast::{BinOp, Pattern, Stmt, UnOp};
use crate::ir::{IrExpr, IrExprKind, IrStmt, Lowerer};
use crate::types::{elem_type_of_iter, module_attr_ty, Ty};

use super::*;


fn ir_body_reassigns(stmts: &[IrStmt], var: &str) -> bool {
    fn target_uses(t: &IrExpr, var: &str) -> bool {
        match &t.kind {
            IrExprKind::Name(n) => n == var,
            IrExprKind::Index { obj, .. } => target_uses(obj, var),
            IrExprKind::Attr { obj, .. } => target_uses(obj, var),
            _ => false,
        }
    }
    fn expr_calls_mut(e: &IrExpr, var: &str) -> bool {
        let mut hit = false;
        match &e.kind {
            IrExprKind::MethodCall { obj, name, args, .. } => {
                if matches!(name.as_str(), "append" | "extend" | "insert" | "pop" | "remove" | "sort" | "reverse")
                    && matches!(&obj.kind, IrExprKind::Name(n) if n == var)
                {
                    hit = true;
                }
                hit |= expr_calls_mut(obj, var);
                for a in args { hit |= expr_calls_mut(a, var); }
            }
            IrExprKind::Call { args, kwargs, .. } => {
                for a in args { hit |= expr_calls_mut(a, var); }
                for (_, v) in kwargs { hit |= expr_calls_mut(v, var); }
            }
            IrExprKind::Bin { l, r, .. } | IrExprKind::BoolOp { l, r, .. } | IrExprKind::Compare { l, r, .. } => {
                hit |= expr_calls_mut(l, var) || expr_calls_mut(r, var);
            }
            IrExprKind::Unary { e, .. } => hit |= expr_calls_mut(e, var),
            IrExprKind::Attr { obj, .. } => hit |= expr_calls_mut(obj, var),
            IrExprKind::Index { obj, idx, .. } => hit |= expr_calls_mut(obj, var) || expr_calls_mut(idx, var),
            IrExprKind::List(items) | IrExprKind::Tuple(items) | IrExprKind::Set(items) => {
                for a in items { hit |= expr_calls_mut(a, var); }
            }
            IrExprKind::Dict(pairs) => {
                for (k, v) in pairs { hit |= expr_calls_mut(k, var) || expr_calls_mut(v, var); }
            }
            _ => {}
        }
        hit
    }
    fn stmt_hit(s: &IrStmt, var: &str) -> bool {
        match s {
            IrStmt::Assign { name, .. } => name == var,
            IrStmt::AugAssign { target, .. } => target_uses(target, var),
            IrStmt::Expr(e) => expr_calls_mut(e, var),
            IrStmt::If { cond, body, orelse } => {
                expr_calls_mut(cond, var)
                    || body.iter().any(|x| stmt_hit(x, var))
                    || orelse.iter().any(|x| stmt_hit(x, var))
            }
            IrStmt::While { cond, body } => {
                expr_calls_mut(cond, var) || body.iter().any(|x| stmt_hit(x, var))
            }
            IrStmt::ForRange { body, .. } | IrStmt::ForIn { body, .. } => {
                body.iter().any(|x| stmt_hit(x, var))
            }
            IrStmt::Try { body, handlers, orelse, finally } => {
                body.iter().any(|x| stmt_hit(x, var))
                    || handlers.iter().any(|h| h.body.iter().any(|x| stmt_hit(x, var)))
                    || orelse.iter().any(|x| stmt_hit(x, var))
                    || finally.iter().any(|x| stmt_hit(x, var))
            }
            IrStmt::Match { cases, .. } => {
                cases.iter().any(|c| c.body.iter().any(|x| stmt_hit(x, var)))
            }
            IrStmt::With { body, .. } => body.iter().any(|x| stmt_hit(x, var)),
            IrStmt::Legacy(st) => super::stmt::stmt_ast_reassigns(st, var),
            _ => false,
        }
    }
    stmts.iter().any(|s| stmt_hit(s, var))
}

impl Gen {
    pub(crate) fn lower_stmt(&self, s: &Stmt) -> IrStmt {
        let lw = Lowerer {
            env: &self.env,
            funcs: &self.funcs,
            classes: &self.classes,
            modules: &self.modules,
        };
        lw.lower_stmt(s)
    }

    pub(crate) fn gen_lowered_stmt(&mut self, ir: &IrStmt) -> Result<(), String> {
        if self.optimize {
            for st in crate::ir::opt::optimize_block(std::slice::from_ref(ir)) {
                self.gen_stmt_ir(&st)?;
            }
            Ok(())
        } else {
            self.gen_stmt_ir(ir)
        }
    }

    pub(crate) fn gen_stmt(&mut self, s: &Stmt) -> Result<(), String> {
        let ir = self.lower_stmt(s);
        self.gen_lowered_stmt(&ir)
    }

    pub(crate) fn try_stmt_ir(&mut self, s: &IrStmt) -> bool {
        if self.errors.len() >= self.max_errors {
            return false;
        }
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.gen_stmt_ir(s)));
        match res {
            Ok(Ok(())) => true,
            Ok(Err(e)) => self.record_err(e),
            Err(_) => self.record_err(
                "internal codegen error while translating this statement".to_string(),
            ),
        }
    }

    pub(crate) fn try_lowered_stmt(&mut self, s: &IrStmt) -> bool {
        if self.errors.len() >= self.max_errors {
            return false;
        }
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.gen_lowered_stmt(s)
        }));
        match res {
            Ok(Ok(())) => true,
            Ok(Err(e)) => self.record_err(e),
            Err(_) => self.record_err(
                "internal codegen error while translating this statement".to_string(),
            ),
        }
    }

    pub(crate) fn block_ir(&mut self, body: &[IrStmt]) -> Result<(), String> {
        self.indent += 1;
        let mut first_err: Option<String> = None;
        for s in body {
            if let Err(e) = self.gen_stmt_ir(s) {
                first_err = Some(e);
                break;
            }
        }
        self.indent -= 1;
        match first_err {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    pub(crate) fn ir_ty(&mut self, e: &IrExpr) -> Result<Ty, String> {
        match &e.kind {
            IrExprKind::Legacy(ast) => self.expr_ty(ast),
            _ => Ok(e.ty.clone()),
        }
    }

    pub(crate) fn gen_cond_ir(&mut self, e: &IrExpr) -> Result<String, String> {
        if let IrExprKind::Legacy(ast) = &e.kind {
            return self.gen_cond(ast);
        }
        let t = self.ir_ty(e)?;
        if t == Ty::Unit {
            return Err("condition has no value".to_string());
        }
        let code = self.gen_expr_ir(e)?;
        if t == Ty::Bool {
            Ok(code)
        } else {
            Ok(format!("__qtruthy(&({}))", code))
        }
    }

    pub(crate) fn gen_stmt_ir(&mut self, s: &IrStmt) -> Result<(), String> {
        let saved_out = self.out.len();
        let saved_indent = self.indent;
        let saved_env = self.env.clone();
        let saved_decl = self.declared.clone();
        let saved_exc = self.exc_stack.clone();
        let res = self.gen_stmt_ir_impl(s);
        if res.is_err() {
            self.out.truncate(saved_out);
            self.indent = saved_indent;
            self.env = saved_env;
            self.declared = saved_decl;
            self.exc_stack = saved_exc;
        }
        res
    }

    fn gen_stmt_ir_impl(&mut self, s: &IrStmt) -> Result<(), String> {
        match s {
            IrStmt::Legacy(st) => self.gen_stmt_legacy(st),
            IrStmt::FuncDef(f) => {
                for p in &f.params {
                    if is_rust_keyword_ident(&p.name) {
                        return Err(format!("parameter '{}' is a Rust keyword", p.name));
                    }
                }
                let sig = self
                    .funcs
                    .get(&f.name)
                    .cloned()
                    .ok_or_else(|| format!("missing signature for '{}'", f.name))?;
                let is_gen = f.is_generator;
                if !is_gen && sig.ret != Ty::Unit && !f.always_returns {
                    return Err(format!(
                        "function '{}' may finish without returning a value; add a return on every path",
                        f.name
                    ));
                }
                if f.params.len() != sig.params.len() {
                    return Err(format!("function '{}': parameter count mismatch", f.name));
                }
                let ps: Vec<String> = f
                    .params
                    .iter()
                    .zip(sig.params.iter())
                    .enumerate()
                    .map(|(i, (p, t))| {
                        let mut_ref = !p.vararg
                            && !p.varkw
                            && sig.mut_params.get(i).copied().unwrap_or(false);
                        self.param_decl(&p.name, t, p.vararg, p.varkw, mut_ref)
                    })
                    .collect();
                self.line(&format!("fn {}({}) -> {} {{", rust_ident(&f.name), ps.join(", "), self.sig_rust(&sig.ret)));
                let saved_env = std::mem::take(&mut self.env);
                let saved_decl = std::mem::take(&mut self.declared);
                let old_ret = self.cur_ret.clone();
                let old_class = self.cur_class.clone();
                let old_def = self.cur_def_class.clone();
                let saved_gen_buf = self.gen_buf.clone();
                let saved_gen_elem = self.gen_elem.clone();
                let saved_exc = std::mem::take(&mut self.exc_stack);
                let saved_refs = std::mem::take(&mut self.ref_params);
                self.cur_ret = sig.ret.clone();
                self.cur_class = None;
                self.cur_def_class = None;
                for (i, (p, t)) in f.params.iter().zip(sig.params.iter()).enumerate() {
                    let pt = if p.vararg {
                        Ty::List(Box::new(t.clone()))
                    } else if p.varkw {
                        Ty::Dict(Box::new(Ty::Str), Box::new(t.clone()))
                    } else {
                        t.clone()
                    };
                    if !p.vararg && !p.varkw && sig.mut_params.get(i).copied().unwrap_or(false) {
                        self.ref_params.insert(p.name.clone());
                    }
                    self.env.insert(p.name.clone(), pt);
                    self.declared.insert(p.name.clone());
                }
                for (k, (t, _)) in &self.module_consts {
                    self.env.entry(k.clone()).or_insert(t.clone());
                }
                self.indent += 1;
                self.hoist_ir_locals(&f.body);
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
                for st in &f.body {
                    if !self.try_lowered_stmt(st) {
                        break;
                    }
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
                self.ref_params = saved_refs;
                self.line("}");
                Ok(())
            }
            IrStmt::ClassDef(cd) => {
                let info = self
                    .classes
                    .get(&cd.name)
                    .cloned()
                    .ok_or_else(|| format!("unknown class '{}'", cd.name))?;
                self.gen_class_ir(cd, &info)
            }
            IrStmt::Yield(e) => {
                let buf = self
                    .gen_buf
                    .clone()
                    .ok_or_else(|| "yield is only supported inside a function".to_string())?;
                let elem = self
                    .gen_elem
                    .clone()
                    .ok_or_else(|| "yield is only supported inside a generator function".to_string())?;
                if let IrExprKind::Call { name, args, kwargs, .. } = &e.kind {
                    if name == "__qantara_yield_from" && args.len() == 1 && kwargs.is_empty() {
                        let t = self.ir_ty(&args[0])?;
                        let inner = elem_type_of_iter(&t)
                            .ok_or_else(|| "yield from needs an iterable".to_string())?;
                        if inner != elem {
                            return Err(format!(
                                "yield from element type {:?} does not match generator element {:?}",
                                inner, elem
                            ));
                        }
                        let raw = self.gen_expr_ir(&args[0])?;
                        let tmp = self.fresh("__yf");
                        self.line(&format!("let {} = ({}).clone();", tmp, raw));
                        self.line(&format!("for __yv in {} {{ {}.push(__yv); }}", tmp, buf));
                        return Ok(());
                    }
                }
                let t = self.ir_ty(e)?;
                if t != elem {
                    return Err(format!(
                        "yield value has type {:?}, expected {:?}",
                        t, elem
                    ));
                }
                let raw = self.gen_expr_ir(e)?;
                let val = self.copy_val(&t, raw);
                self.line(&format!("{}.push({});", buf, val));
                Ok(())
            }
            IrStmt::Assign { name, value } => {
                if let IrExprKind::Legacy(ast) = &value.kind {
                    if matches!(&**ast, crate::ast::Expr::None) {
                        return Ok(());
                    }
                }
                let partial_ast = match &value.kind {
                    IrExprKind::Legacy(ast) => Some((**ast).clone()),
                    IrExprKind::Call { .. } => value.to_ast(),
                    _ => None,
                };
                if let Some(ast) = partial_ast {
                    if self.try_gen_partial(name, &ast)? {
                        return Ok(());
                    }
                }
                let ty = self.ir_ty(value)?;
                if ty == Ty::Unit {
                    return Err(format!("assignment to '{}' has no value", name));
                }
                let raw = self.gen_expr_ir(value)?;
                if self.is_qval_target(name) {
                    return self.qval_bind(name, &ty, raw);
                }
                let val = self.copy_val(&ty, raw);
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
                        self.line(&format!("{} = {};", name, val));
                    }
                } else {
                    self.env.insert(name.clone(), ty.clone());
                    self.declared.insert(name.clone());
                    self.line(&format!("let mut {}: {} = {};", name, ty.rust(), val));
                }
                Ok(())
            }
            IrStmt::AugAssign { target, op, value } => {
                let target_ast = target.to_ast().ok_or_else(|| {
                    "internal IR: augmented assignment target cannot be reconstructed".to_string()
                })?;
                let value_ast = value.to_ast().ok_or_else(|| {
                    "internal IR: augmented assignment value cannot be reconstructed".to_string()
                })?;
                self.gen_aug_assign(&target_ast, *op, &value_ast)
            }
            IrStmt::If {
                cond,
                body,
                orelse,
            } => {
                let c = self.gen_cond_ir(cond)?;
                self.line(&format!("if {} {{", c));
                self.block_ir(body)?;
                if !orelse.is_empty() {
                    self.line("} else {");
                    self.block_ir(orelse)?;
                }
                self.line("}");
                Ok(())
            }
            IrStmt::While { cond, body } => {
                let c = self.gen_cond_ir(cond)?;
                self.line(&format!("while {} {{", c));
                self.block_ir(body)?;
                self.line("}");
                Ok(())
            }
            IrStmt::ForRange {
                var,
                start,
                end,
                step,
                body,
            } => {
                let aty = self.ir_ty(start)?;
                let bty = self.ir_ty(end)?;
                if aty != Ty::Int || bty != Ty::Int {
                    return Err("range() bounds must be integers".to_string());
                }
                let old_var = self.env.get(var).cloned();
                if let Some(st) = step {
                    let sty = self.ir_ty(st)?;
                    if sty != Ty::Int {
                        return Err("range() step must be an integer".to_string());
                    }
                    let a = self.gen_expr_ir(start)?;
                    let b = self.gen_expr_ir(end)?;
                    if let IrExprKind::Int(n) = &st.kind {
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
                                self.line(&format!(
                                    "for {}{} in ((({}) + 1)..=({})).rev() {{",
                                    mv, var, b, a
                                ));
                            } else {
                                self.line(&format!(
                                    "for {}{} in ((({}) + 1)..=({})).rev().step_by({}usize) {{",
                                    mv, var, b, a, mag
                                ));
                            }
                        }
                        self.block_ir(body)?;
                        self.line("}");
                    } else {
                        let s_expr = self.gen_expr_ir(st)?;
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
                            self.gen_stmt_ir(b_stmt)?;
                        }
                        self.indent -= 1;
                        self.line("}");
                    }
                } else {
                    let a = self.gen_expr_ir(start)?;
                    let b = self.gen_expr_ir(end)?;
                    self.env.insert(var.clone(), Ty::Int);
                    let mv = if var == "_" { "" } else { "mut " };
                    self.line(&format!("for {}{} in ({})..({}) {{", mv, var, a, b));
                    self.block_ir(body)?;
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
            IrStmt::ForIn { vars, iter, body } => {
                let ity = self.ir_ty(iter)?;
                let iter_ast = iter.to_ast().ok_or_else(|| {
                    "internal IR: for loop iterable cannot be reconstructed".to_string()
                })?;
                let vec_code = self.to_vec_expr(&iter_ast, &ity)?;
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
                    self.block_ir(body)?;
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
                    self.line(&format!("for ({}) in {} {{", pat.join(", "), vec_code));
                    self.block_ir(body)?;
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
            IrStmt::Return(opt) => match opt {
                Some(e) => {
                    if let Some(buf) = self.gen_buf.clone() {
                        self.line(&format!("return {};", buf));
                        return Ok(());
                    }
                    let t = self.ir_ty(e)?;
                    if t == Ty::Lambda && matches!(self.cur_ret, Ty::Unit | Ty::Lambda) {
                        self.line("return ();");
                        return Ok(());
                    }
                    let empty_list = matches!(&e.kind, IrExprKind::List(items) if items.is_empty());
                    let ok = t == self.cur_ret
                        || (self.cur_ret == Ty::QVal && crate::types::is_prim_or_qval(&t))
                        || (empty_list && matches!(self.cur_ret, Ty::List(_)));
                    if !ok {
                        return Err(format!(
                            "return type {:?} does not match function return type {:?}",
                            t, self.cur_ret
                        ));
                    }
                    let v = self.gen_expr_ir(e)?;
                    let v = if self.cur_ret == Ty::QVal && t != Ty::QVal {
                        self.qval_wrap_value("return value", &t, v)?
                    } else if self.cur_ret == t && self.cur_ret.needs_clone() {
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
                            "return without a value in a function that returns a value"
                                .to_string(),
                        );
                    }
                    self.line("return;");
                    Ok(())
                }
            },
            IrStmt::Break => {
                self.line("break;");
                Ok(())
            }
            IrStmt::Continue => {
                self.line("continue;");
                Ok(())
            }
            IrStmt::Pass => {
                self.line("// pass");
                Ok(())
            }
            IrStmt::Expr(e) => match &e.kind {
                IrExprKind::Legacy(ast) => self.gen_expr_stmt(ast),
                IrExprKind::Call { .. } | IrExprKind::MethodCall { .. } => {
                    let ast = e.to_ast().ok_or_else(|| {
                        "internal IR: expression statement cannot be reconstructed".to_string()
                    })?;
                    self.gen_expr_stmt(&ast)
                }
                _ => {
                    let _t = self.ir_ty(e)?;
                    let code = self.gen_expr_ir(e)?;
                    self.line(&format!("let _ = {};", code));
                    Ok(())
                }
            },
            IrStmt::Try {
                body,
                handlers,
                orelse,
                finally,
            } => {
                self.check_try_body_ir(body, &HashSet::new())?;
                for h in handlers {
                    self.check_try_body_ir(&h.body, &HashSet::new())?;
                }
                self.check_try_body_ir(orelse, &HashSet::new())?;
                self.check_try_body_ir(finally, &HashSet::new())?;
                let tmp = self.fresh("__try");
                self.line(&format!(
                    "let {} = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {{",
                    tmp
                ));
                self.indent += 1;
                for st in body {
                    self.gen_stmt_ir(st)?;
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
                        self.gen_stmt_ir(st)?;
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
                    self.gen_stmt_ir(st)?;
                }
                self.indent -= 1;
                self.line("}");
                if needs_finally {
                    for st in finally {
                        self.gen_stmt_ir(st)?;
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
            IrStmt::With {
                path,
                mode,
                as_name,
                body,
            } => {
                let mode_str = match mode {
                    None => "r".to_string(),
                    Some(s) => s.clone(),
                };
                if !matches!(mode_str.as_str(), "r" | "w" | "a") {
                    return Err(format!(
                        "file mode '{}' is not supported (use \"r\", \"w\" or \"a\")",
                        mode_str
                    ));
                }
                let pt = self.ir_ty(path)?;
                if pt != Ty::Str {
                    return Err("open() path must be a string".to_string());
                }
                let pcode = self.gen_expr_ir(path)?;
                self.env.insert(as_name.clone(), Ty::File);
                self.declared.insert(as_name.clone());
                self.line(&format!(
                    "let mut {}: QFile = QFile::open(({}).as_str(), \"{}\");",
                    as_name, pcode, mode_str
                ));
                self.block_ir(body)?;
                Ok(())
            }
            IrStmt::Match { subject, cases } => {
                let sty = self.ir_ty(subject)?;
                if sty == Ty::Unit {
                    return Err("match subject has no value".to_string());
                }
                let scode = self.gen_expr_ir(subject)?;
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
                        Some(g) => Some(self.gen_cond_ir(g)?),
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
                            self.gen_stmt_ir(st)?;
                        }
                        self.indent -= 1;
                        self.line("}");
                    } else {
                        for st in &c.body {
                            self.gen_stmt_ir(st)?;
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
            IrStmt::Raise { kind, msg } => {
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
                                    let t = self.ir_ty(e)?;
                                    let c = self.gen_expr_ir(e)?;
                                    self.gen_exit_code(&t, c)?
                                }
                                None => "{ std::process::exit(0) }".to_string(),
                            };
                            self.line(&code);
                            return Ok(());
                        }
                        let mcode = match msg {
                            Some(e) => {
                                let t = self.ir_ty(e)?;
                                if t != Ty::Str {
                                    return Err("raise message must be a string".to_string());
                                }
                                self.gen_expr_ir(e)?
                            }
                            None => "String::new()".to_string(),
                        };
                        self.line(&format!("__qraise(\"{}\", {});", escape_str_lit(k), mcode));
                    }
                }
                Ok(())
            }
            IrStmt::Assert { cond, msg } => {
                let c = self.gen_cond_ir(cond)?;
                let mcode = match msg {
                    Some(me) => {
                        let t = self.ir_ty(me)?;
                        if t != Ty::Str {
                            return Err("assert message must be a string".to_string());
                        }
                        self.gen_expr_ir(me)?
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

    pub(crate) fn check_try_body_ir(
        &self,
        stmts: &[IrStmt],
        local_vars: &HashSet<String>,
    ) -> Result<(), String> {
        for s in stmts {
            match s {
                IrStmt::Assign { name, .. } => {
                    if !local_vars.contains(name)
                        && !(self.declared.contains(name) && self.env.contains_key(name))
                    {
                        return Err(format!(
                            "try block assigns '{}' which must be assigned before the try block",
                            name
                        ));
                    }
                }
                IrStmt::AugAssign { target, .. } => {
                    if let IrExprKind::Name(name) = &target.kind {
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
                IrStmt::Return(_) | IrStmt::Break | IrStmt::Continue => {
                    return Err("return/break/continue inside try is not supported yet".to_string())
                }
                IrStmt::If { body, orelse, .. } => {
                    self.check_try_body_ir(body, local_vars)?;
                    self.check_try_body_ir(orelse, local_vars)?;
                }
                IrStmt::While { body, .. } => self.check_try_body_ir(body, local_vars)?,
                IrStmt::ForRange { var, body, .. } => {
                    let mut lv = local_vars.clone();
                    lv.insert(var.clone());
                    self.check_try_body_ir(body, &lv)?;
                }
                IrStmt::ForIn { vars, body, .. } => {
                    let mut lv = local_vars.clone();
                    for v in vars {
                        lv.insert(v.clone());
                    }
                    self.check_try_body_ir(body, &lv)?;
                }
                IrStmt::Try {
                    body,
                    handlers,
                    orelse,
                    finally,
                } => {
                    self.check_try_body_ir(body, local_vars)?;
                    for h in handlers {
                        self.check_try_body_ir(&h.body, local_vars)?;
                    }
                    self.check_try_body_ir(orelse, local_vars)?;
                    self.check_try_body_ir(finally, local_vars)?;
                }
                IrStmt::Match { cases, .. } => {
                    for c in cases {
                        self.check_try_body_ir(&c.body, local_vars)?;
                    }
                }
                IrStmt::With { as_name, body, .. } => {
                    let mut lv = local_vars.clone();
                    lv.insert(as_name.clone());
                    self.check_try_body_ir(body, &lv)?;
                }
                IrStmt::Raise { .. }
                | IrStmt::Assert { .. }
                | IrStmt::Pass
                | IrStmt::Expr(_)
                | IrStmt::Yield(_) => {}
                IrStmt::FuncDef(_) | IrStmt::ClassDef(_) => {
                    return Err("functions/classes inside try are not supported".to_string())
                }
                IrStmt::Legacy(st) => {
                    self.check_try_body(std::slice::from_ref(st), local_vars)?;
                }
            }
        }
        Ok(())
    }

    pub(crate) fn gen_expr_ir(&mut self, e: &IrExpr) -> Result<String, String> {
        match &e.kind {
            IrExprKind::Legacy(ast) => self.gen_expr(ast),
            IrExprKind::BoolOp { .. }
            | IrExprKind::Compare { .. }
            | IrExprKind::Call { .. }
            | IrExprKind::MethodCall { .. }
            | IrExprKind::Attr { .. }
            | IrExprKind::Index { .. }
            | IrExprKind::Slice { .. }
            | IrExprKind::FStr(_)
            | IrExprKind::ListComp { .. }
            | IrExprKind::Lambda { .. } => {
                let ast = e.to_ast().ok_or_else(|| {
                    "internal IR: expression cannot be reconstructed".to_string()
                })?;
                self.gen_expr(&ast)
            }
            IrExprKind::Int(n) => Ok(format!("{}i64", n)),
            IrExprKind::Float(f) => Ok(format!("{:?}", f)),
            IrExprKind::Str(s) => Ok(format!("String::from({:?})", s)),
            IrExprKind::Bool(b) => Ok(if *b {
                "true".to_string()
            } else {
                "false".to_string()
            }),
            IrExprKind::Name(n) => {
                if n == "self" && self.cur_class.is_some() {
                    return Err("'self' must be used with an attribute or method".to_string());
                }
                if !self.env.contains_key(n) {
                    if let Some((module, symbol)) = self.modules.symbols.get(n).cloned() {
                        if module_attr_ty(&module, &symbol).is_ok() {
                            return self.module_attr_code(&module, &symbol);
                        }
                    }
                }
                Ok(n.clone())
            }
            IrExprKind::Unary { op, e: inner } => match op {
                UnOp::BitNot => {
                    let t = self.ir_ty(inner)?;
                    let v = self.gen_expr_ir(inner)?;
                    match t {
                        Ty::Int => Ok(format!("(!({}))", v)),
                        Ty::Bool => Ok(format!("(!(({}) as i64))", v)),
                        _ => Err("~ needs an integer".to_string()),
                    }
                }
                UnOp::Not => {
                    let v = self.gen_cond_ir(inner)?;
                    Ok(format!("(!({}))", v))
                }
                UnOp::Neg => {
                    let t = self.ir_ty(inner)?;
                    let v = self.gen_expr_ir(inner)?;
                    if t == Ty::QVal {
                        return Ok(format!("__qval_neg(&({}))", v));
                    }
                    match t {
                        Ty::Bool => Ok(format!("(-(({}) as i64))", v)),
                        Ty::Int => Ok(format!("__qneg({})", v)),
                        _ => Ok(format!("(-({}))", v)),
                    }
                }
            },
            IrExprKind::Bin { op, l, r } => {
                let lt = self.ir_ty(l)?;
                let rt = self.ir_ty(r)?;
                if lt == Ty::QVal || rt == Ty::QVal {
                    let ast = e.to_ast().ok_or_else(|| {
                        "internal IR: dynamic expression cannot be reconstructed".to_string()
                    })?;
                    return self.gen_expr(&ast);
                }
                let a = self.gen_expr_ir(l)?;
                let b = self.gen_expr_ir(r)?;
                match op {
                    BinOp::Div => Ok(format!(
                        "__qdiv({}, {})",
                        as_f64_code(&lt, &a),
                        as_f64_code(&rt, &b)
                    )),
                    BinOp::FloorDiv => Ok(format!(
                        "__qfloordiv({}, {})",
                        as_i64_code(&lt, &a),
                        as_i64_code(&rt, &b)
                    )),
                    BinOp::Pow => {
                        let out_ty = self.ir_ty(e)?;
                        if out_ty == Ty::Float {
                            Ok(format!(
                                "(({}).powf({}))",
                                as_f64_code(&lt, &a),
                                as_f64_code(&rt, &b)
                            ))
                        } else {
                            Ok(format!(
                                "__qpow({}, {})",
                                as_i64_code(&lt, &a),
                                as_i64_code(&rt, &b)
                            ))
                        }
                    }
                    BinOp::Mod => {
                        if arith_kind_int(&lt) && arith_kind_int(&rt) {
                            Ok(format!(
                                "__qmod({}, {})",
                                as_i64_code(&lt, &a),
                                as_i64_code(&rt, &b)
                            ))
                        } else {
                            Ok(format!(
                                "__qmodf({}, {})",
                                as_f64_code(&lt, &a),
                                as_f64_code(&rt, &b)
                            ))
                        }
                    }
                    BinOp::Add => {
                        if is_num_arith(&lt) && is_num_arith(&rt) {
                            if lt == Ty::Float || rt == Ty::Float {
                                Ok(format!(
                                    "({} + {})",
                                    as_f64_code(&lt, &a),
                                    as_f64_code(&rt, &b)
                                ))
                            } else {
                                Ok(format!(
                                    "__qadd({}, {})",
                                    as_i64_code(&lt, &a),
                                    as_i64_code(&rt, &b)
                                ))
                            }
                        } else {
                            Err(format!(
                                "unsupported binary + between {:?} and {:?}",
                                lt, rt
                            ))
                        }
                    }
                    BinOp::Sub => {
                        if is_num_arith(&lt) && is_num_arith(&rt) {
                            if lt == Ty::Float || rt == Ty::Float {
                                Ok(format!(
                                    "({} - {})",
                                    as_f64_code(&lt, &a),
                                    as_f64_code(&rt, &b)
                                ))
                            } else {
                                Ok(format!(
                                    "__qsub({}, {})",
                                    as_i64_code(&lt, &a),
                                    as_i64_code(&rt, &b)
                                ))
                            }
                        } else {
                            Err(format!(
                                "unsupported binary - between {:?} and {:?}",
                                lt, rt
                            ))
                        }
                    }
                    BinOp::Mul => {
                        if is_num_arith(&lt) && is_num_arith(&rt) {
                            if lt == Ty::Float || rt == Ty::Float {
                                Ok(format!(
                                    "({} * {})",
                                    as_f64_code(&lt, &a),
                                    as_f64_code(&rt, &b)
                                ))
                            } else {
                                Ok(format!(
                                    "__qmul({}, {})",
                                    as_i64_code(&lt, &a),
                                    as_i64_code(&rt, &b)
                                ))
                            }
                        } else {
                            Err(format!(
                                "unsupported binary * between {:?} and {:?}",
                                lt, rt
                            ))
                        }
                    }
                    _ => Err(format!("IR binary operator {:?} is not supported", op)),
                }
            }
            IrExprKind::List(items) => {
                let t = self.ir_ty(e)?;
                let inner = match &t {
                    Ty::List(i) => (**i).clone(),
                    _ => return Err("internal list type error".to_string()),
                };
                let mut parts = Vec::new();
                for it in items {
                    let at = self.ir_ty(it)?;
                    let code = self.gen_expr_ir(it)?;
                    parts.push(self.coerce_value(&inner, &at, code, "list item")?);
                }
                Ok(format!("vec![{}]", parts.join(", ")))
            }
            IrExprKind::Tuple(items) => {
                let mut parts = Vec::new();
                for it in items {
                    let t = self.ir_ty(it)?;
                    if t == Ty::Lambda {
                        parts.push("()".to_string());
                        continue;
                    }
                    let code = self.gen_expr_ir(it)?;
                    parts.push(self.copy_val(&t, code));
                }
                if parts.is_empty() {
                    Ok("()".to_string())
                } else if parts.len() == 1 {
                    Ok(format!("({},)", parts[0]))
                } else {
                    Ok(format!("({})", parts.join(", ")))
                }
            }
            IrExprKind::Set(items) => {
                let t = self.ir_ty(e)?;
                let elem = match &t {
                    Ty::Set(inner) => (**inner).clone(),
                    _ => return Err("internal set type error".to_string()),
                };
                let s = self.fresh("__s");
                let mut out = format!(
                    "{{ let mut {}: BTreeSet<{}> = BTreeSet::new();",
                    s,
                    elem.rust()
                );
                for it in items {
                    let code = self.gen_expr_ir(it)?;
                    let v = self.copy_val(&elem, code);
                    out.push_str(&format!(" {}.insert({});", s, v));
                }
                out.push_str(&format!(" {} }}", s));
                Ok(out)
            }
            IrExprKind::Dict(pairs) => {
                let ty = self.ir_ty(e)?;
                let (kt, vt) = match &ty {
                    Ty::Dict(k, v) => ((**k).clone(), (**v).clone()),
                    _ => return Err("internal dict type error".to_string()),
                };
                let d = self.fresh("__d");
                let mut out = String::new();
                out.push_str(&format!(
                    "{{ let mut {}: {} = HashMap::new();",
                    d,
                    ty.rust()
                ));
                for (k, v) in pairs {
                    let kc = self.gen_expr_ir(k)?;
                    let kk = self.copy_val(&kt, kc);
                    let vc = self.gen_expr_ir(v)?;
                    let at = self.ir_ty(v)?;
                    let vv = self.coerce_value(&vt, &at, vc, "dict value")?;
                    out.push_str(&format!(" {}.insert({}, {});", d, kk, vv));
                }
                out.push_str(&format!(" {} }}", d));
                Ok(out)
            }
        }
    }
}
