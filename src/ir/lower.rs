use std::collections::HashMap;

use crate::ast::{BinOp, Expr, Stmt};
use crate::codegen::{arith_kind_int, is_num_arith};
use crate::types::{infer_ty, ClassInfo, FuncSig, ModuleEnv, Ty};

use super::{Callee, IrExceptHandler, IrExpr, IrExprKind, IrFStrPart, IrMatchCase, IrStmt};

/// محوّل AST → IR. بيقرأ بيئة الأنواع الحالية (المتغيرات والدوال والأصناف والوحدات)
/// باش كل عقدة IR تطلع بنوعها المحلول.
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
                if !matches!(&ty, Ty::List(_)) {
                    return self.fallback(e);
                }
                IrExprKind::List(items.iter().map(|it| self.lower_expr(it)).collect())
            }
            Expr::Tuple(items) => {
                IrExprKind::Tuple(items.iter().map(|it| self.lower_expr(it)).collect())
            }
            Expr::Set(items) => {
                if !matches!(&ty, Ty::Set(_)) {
                    return self.fallback(e);
                }
                IrExprKind::Set(items.iter().map(|it| self.lower_expr(it)).collect())
            }
            Expr::Dict(pairs) => {
                if !matches!(&ty, Ty::Dict(_, _)) {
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
            Stmt::Return(opt) => IrStmt::Return(opt.as_ref().map(|e| self.lower_expr(e))),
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
}
