//! تحسينات IR: طيّ الثوابت (constant folding) وإزالة الفروع والجمل الميتة.
//!
//! التحسين بيشتغل بعد تحويل AST → IR وقبل إصدار Rust، وبيحافظ على دلالات
//! Python: أي عملية غير مؤكدة أو ممكن تتجاوز i64 أو ترفع خطأ وقت التشغيل
//! تُترك زي ما هي عشان وقت التشغيل يرفع نفس الاستثناء.

use crate::ast::{BinOp, BoolOp, CmpOp, Stmt, UnOp};
use crate::types::Ty;

use super::{
    Callee, IrClassItem, IrExceptHandler, IrExpr, IrExprKind, IrFStrPart, IrMatchCase, IrStmt,
};

/// أقصى طول نص ناتج من طيّ الدمج أو التكرار.
const MAX_STR_LEN: usize = 64 * 1024;
/// أقصى معامل تكرار نصوص يُطوى (الباقي وقت التشغيل).
const MAX_STR_REPEAT: i64 = 1024;
/// أقصى عدد صحيح يُضمن تمثيله بالضبط في f64.
const EXACT_F64_LIMIT: u64 = 1u64 << 53;

#[derive(Clone, Copy)]
enum Num {
    Int(i64),
    Float(f64),
}

fn lit_num(e: &IrExpr) -> Option<Num> {
    match &e.kind {
        IrExprKind::Int(n) => Some(Num::Int(*n)),
        IrExprKind::Bool(b) => Some(Num::Int(if *b { 1 } else { 0 })),
        IrExprKind::Float(f) => Some(Num::Float(*f)),
        _ => None,
    }
}

fn lit_int(e: &IrExpr) -> Option<i64> {
    match &e.kind {
        IrExprKind::Int(n) => Some(*n),
        IrExprKind::Bool(b) => Some(if *b { 1 } else { 0 }),
        _ => None,
    }
}

fn to_f64(n: Num) -> f64 {
    match n {
        Num::Int(i) => i as f64,
        Num::Float(f) => f,
    }
}

/// قيمة الصواب (truthiness) في Python للقيم الحرفية.
fn py_truthy(e: &IrExpr) -> Option<bool> {
    match &e.kind {
        IrExprKind::Bool(b) => Some(*b),
        IrExprKind::Int(n) => Some(*n != 0),
        IrExprKind::Float(f) => Some(*f != 0.0),
        IrExprKind::Str(s) => Some(!s.is_empty()),
        _ => None,
    }
}

fn mk_int(v: i64) -> IrExpr {
    IrExpr {
        kind: IrExprKind::Int(v),
        ty: Ty::Int,
    }
}

fn mk_float(v: f64) -> IrExpr {
    IrExpr {
        kind: IrExprKind::Float(v),
        ty: Ty::Float,
    }
}

fn mk_str(v: String) -> IrExpr {
    IrExpr {
        kind: IrExprKind::Str(v),
        ty: Ty::Str,
    }
}

fn mk_bool(v: bool) -> IrExpr {
    IrExpr {
        kind: IrExprKind::Bool(v),
        ty: Ty::Bool,
    }
}

/// `//` بدلالة Python (تقريب نحو -∞).
fn py_floordiv(x: i64, y: i64) -> Option<i64> {
    if y == 0 {
        return None;
    }
    let xi = x as i128;
    let yi = y as i128;
    let mut q = xi / yi;
    let rem = xi % yi;
    if rem != 0 && ((rem < 0) != (yi < 0)) {
        q -= 1;
    }
    i64::try_from(q).ok()
}

/// `%` بدلالة Python (إشارة الناتج زي المقسوم عليه).
fn py_mod(x: i64, y: i64) -> Option<i64> {
    if y == 0 {
        return None;
    }
    let xi = x as i128;
    let yi = y as i128;
    let mut rem = xi % yi;
    if rem != 0 && ((rem < 0) != (yi < 0)) {
        rem += yi;
    }
    i64::try_from(rem).ok()
}

fn fold_num_arith(out_ty: &Ty, op: BinOp, l: &IrExpr, r: &IrExpr) -> Option<IrExpr> {
    let a = lit_num(l)?;
    let b = lit_num(r)?;
    let any_float = matches!(a, Num::Float(_)) || matches!(b, Num::Float(_));
    if any_float {
        if *out_ty != Ty::Float {
            return None;
        }
        let x = to_f64(a);
        let y = to_f64(b);
        let v = match op {
            BinOp::Add => x + y,
            BinOp::Sub => x - y,
            BinOp::Mul => x * y,
            _ => return None,
        };
        if !v.is_finite() {
            return None;
        }
        Some(mk_float(v))
    } else {
        if *out_ty != Ty::Int {
            return None;
        }
        let x = match a {
            Num::Int(i) => i,
            Num::Float(_) => return None,
        };
        let y = match b {
            Num::Int(i) => i,
            Num::Float(_) => return None,
        };
        let v = match op {
            BinOp::Add => x.checked_add(y)?,
            BinOp::Sub => x.checked_sub(y)?,
            BinOp::Mul => x.checked_mul(y)?,
            _ => return None,
        };
        Some(mk_int(v))
    }
}

fn fold_bin(out_ty: &Ty, op: BinOp, l: &IrExpr, r: &IrExpr) -> Option<IrExpr> {
    match op {
        BinOp::Add | BinOp::Sub | BinOp::Mul => {
            if op == BinOp::Add {
                if let (IrExprKind::Str(a), IrExprKind::Str(b)) = (&l.kind, &r.kind) {
                    if *out_ty != Ty::Str {
                        return None;
                    }
                    if a.len().checked_add(b.len())? > MAX_STR_LEN {
                        return None;
                    }
                    return Some(mk_str(format!("{}{}", a, b)));
                }
            }
            if op == BinOp::Mul {
                if let Some(res) = fold_str_repeat(out_ty, l, r) {
                    return Some(res);
                }
                return fold_num_arith(out_ty, op, l, r);
            }
            fold_num_arith(out_ty, op, l, r)
        }
        BinOp::Div => {
            if *out_ty != Ty::Float {
                return None;
            }
            let a = lit_num(l)?;
            let b = lit_num(r)?;
            let y = to_f64(b);
            if y == 0.0 {
                return None;
            }
            let v = to_f64(a) / y;
            if !v.is_finite() {
                return None;
            }
            Some(mk_float(v))
        }
        BinOp::FloorDiv => {
            if *out_ty != Ty::Int {
                return None;
            }
            Some(mk_int(py_floordiv(lit_int(l)?, lit_int(r)?)?))
        }
        BinOp::Mod => {
            if *out_ty != Ty::Int {
                return None;
            }
            Some(mk_int(py_mod(lit_int(l)?, lit_int(r)?)?))
        }
        BinOp::Pow => {
            if *out_ty != Ty::Int {
                return None;
            }
            let x = lit_int(l)?;
            let y = lit_int(r)?;
            if y < 0 || y > i32::MAX as i64 {
                return None;
            }
            let v = x.checked_pow(y as u32)?;
            Some(mk_int(v))
        }
        _ => None,
    }
}

fn fold_str_repeat(out_ty: &Ty, l: &IrExpr, r: &IrExpr) -> Option<IrExpr> {
    if *out_ty != Ty::Str {
        return None;
    }
    let (s, n) = match (&l.kind, &r.kind) {
        (IrExprKind::Str(s), IrExprKind::Int(n)) => (s, *n),
        (IrExprKind::Int(n), IrExprKind::Str(s)) => (s, *n),
        _ => return None,
    };
    if n < 0 || n > MAX_STR_REPEAT {
        return None;
    }
    let total = s.len().checked_mul(n as usize)?;
    if total > MAX_STR_LEN {
        return None;
    }
    Some(mk_str(s.repeat(n as usize)))
}

fn fold_unary(out_ty: &Ty, op: UnOp, e: &IrExpr) -> Option<IrExpr> {
    match op {
        UnOp::BitNot => None,
        UnOp::Not => {
            if *out_ty != Ty::Bool {
                return None;
            }
            Some(mk_bool(!py_truthy(e)?))
        }
        UnOp::Neg => match &e.kind {
            IrExprKind::Int(n) => {
                if *out_ty != Ty::Int {
                    return None;
                }
                Some(mk_int(n.checked_neg()?))
            }
            IrExprKind::Bool(b) => {
                if *out_ty != Ty::Int {
                    return None;
                }
                Some(mk_int(if *b { -1 } else { 0 }))
            }
            IrExprKind::Float(f) => {
                if *out_ty != Ty::Float {
                    return None;
                }
                let v = -*f;
                if !v.is_finite() {
                    return None;
                }
                Some(mk_float(v))
            }
            _ => None,
        },
    }
}

/// مقارنة مساواة بين قيمتين حرفيتين بمنطق Python.
fn py_eq(a: &IrExpr, b: &IrExpr) -> Option<bool> {
    match (&a.kind, &b.kind) {
        (IrExprKind::Str(x), IrExprKind::Str(y)) => Some(x == y),
        (IrExprKind::Bool(x), IrExprKind::Bool(y)) => Some(x == y),
        (IrExprKind::Int(x), IrExprKind::Int(y)) => Some(x == y),
        (IrExprKind::Float(x), IrExprKind::Float(y)) => Some(x == y),
        (IrExprKind::Bool(x), IrExprKind::Int(y)) => Some((if *x { 1 } else { 0 }) == *y),
        (IrExprKind::Int(x), IrExprKind::Bool(y)) => Some(*x == (if *y { 1 } else { 0 })),
        (IrExprKind::Bool(x), IrExprKind::Float(y)) => Some((if *x { 1.0 } else { 0.0 }) == *y),
        (IrExprKind::Float(x), IrExprKind::Bool(y)) => Some(*x == (if *y { 1.0 } else { 0.0 })),
        (IrExprKind::Float(f), IrExprKind::Int(i)) => {
            if !f.is_finite() || i.unsigned_abs() > EXACT_F64_LIMIT {
                return None;
            }
            Some(*f == (*i as f64))
        }
        (IrExprKind::Int(i), IrExprKind::Float(f)) => {
            if !f.is_finite() || i.unsigned_abs() > EXACT_F64_LIMIT {
                return None;
            }
            Some((*i as f64) == *f)
        }
        // نوعان حرفيان مختلفان: Python ترجع False بدون استثناء.
        (
            IrExprKind::Int(_) | IrExprKind::Float(_) | IrExprKind::Bool(_) | IrExprKind::Str(_),
            IrExprKind::Int(_) | IrExprKind::Float(_) | IrExprKind::Bool(_) | IrExprKind::Str(_),
        ) => Some(false),
        _ => None,
    }
}

/// ترتيب بين قيمتين حرفيتين بمنطق Python (None لو غير قابل للمقارنة).
fn py_order(a: &IrExpr, b: &IrExpr) -> Option<std::cmp::Ordering> {
    match (&a.kind, &b.kind) {
        (IrExprKind::Int(x), IrExprKind::Int(y)) => Some(x.cmp(y)),
        (IrExprKind::Float(x), IrExprKind::Float(y)) => x.partial_cmp(y),
        (IrExprKind::Bool(x), IrExprKind::Bool(y)) => Some(x.cmp(y)),
        (IrExprKind::Bool(x), IrExprKind::Int(y)) => {
            Some((if *x { 1i64 } else { 0 }).cmp(y))
        }
        (IrExprKind::Int(x), IrExprKind::Bool(y)) => {
            Some(x.cmp(&(if *y { 1i64 } else { 0 })))
        }
        (IrExprKind::Bool(x), IrExprKind::Float(y)) => {
            (if *x { 1.0f64 } else { 0.0 }).partial_cmp(y)
        }
        (IrExprKind::Float(x), IrExprKind::Bool(y)) => {
            x.partial_cmp(&(if *y { 1.0f64 } else { 0.0 }))
        }
        (IrExprKind::Int(i), IrExprKind::Float(f)) => {
            if !f.is_finite() || i.unsigned_abs() > EXACT_F64_LIMIT {
                return None;
            }
            (*i as f64).partial_cmp(f)
        }
        (IrExprKind::Float(f), IrExprKind::Int(i)) => {
            if !f.is_finite() || i.unsigned_abs() > EXACT_F64_LIMIT {
                return None;
            }
            f.partial_cmp(&(*i as f64))
        }
        (IrExprKind::Str(x), IrExprKind::Str(y)) => Some(x.cmp(y)),
        _ => None,
    }
}

fn is_num_lit(e: &IrExpr) -> bool {
    matches!(
        &e.kind,
        IrExprKind::Int(_) | IrExprKind::Float(_) | IrExprKind::Bool(_)
    )
}

fn is_nan_lit(e: &IrExpr) -> bool {
    matches!(&e.kind, IrExprKind::Float(f) if f.is_nan())
}

fn py_compare_lit(l: &IrExpr, op: CmpOp, r: &IrExpr) -> Option<bool> {
    match op {
        CmpOp::Eq => py_eq(l, r),
        CmpOp::Ne => py_eq(l, r).map(|v| !v),
        CmpOp::Lt | CmpOp::Le | CmpOp::Gt | CmpOp::Ge => {
            match py_order(l, r) {
                Some(ord) => Some(match op {
                    CmpOp::Lt => ord == std::cmp::Ordering::Less,
                    CmpOp::Le => ord != std::cmp::Ordering::Greater,
                    CmpOp::Gt => ord == std::cmp::Ordering::Greater,
                    CmpOp::Ge => ord != std::cmp::Ordering::Less,
                    _ => return None,
                }),
                None => {
                    // NaN مع عدد: Python ترجع False لكل مقارنات الترتيب.
                    if (is_nan_lit(l) || is_nan_lit(r)) && is_num_lit(l) && is_num_lit(r) {
                        Some(false)
                    } else {
                        None
                    }
                }
            }
        }
        CmpOp::In | CmpOp::NotIn => {
            let found = match (&l.kind, &r.kind) {
                (IrExprKind::Str(needle), IrExprKind::Str(hay)) => hay.contains(needle.as_str()),
                (_, IrExprKind::List(items)) => {
                    let mut hit = false;
                    for it in items {
                        match py_eq(l, it) {
                            Some(true) => {
                                hit = true;
                                break;
                            }
                            Some(false) => {}
                            None => return None,
                        }
                    }
                    hit
                }
                _ => return None,
            };
            Some(if op == CmpOp::In { found } else { !found })
        }
        CmpOp::Is | CmpOp::IsNot => None,
    }
}

/// يطوي تعبير IR (وبالتداخل) مع الحفاظ على نوع العقدة الأصلي.
pub fn optimize_expr(e: &IrExpr) -> IrExpr {
    let ty = e.ty.clone();
    let kind = match &e.kind {
        IrExprKind::Int(_)
        | IrExprKind::Float(_)
        | IrExprKind::Str(_)
        | IrExprKind::Bool(_)
        | IrExprKind::Name(_)
        | IrExprKind::Legacy(_) => return e.clone(),
        IrExprKind::Bin { op, l, r } => {
            let l2 = optimize_expr(l);
            let r2 = optimize_expr(r);
            if let Some(res) = fold_bin(&ty, *op, &l2, &r2) {
                return res;
            }
            IrExprKind::Bin {
                op: *op,
                l: Box::new(l2),
                r: Box::new(r2),
            }
        }
        IrExprKind::BoolOp { op, l, r } => {
            let l2 = optimize_expr(l);
            let r2 = optimize_expr(r);
            if let Some(t) = py_truthy(&l2) {
                match op {
                    BoolOp::And => {
                        if t {
                            if r2.ty == ty {
                                return r2;
                            }
                        } else if l2.ty == ty {
                            return l2;
                        }
                    }
                    BoolOp::Or => {
                        if t {
                            if l2.ty == ty {
                                return l2;
                            }
                        } else if r2.ty == ty {
                            return r2;
                        }
                    }
                }
            }
            IrExprKind::BoolOp {
                op: *op,
                l: Box::new(l2),
                r: Box::new(r2),
            }
        }
        IrExprKind::Unary { op, e: inner } => {
            let i2 = optimize_expr(inner);
            if let Some(res) = fold_unary(&ty, *op, &i2) {
                return res;
            }
            IrExprKind::Unary {
                op: *op,
                e: Box::new(i2),
            }
        }
        IrExprKind::Compare { op, l, r } => {
            let l2 = optimize_expr(l);
            let r2 = optimize_expr(r);
            if ty == Ty::Bool {
                if let Some(b) = py_compare_lit(&l2, *op, &r2) {
                    return mk_bool(b);
                }
            }
            IrExprKind::Compare {
                op: *op,
                l: Box::new(l2),
                r: Box::new(r2),
            }
        }
        IrExprKind::Call {
            name,
            args,
            kwargs,
            callee,
        } => {
            let args2: Vec<IrExpr> = args.iter().map(optimize_expr).collect();
            let kwargs2: Vec<(String, IrExpr)> = kwargs
                .iter()
                .map(|(k, v)| (k.clone(), optimize_expr(v)))
                .collect();
            if ty == Ty::Bool
                && name == "bool"
                && args2.len() == 1
                && kwargs2.is_empty()
                && matches!(callee, Callee::Builtin(b) if b.as_str() == "bool")
            {
                if let Some(t) = py_truthy(&args2[0]) {
                    return mk_bool(t);
                }
            }
            IrExprKind::Call {
                name: name.clone(),
                args: args2,
                kwargs: kwargs2,
                callee: callee.clone(),
            }
        }
        IrExprKind::MethodCall {
            obj,
            receiver_ty,
            name,
            args,
            kwargs,
        } => IrExprKind::MethodCall {
            obj: Box::new(optimize_expr(obj)),
            receiver_ty: receiver_ty.clone(),
            name: name.clone(),
            args: args.iter().map(optimize_expr).collect(),
            kwargs: kwargs
                .iter()
                .map(|(k, v)| (k.clone(), optimize_expr(v)))
                .collect(),
        },
        IrExprKind::Attr {
            obj,
            receiver_ty,
            name,
        } => IrExprKind::Attr {
            obj: Box::new(optimize_expr(obj)),
            receiver_ty: receiver_ty.clone(),
            name: name.clone(),
        },
        IrExprKind::Index { obj, idx, obj_ty } => IrExprKind::Index {
            obj: Box::new(optimize_expr(obj)),
            idx: Box::new(optimize_expr(idx)),
            obj_ty: obj_ty.clone(),
        },
        IrExprKind::Slice {
            obj,
            start,
            stop,
            step,
        } => IrExprKind::Slice {
            obj: Box::new(optimize_expr(obj)),
            start: start.as_ref().map(|x| Box::new(optimize_expr(x))),
            stop: stop.as_ref().map(|x| Box::new(optimize_expr(x))),
            step: step.as_ref().map(|x| Box::new(optimize_expr(x))),
        },
        IrExprKind::FStr(parts) => IrExprKind::FStr(
            parts
                .iter()
                .map(|p| match p {
                    IrFStrPart::Lit(s) => IrFStrPart::Lit(s.clone()),
                    IrFStrPart::Expr { expr, spec } => IrFStrPart::Expr {
                        expr: Box::new(optimize_expr(expr)),
                        spec: spec.clone(),
                    },
                })
                .collect(),
        ),
        IrExprKind::ListComp {
            elem,
            var,
            iter,
            cond,
        } => IrExprKind::ListComp {
            elem: Box::new(optimize_expr(elem)),
            var: var.clone(),
            iter: Box::new(optimize_expr(iter)),
            cond: cond.as_ref().map(|c| Box::new(optimize_expr(c))),
        },
        IrExprKind::List(items) => {
            IrExprKind::List(items.iter().map(optimize_expr).collect())
        }
        IrExprKind::Tuple(items) => {
            IrExprKind::Tuple(items.iter().map(optimize_expr).collect())
        }
        IrExprKind::Set(items) => IrExprKind::Set(items.iter().map(optimize_expr).collect()),
        IrExprKind::Dict(pairs) => IrExprKind::Dict(
            pairs
                .iter()
                .map(|(k, v)| (optimize_expr(k), optimize_expr(v)))
                .collect(),
        ),
        IrExprKind::Lambda { params, body } => IrExprKind::Lambda {
            params: params.clone(),
            body: Box::new(optimize_expr(body)),
        },
    };
    IrExpr { kind, ty }
}

fn is_terminator(s: &IrStmt) -> bool {
    match s {
        IrStmt::Return(_) | IrStmt::Break | IrStmt::Continue | IrStmt::Raise { .. } => true,
        IrStmt::Legacy(Stmt::Raise { .. }) => true,
        _ => false,
    }
}

/// يحسّن كل جملة في بلوك لوحدها من غير ما يسقط اللي بعد المنتهيات.
/// بيستخدم في أجسام try/match لأن المسار القديم كان بيمشي على كل جملة
/// لوحدها من غير قطع بين الجمل.
fn optimize_block_flat(stmts: &[IrStmt]) -> Vec<IrStmt> {
    let mut out: Vec<IrStmt> = Vec::new();
    for s in stmts {
        out.extend(optimize_stmt(s));
    }
    out
}

/// يطوي جملة واحدة؛ ممكن ترجع صفر جمل (while False) أو أكتر من جملة
/// (`if True:` بتتحول لمحتوى الفرع المأخوذ).
pub fn optimize_stmt(s: &IrStmt) -> Vec<IrStmt> {
    match s {
        IrStmt::Assign { name, value } => vec![IrStmt::Assign {
            name: name.clone(),
            value: optimize_expr(value),
        }],
        IrStmt::AugAssign { target, op, value } => vec![IrStmt::AugAssign {
            target: optimize_expr(target),
            op: *op,
            value: optimize_expr(value),
        }],
        IrStmt::If {
            cond,
            body,
            orelse,
        } => {
            let c = optimize_expr(cond);
            if let Some(t) = py_truthy(&c) {
                if t {
                    return optimize_block(body);
                } else {
                    return optimize_block(orelse);
                }
            }
            vec![IrStmt::If {
                cond: c,
                body: optimize_block(body),
                orelse: optimize_block(orelse),
            }]
        }
        IrStmt::While { cond, body } => {
            let c = optimize_expr(cond);
            if let Some(false) = py_truthy(&c) {
                return vec![];
            }
            vec![IrStmt::While {
                cond: c,
                body: optimize_block(body),
            }]
        }
        IrStmt::ForRange {
            var,
            start,
            end,
            step,
            body,
        } => vec![IrStmt::ForRange {
            var: var.clone(),
            start: optimize_expr(start),
            end: optimize_expr(end),
            step: step.as_ref().map(optimize_expr),
            body: optimize_block(body),
        }],
        IrStmt::ForIn { vars, iter, body } => vec![IrStmt::ForIn {
            vars: vars.clone(),
            iter: optimize_expr(iter),
            body: optimize_block(body),
        }],
        IrStmt::Return(opt) => vec![IrStmt::Return(opt.as_ref().map(optimize_expr))],
        IrStmt::Break => vec![IrStmt::Break],
        IrStmt::Continue => vec![IrStmt::Continue],
        IrStmt::Pass => vec![IrStmt::Pass],
        IrStmt::Expr(e) => vec![IrStmt::Expr(optimize_expr(e))],
        IrStmt::Try {
            body,
            handlers,
            orelse,
            finally,
        } => vec![IrStmt::Try {
            body: optimize_block_flat(body),
            handlers: handlers
                .iter()
                .map(|h| IrExceptHandler {
                    kinds: h.kinds.clone(),
                    name: h.name.clone(),
                    body: optimize_block_flat(&h.body),
                })
                .collect(),
            orelse: optimize_block_flat(orelse),
            finally: optimize_block_flat(finally),
        }],
        IrStmt::With {
            path,
            mode,
            as_name,
            body,
        } => vec![IrStmt::With {
            path: optimize_expr(path),
            mode: mode.clone(),
            as_name: as_name.clone(),
            body: optimize_block(body),
        }],
        IrStmt::Match { subject, cases } => vec![IrStmt::Match {
            subject: optimize_expr(subject),
            cases: cases
                .iter()
                .map(|c| IrMatchCase {
                    patterns: c.patterns.clone(),
                    guard: c.guard.as_ref().map(optimize_expr),
                    body: optimize_block_flat(&c.body),
                })
                .collect(),
        }],
        IrStmt::Raise { kind, msg } => vec![IrStmt::Raise {
            kind: kind.clone(),
            msg: msg.as_ref().map(optimize_expr),
        }],
        IrStmt::Assert { cond, msg } => vec![IrStmt::Assert {
            cond: optimize_expr(cond),
            msg: msg.as_ref().map(optimize_expr),
        }],
        IrStmt::FuncDef(f) => {
            let mut nf = f.clone();
            nf.body = optimize_block_flat(&f.body);
            vec![IrStmt::FuncDef(nf)]
        }
        IrStmt::ClassDef(cd) => {
            let mut ncd = cd.clone();
            for it in &mut ncd.items {
                if let IrClassItem::Method(m) = it {
                    m.body = optimize_block_flat(&m.body);
                }
            }
            vec![IrStmt::ClassDef(ncd)]
        }
        IrStmt::Yield(e) => vec![IrStmt::Yield(optimize_expr(e))],
        IrStmt::Legacy(st) => vec![IrStmt::Legacy(st.clone())],
    }
}

/// يحسّن بلوك جمل: يطوي/يفرد كل جملة ويسقط أي جملة بعد return/raise/break/continue.
pub fn optimize_block(stmts: &[IrStmt]) -> Vec<IrStmt> {
    let mut out: Vec<IrStmt> = Vec::new();
    for s in stmts {
        out.extend(optimize_stmt(s));
        if out.last().map(is_terminator).unwrap_or(false) {
            break;
        }
    }
    out
}

#[cfg(test)]
#[path = "opt_tests.rs"]
mod tests;
