use std::collections::HashMap;

use crate::ast::{BinOp, CmpOp, Expr, FStrPart, Param, Pattern, Stmt, UnOp};

use super::*;

fn splat_inner(e: &Expr) -> Option<&Expr> {
    if let Expr::Call { name, args, kwargs } = e {
        if kwargs.is_empty()
            && args.len() == 1
            && (name == "__qantara_args_splat" || name == "__qantara_dict_splat")
        {
            return Some(&args[0]);
        }
    }
    None
}

fn merge_elem(a: Ty, b: Ty) -> Option<Ty> {
    if a == b {
        Some(a)
    } else if is_prim_or_qval(&a) && is_prim_or_qval(&b) {
        Some(Ty::QVal)
    } else {
        None
    }
}

pub fn path_name(e: &Expr) -> Option<String> {
    match e {
        Expr::Name(n) => Some(n.clone()),
        Expr::Attr { obj, name } => {
            let mut p = path_name(obj)?;
            p.push('.');
            p.push_str(name);
            Some(p)
        }
        _ => None,
    }
}

pub(crate) fn key_fn_ty(
    key: &Expr,
    elem: &Ty,
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> Result<Ty, String> {
    match key {
        Expr::Lambda { params, body } => {
            infer_lambda_body(params, body, &[elem.clone()], env, funcs, classes, modules)
        }
        Expr::Name(fname) => {
            if let Some(sig) = funcs.get(fname) {
                if sig.params.len() != 1 || sig.params[0] != *elem {
                    return Err(format!("key= function '{}' must take one {:?}", fname, elem));
                }
                return Ok(sig.ret.clone());
            }
            match fname.as_str() {
                "len" => match elem {
                    Ty::Str | Ty::List(_) | Ty::Set(_) | Ty::Dict(_, _) | Ty::Tuple(_) => Ok(Ty::Int),
                    _ => Err(format!("len() key needs a string or list, got {:?}", elem)),
                },
                "abs" => {
                    if elem.numeric() {
                        Ok(elem.clone())
                    } else {
                        Err("abs() key needs a number".to_string())
                    }
                }
                "ord" => {
                    if *elem == Ty::Str {
                        Ok(Ty::Int)
                    } else {
                        Err("ord() key needs a string".to_string())
                    }
                }
                _ => Err(format!("key=: unknown function '{}'", fname)),
            }
        }
        _ => {
            if let Some(idx) = crate::stdlib2::itemgetter_index(key, modules) {
                return match elem {
                    Ty::Tuple(ts) => {
                        let i = if idx < 0 { ts.len() as i64 + idx } else { idx };
                        if i < 0 || i as usize >= ts.len() {
                            return Err("itemgetter index out of range for tuple".to_string());
                        }
                        Ok(ts[i as usize].clone())
                    }
                    Ty::List(inner) => Ok((**inner).clone()),
                    _ => Err("key=: operator.itemgetter needs tuple or list elements".to_string()),
                };
            }
            Err("key= supports a lambda or a named function".to_string())
        }
    }
}

pub(crate) fn infer_lambda_body(
    lam_params: &[String],
    body: &Expr,
    arg_types: &[Ty],
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> Result<Ty, String> {
    if lam_params.len() != arg_types.len() {
        return Err(format!(
            "lambda expects {} argument(s), got {}",
            lam_params.len(),
            arg_types.len()
        ));
    }
    let mut lenv = env.clone();
    for (n, t) in lam_params.iter().zip(arg_types.iter()) {
        lenv.insert(n.clone(), t.clone());
    }
    infer_ty(body, &lenv, funcs, classes, modules)
}

pub(crate) fn arith_kind(t: &Ty) -> Option<Ty> {
    match t {
        Ty::Int | Ty::Bool => Some(Ty::Int),
        Ty::Float => Some(Ty::Float),
        _ => None,
    }
}

pub(crate) fn is_negative_int_literal(e: &Expr) -> bool {
    match e {
        Expr::Int(n) => *n < 0,
        Expr::Unary { op: UnOp::Neg, e } => matches!(&**e, Expr::Int(n) if *n >= 0),
        _ => false,
    }
}

pub fn infer_ty(
    e: &Expr,
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> Result<Ty, String> {
    match e {
        Expr::Int(_) => Ok(Ty::Int),
        Expr::Float(_) => Ok(Ty::Float),
        Expr::Str(_) => Ok(Ty::Str),
        Expr::Bool(_) => Ok(Ty::Bool),
        Expr::None => Err("None is only supported in 'is None' / 'is not None' comparisons".to_string()),
        Expr::Name(n) => {
            if n == "__file__" {
                return Ok(Ty::Str);
            }
            if n == "__name__" {
                return Ok(Ty::Str);
            }
            if let Some(t) = env.get(n) {
                return Ok(t.clone());
            }
            if let Some((module, symbol)) = modules.symbols.get(n) {
                if let Ok(t) = module_attr_ty(module, symbol) {
                    return Ok(t);
                }
            }
            if funcs.contains_key(n) {
                return Ok(Ty::Lambda);
            }
            Err(format!("unknown variable '{}'", n))
        }
        Expr::Lambda { .. } => Err(
            "lambda is only supported directly as key= for sorted() or as an argument to map()/filter()"
                .to_string(),
        ),
        Expr::FStr(parts) => {
            for p in parts {
                if let FStrPart::Expr { expr, spec } = p {
                    let t = infer_ty(expr, env, funcs, classes, modules)?;
                    if t == Ty::Unit {
                        return Err("f-string expression has no value".to_string());
                    }
                    if let Some(sp) = spec {
                        check_format_spec(sp, &t)?;
                    }
                }
            }
            Ok(Ty::Str)
        }
        Expr::Bin { op, l, r } => {
            let a = infer_ty(l, env, funcs, classes, modules)?;
            let b = infer_ty(r, env, funcs, classes, modules)?;
            if a == Ty::QVal || b == Ty::QVal {
                let ok_a = matches!(&a, Ty::QVal | Ty::Int | Ty::Float | Ty::Str | Ty::Bool);
                let ok_b = matches!(&b, Ty::QVal | Ty::Int | Ty::Float | Ty::Str | Ty::Bool);
                let ok_op = matches!(
                    op,
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::FloorDiv | BinOp::Mod | BinOp::Pow
                );
                if ok_a && ok_b && ok_op {
                    return Ok(Ty::QVal);
                }
                return Err(format!("unsupported operation between {:?} and {:?}", a, b));
            }
            match op {
                BinOp::Div => {
                    if a == Ty::Path && (b == Ty::Str || b == Ty::Path) {
                        Ok(Ty::Path)
                    } else if let Ty::Class(cn) = &a {
                        if let Some(mi) = classes.get(cn).and_then(|c| c.methods.get("__truediv__")) {
                            Ok(mi.ret.clone())
                        } else {
                            Err("division needs numbers".to_string())
                        }
                    } else if arith_kind(&a).is_some() && arith_kind(&b).is_some() {
                        Ok(Ty::Float)
                    } else {
                        Err("division needs numbers".to_string())
                    }
                }
                BinOp::FloorDiv => {
                    if let (Some(Ty::Int), Some(Ty::Int)) = (arith_kind(&a), arith_kind(&b)) {
                        Ok(Ty::Int)
                    } else if arith_kind(&a).is_some() && arith_kind(&b).is_some() {
                        Err("floor division // is only supported for ints".to_string())
                    } else {
                        Err("floor division needs numbers".to_string())
                    }
                }
                BinOp::Pow => {
                    if arith_kind(&a).is_some() && arith_kind(&b).is_some() {
                        if a == Ty::Float || b == Ty::Float || is_negative_int_literal(r) {
                            Ok(Ty::Float)
                        } else {
                            Ok(Ty::Int)
                        }
                    } else {
                        Err("power ** needs numbers".to_string())
                    }
                }
                BinOp::Add => {
                    if let (Ty::Counter(x), Ty::Counter(y)) = (&a, &b) {
                        if x != y {
                            return Err("Counter addition needs counters with the same key type".to_string());
                        }
                        return Ok(a);
                    }
                    if a == Ty::Str && b == Ty::Str {
                        Ok(Ty::Str)
                    } else if arith_kind(&a).is_some() && arith_kind(&b).is_some() {
                        if a == Ty::Float || b == Ty::Float {
                            Ok(Ty::Float)
                        } else {
                            Ok(Ty::Int)
                        }
                    } else if let Ty::List(x) = &a {
                        if let Ty::List(y) = &b {
                            if x == y {
                                return Ok(a);
                            }
                        }
                        Err("list concatenation needs two lists of the same element type".to_string())
                    } else if a == Ty::Date && b == Ty::TimeDelta {
                        Ok(Ty::Date)
                    } else if a == Ty::TimeDelta && b == Ty::Date {
                        Ok(Ty::Date)
                    } else if a == Ty::DateTime && b == Ty::TimeDelta {
                        Ok(Ty::DateTime)
                    } else if a == Ty::TimeDelta && b == Ty::DateTime {
                        Ok(Ty::DateTime)
                    } else if a == Ty::TimeDelta && b == Ty::TimeDelta {
                        Ok(Ty::TimeDelta)
                    } else {
                        Err(format!("unsupported operation between {:?} and {:?}", a, b))
                    }
                }
                BinOp::Sub => {
                    if let (Ty::Counter(x), Ty::Counter(y)) = (&a, &b) {
                        if x != y {
                            return Err("Counter subtraction needs counters with the same key type".to_string());
                        }
                        return Ok(a);
                    }
                    if let (Ty::Set(x), Ty::Set(y)) = (&a, &b) {
                        if x == y { return Ok(a); }
                        return Err("set difference needs two sets of the same type".to_string());
                    }
                    if a == Ty::Date && b == Ty::Date {
                        Ok(Ty::TimeDelta)
                    } else if a == Ty::DateTime && b == Ty::DateTime {
                        Ok(Ty::TimeDelta)
                    } else if (a == Ty::Date || a == Ty::DateTime) && b == Ty::TimeDelta {
                        Ok(a)
                    } else if a == Ty::TimeDelta && b == Ty::TimeDelta {
                        Ok(Ty::TimeDelta)
                    } else if arith_kind(&a).is_some() && arith_kind(&b).is_some() {
                        if a == Ty::Float || b == Ty::Float {
                            Ok(Ty::Float)
                        } else {
                            Ok(Ty::Int)
                        }
                    } else {
                        Err(format!("unsupported operation between {:?} and {:?}", a, b))
                    }
                }
                BinOp::Mul => {
                    if arith_kind(&a).is_some() && arith_kind(&b).is_some() {
                        if a == Ty::Float || b == Ty::Float {
                            Ok(Ty::Float)
                        } else {
                            Ok(Ty::Int)
                        }
                    } else if a == Ty::Str && b == Ty::Int {
                        Ok(Ty::Str)
                    } else if a == Ty::Int && b == Ty::Str {
                        Ok(Ty::Str)
                    } else if matches!(&a, Ty::List(_)) && b == Ty::Int {
                        Ok(a)
                    } else if a == Ty::Int && matches!(&b, Ty::List(_)) {
                        Ok(b)
                    } else if a == Ty::TimeDelta && b == Ty::Int {
                        Ok(Ty::TimeDelta)
                    } else {
                        Err(format!("unsupported operation between {:?} and {:?}", a, b))
                    }
                }
                BinOp::BitOr | BinOp::BitAnd | BinOp::BitXor => {
                    match (&a, &b) {
                        (Ty::Set(x), Ty::Set(y)) if x == y => Ok(a),
                        (Ty::Int | Ty::Bool, Ty::Int | Ty::Bool) => Ok(Ty::Int),
                        _ => Err("bitwise operators are only supported on sets of the same type".to_string()),
                    }
                }
                BinOp::MatMul => {
                    Err("matrix multiplication '@' is not supported".to_string())
                }
                BinOp::Mod => {
                    if let (Some(Ty::Int), Some(Ty::Int)) = (arith_kind(&a), arith_kind(&b)) {
                        Ok(Ty::Int)
                    } else if a == Ty::Str {
                        if b == Ty::Unit {
                            return Err("% formatting needs a value on the right".to_string());
                        }
                        Ok(Ty::Str)
                    } else if arith_kind(&a).is_some() && arith_kind(&b).is_some() {
                        Ok(Ty::Float)
                    } else {
                        Err("modulo needs numbers".to_string())
                    }
                }
            }
        }
        Expr::BoolOp { l, r, .. } => {
            let a = infer_ty(l, env, funcs, classes, modules)?;
            let b = infer_ty(r, env, funcs, classes, modules)?;
            if a == Ty::Unit || b == Ty::Unit {
                return Err("'and'/'or' operands have no value".to_string());
            }
            if a == Ty::QVal || b == Ty::QVal {
                let ok_a = matches!(&a, Ty::QVal | Ty::Int | Ty::Float | Ty::Str | Ty::Bool);
                let ok_b = matches!(&b, Ty::QVal | Ty::Int | Ty::Float | Ty::Str | Ty::Bool);
                if ok_a && ok_b {
                    return Ok(Ty::QVal);
                }
                return Err(format!("'and'/'or' between {:?} and {:?} is not supported", a, b));
            }
            if a == b {
                Ok(a)
            } else {
                Ok(Ty::Bool)
            }
        }
        Expr::Unary { op, e } => {
            let t = infer_ty(e, env, funcs, classes, modules)?;
            match op {
                UnOp::Not => {
                    if t == Ty::Unit {
                        Err("'not' needs a value".to_string())
                    } else {
                        Ok(Ty::Bool)
                    }
                }
                UnOp::Neg => {
                    if t == Ty::QVal {
                        Ok(Ty::QVal)
                    } else if t == Ty::Bool {
                        Ok(Ty::Int)
                    } else if t.numeric() {
                        Ok(t)
                    } else if let Ty::Class(cn) = &t {
                        if let Some(mi) = classes.get(cn).and_then(|c| c.methods.get("__neg__")) {
                            Ok(mi.ret.clone())
                        } else {
                            Err("unary minus needs a number".to_string())
                        }
                    } else {
                        Err("unary minus needs a number".to_string())
                    }
                }
                UnOp::BitNot => match t {
                    Ty::Int | Ty::Bool => Ok(Ty::Int),
                    _ => Err("~ needs an integer".to_string()),
                },
            }
        }
        Expr::Compare { op, l, r } => match op {
            CmpOp::Is | CmpOp::IsNot => {
                let other = if matches!(&**r, Expr::None) {
                    l
                } else if matches!(&**l, Expr::None) {
                    r
                } else {
                    let lt = infer_ty(l, env, funcs, classes, modules)?;
                    let rt = infer_ty(r, env, funcs, classes, modules)?;
                    let prim = |t: &Ty| is_prim_or_qval(t);
                    if !(prim(&lt) && prim(&rt) && (lt == rt || lt == Ty::QVal || rt == Ty::QVal)) {
                        return Err(
                            "'is' / 'is not' is only supported on int, float, str, bool or None in this subset"
                                .to_string(),
                        );
                    }
                    return Ok(Ty::Bool);
                };
                let t = infer_ty(other, env, funcs, classes, modules)?;
                if t == Ty::Unit {
                    return Err("'is None' needs a value".to_string());
                }
                Ok(Ty::Bool)
            }
            CmpOp::In | CmpOp::NotIn => {
                let lt = infer_ty(l, env, funcs, classes, modules)?;
                let rt = infer_ty(r, env, funcs, classes, modules)?;
                match &rt {
                    Ty::List(inner) => {
                        let ok = lt == **inner
                            || (**inner == Ty::QVal && is_prim_or_qval(&lt));
                        if !ok {
                            return Err("'in' list element type mismatch".to_string());
                        }
                    }
                    Ty::Set(inner) => {
                        if lt != **inner {
                            return Err("'in' set element type mismatch".to_string());
                        }
                    }
                    Ty::Tuple(ts) => {
                        if !ts.iter().any(|t| *t == lt || *t == Ty::QVal) && lt != Ty::QVal {
                            return Err("'in' tuple element type mismatch".to_string());
                        }
                    }
                    Ty::Deque(inner) => {
                        if lt != **inner {
                            return Err("'in' deque element type mismatch".to_string());
                        }
                    }
                    Ty::Dict(k, _) | Ty::DefaultDict(k, _) => {
                        if lt != **k {
                            return Err("'in' dict key type mismatch".to_string());
                        }
                    }
                    Ty::Counter(k) => {
                        if lt != **k {
                            return Err("'in' counter key type mismatch".to_string());
                        }
                    }
                    Ty::Str => {
                        if lt != Ty::Str {
                            return Err("'in' string needs a string on the left".to_string());
                        }
                    }
                    Ty::Json => {
                        if lt != Ty::Str {
                            return Err("'in' json object needs a string key on the left".to_string());
                        }
                    }
                    _ => {
                        return Err(
                            "'in' needs a list, set, dict or string on the right".to_string()
                        )
                    }
                }
                Ok(Ty::Bool)
            }
            _ => {
                let a = infer_ty(l, env, funcs, classes, modules)?;
                let b = infer_ty(r, env, funcs, classes, modules)?;
                if a == Ty::QVal || b == Ty::QVal {
                    let ok_a = matches!(&a, Ty::QVal | Ty::Int | Ty::Float | Ty::Str | Ty::Bool);
                    let ok_b = matches!(&b, Ty::QVal | Ty::Int | Ty::Float | Ty::Str | Ty::Bool);
                    if ok_a && ok_b {
                        return Ok(Ty::Bool);
                    }
                    return Err(format!("cannot compare {:?} and {:?}", a, b));
                }
                match op {
                    CmpOp::Eq | CmpOp::Ne => {
                        if a == b
                            || (a.numeric() && b.numeric())
                            || (a == Ty::Json && matches!(b, Ty::Int | Ty::Float | Ty::Str | Ty::Bool | Ty::Json))
                            || (b == Ty::Json && matches!(a, Ty::Int | Ty::Float | Ty::Str | Ty::Bool | Ty::Json))
                        {
                            Ok(Ty::Bool)
                        } else {
                            Err(format!("cannot compare {:?} and {:?}", a, b))
                        }
                    }
                    _ => {
                        let method = match op {
                            CmpOp::Lt => "__lt__",
                            CmpOp::Le => "__le__",
                            CmpOp::Gt => "__gt__",
                            CmpOp::Ge => "__ge__",
                            _ => "",
                        };
                        let class_ordered = if let (Ty::Class(c1), Ty::Class(c2)) = (&a, &b) {
                            c1 == c2
                                && classes
                                    .get(c1)
                                    .map(|info| info.methods.contains_key(method))
                                    .unwrap_or(false)
                        } else {
                            false
                        };
                        let ordered = class_ordered
                            || (a.numeric() && b.numeric())
                            || (a == Ty::Str && b == Ty::Str)
                            || (a == Ty::Date && b == Ty::Date)
                            || (a == Ty::DateTime && b == Ty::DateTime)
                            || (a == Ty::TimeDelta && b == Ty::TimeDelta);
                        if ordered {
                            Ok(Ty::Bool)
                        } else {
                            Err(format!(
                                "ordering comparison needs numbers or strings, got {:?} and {:?}",
                                a, b
                            ))
                        }
                    }
                }
            }
        },
        Expr::List(items) => {
            if items.is_empty() {
                return Ok(Ty::List(Box::new(Ty::QVal)));
            }
            let mut elem: Option<Ty> = None;
            for item in items {
                let t = if let Some(inner) = splat_inner(item) {
                    let it = infer_ty(inner, env, funcs, classes, modules)?;
                    match &it {
                        Ty::List(e) => (**e).clone(),
                        Ty::Set(e) => (**e).clone(),
                        Ty::Str => Ty::Str,
                        Ty::Tuple(ts) => {
                            if ts.is_empty() {
                                return Err("starred item needs a non-empty iterable".to_string());
                            }
                            if !ts.iter().all(|x| x == &ts[0]) {
                                return Err("cannot spread a mixed tuple into a list".to_string());
                            }
                            ts[0].clone()
                        }
                        _ => return Err("starred item needs a list, tuple or set".to_string()),
                    }
                } else {
                    infer_ty(item, env, funcs, classes, modules)?
                };
                if t == Ty::Unit {
                    return Err("list items have no value".to_string());
                }
                elem = Some(match elem {
                    None => t,
                    Some(prev) => match merge_elem(prev, t) {
                        Some(m) => m,
                        None => return Err("list items have different types".to_string()),
                    },
                });
            }
            Ok(Ty::List(Box::new(elem.unwrap_or(Ty::QVal))))
        }
        Expr::Set(items) => {
            if items.is_empty() {
                return Err("empty set literal is not supported yet (add at least one item)".to_string());
            }
            let mut elem: Option<Ty> = None;
            for item in items {
                let t = if let Some(inner) = splat_inner(item) {
                    let it = infer_ty(inner, env, funcs, classes, modules)?;
                    match &it {
                        Ty::Set(e) | Ty::List(e) => (**e).clone(),
                        Ty::Str => Ty::Str,
                        _ => return Err("starred item needs a set or list".to_string()),
                    }
                } else {
                    infer_ty(item, env, funcs, classes, modules)?
                };
                if t == Ty::Unit {
                    return Err("set items have no value".to_string());
                }
                if !matches!(t, Ty::Int | Ty::Str | Ty::Bool) {
                    return Err("sets only support int, string or bool items".to_string());
                }
                elem = Some(match elem {
                    None => t,
                    Some(prev) if prev == t => prev,
                    Some(_) => return Err("set items have different types".to_string()),
                });
            }
            Ok(Ty::Set(Box::new(elem.unwrap_or(Ty::Int))))
        }
        Expr::Tuple(items) => {
            if items.iter().any(|it| splat_inner(it).is_some()) {
                let mut elem: Option<Ty> = None;
                for item in items {
                    let t = if let Some(inner) = splat_inner(item) {
                        let it = infer_ty(inner, env, funcs, classes, modules)?;
                        match &it {
                            Ty::List(e) | Ty::Set(e) => (**e).clone(),
                            Ty::Str => Ty::Str,
                            Ty::Tuple(ts) => {
                                if ts.is_empty() || !ts.iter().all(|x| x == &ts[0]) {
                                    return Err(
                                        "cannot spread a mixed or empty tuple".to_string()
                                    );
                                }
                                ts[0].clone()
                            }
                            _ => {
                                return Err(
                                    "starred item needs a list, tuple or set".to_string()
                                )
                            }
                        }
                    } else {
                        infer_ty(item, env, funcs, classes, modules)?
                    };
                    if t == Ty::Unit {
                        return Err("tuple items have no value".to_string());
                    }
                    elem = Some(match elem {
                        None => t,
                        Some(prev) => match merge_elem(prev, t) {
                            Some(m) => m,
                            None => return Err("tuple items have different types".to_string()),
                        },
                    });
                }
                return Ok(Ty::List(Box::new(elem.unwrap_or(Ty::QVal))));
            }
            let mut ts = Vec::new();
            for it in items {
                let t = infer_ty(it, env, funcs, classes, modules)?;
                if t == Ty::Unit {
                    return Err("tuple items have no value".to_string());
                }
                ts.push(t);
            }
            Ok(Ty::Tuple(ts))
        }
        Expr::Dict(pairs) => {
            if pairs.is_empty() {
                return Ok(Ty::Dict(Box::new(Ty::Str), Box::new(Ty::QVal)));
            }
            let mut kt: Option<Ty> = None;
            let mut vt: Option<Ty> = None;
            for (k, v) in pairs {
                let (k2, v2) = if let Some(inner) = splat_inner(k) {
                    if !matches!(v, Expr::None) {
                        return Err("** in a dict literal needs a dict".to_string());
                    }
                    let dt = infer_ty(inner, env, funcs, classes, modules)?;
                    match dt {
                        Ty::Dict(a, b) | Ty::DefaultDict(a, b) => (*a, *b),
                        _ => return Err("** in a dict literal needs a dict".to_string()),
                    }
                } else {
                    (
                        infer_ty(k, env, funcs, classes, modules)?,
                        infer_ty(v, env, funcs, classes, modules)?,
                    )
                };
                if k2 != Ty::Str && k2 != Ty::Int {
                    return Err("dict keys must be strings or ints in this subset".to_string());
                }
                if v2 == Ty::Unit {
                    return Err("dict value has no value".to_string());
                }
                kt = Some(match kt {
                    None => k2,
                    Some(prev) => match merge_elem(prev, k2) {
                        Some(m) => m,
                        None => return Err("dict keys have different types".to_string()),
                    },
                });
                vt = Some(match vt {
                    None => v2,
                    Some(prev) => match merge_elem(prev, v2) {
                        Some(m) => m,
                        None => Ty::QVal,
                    },
                });
            }
            Ok(Ty::Dict(Box::new(kt.unwrap()), Box::new(vt.unwrap())))
        }
        Expr::ListComp { elem, var, iter, cond } => {
            let is_range = matches!(&**iter, Expr::Call { name, args, kwargs } if name == "range" && kwargs.is_empty());
            let elem_ty = if is_range {
                if let Expr::Call { args, .. } = &**iter {
                    if args.is_empty() || args.len() > 3 {
                        return Err("range() takes 1 to 3 arguments".to_string());
                    }
                    for a in args {
                        if infer_ty(a, env, funcs, classes, modules)? != Ty::Int {
                            return Err("range() bounds must be integers".to_string());
                        }
                    }
                }
                Ty::Int
            } else {
                let ity = infer_ty(iter, env, funcs, classes, modules)?;
                elem_type_of_iter(&ity).ok_or_else(|| {
                    "list comprehension can only iterate over a list, set, string, dict, deque or counter"
                        .to_string()
                })?
            };
            let mut lenv = env.clone();
            bind_comp_vars(&mut lenv, var, &elem_ty)?;
            if let Some(c) = cond {
                let ct = infer_ty(c, &lenv, funcs, classes, modules)?;
                if ct == Ty::Unit {
                    return Err("list comprehension condition has no value".to_string());
                }
            }
            let out = infer_ty(elem, &lenv, funcs, classes, modules)?;
            if out == Ty::Unit {
                return Err("list comprehension element has no value".to_string());
            }
            Ok(Ty::List(Box::new(out)))
        }
        Expr::Index { obj, idx } => {
            let t = infer_ty(obj, env, funcs, classes, modules)?;
            let i = infer_ty(idx, env, funcs, classes, modules)?;
            match t {
                Ty::List(inner) => {
                    if i == Ty::Slice {
                        return Ok(Ty::List(inner));
                    }
                    if i != Ty::Int {
                        return Err("list index must be an integer".to_string());
                    }
                    Ok(*inner)
                }
                Ty::Deque(inner) => {
                    if i != Ty::Int {
                        return Err("deque index must be an integer".to_string());
                    }
                    Ok(*inner)
                }
                Ty::Dict(k, v) => {
                    if i != *k && !(i == Ty::QVal && is_prim_or_qval(&k)) && !types_compatible(&k, &i) {
                        return Err("dict key type mismatch".to_string());
                    }
                    Ok(*v)
                }
                Ty::DefaultDict(k, v) => {
                    if i != *k && !(i == Ty::QVal && is_prim_or_qval(&k)) && !types_compatible(&k, &i) {
                        return Err("defaultdict key type mismatch".to_string());
                    }
                    Ok(*v)
                }
                Ty::Counter(k) => {
                    if i != *k && !(i == Ty::QVal && is_prim_or_qval(&k)) && !types_compatible(&k, &i) {
                        return Err("counter key type mismatch".to_string());
                    }
                    Ok(Ty::Int)
                }
                Ty::Str => {
                    if i == Ty::Slice {
                        return Ok(Ty::Str);
                    }
                    if i != Ty::Int {
                        return Err("string index must be an integer".to_string());
                    }
                    Ok(Ty::Str)
                }
                Ty::Tuple(ts) => {
                    if let Expr::Int(n) = &**idx {
                        let idx2 = if *n < 0 { ts.len() as i64 + *n } else { *n };
                        if idx2 < 0 || idx2 as usize >= ts.len() {
                            return Err("tuple index out of range".to_string());
                        }
                        Ok(ts[idx2 as usize].clone())
                    } else {
                        Err("tuple index must be an integer literal".to_string())
                    }
                }
                Ty::Shim(ref shim) if shim == "QFlaskConfig" => {
                    if i != Ty::Str && i != Ty::QVal { return Err("config keys must be strings".to_string()); }
                    Ok(Ty::QVal)
                }
                Ty::Shim(ref shim) if shim == "QBsTag" => {
                    if i == Ty::Str || i == Ty::QVal {
                        Ok(Ty::Str)
                    } else {
                        Err("bs4 tag index must be an attribute name string".to_string())
                    }
                }
                Ty::Json => match i {
                    Ty::Str | Ty::Int => Ok(Ty::Json),
                    _ => Err("json index must be a string key or int index".to_string()),
                },
                Ty::QVal => {
                    if i == Ty::Int || i == Ty::Str {
                        Ok(Ty::QVal)
                    } else {
                        Err("indexing a dynamic value needs an integer or string index".to_string())
                    }
                }
                Ty::Class(cname) => {
                    let info = classes
                        .get(&cname)
                        .ok_or_else(|| format!("unknown class '{}'", cname))?;
                    if !info.consts.iter().any(|(n, _, _)| n == "_fields") {
                        return Err("indexing a non-container value".to_string());
                    }
                    if i != Ty::Int {
                        return Err("namedtuple index must be an integer".to_string());
                    }
                    let order = info.field_order.clone();
                    if let Expr::Int(n) = &**idx {
                        let idx2 = if *n < 0 { order.len() as i64 + *n } else { *n };
                        if idx2 < 0 || idx2 as usize >= order.len() {
                            return Err("namedtuple index out of range".to_string());
                        }
                        let fname = &order[idx2 as usize];
                        let fty = info
                            .fields
                            .iter()
                            .find(|(n, _)| n == fname)
                            .map(|(_, t)| t.clone())
                            .ok_or_else(|| "namedtuple field missing".to_string())?;
                        Ok(fty)
                    } else {
                        let fts: Vec<Ty> = order
                            .iter()
                            .map(|f| {
                                info.fields
                                    .iter()
                                    .find(|(n, _)| n == f)
                                    .map(|(_, t)| t.clone())
                                    .unwrap_or(Ty::Int)
                            })
                            .collect();
                        if !fts.is_empty() && fts.iter().all(|t| *t == fts[0]) {
                            Ok(fts[0].clone())
                        } else {
                            Err("namedtuple dynamic index needs all fields to share one type".to_string())
                        }
                    }
                }
                _ => Err("indexing a non-container value".to_string()),
            }
        }
        Expr::Slice { obj, start, stop, step } => {
            let t = infer_ty(obj, env, funcs, classes, modules)?;
            for part in [start, stop, step].iter() {
                if let Some(p) = part {
                    let pt = infer_ty(p, env, funcs, classes, modules)?;
                    if pt != Ty::Int {
                        return Err("slice bounds must be integers".to_string());
                    }
                }
            }
            match t {
                Ty::List(_) | Ty::Str => Ok(t),
                _ => Err("slicing is supported for lists and strings only".to_string()),
            }
        }
        Expr::Attr { obj, name } => {
            if let Some(path) = path_name(e) {
                if let Some((module, symbol)) = modules.resolve(&path) {
                    let t = module_attr_ty(&module, &symbol)?;
                    return Ok(t);
                }
            }
            if let Expr::Name(n) = &**obj {
                if let Some(info) = classes.get(n) {
                    if let Some((_, t, _)) = info.consts.iter().find(|(cn, _, _)| cn == name) {
                        return Ok(t.clone());
                    }
                    if info.fields.iter().any(|(f, _)| f == name) {
                        return Err(format!(
                            "'{}.{}' is an instance field; access it on an object",
                            n, name
                        ));
                    }
                    if info.methods.contains_key(name) {
                        return Err(format!("'{}.{}' is a method; call it with ()", n, name));
                    }
                    return Err(format!("class '{}' has no attribute '{}'", n, name));
                }
            }
            let t = infer_ty(obj, env, funcs, classes, modules)?;
            match t {
                Ty::Class(cname) => {
                    let info = classes
                        .get(&cname)
                        .ok_or_else(|| format!("unknown class '{}'", cname))?;
                    if let Some((_, t, _)) = info.consts.iter().find(|(cn, _, _)| cn == name) {
                        return Ok(t.clone());
                    }
                    if let Some(m) = info.methods.get(name) {
                        if m.is_property {
                            return Ok(m.ret.clone());
                        }
                        return Err(format!("'{}' is a method; call it with ()", name));
                    }
                    info.fields
                        .iter()
                        .find(|(n, _)| n == name)
                        .map(|(_, t)| t.clone())
                        .ok_or_else(|| format!("class '{}' has no attribute '{}'", cname, name))
                }
                Ty::Args(info) => {
                    if let Some(sp) = info.specs.iter().find(|sp| sp.name.as_str() == name) {
                        Ok(sp.ty.clone())
                    } else {
                        Err(format!("unknown argument '{}'", name))
                    }
                }
                Ty::Path => match name.as_str() {
                    "name" | "suffix" | "stem" => Ok(Ty::Str),
                    "parent" => Ok(Ty::Path),
                    "parts" => Ok(Ty::List(Box::new(Ty::Str))),
                    _ => Err(format!("Path has no attribute '{}' in this subset", name)),
                },
                Ty::Stat => match name.as_str() {
                    "st_size" => Ok(Ty::Int),
                    _ => Err(format!("stat has no attribute '{}' in this subset", name)),
                },
                Ty::DateTime => match name.as_str() {
                    "year" | "month" | "day" | "hour" | "minute" | "second" => Ok(Ty::Int),
                    _ => Err(format!("datetime has no attribute '{}' in this subset", name)),
                },
                Ty::Date => match name.as_str() {
                    "year" | "month" | "day" => Ok(Ty::Int),
                    _ => Err(format!("date has no attribute '{}' in this subset", name)),
                },
                Ty::TimeDelta => match name.as_str() {
                    "days" | "seconds" => Ok(Ty::Int),
                    _ => Err(format!("timedelta has no attribute '{}' in this subset", name)),
                },
                Ty::ReqResponse => match name.as_str() {
                    "status_code" => Ok(Ty::Int),
                    "text" | "content" => Ok(Ty::Str),
                    "ok" => Ok(Ty::Bool),
                    "headers" => Ok(Ty::Dict(Box::new(Ty::Str), Box::new(Ty::Str))),
                    _ => Err(format!("requests response has no attribute '{}' in this subset", name)),
                },
                Ty::ReqSession => match name.as_str() {
                    "headers" => Ok(Ty::Dict(Box::new(Ty::Str), Box::new(Ty::Str))),
                    _ => Err(format!("requests Session has no attribute '{}' in this subset", name)),
                },
                Ty::Shim(shim) => super::shim_attr_ty(&shim, &name),
                _ => Err(format!("attribute '{}' is not supported on {:?}", name, t)),
            }
        }
        Expr::Call { name, args, kwargs } => call_ty(name, args, kwargs, env, funcs, classes, modules),
        Expr::MethodCall { obj, name, args, kwargs } => {
            if let Expr::Call { name: sname, args: sargs, kwargs: skwargs } = &**obj {
                if sname == "super" && sargs.is_empty() && skwargs.is_empty() {
                    let cname = match env.get("self") {
                        Some(Ty::Class(c)) => c.clone(),
                        _ => return Err("super() is only valid inside a class method".to_string()),
                    };
                    let (_owner, m) = find_super_method(classes, &cname, name)?;
                    no_kwargs(name, kwargs)?;
                    if args.len() != m.params.len() {
                        return Err(format!(
                            "super().{}() expects {} argument(s), got {}",
                            name,
                            m.params.len(),
                            args.len()
                        ));
                    }
                    for (i, a) in args.iter().enumerate() {
                        let at = infer_ty(a, env, funcs, classes, modules)?;
                        if at != m.params[i] {
                            return Err(format!(
                                "argument {} to super().{}() has type {:?}, expected {:?}",
                                i + 1,
                                name,
                                at,
                                m.params[i]
                            ));
                        }
                    }
                    return Ok(m.ret.clone());
                }
            }
            if let Some(path) = path_name(obj) {
                let full = format!("{}.{}", path, name);
                if let Some((module, symbol)) = modules.resolve_call(&full) {
                    if let Some(r) = crate::stdlib2::module_call_ty2(
                        &module, &symbol, args, kwargs, env, funcs, classes, modules,
                    ) {
                        return r;
                    }
                    return module_call_ty(&module, &symbol, args, kwargs, env, funcs, classes, modules);
                }
            }
            if let Expr::Name(n) = &**obj {
                if let Some(info) = classes.get(n) {
                    if let Some(m) = info.methods.get(name) {
                        if m.is_static {
                            no_kwargs(name, kwargs)?;
                            if args.len() != m.params.len() {
                                return Err(format!(
                                    "method '{}.{}' expects {} argument(s), got {}",
                                    n, name, m.params.len(), args.len()
                                ));
                            }
                            for (i, a) in args.iter().enumerate() {
                                let at = infer_ty(a, env, funcs, classes, modules)?;
                                if at != m.params[i] {
                                    return Err(format!(
                                        "argument {} to '{}.{}' has type {:?}, expected {:?}",
                                        i + 1, n, name, at, m.params[i]
                                    ));
                                }
                            }
                            return Ok(m.ret.clone());
                        } else {
                            return Err(format!(
                                "method '{}.{}' needs an instance; call it on an object",
                                n, name
                            ));
                        }
                    }
                }
            }
            let t = infer_ty(obj, env, funcs, classes, modules)?;
            method_call_ty(&t, name, args, kwargs, env, funcs, classes, modules)
        }
    }
}

pub(crate) fn method_call_ty(
    t: &Ty,
    name: &str,
    args: &[Expr],
    kwargs: &[(String, Expr)],
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> Result<Ty, String> {
    let arg = |i: usize| -> Result<Ty, String> {
        let a = args
            .get(i)
            .ok_or_else(|| format!("{}() is missing argument {}", name, i + 1))?;
        infer_ty(a, env, funcs, classes, modules)
    };
    match t {
        Ty::List(inner) => match name {
            "append" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                let a = arg(0)?;
                if !types_compatible(inner, &a) {
                    return Err("append() value type does not match the list".to_string());
                }
                Ok(Ty::Unit)
            }
            "pop" => {
                no_kwargs(name, kwargs)?;
                if args.len() > 1 {
                    return Err("pop() takes at most one argument".to_string());
                }
                if args.len() == 1 && arg(0)? != Ty::Int {
                    return Err("pop() index must be an integer".to_string());
                }
                if args.len() == 1 {
                    Ok((**inner).clone())
                } else {
                    Ok((**inner).clone())
                }
            }
            "remove" | "index" | "count" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                let a = arg(0)?;
                if a != **inner && !(**inner == Ty::QVal && is_prim_or_qval(&a)) {
                    return Err(format!("{}() value type does not match the list", name));
                }
                if name == "remove" {
                    Ok(Ty::Unit)
                } else {
                    Ok(Ty::Int)
                }
            }
            "extend" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                let a = arg(0)?;
                match a {
                    Ty::List(other) => {
                        if *other != **inner {
                            return Err("extend() needs a list of the same element type".to_string());
                        }
                        Ok(Ty::Unit)
                    }
                    Ty::Set(other) => {
                        if *other != **inner {
                            return Err("extend() needs a list of the same element type".to_string());
                        }
                        Ok(Ty::Unit)
                    }
                    _ => Err("extend() needs a list argument".to_string()),
                }
            }
            "insert" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 2)?;
                let a = arg(1)?;
                let ok = a == **inner || (**inner == Ty::QVal && is_prim_or_qval(&a));
                if arg(0)? != Ty::Int || !ok {
                    return Err("insert() takes (index, value)".to_string());
                }
                Ok(Ty::Unit)
            }
            "sort" => {
                if args.len() != 0 {
                    return Err("sort() takes no positional arguments".to_string());
                }
                let mut has_key = false;
                for (k, v) in kwargs {
                    match k.as_str() {
                        "reverse" => {
                            if infer_ty(v, env, funcs, classes, modules)? != Ty::Bool {
                                return Err("sort(reverse=...) needs a bool".to_string());
                            }
                        }
                        "key" => {
                            has_key = true;
                            let kt = key_fn_ty(v, &(**inner), env, funcs, classes, modules)?;
                            if !matches!(kt, Ty::Int | Ty::Float | Ty::Str) {
                                return Err("sort key must return int, float or str".to_string());
                            }
                        }
                        other => return Err(format!("sort() keyword '{}' is not supported", other)),
                    }
                }
                let _ = has_key;
                match &**inner {
                    Ty::Int | Ty::Float | Ty::Str | Ty::Tuple(_) | Ty::List(_) => Ok(Ty::Unit),
                    _ => Err("sort() is only supported for lists of numbers, strings or tuples".to_string()),
                }
            }
            "reverse" | "clear" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Unit)
            }
            "copy" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(t.clone())
            }
            _ => Err(format!("method '{}' is not supported on lists", name)),
        },
        Ty::Str => match name {
            "upper" | "lower" | "strip" | "lstrip" | "rstrip" => {
                no_kwargs(name, kwargs)?;
                if !args.is_empty() {
                    if name.ends_with("strip") && args.len() == 1 {
                        if arg(0)? != Ty::Str {
                            return Err(format!("{}() argument must be a string", name));
                        }
                    } else {
                        return Err(format!("{}() takes no arguments in this subset", name));
                    }
                }
                Ok(Ty::Str)
            }
            "replace" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 2)?;
                if arg(0)? != Ty::Str || arg(1)? != Ty::Str {
                    return Err("replace() arguments must be strings".to_string());
                }
                Ok(Ty::Str)
            }
            "split" => {
                no_kwargs(name, kwargs)?;
                if args.len() > 1 {
                    return Err("split() takes at most one argument".to_string());
                }
                if args.len() == 1 && arg(0)? != Ty::Str {
                    return Err("split() separator must be a string".to_string());
                }
                Ok(Ty::List(Box::new(Ty::Str)))
            }
            "join" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                let a = arg(0)?;
                match a {
                    Ty::List(inner) => {
                        if *inner != Ty::Str {
                            return Err("join() needs a list of strings".to_string());
                        }
                        Ok(Ty::Str)
                    }
                    Ty::Set(inner) => {
                        if *inner != Ty::Str {
                            return Err("join() needs a list of strings".to_string());
                        }
                        Ok(Ty::Str)
                    }
                    _ => Err("join() needs a list of strings".to_string()),
                }
            }
            "startswith" | "endswith" | "count" | "find" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != Ty::Str {
                    return Err(format!("{}() argument must be a string", name));
                }
                if name == "startswith" || name == "endswith" {
                    Ok(Ty::Bool)
                } else {
                    Ok(Ty::Int)
                }
            }
            "isdigit" | "isalpha" | "isalnum" | "isspace" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Bool)
            }
            "title" | "capitalize" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Str)
            }
            "encode" | "decode" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Str)
            }
            "swapcase" | "casefold" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Str)
            }
            "expandtabs" => {
                no_kwargs(name, kwargs)?;
                if args.len() > 1 {
                    return Err("expandtabs() takes at most one argument".to_string());
                }
                if args.len() == 1 && arg(0)? != Ty::Int {
                    return Err("expandtabs() tabsize must be an int".to_string());
                }
                Ok(Ty::Str)
            }
            "isupper" | "islower" | "istitle" | "isnumeric" | "isdecimal" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Bool)
            }
            "removeprefix" | "removesuffix" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != Ty::Str {
                    return Err(format!("{}() argument must be a string", name));
                }
                Ok(Ty::Str)
            }
            "partition" | "rpartition" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != Ty::Str {
                    return Err(format!("{}() argument must be a string", name));
                }
                Ok(Ty::Tuple(vec![Ty::Str, Ty::Str, Ty::Str]))
            }
            "rsplit" => {
                no_kwargs(name, kwargs)?;
                if args.len() > 2 {
                    return Err("rsplit() takes at most two arguments".to_string());
                }
                if !args.is_empty() && arg(0)? != Ty::Str {
                    return Err("rsplit() separator must be a string".to_string());
                }
                if args.len() == 2 && arg(1)? != Ty::Int {
                    return Err("rsplit() maxsplit must be an int".to_string());
                }
                Ok(Ty::List(Box::new(Ty::Str)))
            }
            "splitlines" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::List(Box::new(Ty::Str)))
            }
            "zfill" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != Ty::Int {
                    return Err("zfill() width must be an int".to_string());
                }
                Ok(Ty::Str)
            }
            "center" | "ljust" | "rjust" => {
                no_kwargs(name, kwargs)?;
                if args.is_empty() || args.len() > 2 {
                    return Err(format!("{}() takes 1 or 2 arguments", name));
                }
                if arg(0)? != Ty::Int {
                    return Err(format!("{}() width must be an int", name));
                }
                if args.len() == 2 && arg(1)? != Ty::Str {
                    return Err(format!("{}() fill must be a string", name));
                }
                Ok(Ty::Str)
            }
            "format" => {
                for a in args {
                    if infer_ty(a, env, funcs, classes, modules)? == Ty::Unit {
                        return Err("format() argument has no value".to_string());
                    }
                }
                for (_, v) in kwargs {
                    if infer_ty(v, env, funcs, classes, modules)? == Ty::Unit {
                        return Err("format() argument has no value".to_string());
                    }
                }
                Ok(Ty::Str)
            }
            _ => Err(format!("method '{}' is not supported on strings", name)),
        },
        Ty::Dict(k, v) => match name {
            "keys" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::List(k.clone()))
            }
            "values" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::List(v.clone()))
            }
            "items" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::List(Box::new(Ty::Tuple(vec![(**k).clone(), (**v).clone()]))))
            }
            "get" => {
                no_kwargs(name, kwargs)?;
                if args.is_empty() || args.len() > 2 {
                    return Err("get() takes a key and an optional default value".to_string());
                }
                if arg(0)? != **k {
                    return Err("get() key type mismatch".to_string());
                }
                if args.len() == 1 {
                    if !matches!(**v, Ty::Str | Ty::Int | Ty::Float | Ty::Bool) {
                        return Err("get() with one argument needs a scalar value type; pass a default".to_string());
                    }
                    return Ok((**v).clone());
                }
                if arg(1)? != **v {
                    return Err("get() default value type mismatch".to_string());
                }
                Ok((**v).clone())
            }
            "update" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != *t {
                    return Err("update() needs a dict of the same type".to_string());
                }
                Ok(Ty::Unit)
            }
            "pop" => {
                no_kwargs(name, kwargs)?;
                if args.is_empty() || args.len() > 2 {
                    return Err("pop() takes 1 or 2 arguments".to_string());
                }
                if arg(0)? != **k {
                    return Err("pop() key type mismatch".to_string());
                }
                if args.len() == 2 && arg(1)? != **v {
                    return Err("pop() default type mismatch".to_string());
                }
                Ok((**v).clone())
            }
            "setdefault" => {
                no_kwargs(name, kwargs)?;
                if args.is_empty() || args.len() > 2 {
                    return Err("setdefault() takes 1 or 2 arguments".to_string());
                }
                if arg(0)? != **k {
                    return Err("setdefault() key type mismatch".to_string());
                }
                if args.len() == 2 && arg(1)? != **v {
                    return Err("setdefault() default type mismatch".to_string());
                }
                Ok((**v).clone())
            }
            "clear" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Unit)
            }
            "copy" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(t.clone())
            }
            _ => Err(format!("method '{}' is not supported on dicts", name)),
        },
        Ty::DefaultDict(k, v) => match name {
            "keys" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::List(k.clone()))
            }
            "values" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::List(v.clone()))
            }
            "items" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::List(Box::new(Ty::Tuple(vec![(**k).clone(), (**v).clone()]))))
            }
            "get" => {
                no_kwargs(name, kwargs)?;
                if args.len() != 2 {
                    return Err("get() needs a key and a default value in this subset".to_string());
                }
                if arg(0)? != **k || arg(1)? != **v {
                    return Err("get() type mismatch".to_string());
                }
                Ok((**v).clone())
            }
            "update" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                match arg(0)? {
                    Ty::Dict(k2, v2) | Ty::DefaultDict(k2, v2) if k2 == *k && v2 == *v => Ok(Ty::Unit),
                    _ => Err("update() needs a dict of the same type".to_string()),
                }
            }
            "pop" => {
                no_kwargs(name, kwargs)?;
                if args.is_empty() || args.len() > 2 {
                    return Err("pop() takes 1 or 2 arguments".to_string());
                }
                if arg(0)? != **k {
                    return Err("pop() key type mismatch".to_string());
                }
                if args.len() == 2 && arg(1)? != **v {
                    return Err("pop() default type mismatch".to_string());
                }
                Ok((**v).clone())
            }
            "setdefault" => {
                no_kwargs(name, kwargs)?;
                if args.is_empty() || args.len() > 2 {
                    return Err("setdefault() takes 1 or 2 arguments".to_string());
                }
                if arg(0)? != **k {
                    return Err("setdefault() key type mismatch".to_string());
                }
                if args.len() == 2 && arg(1)? != **v {
                    return Err("setdefault() default type mismatch".to_string());
                }
                Ok((**v).clone())
            }
            "clear" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Unit)
            }
            "copy" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(t.clone())
            }
            _ => Err(format!("method '{}' is not supported on defaultdict", name)),
        },
        Ty::Counter(k) => match name {
            "keys" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::List(k.clone()))
            }
            "values" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::List(Box::new(Ty::Int)))
            }
            "items" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::List(Box::new(Ty::Tuple(vec![(**k).clone(), Ty::Int]))))
            }
            "most_common" => {
                no_kwargs(name, kwargs)?;
                if args.len() > 1 {
                    return Err("most_common() takes at most one argument".to_string());
                }
                if args.len() == 1 && arg(0)? != Ty::Int {
                    return Err("most_common() argument must be an int".to_string());
                }
                Ok(Ty::List(Box::new(Ty::Tuple(vec![(**k).clone(), Ty::Int]))))
            }
            "get" => {
                no_kwargs(name, kwargs)?;
                if args.len() != 2 {
                    return Err("get() needs a key and a default value".to_string());
                }
                if arg(0)? != **k || arg(1)? != Ty::Int {
                    return Err("get() type mismatch".to_string());
                }
                Ok(Ty::Int)
            }
            _ => Err(format!("method '{}' is not supported on Counter", name)),
        },
        Ty::Set(inner) => match name {
            "add" | "remove" | "discard" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != **inner {
                    return Err(format!("{}() value type does not match the set", name));
                }
                Ok(Ty::Unit)
            }
            "clear" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Unit)
            }
            "copy" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(t.clone())
            }
            "union" | "intersection" | "difference" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                match arg(0)? {
                    Ty::Set(other) if *other == **inner => Ok(t.clone()),
                    _ => Err(format!("{}() needs a set of the same type", name)),
                }
            }
            _ => Err(format!("method '{}' is not supported on sets", name)),
        },
        Ty::Deque(inner) => match name {
            "append" | "appendleft" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != **inner {
                    return Err("deque append value type mismatch".to_string());
                }
                Ok(Ty::Unit)
            }
            "pop" | "popleft" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok((**inner).clone())
            }
            "extend" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                match arg(0)? {
                    Ty::List(other) if other.as_ref() == inner.as_ref() => Ok(Ty::Unit),
                    _ => Err("deque extend() needs a list of the same type".to_string()),
                }
            }
            "clear" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Unit)
            }
            "rotate" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != Ty::Int {
                    return Err("rotate() needs an int".to_string());
                }
                Ok(Ty::Unit)
            }
            _ => Err(format!("method '{}' is not supported on deque", name)),
        },
        Ty::Tuple(ts) => match name {
            "count" | "index" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if ts.is_empty() || !ts.iter().all(|x| *x == ts[0]) {
                    return Err("tuple count()/index() needs a tuple with one element type".to_string());
                }
                if arg(0)? != ts[0] {
                    return Err(format!("{}() value type does not match the tuple", name));
                }
                Ok(Ty::Int)
            }
            _ => Err(format!("method '{}' is not supported on tuples", name)),
        },
        Ty::File => match name {
            "read" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Str)
            }
            "readline" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Str)
            }
            "readlines" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::List(Box::new(Ty::Str)))
            }
            "write" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != Ty::Str {
                    return Err("write() needs a string".to_string());
                }
                Ok(Ty::Unit)
            }
            "close" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Unit)
            }
            _ => Err(format!("method '{}' is not supported on files", name)),
        },
        Ty::Class(cname) => {
            let info = classes
                .get(cname)
                .ok_or_else(|| format!("unknown class '{}'", cname))?;
            if name == "_asdict" && info.consts.iter().any(|(n, _, _)| n == "_fields") {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                return Ok(Ty::Dict(Box::new(Ty::Str), Box::new(Ty::QVal)));
            }
            let m = info
                .methods
                .get(name)
                .ok_or_else(|| format!("class '{}' has no method '{}'", cname, name))?;
            if m.is_property {
                return Err(format!("'{}' is a property; use it without ()", name));
            }
            let ctx = format!("method '{}' of class '{}'", name, cname);
            bind_call(
                &ctx,
                &m.def.params,
                &m.params,
                &m.def.defaults,
                m.def.vararg,
                m.def.varkw,
                &m.def.kwonly,
                args,
                kwargs,
                env,
                funcs,
                classes,
                modules,
            )?;
            Ok(m.ret.clone())
        }
        Ty::ArgParser(info) => match name {
            "add_argument" => {
                let _ = parse_arg_spec(args, kwargs)?;
                Ok(Ty::Unit)
            }
            "parse_args" => {
                no_kwargs("parse_args", kwargs)?;
                need_args("parse_args", args, 0)?;
                Ok(Ty::Args(info.clone()))
            }
            _ => Err(format!("method '{}' is not supported on ArgumentParser", name)),
        },
        Ty::Args(info) => {
            if let Some(sp) = info.specs.iter().find(|sp| sp.name.as_str() == name) {
                Ok(sp.ty.clone())
            } else {
                Err(format!("unknown argument '{}'", name))
            }
        }
        Ty::Json => match name {
            "get" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != Ty::Str {
                    return Err("json get() needs a string key".to_string());
                }
                Ok(Ty::Json)
            }
            "keys" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::List(Box::new(Ty::Str)))
            }
            _ => Err(format!("method '{}' is not supported on json values", name)),
        },
        Ty::Hash => match name {
            "hexdigest" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Str)
            }
            _ => Err(format!("method '{}' is not supported on hash objects", name)),
        },
        Ty::Match => match name {
            "group" => {
                no_kwargs(name, kwargs)?;
                if args.len() > 1 {
                    return Err("group() takes at most one argument".to_string());
                }
                if args.len() == 1 && arg(0)? != Ty::Int {
                    return Err("group() index must be an integer".to_string());
                }
                Ok(Ty::Str)
            }
            "start" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Int)
            }
            _ => Err(format!("method '{}' is not supported on regex matches", name)),
        },
        Ty::DateTime => match name {
            "strftime" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != Ty::Str {
                    return Err("strftime() needs a string".to_string());
                }
                Ok(Ty::Str)
            }
            "date" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Date)
            }
            _ => Err(format!("method '{}' is not supported on datetime", name)),
        },
        Ty::Date => match name {
            "strftime" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != Ty::Str {
                    return Err("strftime() needs a format string".to_string());
                }
                Ok(Ty::Str)
            }
            "weekday" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Int)
            }
            "isoformat" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Str)
            }
            "replace" => {
                if !args.is_empty() {
                    return Err("date.replace() uses year=, month=, day= keywords".to_string());
                }
                for (k, v) in kwargs {
                    if !matches!(k.as_str(), "year" | "month" | "day") {
                        return Err(format!("date.replace() keyword '{}' is not supported", k));
                    }
                    if infer_ty(v, env, funcs, classes, modules)? != Ty::Int {
                        return Err("date.replace() values must be integers".to_string());
                    }
                }
                Ok(Ty::Date)
            }
            _ => Err(format!("method '{}' is not supported on date", name)),
        },
        Ty::TimeDelta => match name {
            "total_seconds" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Float)
            }
            _ => Err(format!("method '{}' is not supported on timedelta", name)),
        },
        Ty::Path => match name {
            "read_text" => {
                need_args(name, args, 0)?;
                for (k, _v) in kwargs {
                    if k != "encoding" {
                        return Err(format!("read_text() keyword '{}' is not supported", k));
                    }
                }
                Ok(Ty::Str)
            }
            "write_text" => {
                need_args(name, args, 1)?;
                for (k, _v) in kwargs {
                    if k != "encoding" {
                        return Err(format!("write_text() keyword '{}' is not supported", k));
                    }
                }
                if arg(0)? != Ty::Str {
                    return Err("write_text() needs a string".to_string());
                }
                Ok(Ty::Int)
            }
            "exists" | "is_file" | "is_dir" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Bool)
            }
            "unlink" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Unit)
            }
            "mkdir" => {
                need_args(name, args, 0)?;
                for (k, v) in kwargs {
                    match k.as_str() {
                        "exist_ok" => {
                            if infer_ty(v, env, funcs, classes, modules)? != Ty::Bool {
                                return Err("mkdir(exist_ok=...) needs a bool".to_string());
                            }
                        }
                        "parents" => {
                            if infer_ty(v, env, funcs, classes, modules)? != Ty::Bool {
                                return Err("mkdir(parents=...) needs a bool".to_string());
                            }
                        }
                        other => return Err(format!("mkdir() keyword '{}' is not supported", other)),
                    }
                }
                Ok(Ty::Unit)
            }
            "resolve" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Path)
            }
            "iterdir" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::List(Box::new(Ty::Path)))
            }
            "glob" | "rglob" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != Ty::Str {
                    return Err(format!("{}() pattern must be a string", name));
                }
                Ok(Ty::List(Box::new(Ty::Path)))
            }
            "with_suffix" | "with_name" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != Ty::Str {
                    return Err(format!("{}() needs a string", name));
                }
                Ok(Ty::Path)
            }
            "relative_to" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                let t = arg(0)?;
                if t != Ty::Path && t != Ty::Str {
                    return Err("relative_to() needs a Path or string".to_string());
                }
                Ok(Ty::Path)
            }
            "stat" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Stat)
            }
            _ => Err(format!("method '{}' is not supported on Path", name)),
        },
        Ty::CsvDictWriter => match name {
            "writeheader" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Unit)
            }
            "writerow" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                match arg(0)? {
                    Ty::Dict(k, v) if *k == Ty::Str && *v == Ty::Str => Ok(Ty::Unit),
                    _ => Err("DictWriter.writerow() needs a dict of str to str".to_string()),
                }
            }
            _ => Err(format!("method '{}' is not supported on csv DictWriter", name)),
        },
        Ty::CsvWriter => match name {
            "writerow" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                match arg(0)? {
                    Ty::List(inner) if *inner == Ty::Str => Ok(Ty::Unit),
                    _ => Err("writerow() needs a list of strings".to_string()),
                }
            }
            _ => Err(format!("method '{}' is not supported on csv writer", name)),
        },
        Ty::CsvWriterDelim => match name {
            "writerow" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                match arg(0)? {
                    Ty::List(inner) if *inner == Ty::Str => Ok(Ty::Unit),
                    _ => Err("writerow() needs a list of strings".to_string()),
                }
            }
            _ => Err(format!("method '{}' is not supported on csv writer", name)),
        },
        Ty::CsvDictWriterDelim => match name {
            "writeheader" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Unit)
            }
            "writerow" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                match arg(0)? {
                    Ty::Dict(k, v) if *k == Ty::Str && *v == Ty::Str => Ok(Ty::Unit),
                    _ => Err("DictWriter.writerow() needs a dict of str to str".to_string()),
                }
            }
            _ => Err(format!("method '{}' is not supported on csv DictWriter", name)),
        },
        Ty::StringIO => match name {
            "write" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != Ty::Str {
                    return Err("StringIO.write() needs a string".to_string());
                }
                Ok(Ty::Int)
            }
            "getvalue" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Str)
            }
            _ => Err(format!("method '{}' is not supported on StringIO", name)),
        },
        Ty::ReqResponse => match name {
            "json" => { no_kwargs(name, kwargs)?; need_args(name, args, 0)?; Ok(Ty::Json) }
            "raise_for_status" => { no_kwargs(name, kwargs)?; need_args(name, args, 0)?; Ok(Ty::Unit) }
            _ => Err(format!("method '{}' is not supported on a requests response", name)),
        },
        Ty::ReqSession => match name {
            "get" | "post" | "put" | "delete" | "request" => super::stdlib::req_call_ty(name, args, kwargs, env, funcs, classes, modules),
            _ => Err(format!("method '{}' is not supported on requests Session", name)),
        },
        Ty::Shim(shim) => super::stdlib::shim_method_ty(shim, name, args, kwargs, env, funcs, classes, modules),
        Ty::RichConsole => match name {
            "print" => Ok(Ty::Unit),
            "rule" => {
                if args.len() > 1 { return Err("Console.rule() takes at most one argument".to_string()); }
                if args.len() == 1 && arg(0)? != Ty::Str { return Err("Console.rule() title must be a string".to_string()); }
                Ok(Ty::Unit)
            }
            _ => Err(format!("method '{}' is not supported on rich Console", name)),
        },
        Ty::RichTable => match name {
            "add_column" => {
                if args.is_empty() { return Err("Table.add_column() needs at least one header".to_string()); }
                for i in 0..args.len() { if arg(i)? != Ty::Str { return Err("Table.add_column() takes string headers".to_string()); } }
                Ok(Ty::Unit)
            }
            "add_row" => Ok(Ty::Unit),
            _ => Err(format!("method '{}' is not supported on rich Table", name)),
        },
        other => Err(format!("method '{}' is not supported on {:?}", name, other)),
    }
}

fn bind_comp_vars(lenv: &mut HashMap<String, Ty>, vars_s: &str, et: &Ty) -> Result<(), String> {
    let vars: Vec<&str> = vars_s
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if vars.is_empty() {
        return Err("comprehension needs a loop variable".to_string());
    }
    if vars.len() == 1 {
        lenv.insert(vars[0].to_string(), et.clone());
        return Ok(());
    }
    match et {
        Ty::Tuple(ts) if ts.len() == vars.len() => {
            for (v, t) in vars.iter().zip(ts.iter()) {
                lenv.insert((*v).to_string(), t.clone());
            }
            Ok(())
        }
        Ty::Tuple(ts) => Err(format!(
            "comprehension unpacks {} names from a {}-tuple",
            vars.len(),
            ts.len()
        )),
        _ => Err("comprehension tuple unpacking needs a tuple element".to_string()),
    }
}

pub(crate) fn call_ty(
    name: &str,
    args: &[Expr],
    kwargs: &[(String, Expr)],
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> Result<Ty, String> {
    if name == "__qantara_args_splat" || name == "__qantara_dict_splat" {
        if kwargs.is_empty() && args.len() == 1 {
            return infer_ty(&args[0], env, funcs, classes, modules);
        }
        return Err("splat form is invalid".to_string());
    }
    if name == "__qantara_bigint_literal" {
        return Err("integer literal does not fit in i64; big integers are not supported yet".to_string());
    }
    if name == "__qantara_yield_expr" {
        return Err("yield expression inside a value is not supported".to_string());
    }
    if name == "__qantara_del"
        || name == "__qantara_raise_any"
        || name == "__qantara_slice_assign"
    {
        return Ok(Ty::Unit);
    }
    if name == "__qantara_shl" || name == "__qantara_shr" {
        if !kwargs.is_empty() || args.len() != 2 {
            return Err("shift expression form is invalid".to_string());
        }
        let a = infer_ty(&args[0], env, funcs, classes, modules)?;
        let b = infer_ty(&args[1], env, funcs, classes, modules)?;
        if !matches!(a, Ty::Int | Ty::Bool) || !matches!(b, Ty::Int | Ty::Bool) {
            return Err("shift operators need integers".to_string());
        }
        return Ok(Ty::Int);
    }
    if name == "__qantara_ifexp" {
        if !kwargs.is_empty() || args.len() != 3 {
            return Err("conditional expression form is invalid".to_string());
        }
        let ct = infer_ty(&args[0], env, funcs, classes, modules)?;
        if ct == Ty::Unit {
            return Err("conditional expression condition has no value".to_string());
        }
        let a = infer_ty(&args[1], env, funcs, classes, modules)?;
        let b = infer_ty(&args[2], env, funcs, classes, modules)?;
        if a == Ty::Unit || b == Ty::Unit {
            return Err("conditional expression branch has no value".to_string());
        }
        if a == b {
            return Ok(a);
        }
        if a == Ty::QVal || b == Ty::QVal {
            return Ok(Ty::QVal);
        }
        return Err(format!(
            "conditional expression branches have different types: {:?} and {:?}",
            a, b
        ));
    }
    if name == "__qantara_shim" && kwargs.is_empty() && args.len() == 1 {
        if let Expr::Str(s) = &args[0] {
            return Ok(Ty::Shim(s.clone()));
        }
        return Err("__qantara_shim needs a type name".to_string());
    }
    if name == "__qantara_kwget" && kwargs.is_empty() && args.len() == 2 {
        let dt = infer_ty(&args[0], env, funcs, classes, modules)?;
        return match dt {
            Ty::Dict(_, v) | Ty::DefaultDict(_, v) => Ok(*v),
            _ => Err("keyword unpack needs a dict".to_string()),
        };
    }
    if matches!(
        name,
        "__qantara_listcomp_chain" | "__qantara_dictcomp_chain" | "__qantara_setcomp_chain"
    ) {
        if !kwargs.is_empty() {
            return Err("comprehension form is invalid".to_string());
        }
        let is_dict = name == "__qantara_dictcomp_chain";
        let is_list = name == "__qantara_listcomp_chain";
        let prefix = if is_dict { 2 } else { 1 };
        if args.len() <= prefix || (args.len() - prefix) % 3 != 0 {
            return Err("comprehension form is invalid".to_string());
        }
        let mut lenv = env.clone();
        let mut i = prefix;
        while i < args.len() {
            let vars_s = match &args[i] {
                Expr::Str(s) => s.clone(),
                _ => return Err("comprehension variables form is invalid".to_string()),
            };
            let iter_e = &args[i + 1];
            let cond_e = &args[i + 2];
            let ity = infer_ty(iter_e, &lenv, funcs, classes, modules)?;
            let et = elem_type_of_iter(&ity)
                .ok_or_else(|| "comprehension needs an iterable".to_string())?;
            bind_comp_vars(&mut lenv, &vars_s, &et)?;
            let ct = infer_ty(cond_e, &lenv, funcs, classes, modules)?;
            if ct == Ty::Unit {
                return Err("comprehension condition has no value".to_string());
            }
            i += 3;
        }
        if is_dict {
            let kt = infer_ty(&args[0], &lenv, funcs, classes, modules)?;
            let vt = infer_ty(&args[1], &lenv, funcs, classes, modules)?;
            if kt == Ty::Unit || vt == Ty::Unit {
                return Err("comprehension expression has no value".to_string());
            }
            return Ok(Ty::Dict(Box::new(kt), Box::new(vt)));
        }
        let out = infer_ty(&args[0], &lenv, funcs, classes, modules)?;
        if out == Ty::Unit {
            return Err("comprehension expression has no value".to_string());
        }
        if is_list {
            return Ok(Ty::List(Box::new(out)));
        }
        return Ok(Ty::Set(Box::new(out)));
    }
    if name == "__qantara_dictcomp" || name == "__qantara_setcomp" {
        if !kwargs.is_empty() {
            return Err("comprehension form is invalid".to_string());
        }
        let is_dict = name == "__qantara_dictcomp";
        let need = if is_dict { 5 } else { 4 };
        if args.len() != need {
            return Err("comprehension form is invalid".to_string());
        }
        let vars_s = match &args[3] {
            Expr::Str(s) if is_dict => s.clone(),
            _ => String::new(),
        };
        let (vars_s, iter_e, cond_e, elem_a, elem_b) = if is_dict {
            (
                vars_s,
                &args[2],
                &args[4],
                Some(&args[0]),
                Some(&args[1]),
            )
        } else {
            let vs = match &args[2] {
                Expr::Str(s) => s.clone(),
                _ => return Err("comprehension variables form is invalid".to_string()),
            };
            (vs, &args[1], &args[3], Some(&args[0]), None)
        };
        let ity = infer_ty(iter_e, env, funcs, classes, modules)?;
        let et = elem_type_of_iter(&ity)
            .ok_or_else(|| "comprehension needs an iterable".to_string())?;
        let mut lenv = env.clone();
        bind_comp_vars(&mut lenv, &vars_s, &et)?;
        let ct = infer_ty(cond_e, &lenv, funcs, classes, modules)?;
        if ct == Ty::Unit {
            return Err("comprehension condition has no value".to_string());
        }
        if is_dict {
            let kt = infer_ty(elem_a.unwrap(), &lenv, funcs, classes, modules)?;
            let vt = infer_ty(elem_b.unwrap(), &lenv, funcs, classes, modules)?;
            if kt == Ty::Unit || vt == Ty::Unit {
                return Err("comprehension expression has no value".to_string());
            }
            return Ok(Ty::Dict(Box::new(kt), Box::new(vt)));
        }
        if let Some(inner) = splat_inner(elem_a.unwrap()) {
            let it = infer_ty(inner, &lenv, funcs, classes, modules)?;
            match it {
                Ty::Set(e) | Ty::List(e) => return Ok(Ty::Set(e)),
                Ty::Str => return Ok(Ty::Set(Box::new(Ty::Str))),
                _ => return Err("starred comprehension item needs a set or list".to_string()),
            }
        }
        let out = infer_ty(elem_a.unwrap(), &lenv, funcs, classes, modules)?;
        if out == Ty::Unit {
            return Err("comprehension expression has no value".to_string());
        }
        return Ok(Ty::Set(Box::new(out)));
    }
    if let Some(Ty::Partial(fname, bound)) = env.get(name) {
        let fname = fname.clone();
        let bound = *bound;
        let sig = funcs
            .get(&fname)
            .ok_or_else(|| format!("unknown function '{}'", fname))?;
        if args.len() + bound != sig.params.len() {
            return Err(format!(
                "partial '{}' expects {} argument(s), got {}",
                name,
                sig.params.len() - bound,
                args.len()
            ));
        }
        for (i, a) in args.iter().enumerate() {
            let t = infer_ty(a, env, funcs, classes, modules)?;
            if t != sig.params[bound + i] {
                return Err(format!(
                    "argument {} to partial '{}' has type {:?}, expected {:?}",
                    i + 1,
                    name,
                    t,
                    sig.params[bound + i]
                ));
            }
        }
        return Ok(sig.ret.clone());
    }
    if let Some((module, symbol)) = modules.symbols.get(name) {
        let (m, s) = (module.clone(), symbol.clone());
        if let Some(r) = crate::stdlib2::module_call_ty2(&m, &s, args, kwargs, env, funcs, classes, modules) {
            return r;
        }
        return module_call_ty(&m, &s, args, kwargs, env, funcs, classes, modules);
    }
    if let Some(info) = classes.get(name) {
        let ctx = format!("class '{}'", name);
        bind_call(
            &ctx,
            &info.init_params,
            &info.init_args,
            &info.init_defaults,
            info.init_vararg,
            info.init_varkw,
            &info.init_kwonly,
            args,
            kwargs,
            env,
            funcs,
            classes,
            modules,
        )?;
        return Ok(Ty::Class(name.to_string()));
    }
    match name {
        "print" => {
            for a in args {
                let t = infer_ty(a, env, funcs, classes, modules)?;
                if t == Ty::Unit {
                    return Err("print() argument has no value".to_string());
                }
            }
            for (k, v) in kwargs {
                match k.as_str() {
                    "end" | "sep" => {
                        if infer_ty(v, env, funcs, classes, modules)? != Ty::Str {
                            return Err(format!("print({}=...) needs a string", k));
                        }
                    }
                    other => return Err(format!("print() keyword '{}' is not supported", other)),
                }
            }
            Ok(Ty::Unit)
        }
        "len" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 1)?;
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            match t {
                Ty::List(_)
                | Ty::Str
                | Ty::Dict(_, _)
                | Ty::DefaultDict(_, _)
                | Ty::Counter(_)
                | Ty::Set(_)
                | Ty::Tuple(_)
                | Ty::Deque(_)
                | Ty::Json
                | Ty::QVal => Ok(Ty::Int),
                _ => Err("len() needs a list, string, dict, set, tuple or json value".to_string()),
            }
        }
        "str" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 1)?;
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            if t == Ty::Unit {
                return Err("str() argument has no value".to_string());
            }
            if t == Ty::File {
                return Err("str() is not supported for files".to_string());
            }
            Ok(Ty::Str)
        }
        "int" => {
            no_kwargs(name, kwargs)?;
            if args.is_empty() || args.len() > 2 {
                return Err("int() takes 1 or 2 arguments".to_string());
            }
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            if args.len() == 2 {
                if t != Ty::Str {
                    return Err("int(x, base) needs a string as the first argument".to_string());
                }
                if infer_ty(&args[1], env, funcs, classes, modules)? != Ty::Int {
                    return Err("int() base must be an int".to_string());
                }
                return Ok(Ty::Int);
            }
            match t {
                Ty::Int | Ty::Float | Ty::Bool | Ty::Str | Ty::Json | Ty::QVal => Ok(Ty::Int),
                _ => Err("int() supports int, float, bool, str or json values".to_string()),
            }
        }
        "bin" | "oct" | "hex" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 1)?;
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            if t != Ty::Int && t != Ty::Bool {
                return Err(format!("{}() needs an int", name));
            }
            Ok(Ty::Str)
        }
        "divmod" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 2)?;
            let a = infer_ty(&args[0], env, funcs, classes, modules)?;
            let b = infer_ty(&args[1], env, funcs, classes, modules)?;
            if !a.numeric() || !b.numeric() {
                return Err("divmod() needs two numbers".to_string());
            }
            if a == Ty::Float || b == Ty::Float {
                Ok(Ty::Tuple(vec![Ty::Float, Ty::Float]))
            } else {
                Ok(Ty::Tuple(vec![Ty::Int, Ty::Int]))
            }
        }
        "pow" => {
            no_kwargs(name, kwargs)?;
            if args.len() < 2 || args.len() > 3 {
                return Err("pow() takes 2 or 3 arguments".to_string());
            }
            let a = infer_ty(&args[0], env, funcs, classes, modules)?;
            let b = infer_ty(&args[1], env, funcs, classes, modules)?;
            if !a.numeric() || !b.numeric() {
                return Err("pow() needs numbers".to_string());
            }
            if args.len() == 3 {
                if a != Ty::Int
                    || b != Ty::Int
                    || infer_ty(&args[2], env, funcs, classes, modules)? != Ty::Int
                {
                    return Err("pow(a, b, mod) needs three integers".to_string());
                }
                Ok(Ty::Int)
            } else if a == Ty::Float || b == Ty::Float || is_negative_int_literal(&args[1]) {
                Ok(Ty::Float)
            } else {
                Ok(Ty::Int)
            }
        }
        "reversed" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 1)?;
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            let elem = elem_type_of_iter(&t)
                .ok_or_else(|| "reversed() needs an iterable".to_string())?;
            Ok(Ty::List(Box::new(elem)))
        }
        "slice" => {
            no_kwargs(name, kwargs)?;
            if args.is_empty() || args.len() > 3 {
                return Err("slice() takes 1 to 3 arguments".to_string());
            }
            for a in args {
                if infer_ty(a, env, funcs, classes, modules)? != Ty::Int {
                    return Err("slice() arguments must be ints".to_string());
                }
            }
            Ok(Ty::Slice)
        }
        "dict" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 1)?;
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            match &t {
                Ty::List(inner) => match &**inner {
                    Ty::Tuple(ts) if ts.len() == 2 => {
                        if ts[0] != Ty::Str && ts[0] != Ty::Int {
                            return Err("dict() keys must be strings or ints".to_string());
                        }
                        Ok(Ty::Dict(Box::new(ts[0].clone()), Box::new(ts[1].clone())))
                    }
                    _ => Err("dict() needs a list of (key, value) pairs".to_string()),
                },
                _ => Err("dict() needs a list of (key, value) pairs".to_string()),
            }
        }
        "float" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 1)?;
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            match t {
                Ty::Int | Ty::Float | Ty::Bool | Ty::Str | Ty::Json | Ty::QVal => Ok(Ty::Float),
                _ => Err("float() supports int, float, bool, str or json values".to_string()),
            }
        }
        "bool" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 1)?;
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            if t == Ty::Unit {
                return Err("bool() argument has no value".to_string());
            }
            Ok(Ty::Bool)
        }
        "abs" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 1)?;
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            if t.numeric() {
                Ok(t)
            } else {
                Err("abs() needs a number".to_string())
            }
        }
        "sum" => {
            no_kwargs(name, kwargs)?;
            if args.is_empty() || args.len() > 2 {
                return Err("sum() takes 1 or 2 arguments".to_string());
            }
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            match t {
                Ty::List(inner) | Ty::Set(inner) => {
                    if inner.numeric() {
                        if args.len() == 2 {
                            let st = infer_ty(&args[1], env, funcs, classes, modules)?;
                            if st != *inner {
                                return Err("sum() start must match the element type".to_string());
                            }
                        }
                        Ok(*inner)
                    } else {
                        Err("sum() needs a list of numbers".to_string())
                    }
                }
                _ => Err("sum() needs a list of numbers".to_string()),
            }
        }
        "min" | "max" => {
            let mut has_key = false;
            for (k, v) in kwargs {
                if k == "key" {
                    if has_key {
                        return Err("duplicate key=".to_string());
                    }
                    has_key = true;
                    if args.len() != 1 {
                        return Err(format!("{}() with key= needs one iterable", name));
                    }
                    let t = infer_ty(&args[0], env, funcs, classes, modules)?;
                    let elem = match t {
                        Ty::List(inner) | Ty::Set(inner) | Ty::Deque(inner) => *inner,
                        Ty::Dict(k, _) | Ty::DefaultDict(k, _) | Ty::Counter(k) => *k,
                        _ => return Err(format!("{}() needs a non-empty list", name)),
                    };
                    let kt = key_fn_ty(v, &elem, env, funcs, classes, modules)?;
                    if !matches!(kt, Ty::Int | Ty::Float | Ty::Str) {
                        return Err(format!("{} key must return int, float or str", name));
                    }
                } else {
                    return Err(format!("{}() keyword '{}' is not supported", name, k));
                }
            }
            if args.is_empty() {
                return Err(format!("{}() needs at least one argument", name));
            }
            if args.len() == 1 {
                let t = infer_ty(&args[0], env, funcs, classes, modules)?;
                match t {
                    Ty::List(inner) | Ty::Set(inner) | Ty::Deque(inner) => Ok(*inner),
                    Ty::Dict(k, _) | Ty::DefaultDict(k, _) | Ty::Counter(k) => Ok(*k),
                    _ => Err(format!("{}() needs a non-empty list", name)),
                }
            } else {
                let first = infer_ty(&args[0], env, funcs, classes, modules)?;
                for a in &args[1..] {
                    let t = infer_ty(a, env, funcs, classes, modules)?;
                    if t != first {
                        return Err(format!("{}() arguments must have the same type", name));
                    }
                }
                Ok(first)
            }
        }
        "sorted" => {
            if args.len() != 1 {
                return Err("sorted() takes exactly one positional argument".to_string());
            }
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            let elem = elem_type_of_iter(&t)
                .ok_or_else(|| "sorted() needs a list, set, tuple, dict or string".to_string())?;
            for (k, v) in kwargs {
                match k.as_str() {
                    "reverse" => {
                        if infer_ty(v, env, funcs, classes, modules)? != Ty::Bool {
                            return Err("sorted(reverse=...) needs a bool".to_string());
                        }
                    }
                    "key" => {
                        let kt = key_fn_ty(v, &elem, env, funcs, classes, modules)?;
                        if !matches!(kt, Ty::Int | Ty::Float | Ty::Str) {
                            return Err("sorted key must return int, float or str".to_string());
                        }
                    }
                    other => return Err(format!("sorted() keyword '{}' is not supported", other)),
                }
            }
            if !matches!(elem, Ty::Int | Ty::Float | Ty::Str | Ty::Tuple(_)) {
                return Err("sorted() is only supported for numbers, strings and tuples".to_string());
            }
            Ok(Ty::List(Box::new(elem)))
        }
        "enumerate" => {
            if args.is_empty() || args.len() > 2 {
                return Err("enumerate() takes 1 or 2 arguments".to_string());
            }
            if args.len() == 2 && infer_ty(&args[1], env, funcs, classes, modules)? != Ty::Int {
                return Err("enumerate(start=...) needs an int".to_string());
            }
            for (k, v) in kwargs {
                if k == "start" {
                    if infer_ty(v, env, funcs, classes, modules)? != Ty::Int {
                        return Err("enumerate(start=...) needs an int".to_string());
                    }
                } else {
                    return Err(format!("enumerate() keyword '{}' is not supported", k));
                }
            }
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            let elem = elem_type_of_iter(&t)
                .ok_or_else(|| "enumerate() needs a list, set, tuple or string".to_string())?;
            Ok(Ty::List(Box::new(Ty::Tuple(vec![Ty::Int, elem]))))
        }
        "zip" => {
            no_kwargs(name, kwargs)?;
            if args.len() < 2 || args.len() > 3 {
                return Err("zip() supports two or three iterables".to_string());
            }
            let mut elems: Vec<Ty> = Vec::new();
            for a in args {
                let t = infer_ty(a, env, funcs, classes, modules)?;
                elems.push(elem_type_of_iter(&t).ok_or_else(|| "zip() needs iterables".to_string())?);
            }
            Ok(Ty::List(Box::new(Ty::Tuple(elems))))
        }
        "any" | "all" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 1)?;
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            if elem_type_of_iter(&t).is_none() {
                return Err(format!("{}() needs an iterable", name));
            }
            Ok(Ty::Bool)
        }
        "round" => {
            no_kwargs(name, kwargs)?;
            if args.is_empty() || args.len() > 2 {
                return Err("round() takes 1 or 2 arguments".to_string());
            }
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            if !t.numeric() {
                return Err("round() needs a number".to_string());
            }
            if args.len() == 2 && infer_ty(&args[1], env, funcs, classes, modules)? != Ty::Int {
                return Err("round() digits must be an integer".to_string());
            }
            if args.len() == 2 && t == Ty::Float {
                Ok(Ty::Float)
            } else if args.len() == 2 {
                Ok(Ty::Int)
            } else {
                Ok(Ty::Int)
            }
        }
        "isinstance" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 2)?;
            if let Expr::Name(tn) = &args[1] {
                if !matches!(tn.as_str(), "int" | "str" | "float" | "bool" | "list" | "dict") {
                    return Err("isinstance() type must be int, str, float, bool, list or dict".to_string());
                }
            } else {
                return Err("isinstance() type must be a simple name".to_string());
            }
            infer_ty(&args[0], env, funcs, classes, modules)?;
            Ok(Ty::Bool)
        }
        "chr" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 1)?;
            if infer_ty(&args[0], env, funcs, classes, modules)? != Ty::Int {
                return Err("chr() needs an integer".to_string());
            }
            Ok(Ty::Str)
        }
        "ord" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 1)?;
            if infer_ty(&args[0], env, funcs, classes, modules)? != Ty::Str {
                return Err("ord() needs a single-character string".to_string());
            }
            Ok(Ty::Int)
        }
        "repr" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 1)?;
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            if t == Ty::Unit {
                return Err("repr() argument has no value".to_string());
            }
            Ok(Ty::Str)
        }
        "list" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 1)?;
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            match t {
                Ty::List(_) => Ok(t),
                Ty::Str => Ok(Ty::List(Box::new(Ty::Str))),
                Ty::Set(inner) | Ty::Deque(inner) => Ok(Ty::List(inner)),
                Ty::Tuple(ts) => {
                    if ts.is_empty() {
                        Err("list() of an empty tuple has no element type".to_string())
                    } else if ts.iter().all(|x| *x == ts[0]) {
                        Ok(Ty::List(Box::new(ts[0].clone())))
                    } else {
                        Err("list() of a mixed tuple is not supported".to_string())
                    }
                }
                _ => Err("list() needs a list, set, tuple, deque or string".to_string()),
            }
        }
        "set" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 1)?;
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            let elem = elem_type_of_iter(&t)
                .ok_or_else(|| "set() needs a list, set or string".to_string())?;
            if !matches!(elem, Ty::Int | Ty::Str | Ty::Bool) {
                return Err("sets only support int, string or bool items".to_string());
            }
            Ok(Ty::Set(Box::new(elem)))
        }
        "map" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 2)?;
            let iter_ty = infer_ty(&args[1], env, funcs, classes, modules)?;
            let elem = elem_type_of_iter(&iter_ty)
                .ok_or_else(|| "map() needs an iterable".to_string())?;
            match &args[0] {
                Expr::Lambda { params, body } => {
                    let out = infer_lambda_body(
                        params,
                        body,
                        &[elem],
                        env,
                        funcs,
                        classes,
                        modules,
                    )?;
                    if out == Ty::Unit {
                        return Err("map() lambda has no value".to_string());
                    }
                    Ok(Ty::List(Box::new(out)))
                }
                Expr::Name(fname) => {
                    if let Some(sig) = funcs.get(fname) {
                        if sig.params.len() != 1 || sig.params[0] != elem {
                            return Err(format!(
                                "map() function '{}' must take one {:?}",
                                fname, elem
                            ));
                        }
                        if sig.ret == Ty::Unit {
                            return Err(format!("map() function '{}' returns nothing", fname));
                        }
                        return Ok(Ty::List(Box::new(sig.ret.clone())));
                    }
                    match fname.as_str() {
                        "len" => match elem {
                            Ty::Str | Ty::List(_) | Ty::Set(_) | Ty::Dict(_, _) | Ty::Tuple(_) => {
                                Ok(Ty::List(Box::new(Ty::Int)))
                            }
                            _ => Err("map(len, ...) needs strings or lists".to_string()),
                        },
                        "abs" => {
                            if elem.numeric() {
                                Ok(Ty::List(Box::new(elem)))
                            } else {
                                Err("map(abs, ...) needs numbers".to_string())
                            }
                        }
                        "str" => Ok(Ty::List(Box::new(Ty::Str))),
                        "int" => Ok(Ty::List(Box::new(Ty::Int))),
                        "float" => Ok(Ty::List(Box::new(Ty::Float))),
                        _ => Err(format!("map(): unknown function '{}'", fname)),
                    }
                }
                _ => Err("map() supports a lambda or a named function".to_string()),
            }
        }
        "filter" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 2)?;
            let iter_ty = infer_ty(&args[1], env, funcs, classes, modules)?;
            let elem = elem_type_of_iter(&iter_ty)
                .ok_or_else(|| "filter() needs an iterable".to_string())?;
            match &args[0] {
                Expr::Lambda { params, body } => {
                    let out = infer_lambda_body(
                        params,
                        body,
                        &[elem.clone()],
                        env,
                        funcs,
                        classes,
                        modules,
                    )?;
                    if out == Ty::Unit {
                        return Err("filter() lambda has no value".to_string());
                    }
                    Ok(Ty::List(Box::new(elem)))
                }
                Expr::Name(fname) => {
                    if let Some(sig) = funcs.get(fname) {
                        if sig.params.len() != 1 || sig.params[0] != elem {
                            return Err(format!(
                                "filter() function '{}' must take one {:?}",
                                fname, elem
                            ));
                        }
                        if sig.ret != Ty::Bool {
                            return Err(format!("filter() function '{}' must return bool", fname));
                        }
                        return Ok(Ty::List(Box::new(elem)));
                    }
                    Err(format!("filter(): unknown function '{}'", fname))
                }
                _ => Err("filter() supports a lambda or a named function".to_string()),
            }
        }
        "input" => Err(
            "input() is not supported: qantara translates non-interactive programs".to_string(),
        ),
        "open" => Err("open() is only supported directly in 'with open(...) as name:'".to_string()),
        "range" => {
            no_kwargs(name, kwargs)?;
            if args.is_empty() || args.len() > 3 {
                return Err("range() takes 1 to 3 integer arguments".to_string());
            }
            for a in args {
                if infer_ty(a, env, funcs, classes, modules)? != Ty::Int {
                    return Err("range() arguments must be integers".to_string());
                }
            }
            Ok(Ty::List(Box::new(Ty::Int)))
        }
        "type" => Err("type() is not supported".to_string()),
        _ => match funcs.get(name) {
            Some(sig) => {
                let ctx = format!("function '{}'", name);
                bind_call(
                    &ctx,
                    &sig.param_names,
                    &sig.params,
                    &sig.defaults,
                    sig.vararg,
                    sig.varkw,
                    &sig.kwonly,
                    args,
                    kwargs,
                    env,
                    funcs,
                    classes,
                    modules,
                )?;
                Ok(sig.ret.clone())
            }
            None => Err(format!("unknown function '{}'", name)),
        },
    }
}



fn check_format_spec(sp: &str, t: &Ty) -> Result<(), String> {
    if sp.is_empty() {
        return Ok(());
    }
    let chars: Vec<char> = sp.chars().collect();
    let mut i = 0usize;
    if chars.len() >= 2 && matches!(chars[1], '<' | '>' | '^') {
        i = 2;
    } else if matches!(chars[0], '<' | '>' | '^') {
        i = 1;
    }
    if i < chars.len() && matches!(chars[i], '+' | '-' | ' ') {
        i += 1;
    }
    if i < chars.len() && chars[i] == '0' {
        i += 1;
    }
    while i < chars.len() && chars[i].is_ascii_digit() {
        i += 1;
    }
    if i < chars.len() && chars[i] == ',' {
        i += 1;
        if i == chars.len() {
            return Err(format!("unsupported format spec ':{}'", sp));
        }
    }
    let mut has_prec = false;
    if i < chars.len() && chars[i] == '.' {
        i += 1;
        let pstart = i;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        if i == pstart {
            return Err(format!("unsupported format spec ':{}'", sp));
        }
        has_prec = true;
    }
    let ty = if i < chars.len() { Some(chars[i]) } else { None };
    if i < chars.len() {
        i += 1;
    }
    if i != chars.len() {
        return Err(format!("unsupported format spec ':{}'", sp));
    }
    if let Some(c) = ty {
        match c {
            'd' | 'x' | 'X' | 'o' | 'b' => {
                if *t != Ty::Int && *t != Ty::Bool {
                    return Err(format!("format spec ':{}' needs an int", sp));
                }
            }
            'f' => {
                if !t.numeric() && *t != Ty::Bool {
                    return Err(format!("format spec ':{}' needs a number", sp));
                }
            }
            's' => {
                if *t != Ty::Str {
                    return Err(format!("format spec ':{}' needs a string", sp));
                }
            }
            _ => return Err(format!("unsupported format spec ':{}'", sp)),
        }
    } else if has_prec && !t.numeric() && *t != Ty::Bool {
        return Err(format!("format spec ':{}' precision needs a number", sp));
    }
    Ok(())
}
