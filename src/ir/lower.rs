use std::collections::HashMap;

use crate::ast::{BinOp, Expr, Param, Stmt};
use crate::codegen::{always_returns, arith_kind_int, has_yield, is_num_arith};
use crate::types::{infer_ty, ClassInfo, FuncSig, ModuleEnv, Ty};

use super::{
    Callee, IrClassDef, IrClassItem, IrExceptHandler, IrExpr, IrExprKind, IrFStrPart, IrFuncDef,
    IrMatchCase, IrMethod, IrParam, IrStmt,
};

/// محوّل AST → IR. بيقرأ بيئة الأنواع الحالية (المتغيرات والدوال والأصناف والوحدات)
/// باش كل عقدة IR تطلع بنوعها المحلول.
fn expr_has_splat(e: &Expr) -> bool {
    match e {
        Expr::Call { name, args, kwargs } => {
            name == "__qantara_args_splat"
                || name == "__qantara_dict_splat"
                || args.iter().any(expr_has_splat)
                || kwargs.iter().any(|(_, v)| expr_has_splat(v))
        }
        Expr::List(items) | Expr::Tuple(items) | Expr::Set(items) => {
            items.iter().any(expr_has_splat)
        }
        Expr::Dict(pairs) => pairs
            .iter()
            .any(|(k, v)| expr_has_splat(k) || expr_has_splat(v)),
        _ => false,
    }
}

pub struct Lowerer<'a> {
    pub env: &'a HashMap<String, Ty>,
    pub funcs: &'a HashMap<String, FuncSig>,
    pub classes: &'a HashMap<String, ClassInfo>,
    pub modules: &'a ModuleEnv,
}

impl<'a> Lowerer<'a> {
    fn expr_ty(&self, e: &Expr) -> Option<Ty> {
        infer_ty(e, self.env, self.funcs, self.classes, self.modules).ok()
    }

    fn fallback(&self, e: &Expr) -> IrExpr {
        let ty = self.expr_ty(e).unwrap_or(Ty::Unit);
        IrExpr {
            kind: IrExprKind::Legacy(Box::new(e.clone())),
            ty,
        }
    }

    fn callee_of(&self, name: &str) -> Callee {
        if let Some((module, symbol)) = self.modules.symbols.get(name) {
            return Callee::Module {
                module: module.clone(),
                symbol: symbol.clone(),
            };
        }
        if self.classes.contains_key(name) {
            return Callee::Class(name.to_string());
        }
        if self.funcs.contains_key(name) {
            return Callee::Function(name.to_string());
        }
        const BUILTINS: &[&str] = &[
            "print", "len", "str", "int", "float", "bool", "abs", "sum", "min", "max",
            "sorted", "map", "filter", "enumerate", "zip", "any", "all", "round",
            "isinstance", "chr", "ord", "repr", "range", "list", "set",
        ];
        if BUILTINS.contains(&name) {
            Callee::Builtin(name.to_string())
        } else {
            Callee::Other
        }
    }

    pub fn lower_expr(&self, e: &Expr) -> IrExpr {
        if let Expr::Call { name, args, kwargs } = e {
            if name == "__qantara_yield_from" && args.len() == 1 && kwargs.is_empty() {
                let inner = self.lower_expr(&args[0]);
                let ty = self.expr_ty(&args[0]).unwrap_or(Ty::Unit);
                return IrExpr {
                    kind: IrExprKind::Call {
                        name: name.clone(),
                        args: vec![inner],
                        kwargs: Vec::new(),
                        callee: Callee::Other,
                    },
                    ty,
                };
            }
            if name.starts_with("__qantara_") {
                return self.fallback(e);
            }
        }
        if let Expr::Lambda { params, body } = e {
            let inner = self.lower_expr(body);
            return IrExpr {
                kind: IrExprKind::Lambda {
                    params: params.clone(),
                    body: Box::new(inner),
                },
                ty: Ty::Lambda,
            };
        }
        let ty = match self.expr_ty(e) {
            Some(t) => t,
            None => return self.fallback(e),
        };
        let kind = match e {
            Expr::Int(n) => IrExprKind::Int(*n),
            Expr::Float(f) => IrExprKind::Float(*f),
            Expr::Str(s) => IrExprKind::Str(s.clone()),
            Expr::Bool(b) => IrExprKind::Bool(*b),
            Expr::Name(n) => IrExprKind::Name(n.clone()),
            Expr::Unary { op, e: inner } => IrExprKind::Unary {
                op: *op,
                e: Box::new(self.lower_expr(inner)),
            },
            Expr::Bin { op, l, r } => {
                if !self.bin_supported(*op, l, r) {
                    return self.fallback(e);
                }
                IrExprKind::Bin {
                    op: *op,
                    l: Box::new(self.lower_expr(l)),
                    r: Box::new(self.lower_expr(r)),
                }
            }
            Expr::BoolOp { op, l, r } => IrExprKind::BoolOp {
                op: *op,
                l: Box::new(self.lower_expr(l)),
                r: Box::new(self.lower_expr(r)),
            },
            Expr::Compare { op, l, r } => IrExprKind::Compare {
                op: *op,
                l: Box::new(self.lower_expr(l)),
                r: Box::new(self.lower_expr(r)),
            },
            Expr::Call { name, args, kwargs } => IrExprKind::Call {
                name: name.clone(),
                args: args.iter().map(|a| self.lower_expr(a)).collect(),
                kwargs: kwargs
                    .iter()
                    .map(|(k, v)| (k.clone(), self.lower_expr(v)))
                    .collect(),
                callee: self.callee_of(name),
            },
            Expr::MethodCall {
                obj,
                name,
                args,
                kwargs,
            } => {
                let receiver_ty = self.expr_ty(obj).unwrap_or(Ty::Unit);
                IrExprKind::MethodCall {
                    obj: Box::new(self.lower_expr(obj)),
                    receiver_ty,
                    name: name.clone(),
                    args: args.iter().map(|a| self.lower_expr(a)).collect(),
                    kwargs: kwargs
                        .iter()
                        .map(|(k, v)| (k.clone(), self.lower_expr(v)))
                        .collect(),
                }
            }
            Expr::Attr { obj, name } => {
                let receiver_ty = self.expr_ty(obj).unwrap_or(Ty::Unit);
                IrExprKind::Attr {
                    obj: Box::new(self.lower_expr(obj)),
                    receiver_ty,
                    name: name.clone(),
                }
            }
            Expr::Index { obj, idx } => {
                let obj_ty = self.expr_ty(obj).unwrap_or(Ty::Unit);
                IrExprKind::Index {
                    obj: Box::new(self.lower_expr(obj)),
                    idx: Box::new(self.lower_expr(idx)),
                    obj_ty,
                }
            }
            Expr::Slice {
                obj,
                start,
                stop,
                step,
            } => IrExprKind::Slice {
                obj: Box::new(self.lower_expr(obj)),
                start: start.as_ref().map(|x| Box::new(self.lower_expr(x))),
                stop: stop.as_ref().map(|x| Box::new(self.lower_expr(x))),
                step: step.as_ref().map(|x| Box::new(self.lower_expr(x))),
            },
            Expr::FStr(parts) => IrExprKind::FStr(
                parts
                    .iter()
                    .map(|p| match p {
                        crate::ast::FStrPart::Lit(s) => IrFStrPart::Lit(s.clone()),
                        crate::ast::FStrPart::Expr { expr, spec } => IrFStrPart::Expr {
                            expr: Box::new(self.lower_expr(expr)),
                            spec: spec.clone(),
                        },
                    })
                    .collect(),
            ),
            Expr::ListComp {
                elem,
                var,
                iter,
                cond,
            } => IrExprKind::ListComp {
                elem: Box::new(self.lower_expr(elem)),
                var: var.clone(),
                iter: Box::new(self.lower_expr(iter)),
                cond: cond.as_ref().map(|c| Box::new(self.lower_expr(c))),
            },
            Expr::List(items) => {
                if expr_has_splat(e) || !matches!(&ty, Ty::List(_)) {
                    return self.fallback(e);
                }
                IrExprKind::List(items.iter().map(|it| self.lower_expr(it)).collect())
            }
            Expr::Tuple(items) => {
                if expr_has_splat(e) {
                    return self.fallback(e);
                }
                IrExprKind::Tuple(items.iter().map(|it| self.lower_expr(it)).collect())
            }
            Expr::Set(items) => {
                if expr_has_splat(e) || !matches!(&ty, Ty::Set(_)) {
                    return self.fallback(e);
                }
                IrExprKind::Set(items.iter().map(|it| self.lower_expr(it)).collect())
            }
            Expr::Dict(pairs) => {
                if expr_has_splat(e) || !matches!(&ty, Ty::Dict(_, _)) {
                    return self.fallback(e);
                }
                IrExprKind::Dict(
                    pairs
                        .iter()
                        .map(|(k, v)| (self.lower_expr(k), self.lower_expr(v)))
                        .collect(),
                )
            }
            _ => return self.fallback(e),
        };
        IrExpr { kind, ty }
    }

    fn bin_supported(&self, op: BinOp, l: &Expr, r: &Expr) -> bool {
        let lt = match self.expr_ty(l) {
            Some(t) => t,
            None => return false,
        };
        let rt = match self.expr_ty(r) {
            Some(t) => t,
            None => return false,
        };
        match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Pow => {
                is_num_arith(&lt) && is_num_arith(&rt)
            }
            BinOp::FloorDiv => arith_kind_int(&lt) && arith_kind_int(&rt),
            BinOp::Mod => {
                (arith_kind_int(&lt) && arith_kind_int(&rt))
                    || (is_num_arith(&lt) && is_num_arith(&rt))
            }
            _ => false,
        }
    }

    fn lower_params(&self, params: &[Param]) -> Vec<IrParam> {
        params
            .iter()
            .map(|p| IrParam {
                name: p.name.clone(),
                default: p.default.as_ref().map(|e| self.lower_expr(e)),
                vararg: p.vararg,
                varkw: p.varkw,
                kwonly: p.kwonly,
            })
            .collect()
    }

    fn lower_body_with_params(&self, params: &[Param], tys: &[Ty], body: &[Stmt]) -> Vec<IrStmt> {
        let mut env: HashMap<String, Ty> = HashMap::new();
        for (p, t) in params.iter().zip(tys.iter()) {
            let pt = if p.vararg {
                Ty::List(Box::new(t.clone()))
            } else if p.varkw {
                Ty::Dict(Box::new(Ty::Str), Box::new(t.clone()))
            } else {
                t.clone()
            };
            env.insert(p.name.clone(), pt);
        }
        let pnames: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
        let qv = crate::codegen::qval::scan_qval_vars(
            body,
            &pnames,
            &env,
            self.funcs,
            self.classes,
            self.modules,
        );
        for n in qv {
            env.insert(n, Ty::QVal);
        }
        let mut out = Vec::new();
        for st in body {
            let lw = Lowerer {
                env: &env,
                funcs: self.funcs,
                classes: self.classes,
                modules: self.modules,
            };
            let ir = lw.lower_stmt(st);
            match &ir {
                IrStmt::Assign { name, value } => {
                    let vt = value.ty.clone();
                    if vt != Ty::Unit && env.get(name) != Some(&Ty::QVal) {
                        env.insert(name.clone(), vt);
                    }
                }
                IrStmt::Legacy(Stmt::AnnAssign { name, annot, default }) => {
                    let inf = default.as_ref().and_then(|d| {
                        infer_ty(d, &env, self.funcs, self.classes, self.modules).ok()
                    });
                    if let Some(t) = crate::types::merge_decl_ty(annot, inf, self.classes) {
                        if env.get(name) != Some(&Ty::QVal) {
                            env.insert(name.clone(), t);
                        }
                    }
                }
                _ => {}
            }
            out.push(ir);
        }
        out
    }

    fn lower_func_def(
        &self,
        s: &Stmt,
        name: &str,
        params: &[Param],
        body: &[Stmt],
        is_static: bool,
        is_property: bool,
    ) -> IrStmt {
        let sig = match self.funcs.get(name) {
            Some(sig) if sig.params.len() == params.len() => sig.clone(),
            _ => return IrStmt::Legacy(s.clone()),
        };
        let body_ir = self.lower_body_with_params(params, &sig.params, body);
        IrStmt::FuncDef(IrFuncDef {
            name: name.to_string(),
            params: self.lower_params(params),
            body: body_ir,
            is_static,
            is_property,
            is_generator: has_yield(body),
            always_returns: always_returns(body),
        })
    }

    fn lower_class_def(
        &self,
        name: &str,
        base: &Option<String>,
        body: &[Stmt],
        is_dataclass: bool,
    ) -> IrClassDef {
        let mut docstring: Option<String> = None;
        let mut items: Vec<IrClassItem> = Vec::new();
        for (idx, st) in body.iter().enumerate() {
            match st {
                Stmt::ExprStmt(Expr::Str(doc)) if idx == 0 => {
                    docstring = Some(doc.clone());
                }
                Stmt::FuncDef {
                    name: mname,
                    params,
                    body: mbody,
                    is_static,
                    is_property,
                    ..
                } => {
                    let mut menv: HashMap<String, Ty> = HashMap::new();
                    if let Some(info) = self.classes.get(name) {
                        if let Some(mi) = info.methods.get(mname) {
                            if !mi.is_static {
                                menv.insert("self".to_string(), Ty::Class(name.to_string()));
                            }
                            for (p, t) in params.iter().zip(mi.params.iter()) {
                                let pt = if p.vararg {
                                    Ty::List(Box::new(t.clone()))
                                } else if p.varkw {
                                    Ty::Dict(Box::new(Ty::Str), Box::new(t.clone()))
                                } else {
                                    t.clone()
                                };
                                menv.insert(p.name.clone(), pt);
                            }
                        }
                    }
                    let mut mpnames: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
                    mpnames.push("self".to_string());
                    let mqv = crate::codegen::qval::scan_qval_vars(
                        mbody,
                        &mpnames,
                        &menv,
                        self.funcs,
                        self.classes,
                        self.modules,
                    );
                    for n in mqv {
                        menv.insert(n, Ty::QVal);
                    }
                    let mut body_ir: Vec<IrStmt> = Vec::new();
                    for st2 in mbody {
                        let lw = Lowerer {
                            env: &menv,
                            funcs: self.funcs,
                            classes: self.classes,
                            modules: self.modules,
                        };
                        let ir = lw.lower_stmt(st2);
                        match &ir {
                            IrStmt::Assign { name: vname, value } => {
                                let vt = value.ty.clone();
                                if vt != Ty::Unit && menv.get(vname) != Some(&Ty::QVal) {
                                    menv.insert(vname.clone(), vt);
                                }
                            }
                            IrStmt::Legacy(Stmt::AnnAssign { name, annot, default }) => {
                                let inf = default.as_ref().and_then(|d| {
                                    infer_ty(d, &menv, self.funcs, self.classes, self.modules).ok()
                                });
                                if let Some(t) = crate::types::merge_decl_ty(annot, inf, self.classes) {
                                    if menv.get(name) != Some(&Ty::QVal) {
                                        menv.insert(name.clone(), t);
                                    }
                                }
                            }
                            _ => {}
                        }
                        body_ir.push(ir);
                    }
                    let mut decorators: Vec<String> = Vec::new();
                    if *is_static {
                        decorators.push("staticmethod".to_string());
                    }
                    if *is_property {
                        decorators.push("property".to_string());
                    }
                    items.push(IrClassItem::Method(IrMethod {
                        name: mname.clone(),
                        params: self.lower_params(params),
                        body: body_ir,
                        decorators,
                        is_static: *is_static,
                        is_property: *is_property,
                    }));
                }
                Stmt::Assign {
                    name: cname,
                    value,
                } => {
                    items.push(IrClassItem::Const {
                        name: cname.clone(),
                        value: self.lower_expr(value),
                    });
                }
                Stmt::AnnAssign {
                    name: fname,
                    annot,
                    default,
                } => {
                    items.push(IrClassItem::Field {
                        name: fname.clone(),
                        annotation: Some(annot.clone()),
                        default: default.as_ref().map(|e| self.lower_expr(e)),
                    });
                }
                other => items.push(IrClassItem::Other(other.clone())),
            }
        }
        let mut field_inits: Vec<(String, IrExpr)> = Vec::new();
        if let Some(info) = self.classes.get(name) {
            let mut init_env: HashMap<String, Ty> = HashMap::new();
            for (i, (n, t)) in info
                .init_params
                .iter()
                .zip(info.init_args.iter())
                .enumerate()
            {
                let pt = if Some(i) == info.init_vararg {
                    Ty::List(Box::new(t.clone()))
                } else if Some(i) == info.init_varkw {
                    Ty::Dict(Box::new(Ty::Str), Box::new(t.clone()))
                } else {
                    t.clone()
                };
                init_env.insert(n.clone(), pt);
            }
            let lw = Lowerer {
                env: &init_env,
                funcs: self.funcs,
                classes: self.classes,
                modules: self.modules,
            };
            for (fname, expr) in &info.field_inits {
                field_inits.push((fname.clone(), lw.lower_expr(expr)));
            }
        }
        IrClassDef {
            name: name.to_string(),
            base: base.clone(),
            is_dataclass,
            docstring,
            items,
            field_inits,
        }
    }

    pub fn lower_stmt(&self, s: &Stmt) -> IrStmt {
        match s {
            Stmt::Assign { name, value } => IrStmt::Assign {
                name: name.clone(),
                value: self.lower_expr(value),
            },
            Stmt::AugAssign { target, op, value } => IrStmt::AugAssign {
                target: self.lower_expr(target),
                op: *op,
                value: self.lower_expr(value),
            },
            Stmt::If {
                cond,
                body,
                orelse,
            } => IrStmt::If {
                cond: self.lower_expr(cond),
                body: body.iter().map(|x| self.lower_stmt(x)).collect(),
                orelse: orelse.iter().map(|x| self.lower_stmt(x)).collect(),
            },
            Stmt::While { cond, body } => IrStmt::While {
                cond: self.lower_expr(cond),
                body: body.iter().map(|x| self.lower_stmt(x)).collect(),
            },
            Stmt::ForRange {
                var,
                start,
                end,
                step,
                body,
            } => IrStmt::ForRange {
                var: var.clone(),
                start: self.lower_expr(start),
                end: self.lower_expr(end),
                step: step.as_ref().map(|x| self.lower_expr(x)),
                body: body.iter().map(|x| self.lower_stmt(x)).collect(),
            },
            Stmt::ForIn { vars, iter, body } => IrStmt::ForIn {
                vars: vars.clone(),
                iter: self.lower_expr(iter),
                body: body.iter().map(|x| self.lower_stmt(x)).collect(),
            },
            Stmt::Return(opt) => IrStmt::Return(match opt {
                Some(crate::ast::Expr::None) => None,
                other => other.as_ref().map(|e| self.lower_expr(e)),
            }),
            Stmt::Break => IrStmt::Break,
            Stmt::Continue => IrStmt::Continue,
            Stmt::Pass => IrStmt::Pass,
            Stmt::ExprStmt(e) => IrStmt::Expr(self.lower_expr(e)),
            Stmt::Try {
                body,
                handlers,
                orelse,
                finally,
            } => IrStmt::Try {
                body: body.iter().map(|x| self.lower_stmt(x)).collect(),
                handlers: handlers
                    .iter()
                    .map(|h| IrExceptHandler {
                        kinds: h.kinds.clone(),
                        name: h.name.clone(),
                        body: h.body.iter().map(|x| self.lower_stmt(x)).collect(),
                    })
                    .collect(),
                orelse: orelse.iter().map(|x| self.lower_stmt(x)).collect(),
                finally: finally.iter().map(|x| self.lower_stmt(x)).collect(),
            },
            Stmt::With {
                path,
                mode,
                as_name,
                body,
            } => {
                let mode_str = match mode {
                    None => None,
                    Some(Expr::Str(m)) => Some(m.clone()),
                    Some(_) => return IrStmt::Legacy(s.clone()),
                };
                IrStmt::With {
                    path: self.lower_expr(path),
                    mode: mode_str,
                    as_name: as_name.clone(),
                    body: body.iter().map(|x| self.lower_stmt(x)).collect(),
                }
            }
            Stmt::Match { subject, cases } => IrStmt::Match {
                subject: self.lower_expr(subject),
                cases: cases
                    .iter()
                    .map(|c| IrMatchCase {
                        patterns: c.patterns.clone(),
                        guard: c.guard.as_ref().map(|g| self.lower_expr(g)),
                        body: c.body.iter().map(|x| self.lower_stmt(x)).collect(),
                    })
                    .collect(),
            },
            Stmt::Raise { kind, msg } => IrStmt::Raise {
                kind: kind.clone(),
                msg: msg.as_ref().map(|e| self.lower_expr(e)),
            },
            Stmt::Assert(e) => {
                let (cond_e, msg_e) = match e {
                    Expr::Tuple(items) if items.len() == 2 => (&items[0], Some(&items[1])),
                    _ => (e, None),
                };
                IrStmt::Assert {
                    cond: self.lower_expr(cond_e),
                    msg: msg_e.map(|m| self.lower_expr(m)),
                }
            }
            Stmt::FuncDef {
                name,
                params,
                body,
                is_static,
                is_property,
                is_lru_cache,
            } => {
                if *is_lru_cache {
                    IrStmt::Legacy(s.clone())
                } else {
                    self.lower_func_def(s, name, params, body, *is_static, *is_property)
                }
            }
            Stmt::ClassDef {
                name,
                base,
                body,
                is_dataclass,
            } => IrStmt::ClassDef(self.lower_class_def(name, base, body, *is_dataclass)),
            Stmt::Yield(e) => IrStmt::Yield(self.lower_expr(e)),
            _ => IrStmt::Legacy(s.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{BinOp, BoolOp, CmpOp, ExceptHandler, FStrPart, MatchCase, Pattern};

    fn empty_maps() -> (
        HashMap<String, Ty>,
        HashMap<String, FuncSig>,
        HashMap<String, ClassInfo>,
        ModuleEnv,
    ) {
        (
            HashMap::new(),
            HashMap::new(),
            HashMap::new(),
            ModuleEnv::default(),
        )
    }

    #[test]
    fn lowers_simple_function_body_with_types() {
        let (mut env, funcs, classes, modules) = empty_maps();
        env.insert("x".to_string(), Ty::Int);
        let lw = Lowerer {
            env: &env,
            funcs: &funcs,
            classes: &classes,
            modules: &modules,
        };
        let stmt = Stmt::Assign {
            name: "y".to_string(),
            value: Expr::Bin {
                op: BinOp::Add,
                l: Box::new(Expr::Name("x".to_string())),
                r: Box::new(Expr::Int(2)),
            },
        };
        let ir = lw.lower_stmt(&stmt);
        match &ir {
            IrStmt::Assign { name, value } => {
                assert_eq!(name, "y");
                assert_eq!(value.ty, Ty::Int);
                match &value.kind {
                    IrExprKind::Bin { op, l, r } => {
                        assert_eq!(*op, BinOp::Add);
                        assert_eq!(l.ty, Ty::Int);
                        assert_eq!(r.ty, Ty::Int);
                        assert!(matches!(&l.kind, IrExprKind::Name(n) if n == "x"));
                        assert!(matches!(&r.kind, IrExprKind::Int(2)));
                    }
                    other => panic!("expected Bin IR, got {:?}", other),
                }
            }
            other => panic!("expected Assign IR, got {:?}", other),
        }
    }

    #[test]
    fn mixed_program_falls_back_cleanly() {
        let (env, funcs, classes, modules) = empty_maps();
        let lw = Lowerer {
            env: &env,
            funcs: &funcs,
            classes: &classes,
            modules: &modules,
        };
        let try_stmt = Stmt::Try {
            body: vec![Stmt::Pass],
            handlers: vec![ExceptHandler {
                kinds: vec!["ValueError".to_string()],
                name: None,
                body: vec![Stmt::Pass],
            }],
            orelse: vec![],
            finally: vec![],
        };
        let fdef = Stmt::FuncDef {
            name: "f".to_string(),
            params: vec![],
            body: vec![try_stmt.clone()],
            is_static: false,
            is_property: false,
            is_lru_cache: false,
        };
        assert!(matches!(lw.lower_stmt(&fdef), IrStmt::Legacy(_)));

        let if_stmt = Stmt::If {
            cond: Expr::Bool(true),
            body: vec![Stmt::Pass, try_stmt],
            orelse: vec![],
        };
        match lw.lower_stmt(&if_stmt) {
            IrStmt::If { body, .. } => {
                assert!(matches!(&body[0], IrStmt::Pass));
                assert!(matches!(&body[1], IrStmt::Try { .. }));
            }
            other => panic!("expected If IR, got {:?}", other),
        }

        let call = Expr::Call {
            name: "print".to_string(),
            args: vec![Expr::Int(1)],
            kwargs: vec![],
        };
        match &lw.lower_expr(&call).kind {
            IrExprKind::Call { name, args, callee, .. } => {
                assert_eq!(name, "print");
                assert_eq!(*callee, Callee::Builtin("print".to_string()));
                assert_eq!(args.len(), 1);
                assert!(matches!(&args[0].kind, IrExprKind::Int(1)));
            }
            other => panic!("expected Call IR, got {:?}", other),
        }
    }

    #[test]
    fn lowers_calls_methods_attrs_index_slice_compare_and_fstr() {
        let (mut env, funcs, classes, modules) = empty_maps();
        env.insert("xs".to_string(), Ty::List(Box::new(Ty::Int)));
        env.insert("s".to_string(), Ty::Str);
        env.insert("dt".to_string(), Ty::DateTime);
        env.insert("a".to_string(), Ty::Int);
        env.insert("b".to_string(), Ty::Int);
        env.insert("p".to_string(), Ty::Bool);
        env.insert("q".to_string(), Ty::Bool);
        let lw = Lowerer {
            env: &env,
            funcs: &funcs,
            classes: &classes,
            modules: &modules,
        };

        let call = Expr::Call {
            name: "len".to_string(),
            args: vec![Expr::Name("xs".to_string())],
            kwargs: vec![],
        };
        let ir = lw.lower_expr(&call);
        assert_eq!(ir.ty, Ty::Int);
        match &ir.kind {
            IrExprKind::Call { name, callee, args, .. } => {
                assert_eq!(name, "len");
                assert_eq!(*callee, Callee::Builtin("len".to_string()));
                assert_eq!(args[0].ty, Ty::List(Box::new(Ty::Int)));
                assert!(matches!(&args[0].kind, IrExprKind::Name(n) if n == "xs"));
            }
            other => panic!("expected Call IR, got {:?}", other),
        }

        let mc = Expr::MethodCall {
            obj: Box::new(Expr::Name("s".to_string())),
            name: "upper".to_string(),
            args: vec![],
            kwargs: vec![],
        };
        let ir = lw.lower_expr(&mc);
        assert_eq!(ir.ty, Ty::Str);
        match &ir.kind {
            IrExprKind::MethodCall {
                obj,
                receiver_ty,
                name,
                ..
            } => {
                assert_eq!(*receiver_ty, Ty::Str);
                assert_eq!(name, "upper");
                assert_eq!(obj.ty, Ty::Str);
            }
            other => panic!("expected MethodCall IR, got {:?}", other),
        }

        let attr = Expr::Attr {
            obj: Box::new(Expr::Name("dt".to_string())),
            name: "year".to_string(),
        };
        let ir = lw.lower_expr(&attr);
        assert_eq!(ir.ty, Ty::Int);
        match &ir.kind {
            IrExprKind::Attr {
                receiver_ty, name, ..
            } => {
                assert_eq!(*receiver_ty, Ty::DateTime);
                assert_eq!(name, "year");
            }
            other => panic!("expected Attr IR, got {:?}", other),
        }

        let index = Expr::Index {
            obj: Box::new(Expr::Name("xs".to_string())),
            idx: Box::new(Expr::Int(0)),
        };
        let ir = lw.lower_expr(&index);
        assert_eq!(ir.ty, Ty::Int);
        match &ir.kind {
            IrExprKind::Index { obj_ty, idx, .. } => {
                assert_eq!(*obj_ty, Ty::List(Box::new(Ty::Int)));
                assert!(matches!(&idx.kind, IrExprKind::Int(0)));
            }
            other => panic!("expected Index IR, got {:?}", other),
        }

        let slice = Expr::Slice {
            obj: Box::new(Expr::Name("s".to_string())),
            start: Some(Box::new(Expr::Int(1))),
            stop: Some(Box::new(Expr::Int(3))),
            step: None,
        };
        let ir = lw.lower_expr(&slice);
        assert_eq!(ir.ty, Ty::Str);
        match &ir.kind {
            IrExprKind::Slice {
                start,
                stop,
                step,
                ..
            } => {
                assert!(matches!(&start.as_ref().unwrap().kind, IrExprKind::Int(1)));
                assert!(matches!(&stop.as_ref().unwrap().kind, IrExprKind::Int(3)));
                assert!(step.is_none());
            }
            other => panic!("expected Slice IR, got {:?}", other),
        }

        let cmp = Expr::Compare {
            op: CmpOp::Lt,
            l: Box::new(Expr::Name("a".to_string())),
            r: Box::new(Expr::Name("b".to_string())),
        };
        let ir = lw.lower_expr(&cmp);
        assert_eq!(ir.ty, Ty::Bool);
        match &ir.kind {
            IrExprKind::Compare { op, .. } => assert_eq!(*op, CmpOp::Lt),
            other => panic!("expected Compare IR, got {:?}", other),
        }

        let logic = Expr::BoolOp {
            op: BoolOp::And,
            l: Box::new(Expr::Name("p".to_string())),
            r: Box::new(Expr::Name("q".to_string())),
        };
        let ir = lw.lower_expr(&logic);
        assert_eq!(ir.ty, Ty::Bool);
        match &ir.kind {
            IrExprKind::BoolOp { op, .. } => assert_eq!(*op, BoolOp::And),
            other => panic!("expected BoolOp IR, got {:?}", other),
        }

        let fstr = Expr::FStr(vec![
            FStrPart::Lit("a=".to_string()),
            FStrPart::Expr {
                expr: Expr::Name("a".to_string()),
                spec: Some("d".to_string()),
            },
        ]);
        let ir = lw.lower_expr(&fstr);
        assert_eq!(ir.ty, Ty::Str);
        match &ir.kind {
            IrExprKind::FStr(parts) => {
                assert_eq!(parts.len(), 2);
                assert!(matches!(&parts[0], IrFStrPart::Lit(s) if s == "a="));
                match &parts[1] {
                    IrFStrPart::Expr { expr, spec } => {
                        assert_eq!(expr.ty, Ty::Int);
                        assert_eq!(spec.as_deref(), Some("d"));
                    }
                    other => panic!("expected f-string expr part, got {:?}", other),
                }
            }
            other => panic!("expected FStr IR, got {:?}", other),
        }
    }

    #[test]
    fn lowers_listcomp_augassign_forin_and_expr_stmt_calls() {
        let (mut env, funcs, classes, modules) = empty_maps();
        env.insert("x".to_string(), Ty::Int);
        env.insert("xs".to_string(), Ty::List(Box::new(Ty::Int)));
        env.insert("flag".to_string(), Ty::Bool);
        let lw = Lowerer {
            env: &env,
            funcs: &funcs,
            classes: &classes,
            modules: &modules,
        };

        let lc = Expr::ListComp {
            elem: Box::new(Expr::Int(1)),
            var: "item".to_string(),
            iter: Box::new(Expr::Name("xs".to_string())),
            cond: Some(Box::new(Expr::Name("flag".to_string()))),
        };
        let ir = lw.lower_expr(&lc);
        assert_eq!(ir.ty, Ty::List(Box::new(Ty::Int)));
        match &ir.kind {
            IrExprKind::ListComp {
                elem,
                var,
                iter,
                cond,
            } => {
                assert_eq!(var, "item");
                assert_eq!(elem.ty, Ty::Int);
                assert!(matches!(&iter.kind, IrExprKind::Name(n) if n == "xs"));
                assert!(cond.is_some());
            }
            other => panic!("expected ListComp IR, got {:?}", other),
        }

        let aug = Stmt::AugAssign {
            target: Expr::Name("x".to_string()),
            op: BinOp::Add,
            value: Expr::Int(2),
        };
        match lw.lower_stmt(&aug) {
            IrStmt::AugAssign { target, op, value } => {
                assert!(matches!(&target.kind, IrExprKind::Name(n) if n == "x"));
                assert_eq!(op, BinOp::Add);
                assert_eq!(value.ty, Ty::Int);
                assert!(matches!(&value.kind, IrExprKind::Int(2)));
            }
            other => panic!("expected AugAssign IR, got {:?}", other),
        }

        let forin = Stmt::ForIn {
            vars: vec!["item".to_string()],
            iter: Expr::Name("xs".to_string()),
            body: vec![Stmt::Pass],
        };
        match lw.lower_stmt(&forin) {
            IrStmt::ForIn { vars, iter, body } => {
                assert_eq!(vars, vec!["item".to_string()]);
                assert!(matches!(&iter.kind, IrExprKind::Name(n) if n == "xs"));
                assert!(matches!(&body[0], IrStmt::Pass));
            }
            other => panic!("expected ForIn IR, got {:?}", other),
        }

        let expr_stmt = Stmt::ExprStmt(Expr::Call {
            name: "len".to_string(),
            args: vec![Expr::Name("xs".to_string())],
            kwargs: vec![],
        });
        match lw.lower_stmt(&expr_stmt) {
            IrStmt::Expr(e) => {
                assert_eq!(e.ty, Ty::Int);
                assert!(matches!(&e.kind, IrExprKind::Call { name, .. } if name == "len"));
            }
            other => panic!("expected Expr IR, got {:?}", other),
        }
    }

    #[test]
    fn lowers_try_handlers_with_types_and_error_var() {
        let (mut env, funcs, classes, modules) = empty_maps();
        env.insert("msg".to_string(), Ty::Str);
        env.insert("e".to_string(), Ty::Str);
        let lw = Lowerer {
            env: &env,
            funcs: &funcs,
            classes: &classes,
            modules: &modules,
        };
        let stmt = Stmt::Try {
            body: vec![Stmt::Assign {
                name: "msg".to_string(),
                value: Expr::Str("boom".to_string()),
            }],
            handlers: vec![ExceptHandler {
                kinds: vec!["ValueError".to_string(), "KeyError".to_string()],
                name: Some("e".to_string()),
                body: vec![Stmt::ExprStmt(Expr::Call {
                    name: "print".to_string(),
                    args: vec![Expr::Name("e".to_string())],
                    kwargs: vec![],
                })],
            }],
            orelse: vec![Stmt::Pass],
            finally: vec![Stmt::Pass],
        };
        match lw.lower_stmt(&stmt) {
            IrStmt::Try {
                body,
                handlers,
                orelse,
                finally,
            } => {
                assert_eq!(body.len(), 1);
                assert!(matches!(&body[0], IrStmt::Assign { name, .. } if name == "msg"));
                assert_eq!(handlers.len(), 1);
                let h = &handlers[0];
                assert_eq!(h.kinds, vec!["ValueError".to_string(), "KeyError".to_string()]);
                assert_eq!(h.name.as_deref(), Some("e"));
                assert_eq!(h.body.len(), 1);
                match &h.body[0] {
                    IrStmt::Expr(e) => match &e.kind {
                        IrExprKind::Call { name, args, callee, .. } => {
                            assert_eq!(name, "print");
                            assert_eq!(*callee, Callee::Builtin("print".to_string()));
                            assert!(matches!(&args[0].kind, IrExprKind::Name(n) if n == "e"));
                        }
                        other => panic!("expected Call IR, got {:?}", other),
                    },
                    other => panic!("expected Expr IR, got {:?}", other),
                }
                assert_eq!(orelse.len(), 1);
                assert_eq!(finally.len(), 1);
            }
            other => panic!("expected Try IR, got {:?}", other),
        }
    }

    #[test]
    fn lowers_raise_and_assert() {
        let (env, funcs, classes, modules) = empty_maps();
        let lw = Lowerer {
            env: &env,
            funcs: &funcs,
            classes: &classes,
            modules: &modules,
        };
        let raised = Stmt::Raise {
            kind: Some("ValueError".to_string()),
            msg: Some(Expr::Str("bad".to_string())),
        };
        match lw.lower_stmt(&raised) {
            IrStmt::Raise { kind, msg } => {
                assert_eq!(kind.as_deref(), Some("ValueError"));
                let m = msg.as_ref().expect("raise message");
                assert_eq!(m.ty, Ty::Str);
                assert!(matches!(&m.kind, IrExprKind::Str(s) if s == "bad"));
            }
            other => panic!("expected Raise IR, got {:?}", other),
        }
        let bare = Stmt::Raise { kind: None, msg: None };
        match lw.lower_stmt(&bare) {
            IrStmt::Raise { kind, msg } => {
                assert!(kind.is_none());
                assert!(msg.is_none());
            }
            other => panic!("expected Raise IR, got {:?}", other),
        }
        let assert_with_msg = Stmt::Assert(Expr::Tuple(vec![
            Expr::Bool(true),
            Expr::Str("nope".to_string()),
        ]));
        match lw.lower_stmt(&assert_with_msg) {
            IrStmt::Assert { cond, msg } => {
                assert_eq!(cond.ty, Ty::Bool);
                assert!(matches!(&cond.kind, IrExprKind::Bool(true)));
                let m = msg.as_ref().expect("assert message");
                assert_eq!(m.ty, Ty::Str);
                assert!(matches!(&m.kind, IrExprKind::Str(s) if s == "nope"));
            }
            other => panic!("expected Assert IR, got {:?}", other),
        }
        let assert_plain = Stmt::Assert(Expr::Bool(false));
        match lw.lower_stmt(&assert_plain) {
            IrStmt::Assert { cond, msg } => {
                assert!(matches!(&cond.kind, IrExprKind::Bool(false)));
                assert!(msg.is_none());
            }
            other => panic!("expected Assert IR, got {:?}", other),
        }
    }

    #[test]
    fn lowers_with_and_match_patterns() {
        let (mut env, funcs, classes, modules) = empty_maps();
        env.insert("x".to_string(), Ty::Int);
        let lw = Lowerer {
            env: &env,
            funcs: &funcs,
            classes: &classes,
            modules: &modules,
        };
        let with = Stmt::With {
            path: Expr::Str("out.txt".to_string()),
            mode: Some(Expr::Str("w".to_string())),
            as_name: "f".to_string(),
            body: vec![Stmt::Pass],
        };
        match lw.lower_stmt(&with) {
            IrStmt::With {
                path,
                mode,
                as_name,
                body,
            } => {
                assert_eq!(path.ty, Ty::Str);
                assert!(matches!(&path.kind, IrExprKind::Str(s) if s == "out.txt"));
                assert_eq!(mode.as_deref(), Some("w"));
                assert_eq!(as_name, "f");
                assert_eq!(body.len(), 1);
                assert!(matches!(&body[0], IrStmt::Pass));
            }
            other => panic!("expected With IR, got {:?}", other),
        }
        let with_bad_mode = Stmt::With {
            path: Expr::Str("out.txt".to_string()),
            mode: Some(Expr::Name("m".to_string())),
            as_name: "f".to_string(),
            body: vec![Stmt::Pass],
        };
        assert!(matches!(
            lw.lower_stmt(&with_bad_mode),
            IrStmt::Legacy(Stmt::With { .. })
        ));

        let guard = Expr::Compare {
            op: CmpOp::Gt,
            l: Box::new(Expr::Name("x".to_string())),
            r: Box::new(Expr::Int(0)),
        };
        let match_stmt = Stmt::Match {
            subject: Expr::Name("x".to_string()),
            cases: vec![
                MatchCase {
                    patterns: vec![Pattern::Int(1), Pattern::Int(2)],
                    guard: None,
                    body: vec![Stmt::Pass],
                },
                MatchCase {
                    patterns: vec![Pattern::Capture("n".to_string())],
                    guard: Some(guard),
                    body: vec![Stmt::Break],
                },
            ],
        };
        match lw.lower_stmt(&match_stmt) {
            IrStmt::Match { subject, cases } => {
                assert_eq!(subject.ty, Ty::Int);
                assert!(matches!(&subject.kind, IrExprKind::Name(n) if n == "x"));
                assert_eq!(cases.len(), 2);
                assert_eq!(cases[0].patterns.len(), 2);
                assert!(matches!(&cases[0].patterns[0], Pattern::Int(1)));
                assert!(cases[0].guard.is_none());
                assert!(matches!(&cases[0].body[0], IrStmt::Pass));
                assert!(cases[1].guard.is_some());
                let g = cases[1].guard.as_ref().unwrap();
                assert_eq!(g.ty, Ty::Bool);
                assert!(matches!(&g.kind, IrExprKind::Compare { op: CmpOp::Gt, .. }));
                assert!(matches!(&cases[1].body[0], IrStmt::Break));
            }
            other => panic!("expected Match IR, got {:?}", other),
        }
    }
    fn sample_class_info() -> ClassInfo {
        use crate::types::{MethodDef, MethodInfo};
        let init_def = MethodDef {
            name: "__init__".to_string(),
            params: vec!["self".to_string(), "x".to_string()],
            param_annots: Vec::new(),
            defaults: vec![None, None],
            vararg: None,
            varkw: None,
            kwonly: vec![false, false],
            body: vec![],
            is_property: false,
        };
        let scale_def = MethodDef {
            name: "scale".to_string(),
            params: vec!["v".to_string()],
            param_annots: Vec::new(),
            defaults: vec![None],
            vararg: None,
            varkw: None,
            kwonly: vec![false],
            body: vec![],
            is_property: false,
        };
        let mut methods = HashMap::new();
        methods.insert(
            "__init__".to_string(),
            MethodInfo {
                params: vec![Ty::Int],
                annotated: Vec::new(),
                ret: Ty::Unit,
                mutates: false,
                is_static: false,
                is_property: false,
                def: init_def,
                mut_params: Vec::new(),
            },
        );
        methods.insert(
            "scale".to_string(),
            MethodInfo {
                params: vec![Ty::Int],
                annotated: Vec::new(),
                ret: Ty::Int,
                mutates: false,
                is_static: true,
                is_property: false,
                def: scale_def,
                mut_params: Vec::new(),
            },
        );
        ClassInfo {
            name: "Point".to_string(),
            base: Some("Base".to_string()),
            field_order: vec!["x".to_string()],
            fields: vec![("x".to_string(), Ty::Int)],
            methods,
            init_params: vec!["x".to_string()],
            init_args: vec![Ty::Int],
            init_annot: Vec::new(),
            init_defaults: vec![None],
            init_vararg: None,
            init_varkw: None,
            init_kwonly: vec![false],
            field_inits: vec![("x".to_string(), Expr::Int(3))],
            own_methods: vec!["__init__".to_string(), "scale".to_string()],
            consts: vec![],
            init_body: None,
        }
    }

    #[test]
    fn lowers_class_defs_methods_and_decorators() {
        let (env, funcs, mut classes, modules) = empty_maps();
        classes.insert("Point".to_string(), sample_class_info());
        let lw = Lowerer {
            env: &env,
            funcs: &funcs,
            classes: &classes,
            modules: &modules,
        };
        let stmt = Stmt::ClassDef {
            name: "Point".to_string(),
            base: Some("Base".to_string()),
            is_dataclass: true,
            body: vec![
                Stmt::ExprStmt(Expr::Str("Point doc".to_string())),
                Stmt::AnnAssign {
                    name: "x".to_string(),
                    annot: "int".to_string(),
                    default: Some(Expr::Int(3)),
                },
                Stmt::Assign {
                    name: "K".to_string(),
                    value: Expr::Int(7),
                },
                Stmt::FuncDef {
                    name: "scale".to_string(),
                    params: vec![Param {
                        name: "v".to_string(),
                        default: Some(Expr::Int(2)),
                        vararg: false,
                        varkw: false,
                        kwonly: false,
                        annot: None,
                    }],
                    body: vec![Stmt::Return(Some(Expr::Bin {
                        op: BinOp::Mul,
                        l: Box::new(Expr::Name("v".to_string())),
                        r: Box::new(Expr::Int(2)),
                    }))],
                    is_static: true,
                    is_property: false,
                    is_lru_cache: false,
                },
                Stmt::FuncDef {
                    name: "__init__".to_string(),
                    params: vec![
                        Param {
                            name: "self".to_string(),
                            default: None,
                            vararg: false,
                            varkw: false,
                            kwonly: false,
                            annot: None,
                        },
                        Param {
                            name: "x".to_string(),
                            default: None,
                            vararg: false,
                            varkw: false,
                            kwonly: false,
                            annot: None,
                        },
                    ],
                    body: vec![Stmt::AttrAssign {
                        obj: Expr::Name("self".to_string()),
                        attr: "x".to_string(),
                        value: Expr::Name("x".to_string()),
                    }],
                    is_static: false,
                    is_property: false,
                    is_lru_cache: false,
                },
            ],
        };
        match lw.lower_stmt(&stmt) {
            IrStmt::ClassDef(cd) => {
                assert_eq!(cd.name, "Point");
                assert_eq!(cd.base.as_deref(), Some("Base"));
                assert!(cd.is_dataclass);
                assert_eq!(cd.docstring.as_deref(), Some("Point doc"));
                assert_eq!(cd.field_inits.len(), 1);
                assert_eq!(cd.field_inits[0].0, "x");
                assert!(matches!(&cd.field_inits[0].1.kind, IrExprKind::Int(3)));
                let methods: Vec<&IrMethod> = cd
                    .items
                    .iter()
                    .filter_map(|it| match it {
                        IrClassItem::Method(m) => Some(m),
                        _ => None,
                    })
                    .collect();
                assert_eq!(methods.len(), 2);
                let scale = methods
                    .iter()
                    .find(|m| m.name == "scale")
                    .expect("scale method");
                assert_eq!(scale.decorators, vec!["staticmethod".to_string()]);
                assert!(scale.is_static);
                assert_eq!(scale.params.len(), 1);
                assert_eq!(scale.params[0].name, "v");
                assert!(matches!(
                    &scale.params[0].default,
                    Some(IrExpr { kind: IrExprKind::Int(2), .. })
                ));
                match &scale.body[0] {
                    IrStmt::Return(Some(e)) => {
                        assert_eq!(e.ty, Ty::Int);
                        assert!(matches!(
                            &e.kind,
                            IrExprKind::Bin { op: BinOp::Mul, .. }
                        ));
                    }
                    other => panic!("expected Return IR, got {:?}", other),
                }
                let init = methods
                    .iter()
                    .find(|m| m.name == "__init__")
                    .expect("__init__ method");
                assert_eq!(init.body.len(), 1);
                assert!(matches!(
                    &init.body[0],
                    IrStmt::Legacy(Stmt::AttrAssign { .. })
                ));
                assert!(cd
                    .items
                    .iter()
                    .any(|it| matches!(it, IrClassItem::Const { name, .. } if name == "K")));
            }
            other => panic!("expected ClassDef IR, got {:?}", other),
        }
    }

    #[test]
    fn lowers_lambda_expression_and_roundtrips() {
        let (env, funcs, classes, modules) = empty_maps();
        let lw = Lowerer {
            env: &env,
            funcs: &funcs,
            classes: &classes,
            modules: &modules,
        };
        let lam = Expr::Lambda {
            params: vec!["x".to_string()],
            body: Box::new(Expr::Bin {
                op: BinOp::Add,
                l: Box::new(Expr::Name("x".to_string())),
                r: Box::new(Expr::Int(1)),
            }),
        };
        let ir = lw.lower_expr(&lam);
        assert_eq!(ir.ty, Ty::Lambda);
        match &ir.kind {
            IrExprKind::Lambda { params, body } => {
                assert_eq!(params, &vec!["x".to_string()]);
                assert!(matches!(&body.kind, IrExprKind::Legacy(_)));
            }
            other => panic!("expected Lambda IR, got {:?}", other),
        }
        let back = ir.to_ast().expect("lambda ast");
        match back {
            Expr::Lambda { params, body } => {
                assert_eq!(params, vec!["x".to_string()]);
                assert!(matches!(*body, Expr::Bin { .. }));
            }
            other => panic!("expected Expr::Lambda, got {:?}", other),
        }
    }

    #[test]
    fn lowers_func_def_and_generator_yield() {
        let (env, mut funcs, classes, modules) = empty_maps();
        funcs.insert(
            "gen".to_string(),
            FuncSig {
                params: vec![],
                ret: Ty::List(Box::new(Ty::Int)),
                param_names: vec![],
                defaults: vec![],
                vararg: None,
                varkw: None,
                kwonly: vec![],
                mut_params: vec![],
            },
        );
        let lw = Lowerer {
            env: &env,
            funcs: &funcs,
            classes: &classes,
            modules: &modules,
        };
        let stmt = Stmt::FuncDef {
            name: "gen".to_string(),
            params: vec![],
            body: vec![Stmt::Yield(Expr::Int(1)), Stmt::Yield(Expr::Int(2))],
            is_static: false,
            is_property: false,
            is_lru_cache: false,
        };
        match lw.lower_stmt(&stmt) {
            IrStmt::FuncDef(f) => {
                assert_eq!(f.name, "gen");
                assert!(f.is_generator);
                assert_eq!(f.body.len(), 2);
                assert!(matches!(
                    &f.body[0],
                    IrStmt::Yield(e) if matches!(&e.kind, IrExprKind::Int(1))
                ));
                assert!(matches!(
                    &f.body[1],
                    IrStmt::Yield(e) if matches!(&e.kind, IrExprKind::Int(2))
                ));
            }
            other => panic!("expected FuncDef IR, got {:?}", other),
        }
    }

}
