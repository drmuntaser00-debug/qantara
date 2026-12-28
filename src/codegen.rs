use std::collections::{HashMap, HashSet};

use crate::ast::{BinOp, CmpOp, Expr, Stmt, UnOp};
use crate::types::{collect_funcs, FuncSig, Ty};

struct Gen {
    env: HashMap<String, Ty>,
    declared: HashSet<String>,
    funcs: HashMap<String, FuncSig>,
    out: String,
    indent: usize,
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
    };
    g.out.push_str("#![allow(unused_mut, unused_variables, dead_code)]\n\n");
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
        BinOp::Mod => "%",
    }
}

const HELPERS: &str = "fn __qf(x: f64) -> String {\n    let s = format!(\"{}\", x);\n    if s.contains('.') || s.contains('e') { s } else { format!(\"{}.0\", s) }\n}\n\nfn __qb(b: bool) -> &'static str {\n    if b { \"True\" } else { \"False\" }\n}\n\n";

impl Gen {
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
                let val = self.gen_expr(value)?;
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
            Stmt::AugAssign { name, op, value } => {
                let cur = self
                    .env
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("unknown variable '{}'", name))?;
                let vty = self.expr_ty(value)?;
                let v = self.gen_expr(value)?;
                match op {
                    BinOp::Add if cur == Ty::Str && vty == Ty::Str => {
                        let l = format!("{} = format!(\"{{}}{{}}\", {}, {});", name, name, v);
                        self.line(&l);
                    }
                    BinOp::Add | BinOp::Sub | BinOp::Mul => {
                        if cur != vty {
                            return Err(format!("'{}' {} a value of a different type", name, bin_sym(*op)));
                        }
                        let l = format!("{} {}= {};", name, bin_sym(*op), v);
                        self.line(&l);
                    }
                    _ => {
                        return Err(format!("unsupported augmented assignment on '{}'", name));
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
            Stmt::ForRange { var, start, end, body } => {
                let a = self.gen_expr(start)?;
                let b = self.gen_expr(end)?;
                let aty = self.expr_ty(start)?;
                let bty = self.expr_ty(end)?;
                if aty != Ty::Int || bty != Ty::Int {
                    return Err("range() bounds must be integers".to_string());
                }
                self.env.insert(var.clone(), Ty::Int);
                let l = format!("for {} in {}..{} {{", var, a, b);
                self.line(&l);
                self.block(body)?;
                self.line("}");
                Ok(())
            }
            Stmt::ForIn { var, iter, body } => {
                let ity = self.expr_ty(iter)?;
                let elem = match &ity {
                    Ty::List(t) => (**t).clone(),
                    _ => return Err("for loop: only range() and lists are supported".to_string()),
                };
                let it = self.gen_expr(iter)?;
                self.env.insert(var.clone(), elem);
                let l = format!("for {} in {}.clone() {{", var, it);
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
                let ps: Vec<String> = params
                    .iter()
                    .zip(sig.params.iter())
                    .map(|(n, t)| format!("{}: {}", n, t.rust()))
                    .collect();
                let l = format!("fn {}({}) -> {} {{", name, ps.join(", "), sig.ret.rust());
                self.line(&l);
                let saved_env = std::mem::take(&mut self.env);
                let saved_decl = std::mem::take(&mut self.declared);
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
                self.line("}");
                Ok(())
            }
            Stmt::Return(opt) => match opt {
                Some(e) => {
                    let v = self.gen_expr(e)?;
                    let l = format!("return {};", v);
                    self.line(&l);
                    Ok(())
                }
                None => {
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
                    let rendered: Vec<String> = parts
                        .iter()
                        .zip(tys.iter())
                        .map(|(p, t)| match t {
                            Ty::Float => format!("__qf({})", p),
                            Ty::Bool => format!("__qb({})", p),
                            _ => p.clone(),
                        })
                        .collect();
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
                    BinOp::Add if a == Ty::Str && b == Ty::Str => Ok(Ty::Str),
                    _ => {
                        if a.numeric() && b.numeric() {
                            if a == Ty::Float || b == Ty::Float {
                                Ok(Ty::Float)
                            } else {
                                Ok(Ty::Int)
                            }
                        } else {
                            Err(format!("unsupported operation between {:?} and {:?}", a, b))
                        }
                    }
                }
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
            Expr::Compare { .. } => Ok(Ty::Bool),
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
            Expr::Index { obj, idx } => {
                let t = self.expr_ty(obj)?;
                let i = self.expr_ty(idx)?;
                if i != Ty::Int {
                    return Err("list index must be an integer".to_string());
                }
                match t {
                    Ty::List(inner) => Ok(*inner),
                    _ => Err("indexing a non-list value".to_string()),
                }
            }
            Expr::MethodCall { obj, name, args } => {
                let t = self.expr_ty(obj)?;
                match (name.as_str(), &t) {
                    ("append", Ty::List(inner)) => {
                        if args.len() != 1 {
                            return Err("append() takes one argument".to_string());
                        }
                        let a = self.expr_ty(&args[0])?;
                        if &a != inner.as_ref() {
                            return Err("append() value type does not match the list".to_string());
                        }
                        Ok(Ty::Unit)
                    }
                    ("pop", Ty::List(inner)) => {
                        if !args.is_empty() {
                            return Err("pop() with an argument is not supported".to_string());
                        }
                        Ok((**inner).clone())
                    }
                    _ => Err(format!("method '{}' is not supported yet", name)),
                }
            }
            Expr::Call { name, args } => self.call_ty(name, args),
        }
    }

    fn call_ty(&self, name: &str, _args: &[Expr]) -> Result<Ty, String> {
        match name {
            "print" => Ok(Ty::Unit),
            "len" => Ok(Ty::Int),
            "str" => Ok(Ty::Str),
            "int" => Ok(Ty::Int),
            "float" => Ok(Ty::Float),
            "range" => Err("range() can only be used directly in a for loop".to_string()),
            _ => match self.funcs.get(name) {
                Some(sig) => Ok(sig.ret.clone()),
                None => Err(format!("unknown function '{}'", name)),
            },
        }
    }

    fn gen_expr(&self, e: &Expr) -> Result<String, String> {
        match e {
            Expr::Int(n) => Ok(format!("{}", n)),
            Expr::Float(f) => Ok(format!("{:?}", f)),
            Expr::Str(s) => Ok(format!("String::from({:?})", s)),
            Expr::Bool(b) => Ok(if *b { "true".to_string() } else { "false".to_string() }),
            Expr::Name(n) => Ok(n.clone()),
            Expr::Bin { op, l, r } => {
                let a = self.gen_expr(l)?;
                let b = self.gen_expr(r)?;
                match op {
                    BinOp::Div => Ok(format!("(({} as f64) / ({} as f64))", a, b)),
                    BinOp::Add => {
                        let t = self.expr_ty(e)?;
                        if t == Ty::Str {
                            Ok(format!("format!(\"{{}}{{}}\", {}, {})", a, b))
                        } else {
                            Ok(format!("({} + {})", a, b))
                        }
                    }
                    BinOp::Sub => Ok(format!("({} - {})", a, b)),
                    BinOp::Mul => Ok(format!("({} * {})", a, b)),
                    BinOp::Mod => Ok(format!("({} % {})", a, b)),
                }
            }
            Expr::Unary { op, e } => {
                let v = self.gen_expr(e)?;
                match op {
                    UnOp::Not => Ok(format!("(!{})", v)),
                    UnOp::Neg => Ok(format!("(-{})", v)),
                }
            }
            Expr::Compare { op, l, r } => {
                let a = self.gen_expr(l)?;
                let b = self.gen_expr(r)?;
                let sym = match op {
                    CmpOp::Eq => "==",
                    CmpOp::Ne => "!=",
                    CmpOp::Lt => "<",
                    CmpOp::Le => "<=",
                    CmpOp::Gt => ">",
                    CmpOp::Ge => ">=",
                };
                Ok(format!("({} {} {})", a, sym, b))
            }
            Expr::List(items) => {
                let mut parts = Vec::new();
                for it in items {
                    parts.push(self.gen_expr(it)?);
                }
                Ok(format!("vec![{}]", parts.join(", ")))
            }
            Expr::Index { obj, idx } => {
                let o = self.gen_expr(obj)?;
                let i = self.gen_expr(idx)?;
                Ok(format!("{}[{} as usize]", o, i))
            }
            Expr::MethodCall { obj, name, args } => {
                let o = self.gen_expr(obj)?;
                match name.as_str() {
                    "append" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("{}.push({})", o, a))
                    }
                    "pop" => Ok(format!("{}.pop().unwrap()", o)),
                    _ => Err(format!("method '{}' is not supported yet", name)),
                }
            }
            Expr::Call { name, args } => {
                let mut parts = Vec::new();
                for a in args {
                    parts.push(self.gen_expr(a)?);
                }
                match name.as_str() {
                    "len" => Ok(format!("({}.len() as i64)", parts[0])),
                    "str" => Ok(format!("format!(\"{{}}\", {})", parts[0])),
                    "int" => Ok(format!("({} as i64)", parts[0])),
                    "float" => Ok(format!("({} as f64)", parts[0])),
                    "print" => Err("print() cannot be used inside an expression".to_string()),
                    _ => {
                        if self.funcs.contains_key(name) {
                            Ok(format!("{}({})", name, parts.join(", ")))
                        } else {
                            Err(format!("unknown function '{}'", name))
                        }
                    }
                }
            }
        }
    }
}
