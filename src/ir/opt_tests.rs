use super::*;
use crate::ast::ExceptHandler;

fn int(n: i64) -> IrExpr {
    mk_int(n)
}
fn flt(f: f64) -> IrExpr {
    mk_float(f)
}
fn st(s: &str) -> IrExpr {
    mk_str(s.to_string())
}
fn bl(b: bool) -> IrExpr {
    mk_bool(b)
}
fn name(n: &str) -> IrExpr {
    IrExpr {
        kind: IrExprKind::Name(n.to_string()),
        ty: Ty::Int,
    }
}
fn bin(op: BinOp, l: IrExpr, r: IrExpr, ty: Ty) -> IrExpr {
    IrExpr {
        kind: IrExprKind::Bin {
            op,
            l: Box::new(l),
            r: Box::new(r),
        },
        ty,
    }
}
fn cmp(op: CmpOp, l: IrExpr, r: IrExpr) -> IrExpr {
    IrExpr {
        kind: IrExprKind::Compare {
            op,
            l: Box::new(l),
            r: Box::new(r),
        },
        ty: Ty::Bool,
    }
}
fn un(op: UnOp, e: IrExpr, ty: Ty) -> IrExpr {
    IrExpr {
        kind: IrExprKind::Unary {
            op,
            e: Box::new(e),
        },
        ty,
    }
}

#[test]
fn folds_int_arithmetic_and_python_floor_semantics() {
    let e = optimize_expr(&bin(BinOp::Add, int(2), int(3), Ty::Int));
    assert!(matches!(&e.kind, IrExprKind::Int(5)));
    assert_eq!(e.ty, Ty::Int);

    let nested = bin(
        BinOp::Sub,
        int(10),
        bin(BinOp::Mul, int(4), int(2), Ty::Int),
        Ty::Int,
    );
    assert!(matches!(optimize_expr(&nested).kind, IrExprKind::Int(2)));

    let e = optimize_expr(&bin(BinOp::FloorDiv, int(-7), int(2), Ty::Int));
    assert!(matches!(&e.kind, IrExprKind::Int(-4)));
    let e = optimize_expr(&bin(BinOp::Mod, int(-7), int(2), Ty::Int));
    assert!(matches!(&e.kind, IrExprKind::Int(1)));
    let e = optimize_expr(&bin(BinOp::FloorDiv, int(7), int(-2), Ty::Int));
    assert!(matches!(&e.kind, IrExprKind::Int(-4)));
    let e = optimize_expr(&bin(BinOp::Mod, int(7), int(-2), Ty::Int));
    assert!(matches!(&e.kind, IrExprKind::Int(-1)));

    let e = optimize_expr(&bin(BinOp::Pow, int(2), int(10), Ty::Int));
    assert!(matches!(&e.kind, IrExprKind::Int(1024)));
    let e = optimize_expr(&bin(BinOp::Pow, int(0), int(0), Ty::Int));
    assert!(matches!(&e.kind, IrExprKind::Int(1)));
}

#[test]
fn leaves_division_by_zero_overflow_and_bad_pow_alone() {
    for op in [BinOp::Div, BinOp::FloorDiv, BinOp::Mod] {
        let ty = if op == BinOp::Div {
            Ty::Float
        } else {
            Ty::Int
        };
        let e = optimize_expr(&bin(op, int(1), int(0), ty));
        assert!(matches!(&e.kind, IrExprKind::Bin { .. }), "op {:?} folded", op);
    }
    let e = optimize_expr(&bin(BinOp::Div, flt(1.0), flt(0.0), Ty::Float));
    assert!(matches!(&e.kind, IrExprKind::Bin { .. }));

    let max = int(i64::MAX);
    let e = optimize_expr(&bin(BinOp::Add, max, int(1), Ty::Int));
    assert!(matches!(&e.kind, IrExprKind::Bin { .. }));

    let e = optimize_expr(&bin(BinOp::Pow, int(2), int(100), Ty::Int));
    assert!(matches!(&e.kind, IrExprKind::Bin { .. }));
    let e = optimize_expr(&bin(BinOp::Pow, int(2), int(-1), Ty::Float));
    assert!(matches!(&e.kind, IrExprKind::Bin { .. }));
    let e = optimize_expr(&bin(BinOp::Pow, flt(2.0), int(3), Ty::Float));
    assert!(matches!(&e.kind, IrExprKind::Bin { .. }));
}

#[test]
fn folds_float_and_mixed_numeric_arithmetic() {
    let e = optimize_expr(&bin(BinOp::Add, flt(1.5), flt(2.5), Ty::Float));
    assert!(matches!(&e.kind, IrExprKind::Float(v) if *v == 4.0));
    assert_eq!(e.ty, Ty::Float);

    let e = optimize_expr(&bin(BinOp::Div, int(5), int(2), Ty::Float));
    assert!(matches!(&e.kind, IrExprKind::Float(v) if *v == 2.5));

    let e = optimize_expr(&bin(BinOp::Mul, int(2), flt(1.25), Ty::Float));
    assert!(matches!(&e.kind, IrExprKind::Float(v) if *v == 2.5));

    // نوع غير متوقع: لا يُطوى.
    let e = optimize_expr(&bin(BinOp::Add, flt(1.0), flt(2.0), Ty::Int));
    assert!(matches!(&e.kind, IrExprKind::Bin { .. }));
}

#[test]
fn folds_unary_not_neg_and_bool_builtin() {
    let e = optimize_expr(&un(UnOp::Not, int(0), Ty::Bool));
    assert!(matches!(&e.kind, IrExprKind::Bool(true)));
    let e = optimize_expr(&un(UnOp::Not, st("x"), Ty::Bool));
    assert!(matches!(&e.kind, IrExprKind::Bool(false)));
    let e = optimize_expr(&un(UnOp::Neg, int(5), Ty::Int));
    assert!(matches!(&e.kind, IrExprKind::Int(-5)));
    let e = optimize_expr(&un(UnOp::Neg, bl(true), Ty::Int));
    assert!(matches!(&e.kind, IrExprKind::Int(-1)));
    let e = optimize_expr(&un(UnOp::Neg, int(i64::MIN), Ty::Int));
    assert!(matches!(&e.kind, IrExprKind::Unary { .. }));

    let call = IrExpr {
        kind: IrExprKind::Call {
            name: "bool".to_string(),
            args: vec![st("")],
            kwargs: vec![],
            callee: Callee::Builtin("bool".to_string()),
        },
        ty: Ty::Bool,
    };
    assert!(matches!(optimize_expr(&call).kind, IrExprKind::Bool(false)));
}

#[test]
fn folds_boolop_when_operand_type_matches() {
    let and_t = IrExpr {
        kind: IrExprKind::BoolOp {
            op: BoolOp::And,
            l: Box::new(bl(true)),
            r: Box::new(name("x")),
        },
        ty: Ty::Int,
    };
    let e = optimize_expr(&and_t);
    assert!(matches!(&e.kind, IrExprKind::Name(n) if n == "x"));

    let and_f = IrExpr {
        kind: IrExprKind::BoolOp {
            op: BoolOp::And,
            l: Box::new(bl(false)),
            r: Box::new(name("x")),
        },
        ty: Ty::Bool,
    };
    let e = optimize_expr(&and_f);
    assert!(matches!(&e.kind, IrExprKind::Bool(false)));

    let or_zero = IrExpr {
        kind: IrExprKind::BoolOp {
            op: BoolOp::Or,
            l: Box::new(int(0)),
            r: Box::new(int(5)),
        },
        ty: Ty::Int,
    };
    assert!(matches!(optimize_expr(&or_zero).kind, IrExprKind::Int(5)));
}

#[test]
fn folds_string_concat_repeat_and_membership() {
    let e = optimize_expr(&bin(BinOp::Add, st("ab"), st("cd"), Ty::Str));
    assert!(matches!(&e.kind, IrExprKind::Str(s) if s == "abcd"));
    let e = optimize_expr(&bin(BinOp::Mul, st("ab"), int(3), Ty::Str));
    assert!(matches!(&e.kind, IrExprKind::Str(s) if s == "ababab"));
    let e = optimize_expr(&bin(BinOp::Mul, st("ab"), int(0), Ty::Str));
    assert!(matches!(&e.kind, IrExprKind::Str(s) if s.is_empty()));
    let e = optimize_expr(&bin(BinOp::Mul, st("ab"), int(100000), Ty::Str));
    assert!(matches!(&e.kind, IrExprKind::Bin { .. }));

    let e = optimize_expr(&cmp(CmpOp::In, st("bc"), st("abcd")));
    assert!(matches!(&e.kind, IrExprKind::Bool(true)));
    let e = optimize_expr(&cmp(CmpOp::In, int(4), st("abcd")));
    assert!(matches!(&e.kind, IrExprKind::Compare { .. }));

    let items = IrExpr {
        kind: IrExprKind::List(vec![int(1), int(2), int(3)]),
        ty: Ty::List(Box::new(Ty::Int)),
    };
    let e = optimize_expr(&cmp(CmpOp::In, int(2), items.clone()));
    assert!(matches!(&e.kind, IrExprKind::Bool(true)));
    let e = optimize_expr(&cmp(CmpOp::NotIn, int(4), items));
    assert!(matches!(&e.kind, IrExprKind::Bool(true)));

    let dynamic_items = IrExpr {
        kind: IrExprKind::List(vec![name("x"), int(2)]),
        ty: Ty::List(Box::new(Ty::Int)),
    };
    let e = optimize_expr(&cmp(CmpOp::In, int(1), dynamic_items));
    assert!(matches!(&e.kind, IrExprKind::Compare { .. }));
}

#[test]
fn folds_comparisons_and_leaves_mixed_or_inexact_ones() {
    let e = optimize_expr(&cmp(CmpOp::Lt, int(2), int(3)));
    assert!(matches!(&e.kind, IrExprKind::Bool(true)));
    let e = optimize_expr(&cmp(CmpOp::Lt, st("a"), st("b")));
    assert!(matches!(&e.kind, IrExprKind::Bool(true)));
    let e = optimize_expr(&cmp(CmpOp::Eq, int(2), flt(2.0)));
    assert!(matches!(&e.kind, IrExprKind::Bool(true)));
    let e = optimize_expr(&cmp(CmpOp::Lt, st("a"), int(1)));
    assert!(matches!(&e.kind, IrExprKind::Compare { .. }));

    // عدد صحيح أكبر من 2^53 مع float: لا نطوي لأن التحويل ممكن يفقد دقة.
    let big = int(9007199254740993);
    let e = optimize_expr(&cmp(CmpOp::Eq, big, flt(9007199254740992.0)));
    assert!(matches!(&e.kind, IrExprKind::Compare { .. }));

    // NaN: كل المقارنات false ما عدا !=.
    let e = optimize_expr(&cmp(CmpOp::Lt, flt(f64::NAN), flt(1.0)));
    assert!(matches!(&e.kind, IrExprKind::Bool(false)));
}

#[test]
fn statements_fold_if_while_and_drop_unreachable() {
    let if_true = IrStmt::If {
        cond: bl(true),
        body: vec![IrStmt::Expr(int(1))],
        orelse: vec![IrStmt::Expr(int(2))],
    };
    let out = optimize_block(&[if_true]);
    assert_eq!(out.len(), 1);
    assert!(matches!(&out[0], IrStmt::Expr(e) if matches!(&e.kind, IrExprKind::Int(1))));

    let if_false = IrStmt::If {
        cond: bl(false),
        body: vec![IrStmt::Expr(int(1))],
        orelse: vec![IrStmt::Expr(int(2))],
    };
    let out = optimize_block(&[if_false]);
    assert_eq!(out.len(), 1);
    assert!(matches!(&out[0], IrStmt::Expr(e) if matches!(&e.kind, IrExprKind::Int(2))));

    let if_cmp = IrStmt::If {
        cond: IrExpr {
            kind: IrExprKind::Compare {
                op: CmpOp::Lt,
                l: Box::new(int(2)),
                r: Box::new(int(3)),
            },
            ty: Ty::Bool,
        },
        body: vec![IrStmt::Expr(int(7))],
        orelse: vec![],
    };
    let out = optimize_block(&[if_cmp]);
    assert!(matches!(&out[0], IrStmt::Expr(e) if matches!(&e.kind, IrExprKind::Int(7))));
    let while_false = IrStmt::While {
        cond: bl(false),
        body: vec![IrStmt::Expr(int(1))],
    };
    assert!(optimize_block(&[while_false]).is_empty());

    let dead = vec![IrStmt::Return(None), IrStmt::Expr(int(9))];
    assert_eq!(optimize_block(&dead).len(), 1);

    let raise_then = vec![
        IrStmt::Legacy(Stmt::Raise {
            kind: None,
            msg: None,
        }),
        IrStmt::Expr(int(9)),
    ];
    assert_eq!(optimize_block(&raise_then).len(), 1);

    let break_then = vec![IrStmt::Break, IrStmt::Expr(int(9))];
    assert_eq!(optimize_block(&break_then).len(), 1);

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
    let legacy = optimize_block(&[IrStmt::Legacy(try_stmt.clone())]);
    assert!(matches!(&legacy[0], IrStmt::Legacy(Stmt::Try { .. })));

    let fstr = IrExpr {
        kind: IrExprKind::FStr(vec![
            IrFStrPart::Lit("a=".to_string()),
            IrFStrPart::Expr {
                expr: Box::new(bin(BinOp::Add, int(2), int(3), Ty::Int)),
                spec: None,
            },
        ]),
        ty: Ty::Str,
    };
    match optimize_expr(&fstr).kind {
        IrExprKind::FStr(parts) => match &parts[1] {
            IrFStrPart::Expr { expr, .. } => {
                assert!(matches!(&expr.kind, IrExprKind::Int(5)))
            }
            _ => panic!("expected expr part"),
        },
        _ => panic!("expected f-string"),
    }
}
