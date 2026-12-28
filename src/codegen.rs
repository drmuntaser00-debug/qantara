use std::collections::{HashMap, HashSet};

use crate::ast::{BinOp, CmpOp, Expr, Stmt, UnOp};
use crate::types::{collect_funcs, FuncSig, Ty};

struct Gen {
    env: HashMap<String, Ty>,
    declared: HashSet<String>,
    funcs: HashMap<String, FuncSig>,
    out: String,
    indent: usize,
    tmp: usize,
    cur_ret: Ty,
}

/// Translate a parsed module into a Rust source file.
pub fn generate(stmts: &[Stmt]) -> Result<String, String> {
    let funcs = collect_funcs(stmts);
    let mut g = Gen {
        env: HashMap::new(),
        declared: HashSet::new(),
        funcs,
        out: String::new(),
        indent: 0,
        tmp: 0,
        cur_ret: Ty::Unit,
    };
    g.out
        .push_str("#![allow(unused_mut, unused_variables, dead_code, unused_imports)]\n\n");
    g.out.push_str("use std::collections::HashMap;\n\n");
    g.out.push_str(HELPERS);
    for s in stmts {
        if let Stmt::FuncDef { .. } = s {
            g.gen_stmt(s)?;
        }
    }
    g.out.push_str("fn main() {\n");
    g.indent = 1;
    g.declared.clear();
    for s in stmts {
        if let Stmt::FuncDef { .. } = s {
            continue;
        }
        g.gen_stmt(s)?;
    }
    g.out.push_str("}\n");
    Ok(g.out)
}

fn bin_sym(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::FloorDiv => "//",
        BinOp::Mod => "%",
        BinOp::Pow => "**",
    }
}

fn copy_if_needed(ty: &Ty, code: String) -> String {
    match ty {
        Ty::Str | Ty::List(_) | Ty::Dict(_, _) => format!("({}).clone()", code),
        _ => code,
    }
}

fn always_returns(stmts: &[Stmt]) -> bool {
    for s in stmts {
        match s {
            Stmt::Return(_) => return true,
            Stmt::If { body, orelse, .. } => {
                if !orelse.is_empty() && always_returns(body) && always_returns(orelse) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

const HELPERS: &str = "fn __qf(x: f64) -> String {\n    let s = format!(\"{}\", x);\n    if s.contains('.') || s.contains('e') { s } else { format!(\"{}.0\", s) }\n}\n\nfn __qb(b: bool) -> &'static str {\n    if b { \"True\" } else { \"False\" }\n}\n\nfn __qidx(len: usize, i: i64) -> usize {\n    let r = if i < 0 { len as i64 + i } else { i };\n    if r < 0 { panic!(\"list index out of range\"); }\n    r as usize\n}\n\nfn __qfloordiv(a: i64, b: i64) -> i64 {\n    if b == 0 { panic!(\"division by zero\"); }\n    let q = a / b;\n    let r = a % b;\n    if r != 0 && ((r < 0) != (b < 0)) { q - 1 } else { q }\n}\n\nfn __qmod(a: i64, b: i64) -> i64 {\n    if b == 0 { panic!(\"modulo by zero\"); }\n    let r = a % b;\n    if r != 0 && ((r < 0) != (b < 0)) { r + b } else { r }\n}\n\nfn __qmodf(a: f64, b: f64) -> f64 {\n    ((a % b) + b) % b\n}\n\nfn __qpow(a: i64, b: i64) -> i64 {\n    if b < 0 { panic!(\"negative exponent for integer power\"); }\n    a.pow(b as u32)\n}\n\nfn __qstrlist(v: &[String]) -> String {\n    let mut out = String::from(\"[\");\n    for (i, s) in v.iter().enumerate() {\n        if i > 0 { out.push_str(\", \"); }\n        out.push('\\'');\n        for ch in s.chars() {\n            if ch == '\\'' { out.push_str(\"\\\\'\"); } else if ch == '\\\\' { out.push_str(\"\\\\\\\\\"); } else { out.push(ch); }\n        }\n        out.push('\\'');\n    }\n    out.push(']');\n    out\n}\n\nfn __qboollist(v: &[bool]) -> String {\n    let mut out = String::from(\"[\");\n    for (i, b) in v.iter().enumerate() {\n        if i > 0 { out.push_str(\", \"); }\n        out.push_str(if *b { \"True\" } else { \"False\" });\n    }\n    out.push(']');\n    out\n}\n\n";

impl Gen {
    fn fresh(&mut self, base: &str) -> String {
        self.tmp += 1;
        format!("{}_{}", base, self.tmp)
    }

    fn line(&mut self, s: &str) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
        self.out.push_str(s);
        self.out.push('\n');
    }

    fn block(&mut self, body: &[Stmt]) -> Result<(), String> {
        self.indent += 1;
        for s in body {
            self.gen_stmt(s)?;
        }
        self.indent -= 1;
        Ok(())
    }

    fn gen_stmt(&mut self, s: &Stmt) -> Result<(), String> {
        match s {
            Stmt::Assign { name, value } => {
                let ty = self.expr_ty(value)?;
                if ty == Ty::Unit {
                    return Err(format!("assignment to '{}' has no value", name));
                }
                let raw = self.gen_expr(value)?;
                let val = copy_if_needed(&ty, raw);
                if self.declared.contains(name) {
                    let old = self.env.get(name).cloned().unwrap_or(Ty::Int);
                    if old != ty {
                        return Err(format!(
                            "variable '{}' changes type ({:?} -> {:?}); needs manual review",
                            name, old, ty
                        ));
                    }
                    let l = format!("{} = {};", name, val);
                    self.line(&l);
                } else {
                    self.env.insert(name.clone(), ty.clone());
                    self.declared.insert(name.clone());
                    let l = format!("let mut {}: {} = {};", name, ty.rust(), val);
                    self.line(&l);
                }
                Ok(())
            }
            Stmt::IndexAssign { obj, idx, value } => {
                let name = match obj {
                    Expr::Name(n) => n.to_string(),
                    _ => return Err("index assignment only supports a dict variable".to_string()),
                };
                let obj_ty = self
                    .env
                    .get(&name)
                    .cloned()
                    .ok_or_else(|| format!("unknown variable '{}'", name))?;
                let k_ty = self.expr_ty(idx)?;
                let v_ty = self.expr_ty(value)?;
                match obj_ty {
                    Ty::Dict(k, v) => {
                        if k_ty != *k {
                            return Err("dict key type mismatch".to_string());
                        }
                        if v_ty != *v {
                            return Err("dict value type mismatch".to_string());
                        }
                        let k_code = copy_if_needed(&k_ty, self.gen_expr(idx)?);
                        let v_code = copy_if_needed(&v_ty, self.gen_expr(value)?);
                        let l = format!("{}.insert({}, {});", name, k_code, v_code);
                        self.line(&l);
                        Ok(())
                    }
                    _ => Err("index assignment is only supported for dicts".to_string()),
                }
            }
            Stmt::AugAssign { name, op, value } => {
                let cur = self
                    .env
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("unknown variable '{}'", name))?;
                let vty = self.expr_ty(value)?;
                let raw = self.gen_expr(value)?;
                match (cur.clone(), *op) {
                    (Ty::Int, BinOp::Add)
                    | (Ty::Int, BinOp::Sub)
                    | (Ty::Int, BinOp::Mul) => {
                        if vty != Ty::Int {
                            return Err(format!(
                                "'{}' {} a value of a different type",
                                name,
                                bin_sym(*op)
                            ));
                        }
                        let l = format!("{} {}= {};", name, bin_sym(*op), raw);
                        self.line(&l);
                    }
                    (Ty::Int, BinOp::FloorDiv) => {
                        if vty != Ty::Int {
                            return Err(format!("'{}' //= needs an int value", name));
                        }
                        let l = format!("{} = __qfloordiv({}, {});", name, name, raw);
                        self.line(&l);
                    }
                    (Ty::Int, BinOp::Mod) => {
                        if vty != Ty::Int {
                            return Err(format!("'{}' %= needs an int value", name));
                        }
                        let l = format!("{} = __qmod({}, {});", name, name, raw);
                        self.line(&l);
                    }
                    (Ty::Int, BinOp::Pow) => {
                        if vty != Ty::Int {
                            return Err(format!("'{}' **= needs an int value", name));
                        }
                        let l = format!("{} = __qpow({}, {});", name, name, raw);
                        self.line(&l);
                    }
                    (Ty::Float, BinOp::Add)
                    | (Ty::Float, BinOp::Sub)
                    | (Ty::Float, BinOp::Mul)
                    | (Ty::Float, BinOp::Div) => {
                        if !vty.numeric() {
                            return Err(format!("'{}' needs a number", name));
                        }
                        let v = if vty == Ty::Int {
                            format!("({} as f64)", raw)
                        } else {
                            raw
                        };
                        let l = format!("{} {}= {};", name, bin_sym(*op), v);
                        self.line(&l);
                    }
                    (Ty::Float, BinOp::Pow) => {
                        if !vty.numeric() {
                            return Err(format!("'{}' **= needs a number", name));
                        }
                        let v = if vty == Ty::Int {
                            format!("({} as f64)", raw)
                        } else {
                            raw
                        };
                        let l = format!("{} = ({}).powf({});", name, name, v);
                        self.line(&l);
                    }
                    (Ty::Float, BinOp::Mod) => {
                        if !vty.numeric() {
                            return Err(format!("'{}' %= needs a number", name));
                        }
                        let v = if vty == Ty::Int {
                            format!("({} as f64)", raw)
                        } else {
                            raw
                        };
                        let l = format!("{} = __qmodf({}, {});", name, name, v);
                        self.line(&l);
                    }
                    (Ty::Str, BinOp::Add) => {
                        if vty != Ty::Str {
                            return Err(format!("'{}' += needs a string", name));
                        }
                        let l = format!("{} = format!(\"{{}}{{}}\", {}, {});", name, name, raw);
                        self.line(&l);
                    }
                    _ => {
                        return Err(format!(
                            "unsupported augmented assignment on '{}' ({:?})",
                            name, op
                        ))
                    }
                }
                Ok(())
            }
            Stmt::If { cond, body, orelse } => {
                let cty = self.expr_ty(cond)?;
                if cty != Ty::Bool {
                    return Err("if condition is not a boolean expression".to_string());
                }
                let c = self.gen_expr(cond)?;
                let l = format!("if {} {{", c);
                self.line(&l);
                self.block(body)?;
                if !orelse.is_empty() {
                    self.line("} else {");
                    self.block(orelse)?;
                }
                self.line("}");
                Ok(())
            }
            Stmt::While { cond, body } => {
                let cty = self.expr_ty(cond)?;
                if cty != Ty::Bool {
                    return Err("while condition is not a boolean expression".to_string());
                }
                let c = self.gen_expr(cond)?;
                let l = format!("while {} {{", c);
                self.line(&l);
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
                        if n == 1 {
                            let l = format!("for {} in {}..{} {{", var, a, b);
                            self.line(&l);
                        } else if n > 0 {
                            let l = format!(
                                "for {} in ({}..{}).step_by({}usize) {{",
                                var, a, b, n as usize
                            );
                            self.line(&l);
                        } else {
                            let mag = (-n) as usize;
                            if mag == 1 {
                                let l =
                                    format!("for {} in (({} + 1)..=({})).rev() {{", var, b, a);
                                self.line(&l);
                            } else {
                                let l = format!(
                                    "for {} in (({} + 1)..=({})).rev().step_by({}usize) {{",
                                    var, b, a, mag
                                );
                                self.line(&l);
                            }
                        }
                        self.block(body)?;
                        self.line("}");
                    } else {
                        let s_expr = self.gen_expr(st)?;
                        let i_name = self.fresh("__i");
                        let e_name = self.fresh("__end");
                        let s_name = self.fresh("__step");
                        let l = format!("let mut {}: i64 = {};", i_name, a);
                        self.line(&l);
                        let l = format!("let {}: i64 = {};", e_name, b);
                        self.line(&l);
                        let l = format!("let {}: i64 = {};", s_name, s_expr);
                        self.line(&l);
                        let l = format!(
                            "if {} == 0 {{ panic!(\"range() step cannot be zero\"); }}",
                            s_name
                        );
                        self.line(&l);
                        let l = format!(
                            "while (({} > 0 && {} < {}) || ({} < 0 && {} > {})) {{",
                            s_name, i_name, e_name, s_name, i_name, e_name
                        );
                        self.line(&l);
                        self.indent += 1;
                        let l = format!("let {}: i64 = {};", var, i_name);
                        self.line(&l);
                        let l = format!("{} += {};", i_name, s_name);
                        self.line(&l);
                        self.env.insert(var.clone(), Ty::Int);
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
                    let l = format!("for {} in {}..{} {{", var, a, b);
                    self.line(&l);
                    self.block(body)?;
                    self.line("}");
                }
                Ok(())
            }
            Stmt::ForIn { var, iter, body } => {
                let ity = self.expr_ty(iter)?;
                let elem = match ity {
                    Ty::List(t) => (*t).clone(),
                    _ => {
                        return Err(
                            "for loop: only range() and lists are supported".to_string()
                        )
                    }
                };
                let it = self.gen_expr(iter)?;
                self.env.insert(var.clone(), elem);
                let l = format!("for {} in ({}).clone() {{", var, it);
                self.line(&l);
                self.block(body)?;
                self.line("}");
                Ok(())
            }
            Stmt::FuncDef { name, params, body } => {
                let sig = self
                    .funcs
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("missing signature for '{}'", name))?;
                if sig.ret != Ty::Unit && !always_returns(body) {
                    return Err(format!(
                        "function '{}' may finish without returning a value; add a return on every path",
                        name
                    ));
                }
                let ps: Vec<String> = params
                    .iter()
                    .zip(sig.params.iter())
                    .map(|(n, t)| format!("mut {}: {}", n, t.rust()))
                    .collect();
                let l = format!("fn {}({}) -> {} {{", name, ps.join(", "), sig.ret.rust());
                self.line(&l);
                let saved_env = std::mem::take(&mut self.env);
                let saved_decl = std::mem::take(&mut self.declared);
                let old_ret = self.cur_ret.clone();
                self.cur_ret = sig.ret.clone();
                for (n, t) in params.iter().zip(sig.params.iter()) {
                    self.env.insert(n.clone(), t.clone());
                    self.declared.insert(n.clone());
                }
                self.indent += 1;
                for s in body {
                    self.gen_stmt(s)?;
                }
                self.indent -= 1;
                self.env = saved_env;
                self.declared = saved_decl;
                self.cur_ret = old_ret;
                self.line("}");
                Ok(())
            }
            Stmt::Return(opt) => match opt {
                Some(e) => {
                    let t = self.expr_ty(e)?;
                    if t != self.cur_ret {
                        return Err(format!(
                            "return type {:?} does not match function return type {:?}",
                            t, self.cur_ret
                        ));
                    }
                    let v = self.gen_expr(e)?;
                    let l = format!("return {};", v);
                    self.line(&l);
                    Ok(())
                }
                None => {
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
            Stmt::ExprStmt(e) => match e {
                Expr::Call { name, args } if name == "print" => {
                    let mut parts = Vec::new();
                    let mut tys = Vec::new();
                    for a in args {
                        let t = self.expr_ty(a)?;
                        if t == Ty::Unit {
                            return Err("print() argument has no value".to_string());
                        }
                        parts.push(self.gen_expr(a)?);
                        tys.push(t);
                    }
                    let mut rendered: Vec<String> = Vec::new();
                    for (p, t) in parts.iter().zip(tys.iter()) {
                        let r = match t {
                            Ty::Float => format!("__qf({})", p),
                            Ty::Bool => format!("__qb({})", p),
                            Ty::List(inner) => match &**inner {
                                Ty::Int | Ty::Float => {
                                    format!("format!(\"{{:?}}\", {})", p)
                                }
                                Ty::Str => format!("__qstrlist(&({}))", p),
                                Ty::Bool => format!("__qboollist(&({}))", p),
                                _ => {
                                    return Err(
                                        "printing this list type is not supported yet"
                                            .to_string(),
                                    )
                                }
                            },
                            Ty::Dict(_, _) => {
                                return Err(
                                    "printing a dict directly is not supported; print its keys or values"
                                        .to_string(),
                                )
                            }
                            Ty::Unit => return Err("print() argument has no value".to_string()),
                            _ => p.clone(),
                        };
                        rendered.push(r);
                    }
                    let l = match rendered.len() {
                        0 => "println!();".to_string(),
                        1 => format!("println!(\"{{}}\", {});", rendered[0]),
                        n => {
                            let fmt = vec!["{}"; n].join(" ");
                            format!("println!(\"{}\", {});", fmt, rendered.join(", "))
                        }
                    };
                    self.line(&l);
                    Ok(())
                }
                _ => {
                    let _t = self.expr_ty(e)?;
                    let code = self.gen_expr(e)?;
                    let l = format!("{};", code);
                    self.line(&l);
                    Ok(())
                }
            },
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
        }
    }

    fn expr_ty(&self, e: &Expr) -> Result<Ty, String> {
        match e {
            Expr::Int(_) => Ok(Ty::Int),
            Expr::Float(_) => Ok(Ty::Float),
            Expr::Str(_) => Ok(Ty::Str),
            Expr::Bool(_) => Ok(Ty::Bool),
            Expr::Name(n) => self
                .env
                .get(n)
                .cloned()
                .ok_or_else(|| format!("unknown variable '{}'", n)),
            Expr::Bin { op, l, r } => {
                let a = self.expr_ty(l)?;
                let b = self.expr_ty(r)?;
                match op {
                    BinOp::Div => {
                        if a.numeric() && b.numeric() {
                            Ok(Ty::Float)
                        } else {
                            Err("division needs numbers".to_string())
                        }
                    }
                    BinOp::FloorDiv => {
                        if a == Ty::Int && b == Ty::Int {
                            Ok(Ty::Int)
                        } else if a.numeric() && b.numeric() {
                            Err("floor division // is only supported for ints".to_string())
                        } else {
                            Err("floor division needs numbers".to_string())
                        }
                    }
                    BinOp::Pow => {
                        if a.numeric() && b.numeric() {
                            if a == Ty::Float || b == Ty::Float {
                                Ok(Ty::Float)
                            } else {
                                Ok(Ty::Int)
                            }
                        } else {
                            Err("power ** needs numbers".to_string())
                        }
                    }
                    BinOp::Add if a == Ty::Str && b == Ty::Str => Ok(Ty::Str),
                    _ => {
                        if a.numeric() && b.numeric() {
                            if a == Ty::Float || b == Ty::Float {
                                Ok(Ty::Float)
                            } else {
                                Ok(Ty::Int)
                            }
                        } else {
                            Err(format!(
                                "unsupported operation between {:?} and {:?}",
                                a, b
                            ))
                        }
                    }
                }
            }
            Expr::BoolOp { l, r, .. } => {
                let a = self.expr_ty(l)?;
                let b = self.expr_ty(r)?;
                if a != Ty::Bool || b != Ty::Bool {
                    return Err("'and'/'or' need boolean operands in this subset".to_string());
                }
                Ok(Ty::Bool)
            }
            Expr::Unary { op, e } => {
                let t = self.expr_ty(e)?;
                match op {
                    UnOp::Not => {
                        if t == Ty::Bool {
                            Ok(Ty::Bool)
                        } else {
                            Err("'not' needs a boolean expression".to_string())
                        }
                    }
                    UnOp::Neg => {
                        if t.numeric() {
                            Ok(t)
                        } else {
                            Err("unary minus needs a number".to_string())
                        }
                    }
                }
            }
            Expr::Compare { op, l, r } => match op {
                CmpOp::In | CmpOp::NotIn => {
                    let lt = self.expr_ty(l)?;
                    let rt = self.expr_ty(r)?;
                    match rt {
                        Ty::List(inner) => {
                            if lt != *inner {
                                return Err("'in' list element type mismatch".to_string());
                            }
                        }
                        Ty::Dict(k, _) => {
                            if lt != *k {
                                return Err("'in' dict key must be a string".to_string());
                            }
                        }
                        Ty::Str => {
                            if lt != Ty::Str {
                                return Err(
                                    "'in' string needs a string on the left".to_string()
                                );
                            }
                        }
                        _ => {
                            return Err(
                                "'in' needs a list, dict or string on the right".to_string()
                            )
                        }
                    }
                    Ok(Ty::Bool)
                }
                _ => {
                    let a = self.expr_ty(l)?;
                    let b = self.expr_ty(r)?;
                    match op {
                        CmpOp::Eq | CmpOp::Ne => {
                            if a == b || (a.numeric() && b.numeric()) {
                                Ok(Ty::Bool)
                            } else {
                                Err(format!("cannot compare {:?} and {:?}", a, b))
                            }
                        }
                        _ => {
                            if (a.numeric() && b.numeric())
                                || (a == Ty::Str && b == Ty::Str)
                            {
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
                    return Err("empty list is not supported yet".to_string());
                }
                let first = self.expr_ty(&items[0])?;
                for it in &items[1..] {
                    let t = self.expr_ty(it)?;
                    if t != first {
                        return Err("list items have different types".to_string());
                    }
                }
                Ok(Ty::List(Box::new(first)))
            }
            Expr::Dict(pairs) => {
                if pairs.is_empty() {
                    return Err(
                        "empty dict literal is not supported yet (add at least one key)"
                            .to_string(),
                    );
                }
                let (k0, v0) = &pairs[0];
                let kt = self.expr_ty(k0)?;
                if kt != Ty::Str {
                    return Err("dict keys must be strings in this subset".to_string());
                }
                let vt = self.expr_ty(v0)?;
                if vt == Ty::Unit {
                    return Err("dict value has no value".to_string());
                }
                for (k, v) in &pairs[1..] {
                    let k2 = self.expr_ty(k)?;
                    if k2 != Ty::Str {
                        return Err("dict keys must be strings in this subset".to_string());
                    }
                    let v2 = self.expr_ty(v)?;
                    if v2 != vt {
                        return Err("dict values have different types".to_string());
                    }
                }
                Ok(Ty::Dict(Box::new(Ty::Str), Box::new(vt)))
            }
            Expr::Index { obj, idx } => {
                let t = self.expr_ty(obj)?;
                let i = self.expr_ty(idx)?;
                match t {
                    Ty::List(inner) => {
                        if i != Ty::Int {
                            return Err("list index must be an integer".to_string());
                        }
                        Ok(*inner)
                    }
                    Ty::Dict(k, v) => {
                        if i != *k {
                            return Err("dict key must be a string".to_string());
                        }
                        Ok(*v)
                    }
                    Ty::Str => Err("indexing a string is not supported yet".to_string()),
                    _ => Err("indexing a non-list, non-dict value".to_string()),
                }
            }
            Expr::MethodCall { obj, name, args } => {
                let t = self.expr_ty(obj)?;
                match t {
                    Ty::List(inner) => match name.as_str() {
                        "append" => {
                            if args.len() != 1 {
                                return Err("append() takes one argument".to_string());
                            }
                            if !matches!(&**obj, Expr::Name(_)) {
                                return Err(
                                    "append() can only be called on a list variable".to_string()
                                );
                            }
                            let a = self.expr_ty(&args[0])?;
                            if a != *inner {
                                return Err(
                                    "append() value type does not match the list".to_string()
                                );
                            }
                            Ok(Ty::Unit)
                        }
                        "pop" => {
                            if !args.is_empty() {
                                return Err(
                                    "pop() with an argument is not supported".to_string()
                                );
                            }
                            if !matches!(&**obj, Expr::Name(_)) {
                                return Err(
                                    "pop() can only be called on a list variable".to_string()
                                );
                            }
                            Ok((*inner).clone())
                        }
                        "remove" => {
                            if args.len() != 1 {
                                return Err("remove() takes one argument".to_string());
                            }
                            if !matches!(&**obj, Expr::Name(_)) {
                                return Err(
                                    "remove() can only be called on a list variable".to_string()
                                );
                            }
                            let a = self.expr_ty(&args[0])?;
                            if a != *inner {
                                return Err(
                                    "remove() value type does not match the list".to_string()
                                );
                            }
                            Ok(Ty::Unit)
                        }
                        "extend" => {
                            if args.len() != 1 {
                                return Err("extend() takes one argument".to_string());
                            }
                            if !matches!(&**obj, Expr::Name(_)) {
                                return Err(
                                    "extend() can only be called on a list variable".to_string()
                                );
                            }
                            let a = self.expr_ty(&args[0])?;
                            match a {
                                Ty::List(other) => {
                                    if *other != *inner {
                                        return Err(
                                            "extend() needs a list of the same element type"
                                                .to_string(),
                                        );
                                    }
                                    Ok(Ty::Unit)
                                }
                                _ => Err("extend() needs a list argument".to_string()),
                            }
                        }
                        "sort" => {
                            if !args.is_empty() {
                                return Err("sort() takes no arguments".to_string());
                            }
                            if !matches!(&**obj, Expr::Name(_)) {
                                return Err(
                                    "sort() can only be called on a list variable".to_string()
                                );
                            }
                            if *inner == Ty::Int {
                                Ok(Ty::Unit)
                            } else {
                                Err("sort() is only supported for lists of ints".to_string())
                            }
                        }
                        _ => Err(format!("method '{}' is not supported on lists", name)),
                    },
                    Ty::Str => match name.as_str() {
                        "upper" | "lower" => {
                            if !args.is_empty() {
                                return Err(format!("{}() takes no arguments", name));
                            }
                            Ok(Ty::Str)
                        }
                        "replace" => {
                            if args.len() != 2 {
                                return Err("replace() takes two arguments".to_string());
                            }
                            if self.expr_ty(&args[0])? != Ty::Str
                                || self.expr_ty(&args[1])? != Ty::Str
                            {
                                return Err("replace() arguments must be strings".to_string());
                            }
                            Ok(Ty::Str)
                        }
                        "split" => {
                            if args.len() != 1 {
                                return Err(
                                    "split() needs exactly one separator argument".to_string()
                                );
                            }
                            if self.expr_ty(&args[0])? != Ty::Str {
                                return Err("split() separator must be a string".to_string());
                            }
                            Ok(Ty::List(Box::new(Ty::Str)))
                        }
                        _ => Err(format!("method '{}' is not supported on strings", name)),
                    },
                    other => Err(format!(
                        "method '{}' is not supported on {:?}",
                        name, other
                    )),
                }
            }
            Expr::Call { name, args } => self.call_ty(name, args),
        }
    }

    fn call_ty(&self, name: &str, args: &[Expr]) -> Result<Ty, String> {
        match name {
            "print" => Ok(Ty::Unit),
            "len" => {
                if args.len() != 1 {
                    return Err("len() takes exactly one argument".to_string());
                }
                let t = self.expr_ty(&args[0])?;
                match t {
                    Ty::List(_) | Ty::Str | Ty::Dict(_, _) => Ok(Ty::Int),
                    _ => Err("len() needs a list, string or dict".to_string()),
                }
            }
            "str" => {
                if args.len() != 1 {
                    return Err("str() takes exactly one argument".to_string());
                }
                let t = self.expr_ty(&args[0])?;
                match t {
                    Ty::Int | Ty::Float | Ty::Str | Ty::Bool => Ok(Ty::Str),
                    _ => {
                        Err("str() is only supported for int, float, bool and str".to_string())
                    }
                }
            }
            "int" => {
                if args.len() != 1 {
                    return Err("int() takes exactly one argument".to_string());
                }
                let t = self.expr_ty(&args[0])?;
                match t {
                    Ty::Int | Ty::Float | Ty::Bool | Ty::Str => Ok(Ty::Int),
                    _ => Err("int() supports int, float, bool or str".to_string()),
                }
            }
            "float" => {
                if args.len() != 1 {
                    return Err("float() takes exactly one argument".to_string());
                }
                let t = self.expr_ty(&args[0])?;
                match t {
                    Ty::Int | Ty::Float | Ty::Bool | Ty::Str => Ok(Ty::Float),
                    _ => Err("float() supports int, float, bool or str".to_string()),
                }
            }
            "input" => Err(
                "input() is not supported: qantara translates non-interactive programs"
                    .to_string(),
            ),
            "enumerate" => Err("enumerate() is not supported yet".to_string()),
            "sorted" => {
                Err("sorted() is not supported yet; use list.sort() instead".to_string())
            }
            "range" => {
                Err("range() can only be used directly in a for loop".to_string())
            }
            _ => match self.funcs.get(name) {
                Some(sig) => {
                    if args.len() != sig.params.len() {
                        return Err(format!(
                            "function '{}' expects {} argument(s), got {}",
                            name,
                            sig.params.len(),
                            args.len()
                        ));
                    }
                    for (i, a) in args.iter().enumerate() {
                        let t = self.expr_ty(a)?;
                        if t != sig.params[i] {
                            return Err(format!(
                                "argument {} to '{}' has type {:?}, expected {:?}",
                                i + 1,
                                name,
                                t,
                                sig.params[i]
                            ));
                        }
                    }
                    Ok(sig.ret.clone())
                }
                None => Err(format!("unknown function '{}'", name)),
            },
        }
    }

    fn gen_expr(&mut self, e: &Expr) -> Result<String, String> {
        match e {
            Expr::Int(n) => Ok(format!("{}", n)),
            Expr::Float(f) => Ok(format!("{:?}", f)),
            Expr::Str(s) => Ok(format!("String::from({:?})", s)),
            Expr::Bool(b) => Ok(if *b {
                "true".to_string()
            } else {
                "false".to_string()
            }),
            Expr::Name(n) => Ok(n.clone()),
            Expr::Bin { op, l, r } => {
                let lt = self.expr_ty(l)?;
                let rt = self.expr_ty(r)?;
                let a = self.gen_expr(l)?;
                let b = self.gen_expr(r)?;
                match op {
                    BinOp::Div => Ok(format!("((({} as f64) / ({} as f64)))", a, b)),
                    BinOp::FloorDiv => Ok(format!("__qfloordiv({}, {})", a, b)),
                    BinOp::Pow => {
                        let out_ty = self.expr_ty(e)?;
                        if out_ty == Ty::Float {
                            Ok(format!("(({} as f64).powf({} as f64))", a, b))
                        } else {
                            Ok(format!("__qpow({}, {})", a, b))
                        }
                    }
                    BinOp::Mod => {
                        if lt == Ty::Int && rt == Ty::Int {
                            Ok(format!("__qmod({}, {})", a, b))
                        } else {
                            Ok(format!("__qmodf({} as f64, {} as f64)", a, b))
                        }
                    }
                    BinOp::Add if lt == Ty::Str && rt == Ty::Str => {
                        Ok(format!("format!(\"{{}}{{}}\", {}, {})", a, b))
                    }
                    BinOp::Add | BinOp::Sub | BinOp::Mul => {
                        let sym = bin_sym(*op);
                        if lt == Ty::Int && rt == Ty::Float {
                            Ok(format!("(({} as f64) {} {})", a, sym, b))
                        } else if lt == Ty::Float && rt == Ty::Int {
                            Ok(format!("({} {} ({} as f64))", a, sym, b))
                        } else {
                            Ok(format!("({} {} {})", a, sym, b))
                        }
                    }
                }
            }
            Expr::BoolOp { op, l, r } => {
                let a = self.gen_expr(l)?;
                let b = self.gen_expr(r)?;
                let sym = match op {
                    crate::ast::BoolOp::And => "&&",
                    crate::ast::BoolOp::Or => "||",
                };
                Ok(format!("({} {} {})", a, sym, b))
            }
            Expr::Unary { op, e } => {
                let v = self.gen_expr(e)?;
                match op {
                    UnOp::Not => Ok(format!("(!({}))", v)),
                    UnOp::Neg => Ok(format!("(-({}))", v)),
                }
            }
            Expr::Compare { op, l, r } => match op {
                CmpOp::In | CmpOp::NotIn => {
                    let rt = self.expr_ty(r)?;
                    let a = self.gen_expr(l)?;
                    let b = self.gen_expr(r)?;
                    let inner = match rt {
                        Ty::List(_) => format!("{}.contains(&({}))", b, a),
                        Ty::Dict(_, _) => format!("{}.contains_key(&({}))", b, a),
                        Ty::Str => format!("{}.contains(({}).as_str())", b, a),
                        _ => {
                            return Err(
                                "'in' needs a list, dict or string on the right".to_string()
                            )
                        }
                    };
                    if *op == CmpOp::NotIn {
                        Ok(format!("(!{})", inner))
                    } else {
                        Ok(inner)
                    }
                }
                _ => {
                    let lt = self.expr_ty(l)?;
                    let rt = self.expr_ty(r)?;
                    let a = self.gen_expr(l)?;
                    let b = self.gen_expr(r)?;
                    let sym = match op {
                        CmpOp::Eq => "==",
                        CmpOp::Ne => "!=",
                        CmpOp::Lt => "<",
                        CmpOp::Le => "<=",
                        CmpOp::Gt => ">",
                        CmpOp::Ge => ">=",
                        _ => return Err("unsupported comparison".to_string()),
                    };
                    if lt == Ty::Int && rt == Ty::Float {
                        Ok(format!("(({} as f64) {} {})", a, sym, b))
                    } else if lt == Ty::Float && rt == Ty::Int {
                        Ok(format!("({} {} ({} as f64))", a, sym, b))
                    } else {
                        Ok(format!("({} {} {})", a, sym, b))
                    }
                }
            },
            Expr::List(items) => {
                let mut parts = Vec::new();
                for it in items {
                    parts.push(self.gen_expr(it)?);
                }
                Ok(format!("vec![{}]", parts.join(", ")))
            }
            Expr::Dict(pairs) => {
                let ty = self.expr_ty(e)?;
                let d = self.fresh("__d");
                let mut out = String::new();
                out.push_str(&format!(
                    "{{ let mut {}: {} = HashMap::new();",
                    d,
                    ty.rust()
                ));
                for (k, v) in pairs {
                    let kt = self.expr_ty(k)?;
                    let vt = self.expr_ty(v)?;
                    let kk = copy_if_needed(&kt, self.gen_expr(k)?);
                    let vv = copy_if_needed(&vt, self.gen_expr(v)?);
                    out.push_str(&format!(" {}.insert({}, {});", d, kk, vv));
                }
                out.push_str(&format!(" {} }}", d));
                Ok(out)
            }
            Expr::Index { obj, idx } => {
                let t = self.expr_ty(obj)?;
                match t {
                    Ty::List(_) => {
                        let o = self.gen_expr(obj)?;
                        let i = self.gen_expr(idx)?;
                        let tname = self.fresh("__ix");
                        Ok(format!(
                            "{{ let {} = &({}); (*{})[__qidx({}.len(), {})].clone() }}",
                            tname, o, tname, tname, i
                        ))
                    }
                    Ty::Dict(_, _) => {
                        let o = self.gen_expr(obj)?;
                        let k = self.gen_expr(idx)?;
                        Ok(format!("{}.get(&({})).cloned().unwrap()", o, k))
                    }
                    _ => Err("indexing is only supported for lists and dicts".to_string()),
                }
            }
            Expr::MethodCall { obj, name, args } => {
                let ot = self.expr_ty(obj)?;
                match (name.as_str(), ot) {
                    ("upper", Ty::Str) => {
                        let o = self.gen_expr(obj)?;
                        Ok(format!("({}).to_uppercase()", o))
                    }
                    ("lower", Ty::Str) => {
                        let o = self.gen_expr(obj)?;
                        Ok(format!("({}).to_lowercase()", o))
                    }
                    ("replace", Ty::Str) => {
                        let o = self.gen_expr(obj)?;
                        let a = self.gen_expr(&args[0])?;
                        let b = self.gen_expr(&args[1])?;
                        Ok(format!(
                            "({}).replace(({}).as_str(), ({}).as_str())",
                            o, a, b
                        ))
                    }
                    ("split", Ty::Str) => {
                        let o = self.gen_expr(obj)?;
                        let sep = self.gen_expr(&args[0])?;
                        Ok(format!(
                            "({}).split(({}).as_str()).map(|__s| __s.to_string()).collect::<Vec<String>>()",
                            o, sep
                        ))
                    }
                    ("append", Ty::List(_)) => {
                        let o = self.gen_expr(obj)?;
                        let at = self.expr_ty(&args[0])?;
                        let a = copy_if_needed(&at, self.gen_expr(&args[0])?);
                        Ok(format!("{}.push({})", o, a))
                    }
                    ("pop", Ty::List(_)) => {
                        let o = self.gen_expr(obj)?;
                        Ok(format!("{}.pop().unwrap()", o))
                    }
                    ("extend", Ty::List(_)) => {
                        let o = self.gen_expr(obj)?;
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("{}.extend(({}).clone())", o, a))
                    }
                    ("sort", Ty::List(_)) => {
                        let o = self.gen_expr(obj)?;
                        Ok(format!("{}.sort()", o))
                    }
                    ("remove", Ty::List(_)) => {
                        let o = self.gen_expr(obj)?;
                        let at = self.expr_ty(&args[0])?;
                        let a = copy_if_needed(&at, self.gen_expr(&args[0])?);
                        let v = self.fresh("__rv");
                        let p = self.fresh("__rp");
                        Ok(format!(
                            "{{ let {} = {}; let {} = {}.iter().position(|__e| *__e == {}).unwrap(); {}.remove({}); }}",
                            v, a, p, o, v, o, p
                        ))
                    }
                    _ => Err(format!("method '{}' is not supported here", name)),
                }
            }
            Expr::Call { name, args } => match name.as_str() {
                "len" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("({}.len() as i64)", a))
                }
                "str" => {
                    let t = self.expr_ty(&args[0])?;
                    let a = self.gen_expr(&args[0])?;
                    match t {
                        Ty::Bool => Ok(format!("String::from(__qb({}))", a)),
                        Ty::Float => Ok(format!("__qf({})", a)),
                        _ => Ok(format!("format!(\"{{}}\", {})", a)),
                    }
                }
                "int" => {
                    let t = self.expr_ty(&args[0])?;
                    let a = self.gen_expr(&args[0])?;
                    match t {
                        Ty::Str => Ok(format!("({}).trim().parse::<i64>().unwrap()", a)),
                        Ty::Float => Ok(format!("({} as i64)", a)),
                        Ty::Bool => Ok(format!("(if {} {{ 1 }} else {{ 0 }})", a)),
                        _ => Ok(a),
                    }
                }
                "float" => {
                    let t = self.expr_ty(&args[0])?;
                    let a = self.gen_expr(&args[0])?;
                    match t {
                        Ty::Str => Ok(format!("({}).trim().parse::<f64>().unwrap()", a)),
                        Ty::Bool => Ok(format!("(if {} {{ 1.0 }} else {{ 0.0 }})", a)),
                        _ => Ok(format!("({} as f64)", a)),
                    }
                }
                "input" => Err(
                    "input() is not supported: qantara translates non-interactive programs"
                        .to_string(),
                ),
                "enumerate" => Err("enumerate() is not supported yet".to_string()),
                "sorted" => {
                    Err("sorted() is not supported yet; use list.sort() instead".to_string())
                }
                "print" => Err("print() cannot be used inside an expression".to_string()),
                "range" => Err("range() can only be used directly in a for loop".to_string()),
                _ => match self.funcs.get(name).cloned() {
                    Some(sig) => {
                        if args.len() != sig.params.len() {
                            return Err(format!(
                                "function '{}' expects {} argument(s), got {}",
                                name,
                                sig.params.len(),
                                args.len()
                            ));
                        }
                        let mut parts = Vec::new();
                        for (i, a) in args.iter().enumerate() {
                            let t = self.expr_ty(a)?;
                            if t != sig.params[i] {
                                return Err(format!(
                                    "argument {} to '{}' has type {:?}, expected {:?}",
                                    i + 1,
                                    name,
                                    t,
                                    sig.params[i]
                                ));
                            }
                            let code = self.gen_expr(a)?;
                            parts.push(copy_if_needed(&t, code));
                        }
                        Ok(format!("{}({})", name, parts.join(", ")))
                    }
                    None => Err(format!("unknown function '{}'", name)),
                },
            },
        }
    }
}
