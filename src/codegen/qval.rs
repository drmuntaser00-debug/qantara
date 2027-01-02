use std::collections::{HashMap, HashSet};

use crate::ast::{Expr, Stmt};
use crate::types::{infer_ty, ClassInfo, FuncSig, ModuleEnv, Ty};

use super::*;

fn is_prim(t: &Ty) -> bool {
    matches!(t, Ty::Int | Ty::Float | Ty::Str | Ty::Bool)
}

fn note_assign(
    name: &str,
    value_ty: Option<&Ty>,
    pset: &HashSet<String>,
    env2: &mut HashMap<String, Ty>,
    assigned: &mut HashMap<String, Ty>,
    qval: &mut HashSet<String>,
) {
    if pset.contains(name) {
        return;
    }
    let ty = match value_ty {
        Some(t) => t.clone(),
        None => return,
    };
    if qval.contains(name) {
        env2.insert(name.to_string(), Ty::QVal);
        return;
    }
    if ty == Ty::QVal {
        qval.insert(name.to_string());
        assigned.insert(name.to_string(), Ty::QVal);
        env2.insert(name.to_string(), Ty::QVal);
        return;
    }
    if !is_prim(&ty) {
        if !assigned.contains_key(name) {
            assigned.insert(name.to_string(), ty.clone());
            env2.insert(name.to_string(), ty);
        }
        return;
    }
    if let Some(prev) = assigned.get(name).cloned() {
        if prev != ty {
            if is_prim(&prev) {
                qval.insert(name.to_string());
                assigned.insert(name.to_string(), Ty::QVal);
                env2.insert(name.to_string(), Ty::QVal);
            }
        } else {
            env2.insert(name.to_string(), ty);
        }
    } else {
        assigned.insert(name.to_string(), ty.clone());
        env2.insert(name.to_string(), ty);
    }
}

fn walk_stmts(
    stmts: &[Stmt],
    pset: &HashSet<String>,
    env2: &mut HashMap<String, Ty>,
    assigned: &mut HashMap<String, Ty>,
    qval: &mut HashSet<String>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) {
    for s in stmts {
        match s {
            Stmt::Assign { name, value } => {
                let t = infer_ty(value, env2, funcs, classes, modules).ok();
                note_assign(name, t.as_ref(), pset, env2, assigned, qval);
            }
            Stmt::TupleAssign { targets, value } => {
                if let Some(Ty::Tuple(ts)) =
                    infer_ty(value, env2, funcs, classes, modules).ok()
                {
                    if ts.len() == targets.len() {
                        for (tgt, t) in targets.iter().zip(ts.iter()) {
                            note_assign(tgt, Some(t), pset, env2, assigned, qval);
                        }
                    }
                }
            }
            Stmt::AugAssign { target, op, value } => {
                if let Expr::Name(name) = target {
                    let synth = Expr::Bin {
                        op: *op,
                        l: Box::new(Expr::Name(name.clone())),
                        r: Box::new(value.clone()),
                    };
                    let rt = infer_ty(&synth, env2, funcs, classes, modules).ok();
                    note_assign(name, rt.as_ref(), pset, env2, assigned, qval);
                }
            }
            Stmt::If { body, orelse, .. } => {
                walk_stmts(body, pset, env2, assigned, qval, funcs, classes, modules);
                walk_stmts(orelse, pset, env2, assigned, qval, funcs, classes, modules);
            }
            Stmt::While { body, .. } => {
                walk_stmts(body, pset, env2, assigned, qval, funcs, classes, modules);
            }
            Stmt::ForRange { body, .. } => {
                walk_stmts(body, pset, env2, assigned, qval, funcs, classes, modules);
            }
            Stmt::ForIn { body, .. } => {
                walk_stmts(body, pset, env2, assigned, qval, funcs, classes, modules);
            }
            Stmt::Try {
                body,
                handlers,
                orelse,
                finally,
            } => {
                walk_stmts(body, pset, env2, assigned, qval, funcs, classes, modules);
                for h in handlers {
                    walk_stmts(&h.body, pset, env2, assigned, qval, funcs, classes, modules);
                }
                walk_stmts(orelse, pset, env2, assigned, qval, funcs, classes, modules);
                walk_stmts(finally, pset, env2, assigned, qval, funcs, classes, modules);
            }
            Stmt::Match { cases, .. } => {
                for c in cases {
                    walk_stmts(&c.body, pset, env2, assigned, qval, funcs, classes, modules);
                }
            }
            Stmt::With { body, .. } => {
                walk_stmts(body, pset, env2, assigned, qval, funcs, classes, modules);
            }
            _ => {}
        }
    }
}

pub(crate) fn scan_qval_vars(
    stmts: &[Stmt],
    params: &[String],
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> HashSet<String> {
    let mut env2 = env.clone();
    let mut assigned: HashMap<String, Ty> = HashMap::new();
    let mut qval: HashSet<String> = HashSet::new();
    let pset: HashSet<String> = params.iter().cloned().collect();
    walk_stmts(
        stmts,
        &pset,
        &mut env2,
        &mut assigned,
        &mut qval,
        funcs,
        classes,
        modules,
    );
    qval
}

impl Gen {
    pub(crate) fn is_qval_target(&self, name: &str) -> bool {
        if self.qval.contains(name) {
            return true;
        }
        match self.env.get(name) {
            Some(t) => *t == Ty::QVal,
            None => false,
        }
    }

    pub(crate) fn qval_wrap_value(
        &self,
        name: &str,
        ty: &Ty,
        raw: String,
    ) -> Result<String, String> {
        match ty {
            Ty::QVal => Ok(format!("({}).clone()", raw)),
            Ty::Int => Ok(format!("qint({})", raw)),
            Ty::Float => Ok(format!("qfloat({})", raw)),
            Ty::Str => Ok(format!("qstr(&({}))", raw)),
            Ty::Bool => Ok(format!("qbool({})", raw)),
            Ty::List(inner) => {
                let w = self.qval_wrap_value(name, inner, "__x".to_string())?;
                Ok(format!(
                    "QVal::List((({}).clone()).into_iter().map(|__x| {}).collect::<Vec<QVal>>())",
                    raw, w
                ))
            }
            Ty::Dict(k, v) => {
                if **k != Ty::Str {
                    return Err(format!(
                        "variable '{}' holds a dynamic value: only string-keyed dicts can be stored in QVal",
                        name
                    ));
                }
                let w = if **v == Ty::QVal {
                    "__x".to_string()
                } else {
                    self.qval_wrap_value(name, v, "__x".to_string())?
                };
                Ok(format!(
                    "QVal::Dict((({}).clone()).into_iter().map(|(k, __x)| (k, {})).collect::<Vec<(String, QVal)>>())",
                    raw, w
                ))
            }
            Ty::Tuple(ts) => {
                if ts.len() > 12 {
                    return Err(format!("variable '{}' holds a dynamic tuple longer than 12 items", name));
                }
                if ts.is_empty() {
                    return Ok("QVal::Tuple(Vec::new())".to_string());
                }
                let mut vals = Vec::new();
                for (i, t) in ts.iter().enumerate() {
                    let acc = if ts.len() == 1 { "(__tup).0".to_string() } else { format!("(__tup).{}", i) };
                    vals.push(self.qval_wrap_value(name, t, acc)?);
                }
                Ok(format!(
                    "{{ let __tup = ({}); QVal::Tuple(vec![{}]) }}",
                    raw,
                    vals.join(", ")
                ))
            }
            _ => Err(format!(
                "variable '{}' holds a dynamic value (QVal supports int, float, str, bool, list, tuple); cannot assign {:?}",
                name, ty
            )),
        }
    }

    pub(crate) fn qval_ref(&self, ty: &Ty, code: &str) -> String {
        match ty {
            Ty::QVal => format!("&({})", code),
            Ty::Int => format!("&qint({})", code),
            Ty::Float => format!("&qfloat({})", code),
            Ty::Str => format!("&qstr(&({}))", code),
            Ty::Bool => format!("&qbool({})", code),
            Ty::List(_) => format!("&QVal::List(({}).clone())", code),
            Ty::Tuple(_) => format!("&QVal::Tuple(({}).clone().into_iter().collect())", code),
            _ => format!("&({})", code),
        }
    }

    pub(crate) fn coerce_value(
        &self,
        target: &Ty,
        actual: &Ty,
        code: String,
        what: &str,
    ) -> Result<String, String> {
        if *target == Ty::Lambda || *actual == Ty::Lambda {
            return Ok("()".to_string());
        }
        if *target == Ty::QVal {
            if matches!(actual, Ty::QVal | Ty::Int | Ty::Float | Ty::Str | Ty::Bool | Ty::List(_) | Ty::Tuple(_) | Ty::Dict(_, _)) {
                return self.qval_wrap_value(what, actual, code);
            }
            return Ok(self.copy_val(target, code));
        }
        if *actual == Ty::QVal && *target != Ty::QVal {
            let inner = match target {
                Ty::Int => format!("__qval_to_int(&({}))", code),
                Ty::Float => format!("__qval_to_float(&({}))", code),
                Ty::Bool => format!("__qval_truthy(&({}))", code),
                Ty::Str => format!("__qval_str(&({}))", code),
                _ => return Ok(self.copy_val(target, code)),
            };
            return Ok(inner);
        }
        if *target == Ty::Float && *actual == Ty::Int {
            return Ok(format!("(({}) as f64)", code));
        }
        if let (Ty::Tuple(ts), Ty::Tuple(as_)) = (target, actual) {
            if ts.len() == as_.len() && ts.len() <= 5 {
                let names: Vec<String> = (0..ts.len()).map(|i| format!("__ta{}", i)).collect();
                let pat = if names.len() == 1 { format!("({},)", names[0]) } else { format!("({})", names.join(", ")) };
                let mut vals: Vec<String> = Vec::new();
                for i in 0..ts.len() {
                    vals.push(self.coerce_value(&ts[i], &as_[i], names[i].clone(), what)?);
                }
                let out = if vals.len() == 1 { format!("({},)", vals[0]) } else { format!("({})", vals.join(", ")) };
                return Ok(format!("{{ let {} = {}; {} }}", pat, code, out));
            }
        }
        if let Ty::Dict(tk, tv) = target {
            if *actual == Ty::QVal && **tk == Ty::Str {
                let conv = if **tv == Ty::QVal {
                    "__x".to_string()
                } else {
                    self.coerce_value(tv, &Ty::QVal, "__x".to_string(), what)?
                };
                return Ok(format!(
                    "{{ let __qd = match ({}) {{ QVal::Dict(__v) => __v, _ => __qraise(\"TypeError\", \"expected a dict value\".to_string()) }}; __qd.into_iter().map(|(k, __x)| (k, {})).collect::<HashMap<String, {}>>() }}",
                    code,
                    conv,
                    tv.rust()
                ));
            }
        }
        if let Ty::List(t) = target {
            if *actual == Ty::QVal {
                let conv = if **t == Ty::QVal {
                    "__x".to_string()
                } else {
                    self.coerce_value(t, &Ty::QVal, "__x".to_string(), what)?
                };
                return Ok(format!(
                    "{{ let __ql = match ({}) {{ QVal::List(__v) => __v, _ => __qraise(\"TypeError\", \"expected a list value\".to_string()) }}; __ql.into_iter().map(|__x| {}).collect::<Vec<{}>>() }}",
                    code,
                    conv,
                    t.rust()
                ));
            }
        }
        if let (Ty::Dict(tk, tv), Ty::Dict(ak, av)) = (target, actual) {
            if tk == ak && **tv == Ty::Float && **av == Ty::QVal {
                return Ok(format!(
                    "(({}).into_iter().map(|(k, v)| (k, __qval_to_float(&v))).collect::<HashMap<{}, f64>>())",
                    code, tk.rust()
                ));
            }
            if tk == ak && **tv == Ty::Float && **av == Ty::Int {
                return Ok(format!(
                    "(({}).into_iter().map(|(k, v)| (k, v as f64)).collect::<HashMap<{}, f64>>())",
                    code, tk.rust()
                ));
            }
            if tk == ak && **tv == Ty::Int && **av == Ty::QVal {
                return Ok(format!(
                    "(({}).into_iter().map(|(k, v)| (k, __qval_to_int(&v))).collect::<HashMap<{}, i64>>())",
                    code, tk.rust()
                ));
            }
            if tk == ak && tv != av {
                let vconv = self.coerce_value(tv, av, "__v".to_string(), what)?;
                return Ok(format!(
                    "(({}).into_iter().map(|(k, __v)| (k, {})).collect::<HashMap<{}, {}>>())",
                    code, vconv, tk.rust(), tv.rust()
                ));
            }
        }
        if let (Ty::List(t), Ty::List(a)) = (target, actual) {
            if code.trim() == "vec![]" {
                return Ok(format!("Vec::<{}>::new()", t.rust()));
            }
            if **t == Ty::QVal && matches!(&**a, Ty::Int | Ty::Float | Ty::Str | Ty::Bool | Ty::List(_) | Ty::Tuple(_)) {
                let wrap = self.qval_wrap_value(what, a, "__x".to_string())?;
                return Ok(format!(
                    "((({}).clone()).into_iter().map(|__x: {}| {}).collect::<Vec<QVal>>())",
                    code, a.rust(), wrap
                ));
            }
            if **t == Ty::Float && **a == Ty::Int {
                return Ok(format!(
                    "((({}).clone()).into_iter().map(|__x: {}| (__x) as f64).collect::<Vec<f64>>())",
                    code, a.rust()
                ));
            }
            if **t == Ty::QVal && **a == Ty::QVal {
                return Ok(self.copy_val(target, code));
            }
            if t != a {
                let conv = self.coerce_value(t, a, "__x".to_string(), what)?;
                return Ok(format!(
                    "((({}).clone()).into_iter().map(|__x: {}| {}).collect::<Vec<{}>>())",
                    code, a.rust(), conv, t.rust()
                ));
            }
        }
        Ok(self.copy_val(target, code))
    }

    pub(crate) fn qval_bind(&mut self, name: &str, ty: &Ty, raw: String) -> Result<(), String> {
        let val = self.qval_wrap_value(name, ty, raw)?;
        if self.declared.contains(name) {
            let old = self.env.get(name).cloned().unwrap_or(Ty::QVal);
            if old != Ty::QVal {
                return Err(format!(
                    "variable '{}' changes type ({:?} -> {:?}); needs manual review",
                    name, old, Ty::QVal
                ));
            }
            self.line(&format!("{} = {};", name, val));
        } else {
            self.env.insert(name.to_string(), Ty::QVal);
            self.declared.insert(name.to_string());
            self.line(&format!("let mut {}: QVal = {};", name, val));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan_src(src: &str) -> HashSet<String> {
        let (toks, lines) = crate::lexer::tokenize_with_lines(src).expect("lex");
        let mut p = crate::parser::Parser::with_lines(toks, lines);
        let stmts = p.parse_module().expect("parse");
        let info = crate::types::collect_program(&stmts).expect("collect");
        let params: Vec<String> = Vec::new();
        scan_qval_vars(
            &stmts,
            &params,
            &HashMap::new(),
            &info.funcs,
            &info.classes,
            &info.modules,
        )
    }

    #[test]
    fn detects_primitive_reassignment() {
        let q = scan_src("x = 1\nx = \"two\"\nprint(x)\n");
        assert!(q.contains("x"), "expected x to be marked QVal");
    }

    #[test]
    fn leaves_single_type_variables_alone() {
        let q = scan_src("x = 1\nx = 2\nprint(x)\n");
        assert!(q.is_empty(), "did not expect QVal for a single-typed variable");
    }

    #[test]
    fn leaves_mixed_non_primitive_mismatch_strict() {
        let q = scan_src("x = [1]\nx = \"two\"\nprint(x)\n");
        assert!(!q.contains("x"), "list/int mismatch stays a strict error");
    }
}
