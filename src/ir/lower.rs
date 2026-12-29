use std::collections::HashMap;

use crate::ast::{BinOp, Expr, Stmt};
use crate::codegen::{arith_kind_int, is_num_arith};
use crate::types::{infer_ty, ClassInfo, FuncSig, ModuleEnv, Ty};

use super::{IrExpr, IrExprKind, IrStmt};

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
            Stmt::Return(opt) => IrStmt::Return(opt.as_ref().map(|e| self.lower_expr(e))),
            Stmt::Break => IrStmt::Break,
            Stmt::Continue => IrStmt::Continue,
            Stmt::Pass => IrStmt::Pass,
            Stmt::ExprStmt(e) => IrStmt::Expr(self.lower_expr(e)),
            _ => IrStmt::Legacy(s.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{BinOp, ExceptHandler};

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
                assert!(matches!(&body[1], IrStmt::Legacy(_)));
            }
            other => panic!("expected If IR, got {:?}", other),
        }

        let call = Expr::Call {
            name: "print".to_string(),
            args: vec![Expr::Int(1)],
            kwargs: vec![],
        };
        assert!(matches!(
            &lw.lower_expr(&call).kind,
            IrExprKind::Legacy(_)
        ));
    }
}
