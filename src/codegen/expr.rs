use std::collections::{HashMap, HashSet};

use crate::ast::{BinOp, BoolOp, CmpOp, Expr, FStrPart, Pattern, Stmt, UnOp};
use crate::types::{
    bind_call, collect_program, BoundArg, BoundCall, elem_type_of_iter, infer_ty, module_attr_ty, path_name,
    stmts_have_yield, ArgDefault, ClassInfo, FuncSig, MethodInfo, ModuleEnv, Ty,
};

use super::*;

fn splat_src(e: &Expr) -> Option<&Expr> {
    if let Expr::Call { name, args, kwargs } = e {
        if kwargs.is_empty() && args.len() == 1 && name == "__qantara_args_splat" {
            return Some(&args[0]);
        }
    }
    None
}

fn dict_splat_src(e: &Expr) -> Option<&Expr> {
    if let Expr::Call { name, args, kwargs } = e {
        if kwargs.is_empty() && args.len() == 1 && name == "__qantara_dict_splat" {
            return Some(&args[0]);
        }
    }
    None
}

impl Gen {
    pub(crate) fn gen_splat_seq(
        &mut self,
        kind: &str,
        items: &[Expr],
        inner: &Ty,
    ) -> Result<String, String> {
        let v = self.fresh("__sq");
        let is_set = kind == "set";
        let mut out = if is_set {
            format!("{{ let mut {}: BTreeSet<{}> = BTreeSet::new();", v, inner.rust())
        } else {
            format!("{{ let mut {}: Vec<{}> = Vec::new();", v, inner.rust())
        };
        for it in items {
            if let Some(src) = splat_src(it) {
                let st = self.expr_ty(src)?;
                let sc = self.gen_expr(src)?;
                match &st {
                    Ty::List(se) | Ty::Set(se) if **se == *inner => {
                        if is_set {
                            out.push_str(&format!(" {}.extend(({}).iter().cloned());", v, sc));
                        } else {
                            out.push_str(&format!(" {}.extend(({}).clone());", v, sc));
                        }
                    }
                    Ty::List(se) | Ty::Set(se)
                        if *inner == Ty::QVal && crate::types::is_prim_or_qval(se) =>
                    {
                        let wrap =
                            self.qval_wrap_value("item", se, "(__sv).clone()".to_string())?;
                        out.push_str(&format!(
                            " {}.extend(({}).iter().map(|__sv| {}));",
                            v, sc, wrap
                        ));
                    }
                    Ty::Tuple(ts)
                        if !ts.is_empty()
                            && ts.iter().all(|x| x == &ts[0])
                            && ts[0] == *inner =>
                    {
                        for i in 0..ts.len() {
                            if is_set {
                                out.push_str(&format!(" {}.insert(({}).{}.clone());", v, sc, i));
                            } else {
                                out.push_str(&format!(" {}.push(({}).{}.clone());", v, sc, i));
                            }
                        }
                    }
                    _ => {
                        return Err(format!(
                            "starred item in a {} literal needs a matching iterable",
                            kind
                        ))
                    }
                }
            } else {
                let at = self.expr_ty(it)?;
                let code = self.gen_expr(it)?;
                let val = self.coerce_value(inner, &at, code, "item")?;
                if is_set {
                    out.push_str(&format!(" {}.insert({});", v, val));
                } else {
                    out.push_str(&format!(" {}.push({});", v, val));
                }
            }
        }
        out.push_str(&format!(" {} }}", v));
        Ok(out)
    }

    pub(crate) fn class_str_expr(&mut self, e: &Expr, cname: &str) -> Result<String, String> {
        let info = self
            .classes
            .get(cname)
            .cloned()
            .ok_or_else(|| format!("unknown class '{}'", cname))?;
        let mname = if info.methods.contains_key("__str__") {
            "__str__"
        } else if info.methods.contains_key("__repr__") {
            "__repr__"
        } else {
            return Err(format!(
                "printing a '{}' object is not supported; add a __str__ or __repr__ method",
                cname
            ));
        };
        let m = info.methods.get(mname).unwrap().clone();
        if !m.params.is_empty() {
            return Err(format!("{}.{} must take only self", cname, mname));
        }
        if m.ret != Ty::Str {
            return Err(format!("{}.{} must return a string", cname, mname));
        }
        let o = self.gen_expr(e)?;
        let borrow = if m.mutates { "borrow_mut" } else { "borrow" };
        Ok(format!("({}).{}().{}()", o, borrow, mname))
    }

    pub(crate) fn gen_expr_stmt(&mut self, e: &Expr) -> Result<(), String> {
        if let Expr::MethodCall { obj, name, args, kwargs } = e {
            if name == "add_argument" {
                if let Expr::Name(pvar) = &**obj {
                    if let Some(Ty::ArgParser(info)) = self.env.get(pvar).cloned() {
                        let sp = crate::types::parse_arg_spec(args, kwargs)?;
                        let mut ni = info.clone();
                        ni.specs.push(sp);
                        self.env.insert(pvar.clone(), Ty::ArgParser(ni));
                        return Ok(());
                    }
                }
            }
        }
        if let Expr::Call { name, args, kwargs } = e {
            if name == "print" {
                let rich_print = matches!(self.modules.symbols.get("print"), Some((m, _)) if m.as_str() == "rich");
                let mut parts = Vec::new();
                for a in args {
                    let v = self.render_value(a)?;
                    if rich_print {
                        parts.push(format!("__qrich_strip_markup(&({}))", v));
                    } else {
                        parts.push(v);
                    }
                }
                let mut sep = " ".to_string();
                let mut end = "\\n".to_string();
                let mut to_stderr = false;
                for (k, v) in kwargs {
                    match k.as_str() {
                        "sep" => {
                            if let Expr::Str(s) = v {
                                sep = s.clone();
                            } else {
                                return Err("print(sep=...) only supports a string literal".to_string());
                            }
                        }
                        "end" => {
                            if let Expr::Str(s) = v {
                                end = s.clone();
                            } else {
                                return Err("print(end=...) only supports a string literal".to_string());
                            }
                        }
                        "file" => {
                            let ft = self.expr_ty(v)?;
                            if ft != Ty::Stderr {
                                return Err("print(file=...) only supports sys.stderr".to_string());
                            }
                            to_stderr = true;
                        }
                        other => {
                            if rich_print && matches!(other, "style" | "markup" | "highlight" | "justify" | "soft_wrap") {
                                continue;
                            }
                            return Err(format!("print() keyword '{}' is not supported", other));
                        }
                    }
                }
                let joined = if parts.is_empty() {
                    "String::new()".to_string()
                } else if sep == " " {
                    let fmt = vec!["{}"; parts.len()].join(" ");
                    format!("format!(\"{}\", {})", fmt, parts.join(", "))
                } else {
                    let mut fmt = String::new();
                    for (i, _) in parts.iter().enumerate() {
                        if i > 0 {
                            fmt.push_str(&escape_str_lit(&escape_fmt(&sep)));
                        }
                        fmt.push_str("{}");
                    }
                    format!("format!(\"{}\", {})", fmt, parts.join(", "))
                };
                if to_stderr {
                    if end == "\\n" {
                        self.line(&format!("eprintln!(\"{{}}\", {});", joined));
                    } else {
                        self.line(&format!(
                            "eprint!(\"{{}}{{}}\", {}, \"{}\");",
                            joined,
                            escape_str_lit(&end)
                        ));
                    }
                } else if end == "\\n" {
                    self.line(&format!("println!(\"{{}}\", {});", joined));
                } else {
                    self.line(&format!(
                        "print!(\"{{}}{{}}\", {}, \"{}\");",
                        joined,
                        escape_str_lit(&end)
                    ));
                }
                return Ok(());
            }
        }
        let _t = self.expr_ty(e)?;
        let code = self.gen_expr(e)?;
        self.line(&format!("let _ = {};", code));
        Ok(())
    }

    pub(crate) fn render_value(&mut self, e: &Expr) -> Result<String, String> {
        let t = self.expr_ty(e)?;
        if t == Ty::Unit {
            return Err("print() argument has no value".to_string());
        }
        if let Ty::Class(cname) = &t {
            let cname = cname.clone();
            return self.class_str_expr(e, &cname);
        }
        if t == Ty::File {
            return Err("printing a file object is not supported".to_string());
        }
        if matches!(t, Ty::CsvWriter) {
            return Err("printing a csv writer is not supported".to_string());
        }
        if t == Ty::Path {
            let c = self.gen_expr(e)?;
            return Ok(format!("({}).__str()", c));
        }
        if t == Ty::QVal {
            let code = self.gen_expr(e)?;
            return Ok(format!("__qval_str(&({}))", code));
        }
        let code = self.gen_expr(e)?;
        if t == Ty::Str {
            Ok(code)
        } else if t == Ty::Json {
            Ok(format!("__qjson_py(&({}))", code))
        } else {
            Ok(format!("__qrepr(&({}))", code))
        }
    }

    pub(crate) fn str_of_expr(&mut self, e: &Expr) -> Result<String, String> {
        let t = self.expr_ty(e)?;
        if t == Ty::Unit {
            return Err("expression has no value".to_string());
        }
        if let Ty::Class(cname) = &t {
            let cname = cname.clone();
            return self.class_str_expr(e, &cname);
        }
        if t == Ty::Path {
            let code = self.gen_expr(e)?;
            return Ok(format!("({}).__str()", code));
        }
        let code = self.gen_expr(e)?;
        match t {
            Ty::QVal => Ok(format!("__qval_str(&({}))", code)),
            Ty::Str => Ok(format!("({}).clone()", code)),
            Ty::Bool => Ok(format!("String::from(__qb({}))", code)),
            Ty::Float => Ok(format!("__qf({})", code)),
            Ty::Json => Ok(format!("__qjson_py(&({}))", code)),
            _ => Ok(format!("__qrepr(&({}))", code)),
        }
    }

    pub(crate) fn gen_synthetic_comp(
        &mut self,
        kind: &str,
        args: &[Expr],
    ) -> Result<String, String> {
        let is_dict = kind == "dict";
        let need = if is_dict { 5 } else { 4 };
        if args.len() != need {
            return Err("comprehension form is invalid".to_string());
        }
        let (vars_s, iter_e, cond_e, elem_a, elem_b) = if is_dict {
            let vs = match &args[3] {
                Expr::Str(s) => s.clone(),
                _ => return Err("comprehension variables form is invalid".to_string()),
            };
            (vs, &args[2], &args[4], Some(&args[0]), Some(&args[1]))
        } else {
            let vs = match &args[2] {
                Expr::Str(s) => s.clone(),
                _ => return Err("comprehension variables form is invalid".to_string()),
            };
            (vs, &args[1], &args[3], Some(&args[0]), None)
        };
        let vars: Vec<String> = vars_s
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if vars.is_empty() {
            return Err("comprehension needs a loop variable".to_string());
        }
        let is_range = matches!(iter_e, Expr::Call { name, kwargs, .. } if name == "range" && kwargs.is_empty());
        let (e_ty, iter_code): (Ty, String) = if is_range {
            let rargs = match iter_e {
                Expr::Call { args, .. } => args.clone(),
                _ => Vec::new(),
            };
            let mut c = Vec::new();
            for a in &rargs {
                if self.expr_ty(a)? != Ty::Int {
                    return Err("range() bounds must be integers".to_string());
                }
                c.push(self.gen_expr(a)?);
            }
            let code = match c.len() {
                1 => format!("__qrange(0, {}, 1)", c[0]),
                2 => format!("__qrange({}, {}, 1)", c[0], c[1]),
                3 => format!("__qrange({}, {}, {})", c[0], c[1], c[2]),
                _ => return Err("range() takes 1 to 3 arguments".to_string()),
            };
            (Ty::Int, code)
        } else {
            let ity = self.expr_ty(iter_e)?;
            let et = elem_type_of_iter(&ity)
                .ok_or_else(|| "comprehension needs an iterable".to_string())?;
            let code = self.to_vec_expr(iter_e, &ity)?;
            (et, code)
        };
        let mut bound: Vec<(String, Ty)> = Vec::new();
        if vars.len() == 1 {
            bound.push((vars[0].clone(), e_ty.clone()));
        } else if let Ty::Tuple(ts) = &e_ty {
            if ts.len() != vars.len() {
                return Err(format!(
                    "comprehension unpacks {} names from a {}-tuple",
                    vars.len(),
                    ts.len()
                ));
            }
            for (v, t) in vars.iter().zip(ts.iter()) {
                bound.push((v.clone(), t.clone()));
            }
        } else {
            return Err("comprehension tuple unpacking needs a tuple element".to_string());
        }
        let mut saved: Vec<(String, Option<Ty>)> = Vec::new();
        for (v, t) in &bound {
            saved.push((v.clone(), self.env.get(v).cloned()));
            self.env.insert(v.clone(), t.clone());
        }
        let cond_part = {
            let cc = self.gen_cond(cond_e)?;
            format!("if !({}) {{ continue; }} ", cc)
        };
        let pat = if vars.len() == 1 {
            vars[0].clone()
        } else {
            format!("({})", vars.join(", "))
        };
        if is_dict {
            let k_e = elem_a.unwrap();
            let v_e = elem_b.unwrap();
            let kt = self.expr_ty(k_e)?;
            let vt = self.expr_ty(v_e)?;
            if kt == Ty::Unit || vt == Ty::Unit {
                return Err("comprehension expression has no value".to_string());
            }
            let kc = self.gen_expr(k_e)?;
            let vc = self.gen_expr(v_e)?;
            let kk = self.copy_val(&kt, kc);
            let vv = self.copy_val(&vt, vc);
            for (v, old) in saved {
                match old {
                    Some(t) => {
                        self.env.insert(v, t);
                    }
                    None => {
                        self.env.remove(&v);
                    }
                }
            }
            let d = self.fresh("__dc");
            Ok(format!(
                "{{ let mut {}: HashMap<{}, {}> = HashMap::new(); for {} in {} {{ {} {}.insert({}, {}); }} {} }}",
                d,
                kt.rust(),
                vt.rust(),
                pat,
                iter_code,
                cond_part,
                d,
                kk,
                vv,
                d
            ))
        } else {
            let el_e = elem_a.unwrap();
            if let Some(inner) = splat_src(el_e) {
                let ity = self.expr_ty(inner)?;
                let et_out = match &ity {
                    Ty::Set(e) | Ty::List(e) => (**e).clone(),
                    Ty::Str => Ty::Str,
                    _ => return Err("starred comprehension item needs a set or list".to_string()),
                };
                let ic = self.to_vec_expr(inner, &ity)?;
                for (v, old) in saved {
                    match old {
                        Some(t) => { self.env.insert(v, t); }
                        None => { self.env.remove(&v); }
                    }
                }
                let d = self.fresh("__dc");
                return Ok(format!(
                    "{{ let mut {}: BTreeSet<{}> = BTreeSet::new(); for {} in {} {{ {} for __sx in {} {{ {}.insert(__sx); }} }} {} }}",
                    d, et_out.rust(), pat, iter_code, cond_part, ic, d, d
                ));
            }
            let et_out = self.expr_ty(el_e)?;
            if et_out == Ty::Unit {
                return Err("comprehension expression has no value".to_string());
            }
            let ec = self.gen_expr(el_e)?;
            let ev = self.copy_val(&et_out, ec);
            for (v, old) in saved {
                match old {
                    Some(t) => {
                        self.env.insert(v, t);
                    }
                    None => {
                        self.env.remove(&v);
                    }
                }
            }
            let d = self.fresh("__dc");
            Ok(format!(
                "{{ let mut {}: BTreeSet<{}> = BTreeSet::new(); for {} in {} {{ {} {}.insert({}); }} {} }}",
                d,
                et_out.rust(),
                pat,
                iter_code,
                cond_part,
                d,
                ev,
                d
            ))
        }
    }

    pub(crate) fn gen_comp_chain(
        &mut self,
        name: &str,
        args: &[Expr],
    ) -> Result<String, String> {
        let is_dict = name == "__qantara_dictcomp_chain";
        let is_list = name == "__qantara_listcomp_chain";
        let prefix = if is_dict { 2 } else { 1 };
        if args.len() <= prefix || (args.len() - prefix) % 3 != 0 {
            return Err("comprehension form is invalid".to_string());
        }
        struct ClauseCode {
            pat: String,
            iter_code: String,
            cond_part: String,
        }
        let mut code_clauses: Vec<ClauseCode> = Vec::new();
        let mut saved_all: Vec<(String, Option<Ty>)> = Vec::new();
        let mut i = prefix;
        let mut build_err: Option<String> = None;
        while i < args.len() {
            let vars_s = match &args[i] {
                Expr::Str(s) => s.clone(),
                _ => {
                    build_err = Some("comprehension variables form is invalid".to_string());
                    break;
                }
            };
            let iter_e = &args[i + 1];
            let cond_e = &args[i + 2];
            let is_range = matches!(iter_e, Expr::Call { name, kwargs, .. } if name == "range" && kwargs.is_empty());
            let iter_res: Result<(Ty, String), String> = if is_range {
                let rargs = match iter_e {
                    Expr::Call { args, .. } => args.clone(),
                    _ => Vec::new(),
                };
                let mut c = Vec::new();
                let mut rerr = None;
                for a in &rargs {
                    match self.expr_ty(a) {
                        Ok(t) if t == Ty::Int => {}
                        _ => {
                            rerr = Some("range() bounds must be integers".to_string());
                            break;
                        }
                    }
                    match self.gen_expr(a) {
                        Ok(x) => c.push(x),
                        Err(e) => {
                            rerr = Some(e);
                            break;
                        }
                    }
                }
                if let Some(e) = rerr {
                    Err(e)
                } else {
                    let code = match c.len() {
                        1 => format!("__qrange(0, {}, 1)", c[0]),
                        2 => format!("__qrange({}, {}, 1)", c[0], c[1]),
                        3 => format!("__qrange({}, {}, {})", c[0], c[1], c[2]),
                        _ => return Err("range() takes 1 to 3 arguments".to_string()),
                    };
                    Ok((Ty::Int, code))
                }
            } else {
                match self.expr_ty(iter_e) {
                    Ok(ity) => match elem_type_of_iter(&ity) {
                        Some(et) => match self.to_vec_expr(iter_e, &ity) {
                            Ok(code) => Ok((et, code)),
                            Err(e) => Err(e),
                        },
                        None => Err("comprehension needs an iterable".to_string()),
                    },
                    Err(e) => Err(e),
                }
            };
            let (e_ty, iter_code) = match iter_res {
                Ok(v) => v,
                Err(e) => {
                    build_err = Some(e);
                    break;
                }
            };
            let vars: Vec<String> = vars_s
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if vars.is_empty() {
                build_err = Some("comprehension needs a loop variable".to_string());
                break;
            }
            let mut bound: Vec<(String, Ty)> = Vec::new();
            if vars.len() == 1 {
                bound.push((vars[0].clone(), e_ty.clone()));
            } else if let Ty::Tuple(ts) = &e_ty {
                if ts.len() != vars.len() {
                    build_err = Some(format!(
                        "comprehension unpacks {} names from a {}-tuple",
                        vars.len(),
                        ts.len()
                    ));
                    break;
                }
                for (v, t) in vars.iter().zip(ts.iter()) {
                    bound.push((v.clone(), t.clone()));
                }
            } else {
                build_err = Some("comprehension tuple unpacking needs a tuple element".to_string());
                break;
            }
            for (v, t) in &bound {
                saved_all.push((v.clone(), self.env.get(v).cloned()));
                self.env.insert(v.clone(), t.clone());
            }
            let cond_part = match self.gen_cond(cond_e) {
                Ok(cc) => format!("if !({}) {{ continue; }} ", cc),
                Err(e) => {
                    build_err = Some(e);
                    break;
                }
            };
            let pat = if vars.len() == 1 {
                vars[0].clone()
            } else {
                format!("({})", vars.join(", "))
            };
            code_clauses.push(ClauseCode {
                pat,
                iter_code,
                cond_part,
            });
            i += 3;
        }
        let res: Result<String, String> = if let Some(e) = build_err {
            Err(e)
        } else if is_dict {
            (|| -> Result<String, String> {
                let kt = self.expr_ty(&args[0])?;
                let vt = self.expr_ty(&args[1])?;
                if kt == Ty::Unit || vt == Ty::Unit {
                    return Err("comprehension expression has no value".to_string());
                }
                let kc = self.gen_expr(&args[0])?;
                let vc = self.gen_expr(&args[1])?;
                let kk = self.copy_val(&kt, kc);
                let vv = self.copy_val(&vt, vc);
                let d = self.fresh("__dc");
                let mut inner = format!("{}.insert({}, {});", d, kk, vv);
                for c in code_clauses.iter().rev() {
                    inner = format!(
                        "for {} in {} {{ {} {} }}",
                        c.pat, c.iter_code, c.cond_part, inner
                    );
                }
                Ok(format!(
                    "{{ let mut {}: HashMap<{}, {}> = HashMap::new(); {} {} }}",
                    d,
                    kt.rust(),
                    vt.rust(),
                    inner,
                    d
                ))
            })()
        } else if is_list {
            (|| -> Result<String, String> {
                let et_out = self.expr_ty(&args[0])?;
                if et_out == Ty::Unit {
                    return Err("comprehension expression has no value".to_string());
                }
                let ec = self.gen_expr(&args[0])?;
                let ev = self.copy_val(&et_out, ec);
                let d = self.fresh("__lc");
                let mut inner = format!("{}.push({});", d, ev);
                for c in code_clauses.iter().rev() {
                    inner = format!(
                        "for {} in {} {{ {} {} }}",
                        c.pat, c.iter_code, c.cond_part, inner
                    );
                }
                Ok(format!(
                    "{{ let mut {}: Vec<{}> = Vec::new(); {} {} }}",
                    d,
                    et_out.rust(),
                    inner,
                    d
                ))
            })()
        } else {
            (|| -> Result<String, String> {
                let et_out = self.expr_ty(&args[0])?;
                if et_out == Ty::Unit {
                    return Err("comprehension expression has no value".to_string());
                }
                let ec = self.gen_expr(&args[0])?;
                let ev = self.copy_val(&et_out, ec);
                let d = self.fresh("__dc");
                let mut inner = format!("{}.insert({});", d, ev);
                for c in code_clauses.iter().rev() {
                    inner = format!(
                        "for {} in {} {{ {} {} }}",
                        c.pat, c.iter_code, c.cond_part, inner
                    );
                }
                Ok(format!(
                    "{{ let mut {}: BTreeSet<{}> = BTreeSet::new(); {} {} }}",
                    d,
                    et_out.rust(),
                    inner,
                    d
                ))
            })()
        };
        for (v, old) in saved_all.into_iter().rev() {
            match old {
                Some(t) => {
                    self.env.insert(v, t);
                }
                None => {
                    self.env.remove(&v);
                }
            }
        }
        res
    }

    pub(crate) fn gen_expr(&mut self, e: &Expr) -> Result<String, String> {
        match e {
            Expr::Int(n) => Ok(format!("{}i64", n)),
            Expr::Float(f) => Ok(format!("{:?}", f)),
            Expr::Str(s) => Ok(format!("String::from({:?})", s)),
            Expr::Bool(b) => Ok(if *b {
                "true".to_string()
            } else {
                "false".to_string()
            }),
            Expr::None => Err("None is only supported in 'is None' comparisons".to_string()),
            Expr::Name(n) => {
                if n == "__file__" {
                    return Ok(format!("String::from({:?})", self.source_label));
                }
                if n == "__name__" {
                    return Ok("String::from(\"__main__\")".to_string());
                }
                if n == "self" && self.cur_class.is_some() {
                    return Err("'self' must be used with an attribute or method".to_string());
                }
                if self.module_consts.contains_key(n) && !self.declared.contains(n) {
                    return Ok(format!("__QCONST_{}", n));
                }
                if !self.env.contains_key(n) {
                    if let Some((module, symbol)) = self.modules.symbols.get(n).cloned() {
                        if module_attr_ty(&module, &symbol).is_ok() {
                            return self.module_attr_code(&module, &symbol);
                        }
                    }
                }
                if self.ref_params.contains(n) {
                    return Ok(format!("(*{})", n));
                }
                Ok(n.clone())
            }
            Expr::Lambda { .. } => Err(
                "lambda is only supported directly as key= for sorted() or as an argument to map()/filter()"
                    .to_string(),
            ),
            Expr::FStr(parts) => {
                let tmp = self.fresh("__fs");
                let mut out = format!("{{ let mut {} = String::new();", tmp);
                for p in parts {
                    match p {
                        FStrPart::Lit(s) => {
                            out.push_str(&format!(
                                " {}.push_str({:?});",
                                tmp, s
                            ));
                        }
                        FStrPart::Expr { expr, spec } => {
                            let push = self.push_value_str(expr, spec.as_deref(), &tmp)?;
                            out.push(' ');
                            out.push_str(&push);
                        }
                    }
                }
                out.push_str(&format!(" {} }}", tmp));
                Ok(out)
            }
            Expr::Tuple(items) => {
                if items.iter().any(|it| splat_src(it).is_some()) {
                    let t = self.expr_ty(e)?;
                    let inner = match &t {
                        Ty::List(i) => (**i).clone(),
                        _ => return Err("internal tuple splat type error".to_string()),
                    };
                    return self.gen_splat_seq("list", items, &inner);
                }
                let mut parts = Vec::new();
                for it in items {
                    let t = self.expr_ty(it)?;
                    if t == Ty::Lambda {
                        parts.push("()".to_string());
                        continue;
                    }
                    let code = self.gen_expr(it)?;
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
            Expr::Set(items) => {
                let t = self.expr_ty(e)?;
                let elem = match &t {
                    Ty::Set(inner) => (**inner).clone(),
                    _ => return Err("internal set type error".to_string()),
                };
                if items.iter().any(|it| splat_src(it).is_some()) {
                    return self.gen_splat_seq("set", items, &elem);
                }
                let s = self.fresh("__s");
                let mut out = format!(
                    "{{ let mut {}: BTreeSet<{}> = BTreeSet::new();",
                    s,
                    elem.rust()
                );
                for it in items {
                    let code = self.gen_expr(it)?;
                    let v = self.copy_val(&elem, code);
                    out.push_str(&format!(" {}.insert({});", s, v));
                }
                out.push_str(&format!(" {} }}", s));
                Ok(out)
            }
            Expr::List(items) => {
                let t = self.expr_ty(e)?;
                let inner = match &t {
                    Ty::List(i) => (**i).clone(),
                    _ => return Err("internal list type error".to_string()),
                };
                if items.iter().any(|it| splat_src(it).is_some()) {
                    return self.gen_splat_seq("list", items, &inner);
                }
                let mut parts = Vec::new();
                for it in items {
                    let at = self.expr_ty(it)?;
                    let code = self.gen_expr(it)?;
                    parts.push(self.coerce_value(&inner, &at, code, "list item")?);
                }
                Ok(format!("vec![{}]", parts.join(", ")))
            }
            Expr::Dict(pairs) => {
                let ty = self.expr_ty(e)?;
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
                    if let Some(src) = dict_splat_src(k) {
                        let st = self.expr_ty(src)?;
                        let sc = self.gen_expr(src)?;
                        match &st {
                            Ty::Dict(sk, sv) | Ty::DefaultDict(sk, sv)
                                if **sk == kt && **sv == vt =>
                            {
                                out.push_str(&format!(" {}.extend(({}).clone());", d, sc));
                            }
                            Ty::Dict(sk, sv) | Ty::DefaultDict(sk, sv)
                                if **sk == kt
                                    && vt == Ty::QVal
                                    && crate::types::is_prim_or_qval(sv) =>
                            {
                                let wrap = self.qval_wrap_value(
                                    "value",
                                    sv,
                                    "(__v).clone()".to_string(),
                                )?;
                                out.push_str(&format!(
                                    " for (__k, __v) in ({}).clone() {{ {}.insert(__k, {}); }}",
                                    sc, d, wrap
                                ));
                            }
                            _ => {
                                return Err(
                                    "** in a dict literal needs a matching dict".to_string()
                                )
                            }
                        }
                        continue;
                    }
                    let kc = self.gen_expr(k)?;
                    let kk = self.copy_val(&kt, kc);
                    let vc = self.gen_expr(v)?;
                    let at = self.expr_ty(v)?;
                    let vv = self.coerce_value(&vt, &at, vc, "dict value")?;
                    out.push_str(&format!(" {}.insert({}, {});", d, kk, vv));
                }
                out.push_str(&format!(" {} }}", d));
                Ok(out)
            }
            Expr::ListComp { elem, var, iter, cond } => {
                let is_range = matches!(&**iter, Expr::Call { name, kwargs, .. } if name == "range" && kwargs.is_empty());
                let (elem_ty, iter_code): (Ty, String) = if is_range {
                    let args = match &**iter {
                        Expr::Call { args, .. } => args.clone(),
                        _ => Vec::new(),
                    };
                    let mut c = Vec::new();
                    for a in &args {
                        let t = self.expr_ty(a)?;
                        if t != Ty::Int {
                            return Err("range() bounds must be integers".to_string());
                        }
                        c.push(self.gen_expr(a)?);
                    }
                    let code = match c.len() {
                        1 => format!("__qrange(0, {}, 1)", c[0]),
                        2 => format!("__qrange({}, {}, 1)", c[0], c[1]),
                        3 => format!("__qrange({}, {}, {})", c[0], c[1], c[2]),
                        _ => return Err("range() takes 1 to 3 arguments".to_string()),
                    };
                    (Ty::Int, code)
                } else {
                    let ity = self.expr_ty(iter)?;
                    let et = elem_type_of_iter(&ity)
                        .ok_or_else(|| "list comprehension needs an iterable".to_string())?;
                    let code = self.to_vec_expr(iter, &ity)?;
                    (et, code)
                };
                let vars: Vec<String> = var
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if vars.is_empty() {
                    return Err("comprehension needs a loop variable".to_string());
                }
                let mut bound: Vec<(String, Ty)> = Vec::new();
                if vars.len() == 1 {
                    bound.push((vars[0].clone(), elem_ty.clone()));
                } else if let Ty::Tuple(ts) = &elem_ty {
                    if ts.len() != vars.len() {
                        return Err(format!(
                            "comprehension unpacks {} names from a {}-tuple",
                            vars.len(),
                            ts.len()
                        ));
                    }
                    for (v, t) in vars.iter().zip(ts.iter()) {
                        bound.push((v.clone(), t.clone()));
                    }
                } else {
                    return Err("comprehension tuple unpacking needs a tuple element".to_string());
                }
                let mut saved: Vec<(String, Option<Ty>)> = Vec::new();
                for (v, t) in &bound {
                    saved.push((v.clone(), self.env.get(v).cloned()));
                    self.env.insert(v.clone(), t.clone());
                }
                let elem_ty_out = self.expr_ty(elem)?;
                if elem_ty_out == Ty::Unit {
                    return Err("list comprehension element has no value".to_string());
                }
                let cond_part = if let Some(c) = cond {
                    let cc = self.gen_cond(c)?;
                    format!("if !({}) {{ continue; }} ", cc)
                } else {
                    String::new()
                };
                let elem_code = self.gen_expr(elem)?;
                let pushed = self.copy_val(&elem_ty_out, elem_code);
                for (v, old) in saved {
                    match old {
                        Some(t) => {
                            self.env.insert(v, t);
                        }
                        None => {
                            self.env.remove(&v);
                        }
                    }
                }
                let lc = self.fresh("__lc");
                let pat = if vars.len() == 1 {
                    vars[0].clone()
                } else {
                    format!("({})", vars.join(", "))
                };
                Ok(format!(
                    "{{ let mut {}: Vec<{}> = Vec::new(); for {} in {} {{ {} {}.push({}); }} {} }}",
                    lc,
                    elem_ty_out.rust(),
                    pat,
                    iter_code,
                    cond_part,
                    lc,
                    pushed,
                    lc
                ))
            }
            Expr::Bin { op, l, r } => {
                let lt = self.expr_ty(l)?;
                let rt = self.expr_ty(r)?;
                let a = self.gen_expr(l)?;
                let b = self.gen_expr(r)?;
                if lt == Ty::QVal || rt == Ty::QVal {
                    let helper = match op {
                        BinOp::Add => "__qval_add",
                        BinOp::Sub => "__qval_sub",
                        BinOp::Mul => "__qval_mul",
                        BinOp::Div => "__qval_div",
                        BinOp::FloorDiv => "__qval_floordiv",
                        BinOp::Mod => "__qval_mod",
                        BinOp::Pow => "__qval_pow",
                        BinOp::MatMul => return Err("matrix multiplication '@' is not supported".to_string()),
                        _ => {
                            return Err(
                                "bitwise operators are not supported on dynamic values (QVal)"
                                    .to_string(),
                            )
                        }
                    };
                    let ar = self.qval_ref(&lt, &a);
                    let br = self.qval_ref(&rt, &b);
                    return Ok(format!("{}({}, {})", helper, ar, br));
                }
                match op {
                    BinOp::Div => {
                        if let Ty::Class(cn) = &lt {
                            if self.classes.get(cn).map(|c| c.methods.contains_key("__truediv__")).unwrap_or(false) {
                                return self.gen_method_call(l, "__truediv__", &[ (**r).clone() ], &[]);
                            }
                        }
                        if lt == Ty::Path && rt == Ty::Str {
                            Ok(format!("__qpath_div(&({}), &({}))", a, b))
                        } else if lt == Ty::Path && rt == Ty::Path {
                            Ok(format!("__qpath_div(&({}), &(({}).__str()))", a, b))
                        } else {
                            Ok(format!(
                                "__qdiv({}, {})",
                                as_f64_code(&lt, &a),
                                as_f64_code(&rt, &b)
                            ))
                        }
                    }
                    BinOp::FloorDiv => Ok(format!(
                        "__qfloordiv({}, {})",
                        as_i64_code(&lt, &a),
                        as_i64_code(&rt, &b)
                    )),
                    BinOp::Pow => {
                        let out_ty = self.expr_ty(e)?;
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
                    BinOp::MatMul => Err("matrix multiplication '@' is not supported".to_string()),
                    BinOp::BitOr | BinOp::BitAnd | BinOp::BitXor => {
                        if matches!(lt, Ty::Int | Ty::Bool) && matches!(rt, Ty::Int | Ty::Bool) {
                            let sym = match op {
                                BinOp::BitOr => "|",
                                BinOp::BitAnd => "&",
                                _ => "^",
                            };
                            return Ok(format!("((({}) as i64) {} (({}) as i64))", a, sym, b));
                        }
                        let bvar = self.fresh("__sb");
                        match op {
                            BinOp::BitOr => Ok(format!(
                                "{{ let __sb = ({}).clone(); let mut __sa = ({}).clone(); __sa.extend(__sb.iter().cloned()); __sa }}",
                                b, a
                            )),
                            BinOp::BitAnd => Ok(format!(
                                "{{ let {} = ({}).clone(); let mut __sa = ({}).clone(); __sa.retain(|__x| {}.contains(__x)); __sa }}",
                                bvar, b, a, bvar
                            )),
                            _ => Ok(format!(
                                "{{ let {} = ({}).clone(); let __sa = ({}).clone(); let mut __oa = __sa.clone(); __oa.retain(|__x| !{}.contains(__x)); let mut __ob = {}.clone(); __ob.retain(|__x| !__sa.contains(__x)); __oa.extend(__ob.into_iter()); __oa }}",
                                bvar, b, a, bvar, bvar
                            )),
                        }
                    }
                    BinOp::Mod => {
                        if lt == Ty::Str {
                            let tmpl = match &**l {
                                Expr::Str(s) => s.clone(),
                                _ => return Err("% formatting needs a literal string on the left".to_string()),
                            };
                            self.emit_percent_format(&tmpl, r)
                        } else if arith_kind_int(&lt) && arith_kind_int(&rt) {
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
                        if let (Ty::Counter(_), Ty::Counter(_)) = (&lt, &rt) {
                            return Ok(format!(
                                "{{ let mut __ca: HashMap<_, i64> = ({}).clone(); for (__k, __v) in ({}).iter() {{ *__ca.entry(__k.clone()).or_insert(0) += *__v; }} __ca.retain(|_, __v| *__v > 0); __ca }}",
                                a, b
                            ));
                        }
                        if lt == Ty::Str && rt == Ty::Str {
                            Ok(format!("format!(\"{{}}{{}}\", {}, {})", a, b))
                        } else if let Ty::List(inner) = &lt {
                            let _ = inner;
                            Ok(format!(
                                "{{ let mut __l = ({}).clone(); __l.extend(({}).clone()); __l }}",
                                a, b
                            ))
                        } else if (lt == Ty::Date || lt == Ty::DateTime) && rt == Ty::TimeDelta {
                            let f = if lt == Ty::Date { "__qdate_add" } else { "__qdt_add" };
                            Ok(format!("{}({}, {})", f, a, b))
                        } else if lt == Ty::TimeDelta && rt == Ty::Date {
                            Ok(format!("__qdate_add({}, {})", b, a))
                        } else if lt == Ty::TimeDelta && rt == Ty::DateTime {
                            Ok(format!("__qdt_add({}, {})", b, a))
                        } else if lt == Ty::TimeDelta && rt == Ty::TimeDelta {
                            Ok(format!("__qtd_add({}, {})", a, b))
                        } else if is_num_arith(&lt) && is_num_arith(&rt) {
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
                            Err(format!("unsupported binary + between {:?} and {:?}", lt, rt))
                        }
                    }
                    BinOp::Sub => {
                        if let (Ty::Counter(_), Ty::Counter(_)) = (&lt, &rt) {
                            return Ok(format!(
                                "{{ let mut __ca: HashMap<_, i64> = ({}).clone(); for (__k, __v) in ({}).iter() {{ *__ca.entry(__k.clone()).or_insert(0) -= *__v; }} __ca.retain(|_, __v| *__v > 0); __ca }}",
                                a, b
                            ));
                        }
                        if let Ty::Set(_) = &lt {
                            Ok(format!(
                                "{{ let __so = ({}).clone(); let mut __su = ({}).clone(); __su.retain(|__x| !__so.contains(__x)); __su }}",
                                b, a
                            ))
                        } else if lt == Ty::Date && rt == Ty::Date {
                            Ok(format!("__qdate_diff({}, {})", a, b))
                        } else if lt == Ty::DateTime && rt == Ty::DateTime {
                            Ok(format!("__qdt_diff({}, {})", a, b))
                        } else if lt == Ty::Date && rt == Ty::TimeDelta {
                            Ok(format!("__qdate_sub_td({}, {})", a, b))
                        } else if lt == Ty::DateTime && rt == Ty::TimeDelta {
                            Ok(format!("__qdt_sub_td({}, {})", a, b))
                        } else if lt == Ty::TimeDelta && rt == Ty::TimeDelta {
                            Ok(format!("__qtd_sub({}, {})", a, b))
                        } else if is_num_arith(&lt) && is_num_arith(&rt) {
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
                            Err(format!("unsupported binary - between {:?} and {:?}", lt, rt))
                        }
                    }
                    BinOp::Mul => {
                        if lt == Ty::Str && rt == Ty::Int {
                            Ok(format!("__qstr_repeat(&({}), {})", a, b))
                        } else if lt == Ty::Int && rt == Ty::Str {
                            Ok(format!("__qstr_repeat(&({}), {})", b, a))
                        } else if matches!(lt, Ty::List(_)) && rt == Ty::Int {
                            Ok(format!("__qlist_repeat(&({}), {})", a, b))
                        } else if lt == Ty::Int && matches!(rt, Ty::List(_)) {
                            Ok(format!("__qlist_repeat(&({}), {})", b, a))
                        } else if lt == Ty::TimeDelta && rt == Ty::Int {
                            Ok(format!("__qtd_mul({}, {})", a, b))
                        } else if is_num_arith(&lt) && is_num_arith(&rt) {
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
                            Err(format!("unsupported binary * between {:?} and {:?}", lt, rt))
                        }
                    }
                }
            }
            Expr::BoolOp { op, l, r } => {
                let out_ty = self.expr_ty(e)?;
                let sym = match op {
                    BoolOp::And => "&&",
                    BoolOp::Or => "||",
                };
                if out_ty == Ty::Bool {
                    let a = self.gen_cond(l)?;
                    let b = self.gen_cond(r)?;
                    Ok(format!("({} {} {})", a, sym, b))
                } else {
                    let lt = self.expr_ty(l)?;
                    let rt = self.expr_ty(r)?;
                    let a = self.gen_expr(l)?;
                    let b = self.gen_expr(r)?;
                    let a = if out_ty == Ty::QVal {
                        self.qval_wrap_value("logical value", &lt, a)?
                    } else {
                        self.copy_val(&out_ty, a)
                    };
                    let b = if out_ty == Ty::QVal {
                        self.qval_wrap_value("logical value", &rt, b)?
                    } else {
                        self.copy_val(&out_ty, b)
                    };
                    let lv = self.fresh("__lv");
                    match op {
                        BoolOp::And => Ok(format!(
                            "{{ let {} = ({}); if __qtruthy(&{}) {{ ({}) }} else {{ {} }} }}",
                            lv, a, lv, b, lv
                        )),
                        BoolOp::Or => Ok(format!(
                            "{{ let {} = ({}); if __qtruthy(&{}) {{ {} }} else {{ ({}) }} }}",
                            lv, a, lv, lv, b
                        )),
                    }
                }
            }
            Expr::Unary { op, e } => match op {
                UnOp::Not => {
                    let v = self.gen_cond(e)?;
                    Ok(format!("(!({}))", v))
                }
                UnOp::Neg => {
                    let t = self.expr_ty(e)?;
                    if let Ty::Class(cn) = &t {
                        if self.classes.get(cn).map(|c| c.methods.contains_key("__neg__")).unwrap_or(false) {
                            return self.gen_method_call(e, "__neg__", &[], &[]);
                        }
                    }
                    let v = self.gen_expr(e)?;
                    if t == Ty::QVal {
                        return Ok(format!("__qval_neg(&({}))", v));
                    }
                    match t {
                        Ty::Bool => Ok(format!("(-(({}) as i64))", v)),
                        Ty::Int => Ok(format!("__qneg({})", v)),
                        _ => Ok(format!("(-({}))", v)),
                    }
                }
                UnOp::BitNot => {
                    let t = self.expr_ty(e)?;
                    let v = self.gen_expr(e)?;
                    match t {
                        Ty::Int => Ok(format!("(!({}))", v)),
                        Ty::Bool => Ok(format!("(!(({}) as i64))", v)),
                        _ => Err("~ needs an integer".to_string()),
                    }
                }
            },
            Expr::Compare { op, l, r } => self.gen_compare(*op, l, r),
            Expr::Index { obj, idx } => {
                let ot = self.expr_ty(obj)?;
                let it = self.expr_ty(idx)?;
                let o = self.gen_expr(obj)?;
                match ot {
                    Ty::List(inner) => {
                        if it == Ty::Slice {
                            let sl = self.gen_expr(idx)?;
                            let sv = self.fresh("__sl");
                            let src = self.fresh("__src");
                            let id = self.fresh("__idx");
                            Ok(format!(
                                "{{ let {} = {}; let {} = ({}).clone(); let {} = __qslice({}.len(), {}.start, {}.stop, {}.step); {}.into_iter().map(|__i| {}[__i].clone()).collect::<Vec<{}>>() }}",
                                sv, sl, src, o, id, src, sv, sv, sv, id, src, inner.rust()
                            ))
                        } else {
                            let i = self.gen_expr(idx)?;
                            let tname = self.fresh("__ix");
                            Ok(format!(
                                "{{ let {} = &({}); (*{})[__qidx({}.len(), {})].clone() }}",
                                tname, o, tname, tname, i
                            ))
                        }
                    }
                    Ty::Deque(_) => {
                        let i = self.gen_expr(idx)?;
                        let d = self.fresh("__dq");
                        Ok(format!(
                            "{{ let {} = ({}).clone(); {}[__qidx({}.len(), {})].clone() }}",
                            d, o, d, d, i
                        ))
                    }
                    Ty::Dict(kty, _) => {
                        let k = self.gen_expr(idx)?;
                        let k = if it == Ty::QVal && *kty != Ty::QVal {
                            match *kty {
                                Ty::Str => format!("__qval_str(&({}))", k),
                                Ty::Int => format!("__qval_int_of(&({})).unwrap()", k),
                                Ty::Float => format!("__qval_float_of(&({})).unwrap()", k),
                                Ty::Bool => format!("__qval_truthy(&({}))", k),
                                _ => k,
                            }
                        } else { k };
                        Ok(format!(
                            "({}).get(&({})).cloned().unwrap_or_else(|| panic!(\"key not found\"))",
                            o, k
                        ))
                    }
                    Ty::DefaultDict(_, v) => {
                        let k = self.gen_expr(idx)?;
                        let def = v
                            .default_rust()
                            .ok_or_else(|| "defaultdict value has no default".to_string())?;
                        if let Expr::Name(n) = obj.as_ref() {
                            let kn = self.fresh("__dk");
                            let en = self.fresh("__de");
                            Ok(format!(
                                "{{ let {} = ({}).clone(); let {} = {}.entry({}).or_insert({}); (*{}).clone() }}",
                                kn, k, en, n, kn, def, en
                            ))
                        } else {
                            Ok(format!(
                                "({}).get(&({})).cloned().unwrap_or({})",
                                o, k, def
                            ))
                        }
                    }
                    Ty::Counter(_) => {
                        let k = self.gen_expr(idx)?;
                        Ok(format!("({}).get(&({})).cloned().unwrap_or(0i64)", o, k))
                    }
                    Ty::Shim(ref shim) if shim == "QFlaskConfig" => {
                        let k = self.gen_expr(idx)?;
                        let kk = if it == Ty::QVal { format!("__qval_str(&({}))", k) } else { k };
                        Ok(format!("__qfc_get(&({}), &({}))", o, kk))
                    }
                    Ty::Shim(ref shim) if shim == "QBsTag" => {
                        if it != Ty::Str && it != Ty::QVal {
                            return Err("bs4 tag index must be an attribute name string".to_string());
                        }
                        let k = self.gen_expr(idx)?;
                        let kk = if it == Ty::QVal { format!("__qval_str(&({}))", k) } else { k };
                        Ok(format!("__qbs_get(&({}), &({}))", o, kk))
                    }
                    Ty::Str => {
                        if it == Ty::Slice {
                            let sl = self.gen_expr(idx)?;
                            let sv = self.fresh("__sl");
                            let cs = self.fresh("__cs");
                            let id = self.fresh("__idx");
                            Ok(format!(
                                "{{ let {} = {}; let {}: Vec<char> = ({}).chars().collect(); let {} = __qslice({}.len(), {}.start, {}.stop, {}.step); {}.into_iter().map(|__i| {}[__i]).collect::<String>() }}",
                                sv, sl, cs, o, id, cs, sv, sv, sv, id, cs
                            ))
                        } else {
                            let i = self.gen_expr(idx)?;
                            let s = self.fresh("__sv");
                            Ok(format!(
                                "{{ let {}: Vec<char> = ({}) .chars().collect(); {}[__qidx({}.len(), {})].to_string() }}",
                                s, o, s, s, i
                            ))
                        }
                    }
                    Ty::Tuple(ts) => {
                        let n = match idx.as_ref() {
                            Expr::Int(n) => {
                                let idx2 = if *n < 0 { ts.len() as i64 + *n } else { *n };
                                if idx2 < 0 || idx2 as usize >= ts.len() {
                                    return Err("tuple index out of range".to_string());
                                }
                                idx2 as usize
                            }
                            _ => return Err("tuple index must be an integer literal".to_string()),
                        };
                        Ok(format!("({}).{}", o, n))
                    }
                    Ty::Class(cname) => {
                        let info = self
                            .classes
                            .get(&cname)
                            .cloned()
                            .ok_or_else(|| format!("unknown class '{}'", cname))?;
                        if !info.consts.iter().any(|(n, _, _)| n == "_fields") {
                            return Err("indexing a non-container value".to_string());
                        }
                        let fields = info.field_order.clone();
                        if let Expr::Int(n) = idx.as_ref() {
                            let mut idx2 = *n;
                            if idx2 < 0 {
                                idx2 += fields.len() as i64;
                            }
                            if idx2 < 0 || idx2 as usize >= fields.len() {
                                return Err("namedtuple index out of range".to_string());
                            }
                            let f = &fields[idx2 as usize];
                            Ok(format!("({}).borrow().{}.clone()", o, member_ident(f)))
                        } else {
                            let iv = self.gen_expr(idx)?;
                            let mut arms = Vec::new();
                            for (i, f) in fields.iter().enumerate() {
                                arms.push(format!(
                                    "{}usize => ({}).borrow().{}.clone()",
                                    i, o, member_ident(f)
                                ));
                            }
                            Ok(format!(
                                "{{ let __ni = __qidx({}usize, {}); match __ni {{ {}, _ => panic!(\"namedtuple index out of range\"), }} }}",
                                fields.len(),
                                iv,
                                arms.join(", ")
                            ))
                        }
                    }
                    Ty::QVal => {
                        if it == Ty::Str {
                            let k = self.gen_expr(idx)?;
                            let kref = self.qval_ref(&it, &k);
                            Ok(format!(
                                "{{ let __qo = &({}); let __qk = __qval_str({}); match __qo {{ QVal::Dict(__xs) => match __xs.iter().find(|(__kk, _)| __kk == &__qk) {{ Some((_, __v)) => __v.clone(), None => __qraise(\"KeyError\", __qk.clone()) }}, _ => __qraise(\"TypeError\", format!(\"'{{}}' object is not subscriptable\", __qval_typename(__qo))) }} }}",
                                o, kref
                            ))
                        } else {
                            let i = self.gen_expr(idx)?;
                            Ok(format!("__qval_index(&({}), {})", o, i))
                        }
                    }
                    Ty::Json => match it {
                        Ty::Str => {
                            let k = self.gen_expr(idx)?;
                            Ok(format!("({}).__get(&({}))", o, k))
                        }
                        _ => {
                            let i = self.gen_expr(idx)?;
                            Ok(format!("({}).__geti({})", o, i))
                        }
                    },
                    _ => Err("indexing is only supported for containers".to_string()),
                }
            }
            Expr::Slice { obj, start, stop, step } => {
                let ot = self.expr_ty(obj)?;
                let o = self.gen_expr(obj)?;
                let opt = |g: &mut Gen, x: &Option<Box<Expr>>, lbl: &str| -> Result<String, String> {
                    let _ = lbl;
                    match x {
                        None => Ok("None".to_string()),
                        Some(e) => {
                            let t = g.expr_ty(e)?;
                            if t != Ty::Int {
                                return Err("slice bounds must be integers".to_string());
                            }
                            let c = g.gen_expr(e)?;
                            Ok(format!("Some({})", c))
                        }
                    }
                };
                let sc = opt(self, start, "start")?;
                let ec = opt(self, stop, "stop")?;
                let tc = opt(self, step, "step")?;
                match ot {
                    Ty::List(inner) => {
                        let src = self.fresh("__src");
                        let id = self.fresh("__idx");
                        Ok(format!(
                            "{{ let {} = ({}).clone(); let {} = __qslice({}.len(), {}, {}, {}); {}.into_iter().map(|__i| {}[__i].clone()).collect::<Vec<{}>>() }}",
                            src, o, id, src, sc, ec, tc, id, src, inner.rust()
                        ))
                    }
                    Ty::Str => {
                        let cs = self.fresh("__cs");
                        let id = self.fresh("__idx");
                        Ok(format!(
                            "{{ let {}: Vec<char> = ({}).chars().collect(); let {} = __qslice({}.len(), {}, {}, {}); {}.into_iter().map(|__i| {}[__i]).collect::<String>() }}",
                            cs, o, id, cs, sc, ec, tc, id, cs
                        ))
                    }
                    _ => Err("slicing is only supported for lists and strings".to_string()),
                }
            }
            Expr::Attr { obj, name } => {
                if let Some(path) = path_name(e) {
                    if let Some((module, symbol)) = self.modules.resolve(&path) {
                        if let Ok(t) = module_attr_ty(&module, &symbol) {
                            let _ = t;
                            return self.module_attr_code(&module, &symbol);
                        }
                    }
                }
                if let Expr::Name(n) = &**obj {
                    if !self.env.contains_key(n) && n != "self" {
                        if let Some(info) = self.classes.get(n).cloned() {
                            if let Some((_, _, ce)) =
                                info.consts.iter().find(|(cn, _, _)| cn == name)
                            {
                                let ce = ce.clone();
                                return self.gen_expr(&ce);
                            }
                            if info.fields.iter().any(|(f, _)| f == name) {
                                return Err(format!(
                                    "'{}.{}' is an instance field; access it on an object",
                                    n, name
                                ));
                            }
                            if info.methods.contains_key(name) {
                                return Err(format!(
                                    "'{}.{}' is a method; call it with ()",
                                    n, name
                                ));
                            }
                            return Err(format!(
                                "class '{}' has no attribute '{}'",
                                n, name
                            ));
                        }
                    }
                    if n == "self" {
                        if let Some(map) = &self.init_field_values {
                            if let Some(v) = map.get(name) {
                                return Ok(v.clone());
                            }
                            return Err(format!(
                                "class __init__: 'self.{}' is used before it is assigned",
                                name
                            ));
                        }
                        let cname = self
                            .cur_class
                            .clone()
                            .ok_or_else(|| "'self' can only be used inside a class method".to_string())?;
                        let info = self
                            .classes
                            .get(&cname)
                            .cloned()
                            .ok_or_else(|| format!("unknown class '{}'", cname))?;
                        if let Some((_, _, ce)) = info.consts.iter().find(|(cn, _, _)| cn == name)
                        {
                            let ce = ce.clone();
                            return self.gen_expr(&ce);
                        }
                        if let Some(m) = info.methods.get(name) {
                            if m.is_property {
                                return Ok(format!("self.{}()", member_ident(name)));
                            }
                            return Err(format!("'{}' is a method; call it with ()", name));
                        }
                        if !info.fields.iter().any(|(n, _)| n == name) {
                            return Err(format!(
                                "class '{}' has no attribute '{}'",
                                cname, name
                            ));
                        }
                        return Ok(format!("self.{}.clone()", member_ident(name)));
                    }
                }
                let ot = self.expr_ty(obj)?;
                let o = self.gen_expr(obj)?;
                match ot {
                    Ty::Class(cname) => {
                        let info = self
                            .classes
                            .get(&cname)
                            .cloned()
                            .ok_or_else(|| format!("unknown class '{}'", cname))?;
                        if let Some((_, _, ce)) = info.consts.iter().find(|(cn, _, _)| cn == name)
                        {
                            let ce = ce.clone();
                            return self.gen_expr(&ce);
                        }
                        if let Some(m) = info.methods.get(name) {
                            if m.is_property {
                                let borrow = if m.mutates { "borrow_mut" } else { "borrow" };
                                return Ok(format!("({}).{}().{}()", o, borrow, member_ident(name)));
                            }
                            return Err(format!("'{}' is a method; call it with ()", name));
                        }
                        if !info.fields.iter().any(|(n, _)| n == name) {
                            return Err(format!(
                                "class '{}' has no attribute '{}'",
                                cname, name
                            ));
                        }
                        Ok(format!("({}).borrow().{}.clone()", o, member_ident(name)))
                    }
                    Ty::Args(info) => {
                        if let Some(sp) = info.specs.iter().find(|sp| sp.name.as_str() == name) {
                            let m = match sp.ty {
                                Ty::Int => "get_int",
                                Ty::Float => "get_float",
                                Ty::Bool => "get_bool",
                                _ => "get_str",
                            };
                            Ok(format!("({}).{}(\"{}\")", o, m, name))
                        } else {
                            Err(format!("unknown argument '{}'", name))
                        }
                    }
                    Ty::Path => match name.as_str() {
                        "name" => Ok(format!("({}).name()", o)),
                        "suffix" => Ok(format!("({}).suffix()", o)),
                        "stem" => Ok(format!("({}).stem()", o)),
                        "parent" => Ok(format!("({}).parent()", o)),
                        "parts" => Ok(format!("__qpath_parts(&({}))", o)),
                        _ => Err(format!("Path has no attribute '{}' in this subset", name)),
                    },
                    Ty::Stat => match name.as_str() {
                        "st_size" => Ok(format!("({}).st_size()", o)),
                        _ => Err(format!("stat has no attribute '{}' in this subset", name)),
                    },
                    Ty::DateTime => match name.as_str() {
                        "year" | "month" | "day" | "hour" | "minute" | "second" => {
                            Ok(format!("({}).{}()", o, name))
                        }
                        _ => Err(format!("datetime has no attribute '{}' in this subset", name)),
                    },
                    Ty::Date => match name.as_str() {
                        "year" | "month" | "day" => Ok(format!("({}).{}()", o, name)),
                        _ => Err(format!("date has no attribute '{}' in this subset", name)),
                    },
                    Ty::TimeDelta => match name.as_str() {
                        "days" | "seconds" => Ok(format!("({}).{}()", o, name)),
                        _ => Err(format!("timedelta has no attribute '{}' in this subset", name)),
                    },
                    Ty::ReqResponse => match name.as_str() {
                        "status_code" => Ok(format!("({}).status", o)),
                        "text" | "content" => Ok(format!("({}).text.clone()", o)),
                        "ok" => Ok(format!("(({0}).status >= 200 && ({0}).status < 400)", o)),
                        "headers" => Ok(format!("({}).headers.clone()", o)),
                        _ => Err(format!("requests response has no attribute '{}' in this subset", name)),
                    },
                    Ty::ReqSession => match name.as_str() {
                        "headers" => Ok(format!("({}).borrow().headers.clone()", o)),
                        _ => Err(format!("requests Session has no attribute '{}' in this subset", name)),
                    },
                    Ty::Shim(shim) => match (shim.as_str(), name.as_str()) {
                        ("QUrlParse", "scheme") => Ok(format!("({}).scheme.clone()", o)),
                        ("QUrlParse", "netloc") => Ok(format!("({}).netloc.clone()", o)),
                        ("QUrlParse", "path") => Ok(format!("({}).path.clone()", o)),
                        ("QUrlParse", "params") => Ok(format!("({}).params.clone()", o)),
                        ("QUrlParse", "query") => Ok(format!("({}).query.clone()", o)),
                        ("QUrlParse", "fragment") => Ok(format!("({}).fragment.clone()", o)),
                        ("QUrlParse", "hostname") => Ok(format!("({}).hostname.clone()", o)),
                        ("QUrlParse", "port") => Ok(format!("({}).port", o)),
                        ("QUrlResp", "status") | ("QUrlResp", "status_code") => Ok(format!("({}).status", o)),
                        ("QUrlResp", "text") => Ok(format!("({}).text.clone()", o)),
                        ("QCurThread", "name") => Ok(format!("({}).name.clone()", o)),
                        ("QFlaskRequest", "method") => Ok("__qflask_req_method()".to_string()),
                        ("QFlaskRequest", "path") => Ok("__qflask_path()".to_string()),
                        ("QFlaskRequest", "args") => Ok("__qflask_req_all(\"args\")".to_string()),
                        ("QFlaskRequest", "form") => Ok("__qflask_req_all(\"form\")".to_string()),
                        ("QFlask", "config") => Ok(format!("({}).config.clone()", o)),
                        ("QFlask", "cli") => Ok(format!("({}).cli.clone()", o)),
                        ("QBsTag", "name") => Ok(format!("({}).name.clone()", o)),
                        ("QBsTag", "text") => Ok(format!("({}).text.clone()", o)),
                        ("QBsTag", "string") => Ok(format!("({}).string.clone()", o)),
                        ("QBsTag", "attrs") => Ok(format!("__qbs_attrs_map(&({}))", o)),
                        ("QBsTag", other) => Ok(format!("__qbs_find_one(&({}), {:?}, &[])", o, other)),
                        _ => Err(format!("attribute '{}' is not supported on {}", name, shim)),
                    },
                    _ => Err(format!("attribute '{}' is not supported here", name)),
                }
            }
            Expr::MethodCall { obj, name, args, kwargs } => {
                self.gen_method_call(obj, name, args, kwargs)
            }
            Expr::Call { name, args, kwargs } => {
                if kwargs.is_empty()
                    && (name == "__qantara_shl" || name == "__qantara_shr")
                    && args.len() == 2
                {
                    let a = self.gen_expr(&args[0])?;
                    let b = self.gen_expr(&args[1])?;
                    let m = if name == "__qantara_shl" {
                        "wrapping_shl"
                    } else {
                        "wrapping_shr"
                    };
                    Ok(format!("((({}) as i64).{}(({}) as u32))", a, m, b))
                } else if kwargs.is_empty() && name == "__qantara_ifexp" && args.len() == 3 {
                    let ty = self.expr_ty(e)?;
                    let cond = self.gen_cond(&args[0])?;
                    let at = self.expr_ty(&args[1])?;
                    let a = self.gen_expr(&args[1])?;
                    let a = self.coerce_value(&ty, &at, a, "conditional branch")?;
                    let bt = self.expr_ty(&args[2])?;
                    let b = self.gen_expr(&args[2])?;
                    let b = self.coerce_value(&ty, &bt, b, "conditional branch")?;
                    Ok(format!("(if {} {{ {} }} else {{ {} }})", cond, a, b))
                } else if kwargs.is_empty() && name == "__qantara_shim" && args.len() == 1 {
                    Ok("__qraise(\"NotImplementedError\", \"linked function stub\".to_string())".to_string())
                } else if kwargs.is_empty() && name == "__qantara_kwget" && args.len() == 2 {
                    let dt = self.expr_ty(&args[0])?;
                    let vt = match dt {
                        Ty::Dict(_, v) | Ty::DefaultDict(_, v) => *v,
                        _ => return Err("keyword unpack needs a dict".to_string()),
                    };
                    let a = self.gen_expr(&args[0])?;
                    let b = self.gen_expr(&args[1])?;
                    let expr = format!(
                        "({}).get(&({})).cloned().unwrap_or_else(|| panic!(\"KeyError\"))",
                        a, b
                    );
                    Ok(self.copy_val(&vt, expr))
                } else if kwargs.is_empty() && name == "__qantara_dictcomp" {
                    self.gen_synthetic_comp("dict", args)
                } else if kwargs.is_empty() && name == "__qantara_setcomp" {
                    self.gen_synthetic_comp("set", args)
                } else if kwargs.is_empty()
                    && matches!(
                        name.as_str(),
                        "__qantara_listcomp_chain"
                            | "__qantara_dictcomp_chain"
                            | "__qantara_setcomp_chain"
                    )
                {
                    self.gen_comp_chain(name, args)
                } else {
                    self.gen_call(name, args, kwargs)
                }
            }
        }
    }

    pub(crate) fn gen_compare(&mut self, op: CmpOp, l: &Expr, r: &Expr) -> Result<String, String> {
        match op {
            CmpOp::Is | CmpOp::IsNot => {
                if !matches!(r, Expr::None) && !matches!(l, Expr::None) {
                    let lt = self.expr_ty(l)?;
                    let rt = self.expr_ty(r)?;
                    let a = self.gen_expr(l)?;
                    let b = self.gen_expr(r)?;
                    let eq = if lt == Ty::QVal || rt == Ty::QVal {
                        format!("__qval_eq({}, {})", self.qval_ref(&lt, &a), self.qval_ref(&rt, &b))
                    } else {
                        format!("(({}) == ({}))", a, b)
                    };
                    return Ok(if op == CmpOp::IsNot { format!("(!{})", eq) } else { eq });
                }
                let other = if matches!(r, Expr::None) { l } else { r };
                let code = self.gen_expr(other)?;
                let base = format!("__qis_none(&({}))", code);
                if op == CmpOp::IsNot {
                    Ok(format!("(!{})", base))
                } else {
                    Ok(base)
                }
            }
            CmpOp::In | CmpOp::NotIn => {
                let lt = self.expr_ty(l)?;
                let rt = self.expr_ty(r)?;
                let a = self.gen_expr(l)?;
                let b = self.gen_expr(r)?;
                if let Ty::List(el) = &rt {
                    if **el == Ty::QVal {
                        let needle = self.qval_wrap_value("value", &lt, a)?;
                        let has = format!(
                            "{{ let __needle = {}; ({len}).iter().any(|__e| __qval_eq(__e, &__needle)) }}",
                            needle,
                            len = b
                        );
                        return if op == CmpOp::NotIn {
                            Ok(format!("(!{})", has))
                        } else {
                            Ok(has)
                        };
                    }
                }
                let inner = match rt {
                    Ty::List(_) | Ty::Set(_) | Ty::Deque(_) => {
                        format!("{}.contains(&({}))", b, a)
                    }
                    Ty::Tuple(ts) => {
                        let t = self.expr_ty(l)?;
                        let mut checks: Vec<String> = Vec::new();
                        for (i, et) in ts.iter().enumerate() {
                            if t == Ty::QVal || *et == Ty::QVal {
                                let needle = self.qval_wrap_value("value", &t, a.clone())?;
                                let eref = self.qval_ref(et, &format!("__qt.{}", i));
                                checks.push(format!(
                                    "{{ let __needle = {}; __qval_eq({}, &__needle) }}",
                                    needle, eref
                                ));
                            } else if *et == Ty::Float && t == Ty::Int {
                                checks.push(format!("((__qt.{} == (({}) as f64)))", i, a));
                            } else if *et == Ty::Int && t == Ty::Float {
                                checks.push(format!("(((__qt.{} as f64) == ({})))", i, a));
                            } else {
                                checks.push(format!("(__qt.{} == ({}))", i, a));
                            }
                        }
                        let cond = if checks.is_empty() { "false".to_string() } else { format!("({})", checks.join(" || ")) };
                        format!("{{ let __qt = ({}); {} }}", b, cond)
                    }
                    Ty::Dict(_, _) | Ty::DefaultDict(_, _) => {
                        format!("{}.contains_key(&({}))", b, a)
                    }
                    Ty::Counter(_) => format!("{}.contains_key(&({}))", b, a),
                    Ty::Str => format!("{}.contains(({}).as_str())", b, a),
                    Ty::Json => format!("{}.__contains(&({}))", b, a),
                    _ => return Err("'in' needs a list, set, dict or string on the right".to_string()),
                };
                if op == CmpOp::NotIn {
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
                if lt == Ty::QVal || rt == Ty::QVal {
                    let ar = self.qval_ref(&lt, &a);
                    let br = self.qval_ref(&rt, &b);
                    return match op {
                        CmpOp::Eq => Ok(format!("__qval_eq({}, {})", ar, br)),
                        CmpOp::Ne => Ok(format!("(!__qval_eq({}, {}))", ar, br)),
                        CmpOp::Lt => Ok(format!("__qval_lt({}, {})", ar, br)),
                        CmpOp::Le => Ok(format!("__qval_le({}, {})", ar, br)),
                        CmpOp::Gt => Ok(format!("__qval_gt({}, {})", ar, br)),
                        CmpOp::Ge => Ok(format!("__qval_ge({}, {})", ar, br)),
                        _ => Err("unsupported comparison on dynamic values (QVal)".to_string()),
                    };
                }
                if let (Ty::Class(c1), Ty::Class(c2)) = (&lt, &rt) {
                    if c1 == c2 {
                        let cname = c1.clone();
                        if let Some(info) = self.classes.get(&cname).cloned() {
                            let method_name = match op {
                                CmpOp::Eq => Some("__eq__"),
                                CmpOp::Ne => Some("__ne__"),
                                CmpOp::Lt => Some("__lt__"),
                                CmpOp::Le => Some("__le__"),
                                CmpOp::Gt => Some("__gt__"),
                                CmpOp::Ge => Some("__ge__"),
                                _ => None,
                            };
                            if let Some(mn) = method_name {
                                if let Some(m) = info.methods.get(mn).cloned() {
                                    let borrow = if m.mutates { "borrow_mut" } else { "borrow" };
                                    let call = format!(
                                        "({}).{}().{}(({}).clone())",
                                        a, borrow, mn, b
                                    );
                                    return Ok(call);
                                }
                            }
                            if matches!(op, CmpOp::Eq | CmpOp::Ne) {
                                if let Some(m) = info.methods.get("__eq__").cloned() {
                                    let borrow = if m.mutates { "borrow_mut" } else { "borrow" };
                                    let call = format!("({}).{}().__eq__(({}).clone())", a, borrow, b);
                                    return if op == CmpOp::Ne {
                                        Ok(format!("(!{})", call))
                                    } else {
                                        Ok(call)
                                    };
                                }
                                let base = format!(
                                    "std::rc::Rc::ptr_eq(&({}), &({}))",
                                    a, b
                                );
                                return if op == CmpOp::Ne {
                                    Ok(format!("(!{})", base))
                                } else {
                                    Ok(base)
                                };
                            }
                            return Err(format!(
                                "class '{}' needs a comparison method for this operator",
                                cname
                            ));
                        }
                    }
                }
                if matches!(op, CmpOp::Eq | CmpOp::Ne)
                    && (lt == Ty::Json || rt == Ty::Json)
                {
                    let base = if lt == Ty::Json {
                        format!("__qjson_eq(&({}), &({}))", a, b)
                    } else {
                        format!("__qjson_eq(&({}), &({}))", b, a)
                    };
                    return if op == CmpOp::Ne {
                        Ok(format!("(!{})", base))
                    } else {
                        Ok(base)
                    };
                }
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
        }
    }

    pub(crate) fn gen_method_call(
        &mut self,
        obj: &Expr,
        name: &str,
        args: &[Expr],
        kwargs: &[(String, Expr)],
    ) -> Result<String, String> {
        if let Expr::Call { name: sn, args: sa, kwargs: sk } = obj {
            if sn == "super" && sa.is_empty() && sk.is_empty() {
                let cur = self
                    .cur_def_class
                    .clone()
                    .ok_or_else(|| "super() is only valid inside a class method".to_string())?;
                let mut anc = self
                    .classes
                    .get(&cur)
                    .and_then(|ci| ci.base.clone())
                    .ok_or_else(|| "super() is only valid in a class that has a base class".to_string())?;
                let mut found: Option<(String, MethodInfo)> = None;
                let mut guard = 0usize;
                while guard < 64 {
                    guard += 1;
                    let ai = match self.classes.get(&anc) {
                        Some(x) => x.clone(),
                        None => break,
                    };
                    if ai.own_methods.iter().any(|x| x == name) {
                        if let Some(m) = ai.methods.get(name) {
                            found = Some((anc.clone(), m.clone()));
                            break;
                        }
                    }
                    match &ai.base {
                        Some(b) => anc = b.clone(),
                        None => break,
                    }
                }
                let (owner, m) = found.ok_or_else(|| {
                    format!("super().{}() was not found in any base class", name)
                })?;
                let ctx = format!("method '{}' of class '{}'", name, owner);
                let bound = bind_call(
                    &ctx,
                    &m.def.params,
                    &m.params,
                    &m.def.defaults,
                    m.def.vararg,
                    m.def.varkw,
                    &m.def.kwonly,
                    args,
                    kwargs,
                    &self.env,
                    &self.funcs,
                    &self.classes,
                    &self.modules,
                )?;
                let (parts, pre) = self.gen_bound_muts(&m.params, &m.mut_params, &bound)?;
                let call = format!("self.__super_{}_{}({})", owner, name, parts.join(", "));
                return Ok(if pre.is_empty() {
                    call
                } else {
                    format!("{{ {} {} }}", pre.join(" "), call)
                });
            }
        }
        if let Some(path) = path_name(obj) {
            let full = format!("{}.{}", path, name);
            if let Some((module, symbol)) = self.modules.resolve_call(&full) {
                if let Some(r) = self.module_call_code2(&module, &symbol, args, kwargs)? {
                    return Ok(r);
                }
                return self.module_call_code(&module, &symbol, args, kwargs);
            }
        }
        if let Expr::Name(cn) = obj {
            if !self.env.contains_key(cn) {
                if let Some(info) = self.classes.get(cn).cloned() {
                    if let Some(m) = info.methods.get(name).cloned() {
                        if !m.is_static {
                            return Err(format!(
                                "method '{}.{}' needs an instance; call it on an object",
                                cn, name
                            ));
                        }
                        let ctx = format!("method '{}.{}'", cn, name);
                        let bound = bind_call(
                            &ctx,
                            &m.def.params,
                            &m.params,
                            &m.def.defaults,
                            m.def.vararg,
                            m.def.varkw,
                            &m.def.kwonly,
                            args,
                            kwargs,
                            &self.env,
                            &self.funcs,
                            &self.classes,
                            &self.modules,
                        )?;
                        let (parts, pre) = self.gen_bound_muts(&m.params, &m.mut_params, &bound)?;
                        let call = format!(
                            "{}::{}({})",
                            member_ident(cn),
                            member_ident(name),
                            parts.join(", ")
                        );
                        return Ok(if pre.is_empty() {
                            call
                        } else {
                            format!("{{ {} {} }}", pre.join(" "), call)
                        });
                    }
                }
            }
        }
        if name == "update" {
            if let Expr::Attr { obj: base, name: attr } = obj {
                if attr.as_str() == "headers" {
                    if let Ok(Ty::ReqSession) = self.expr_ty(base) {
                        let b = self.gen_expr(base)?;
                        if args.len() == 1 {
                            let a = self.gen_expr(&args[0])?;
                            return Ok(format!(
                                "{{ let __qh = __qreq_map_from_json(&({})); ({}).borrow_mut().headers.extend(__qh); }}",
                                a, b
                            ));
                        } else if args.is_empty() && !kwargs.is_empty() {
                            let mut body = format!("{{ let __qb = ({}).clone();", b);
                            for (k, v) in kwargs {
                                let vc = self.gen_expr(v)?;
                                body.push_str(&format!(" __qb.borrow_mut().headers.insert(\"{}\".to_string(), ({}).clone());", escape_str_lit(k), vc));
                            }
                            body.push_str(" }");
                            return Ok(body);
                        }
                        return Err("headers.update() needs a dict argument".to_string());
                    }
                }
            }
        }
        let ot = self.expr_ty(obj)?;
        match ot {
            Ty::Class(cname) => {
                let info = self
                    .classes
                    .get(&cname)
                    .cloned()
                    .ok_or_else(|| format!("unknown class '{}'", cname))?;
                if name == "_asdict" && info.consts.iter().any(|(n, _, _)| n == "_fields") {
                    let o = self.gen_expr(obj)?;
                    let mut body = format!(
                        "{{ let __nt = ({}).clone(); let mut __d: HashMap<String, QVal> = HashMap::new();",
                        o
                    );
                    for f in &info.field_order {
                        let fty = info
                            .fields
                            .iter()
                            .find(|(n, _)| n == f)
                            .map(|(_, t)| t.clone())
                            .unwrap_or(Ty::QVal);
                        let raw = format!("__nt.borrow().{}.clone()", member_ident(f));
                        let wrapped = self.qval_wrap_value(f, &fty, raw)?;
                        body.push_str(&format!(
                            " __d.insert(\"{}\".to_string(), {});",
                            escape_str_lit(f),
                            wrapped
                        ));
                    }
                    body.push_str(" __d }");
                    return Ok(body);
                }
                let m = info
                    .methods
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("class '{}' has no method '{}'", cname, name))?;
                let local_struct = self.out.contains(&format!("struct {} {{", member_ident(&cname)));
                if !local_struct
                    && (m.ret == Ty::QVal || m.params.iter().any(|t| *t == Ty::QVal))
                {
                    return Err(format!(
                        "cross-module method '{}.{}' passes dynamic (QVal) values and is not linkable",
                        cname, name
                    ));
                }
                if m.is_property {
                    return Err(format!("'{}' is a property; use it without ()", name));
                }
                let ctx = format!("method '{}' of class '{}'", name, cname);
                let bound = bind_call(
                    &ctx,
                    &m.def.params,
                    &m.params,
                    &m.def.defaults,
                    m.def.vararg,
                    m.def.varkw,
                    &m.def.kwonly,
                    args,
                    kwargs,
                    &self.env,
                    &self.funcs,
                    &self.classes,
                    &self.modules,
                )?;
                let (parts, pre) = self.gen_bound_muts(&m.params, &m.mut_params, &bound)?;
                let wrap = |call: String| -> String {
                    if pre.is_empty() {
                        call
                    } else {
                        format!("{{ {} {} }}", pre.join(" "), call)
                    }
                };
                if m.is_static {
                    return Ok(wrap(format!(
                        "{}::{}({})",
                        member_ident(&cname),
                        member_ident(name),
                        parts.join(", ")
                    )));
                }
                if matches!(obj, Expr::Name(n) if n == "self") {
                    return Ok(wrap(format!(
                        "self.{}({})",
                        member_ident(name),
                        parts.join(", ")
                    )));
                }
                let o = self.gen_expr(obj)?;
                let borrow = if m.mutates { "borrow_mut" } else { "borrow" };
                Ok(wrap(format!(
                    "({}).{}().{}({})",
                    o,
                    borrow,
                    member_ident(name),
                    parts.join(", ")
                )))
            }
            Ty::Tuple(ts) => {
                let var = self.fresh("__tup");
                let o = self.gen_expr(obj)?;
                let mut items = Vec::new();
                for i in 0..ts.len() {
                    items.push(format!("{}.{}.clone()", var, i));
                }
                let v = self.gen_expr(&args[0])?;
                let arr = format!("[{}]", items.join(", "));
                match name {
                    "count" => Ok(format!(
                        "{{ let {} = ({}).clone(); let __v = {}; {} .iter().filter(|__e| **__e == __v).count() as i64 }}",
                        var, o, v, arr
                    )),
                    "index" => Ok(format!(
                        "{{ let {} = ({}).clone(); let __v = {}; {} .iter().position(|__e| *__e == __v).unwrap_or_else(|| panic!(\"tuple.index(x): x not in tuple\")) as i64 }}",
                        var, o, v, arr
                    )),
                    _ => Err(format!("method '{}' is not supported on tuples", name)),
                }
            }
            Ty::Str => self.gen_str_method(obj, name, args, kwargs),
            Ty::List(inner) => self.gen_list_method(obj, &inner, name, args, kwargs),
            Ty::Dict(k, v) => self.gen_dict_method(obj, &k, &v, name, args, false, None),
            Ty::DefaultDict(k, v) => self.gen_dict_method(obj, &k, &v, name, args, true, None),
            Ty::Counter(k) => {
                let v = Box::new(Ty::Int);
                self.gen_dict_method(obj, &k, &v, name, args, false, Some(&k))
            }
            Ty::Set(inner) => self.gen_set_method(obj, &inner, name, args),
            Ty::Deque(inner) => self.gen_deque_method(obj, &inner, name, args),
            Ty::File => {
                let o = self.gen_expr(obj)?;
                match name {
                    "read" => Ok(format!("({}).read()", o)),
                    "readline" => Ok(format!("({}).readline()", o)),
                    "readlines" => Ok(format!("({}).readlines()", o)),
                    "write" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).write(({}).as_str())", o, a))
                    }
                    "close" => Ok(format!("({}).close()", o)),
                    _ => Err(format!("method '{}' is not supported on files", name)),
                }
            }
            Ty::ArgParser(info) => {
                match name {
                    "parse_args" => {
                        let mut parts: Vec<String> = Vec::new();
                        for sp in &info.specs {
                            let kind = match sp.ty {
                                Ty::Int => "int",
                                Ty::Float => "float",
                                Ty::Bool => "bool",
                                _ => "str",
                            };
                            let dflt = match &sp.default {
                                Some(ArgDefault::Str(x)) => x.clone(),
                                Some(ArgDefault::Int(n)) => n.to_string(),
                                Some(ArgDefault::Float(f)) => format!("{:?}", f),
                                Some(ArgDefault::Bool(b)) => if *b { "1".to_string() } else { "0".to_string() },
                                None => match sp.ty {
                                    Ty::Int => "0".to_string(),
                                    Ty::Float => "0.0".to_string(),
                                    Ty::Bool => "0".to_string(),
                                    _ => String::new(),
                                },
                            };
                            parts.push(format!(
                                "QArgSpec::new(\"{}\", \"{}\", \"{}\", {}, {})",
                                sp.name,
                                kind,
                                escape_str_lit(&dflt),
                                sp.flag,
                                sp.positional
                            ));
                        }
                        let o = self.gen_expr(obj)?;
                        let _ = o;
                        Ok(format!("QArgs::parse(&[{}])", parts.join(", ")))
                    }
                    _ => Err(format!("method '{}' is not supported on ArgumentParser", name)),
                }
            }
            Ty::Json => {
                let o = self.gen_expr(obj)?;
                match name {
                    "get" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).__get(&({}))", o, a))
                    }
                    "keys" => Ok(format!("({}).__keys()", o)),
                    _ => Err(format!("method '{}' is not supported on json values", name)),
                }
            }
            Ty::Hash => {
                let o = self.gen_expr(obj)?;
                match name {
                    "hexdigest" => Ok(format!("({}).hexdigest()", o)),
                    _ => Err(format!("method '{}' is not supported on hash objects", name)),
                }
            }
            Ty::Match => {
                let o = self.gen_expr(obj)?;
                match name {
                    "group" => {
                        if args.is_empty() {
                            Ok(format!("({}).group()", o))
                        } else {
                            let a = self.gen_expr(&args[0])?;
                            Ok(format!("({}).groupn({})", o, a))
                        }
                    }
                    "start" => Ok(format!("({}).start()", o)),
                    _ => Err(format!("method '{}' is not supported on regex matches", name)),
                }
            }
            Ty::DateTime => {
                let o = self.gen_expr(obj)?;
                match name {
                    "strftime" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).strftime(&({}))", o, a))
                    }
                    "date" => Ok(format!("({}).date()", o)),
                    _ => Err(format!("method '{}' is not supported on datetime", name)),
                }
            }
            Ty::Date => {
                let o = self.gen_expr(obj)?;
                match name {
                    "weekday" => Ok(format!("({}).weekday()", o)),
                    "isoformat" => Ok(format!("({}).isoformat()", o)),
                    "strftime" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).strftime(&({}))", o, a))
                    }
                    "replace" => {
                        let mut y = format!("({}).year()", o);
                        let mut mo = format!("({}).month()", o);
                        let mut d = format!("({}).day()", o);
                        for (k, v) in kwargs {
                            let code = self.gen_expr(v)?;
                            match k.as_str() {
                                "year" => y = code,
                                "month" => mo = code,
                                "day" => d = code,
                                _ => return Err(format!("date.replace() keyword '{}' is not supported", k)),
                            }
                        }
                        Ok(format!("QDate::from_ymd({}, {}, {})", y, mo, d))
                    }
                    _ => Err(format!("method '{}' is not supported on date", name)),
                }
            }
            Ty::TimeDelta => {
                let o = self.gen_expr(obj)?;
                match name {
                    "total_seconds" => Ok(format!("__qtd_total_seconds({})", o)),
                    _ => Err(format!("method '{}' is not supported on timedelta", name)),
                }
            }
            Ty::Path => {
                let o = self.gen_expr(obj)?;
                match name {
                    "read_text" => Ok(format!("({}).read_text()", o)),
                    "write_text" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).write_text(&({}))", o, a))
                    }
                    "exists" => Ok(format!("({}).exists()", o)),
                    "is_file" => Ok(format!("({}).is_file()", o)),
                    "is_dir" => Ok(format!("({}).is_dir()", o)),
                    "mkdir" => {
                        let exist_ok = match kwargs.iter().find(|(k, _)| k == "exist_ok") {
                            Some((_, v)) => self.gen_expr(v)?,
                            None => "false".to_string(),
                        };
                        let parents = match kwargs.iter().find(|(k, _)| k == "parents") {
                            Some((_, v)) => self.gen_expr(v)?,
                            None => "false".to_string(),
                        };
                        Ok(format!("({}).mkdir({}, {})", o, parents, exist_ok))
                    }
                    "unlink" => Ok(format!("({}).unlink()", o)),
                    "resolve" => Ok(format!("({}).resolve()", o)),
                    "iterdir" => Ok(format!("({}).iterdir()", o)),
                    "glob" | "rglob" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).glob(&({}))", o, a))
                    }
                    "with_suffix" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("__qpath_with_suffix(&({}), &({}))", o, a))
                    }
                    "with_name" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("__qpath_with_name(&({}), &({}))", o, a))
                    }
                    "relative_to" => {
                        let a = self.gen_expr(&args[0])?;
                        let at = self.expr_ty(&args[0])?;
                        let arg = if at == Ty::Path {
                            format!("({}).__str()", a)
                        } else {
                            a
                        };
                        Ok(format!("__qpath_relative_to(&({}), &({}))", o, arg))
                    }
                    "stat" => Ok(format!("__qpath_stat(&({}))", o)),
                    _ => Err(format!("method '{}' is not supported on Path", name)),
                }
            }
            Ty::CsvWriter => {
                let o = self.gen_expr(obj)?;
                match name {
                    "writerow" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).writerow(&({}))", o, a))
                    }
                    _ => Err(format!("method '{}' is not supported on csv writer", name)),
                }
            }
            Ty::CsvDictWriter => {
                let o = self.gen_expr(obj)?;
                match name {
                    "writeheader" => Ok(format!("({}).writeheader()", o)),
                    "writerow" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).writerow(&({}))", o, a))
                    }
                    _ => Err(format!("method '{}' is not supported on csv DictWriter", name)),
                }
            }
            Ty::CsvWriterDelim => {
                let o = self.gen_expr(obj)?;
                match name {
                    "writerow" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).writerow(&({}))", o, a))
                    }
                    _ => Err(format!("method '{}' is not supported on csv writer", name)),
                }
            }
            Ty::CsvDictWriterDelim => {
                let o = self.gen_expr(obj)?;
                match name {
                    "writeheader" => Ok(format!("({}).writeheader()", o)),
                    "writerow" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).writerow(&({}))", o, a))
                    }
                    _ => Err(format!("method '{}' is not supported on csv DictWriter", name)),
                }
            }
            Ty::StringIO => {
                let o = self.gen_expr(obj)?;
                match name {
                    "write" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).write(&({}))", o, a))
                    }
                    "getvalue" => Ok(format!("({}).getvalue()", o)),
                    _ => Err(format!("method '{}' is not supported on StringIO", name)),
                }
            }
            Ty::Shim(shim) => {
                let o = self.gen_expr(obj)?;
                match (shim.as_str(), name) {
                    ("QUrlParse", "geturl") => Ok(format!("({}).geturl()", o)),
                    ("QUrlResp", "read") => Ok(format!("({}).read()", o)),
                    ("QUrlResp", "getcode") => Ok(format!("({}).getcode()", o)),
                    ("QSqlConn", "execute") | ("QSqlCursor", "execute") => {
                        let sql = self.gen_expr(&args[0])?;
                        let params = if args.len() > 1 { self.gen_sql_params(&args[1])? } else { "Vec::<QVal>::new()".to_string() };
                        if shim == "QSqlConn" {
                            Ok(format!("__qsql_execute(&({}), &({}), &({}))", o, sql, params))
                        } else {
                            Ok(format!("__qsql_cur_execute(&({}), &({}), &({}))", o, sql, params))
                        }
                    }
                    ("QSqlConn", "cursor") => Ok(format!("__qsql_cursor(&({}))", o)),
                    ("QSqlConn", "commit") => Ok(format!("__qsql_commit(&({}))", o)),
                    ("QSqlConn", "rollback") => Ok(format!("__qsql_rollback(&({}))", o)),
                    ("QSqlConn", "close") => Ok(format!("__qsql_close(&({}))", o)),
                    ("QSqlCursor", "fetchall") => Ok(format!("({}).fetchall()", o)),
                    ("QSqlCursor", "fetchone") => Ok(format!("({}).fetchone()", o)),
                    ("QFlask", "route") => {
                        let rule = self.gen_expr(&args[0])?;
                        let methods = self.gen_expr(&args[1])?;
                        let endpoint = self.gen_expr(&args[2])?;
                        let fname = match &args[3] { Expr::Name(n) => n.clone(), _ => return Err("app.route() handler must be a function name".to_string()) };
                        Ok(format!("__qflask_route(&({}), &({}), &({}), &({}), move || -> String {{ let __qv = {}(); format!(\"{{}}\", __qv) }})", o, rule, methods, endpoint, fname))
                    }
                    ("QFlask", "app_context") => Ok(format!("__qflask_app_context(&({}))", o)),
                    ("QFlaskCli", "add_command") => {
                        let cname = match &args[0] { Expr::Name(n) => n.clone(), _ => return Err("app.cli.add_command() needs a function name".to_string()) };
                        Ok(format!("__qflask_cli_add_command(&({}), {:?})", o, cname))
                    }
                    ("QFlaskConfig", "get") => {
                        let key = self.gen_expr(&args[0])?;
                        if args.len() == 1 {
                            Ok(format!("__qfc_get_or(&({}), &({}), QVal::None)", o, key))
                        } else {
                            let dt = self.expr_ty(&args[1])?;
                            let dc = self.gen_expr(&args[1])?;
                            let dq = self.qval_wrap_value("config default", &dt, dc)?;
                            let raw = format!("__qfc_get_or(&({}), &({}), {})", o, key, dq);
                            self.coerce_value(&dt, &Ty::QVal, raw, "config.get default")
                        }
                    }
                    ("QFlaskConfig", "update") => {
                        let at = self.expr_ty(&args[0])?;
                        let ac = self.gen_expr(&args[0])?;
                        let q = match at {
                            Ty::QVal => ac,
                            Ty::Dict(_, _) => self.qval_wrap_value("config.update", &at, ac)?,
                            _ => return Err("config.update() needs a dict".to_string()),
                        };
                        Ok(format!("__qfc_update(&({}), {})", o, q))
                    }
                    ("QFlaskConfig", "from_object") => Err("app.config.from_object() needs a literal class path resolved at conversion time".to_string()),
                    ("QFlask", "run") => {
                        let host = match kwargs.iter().find(|(k, _)| k == "host") {
                            Some((_, v)) => self.gen_expr(v)?,
                            None => "String::from(\"127.0.0.1\")".to_string(),
                        };
                        let port = match kwargs.iter().find(|(k, _)| k == "port") {
                            Some((_, v)) => self.gen_expr(v)?,
                            None => "5000i64".to_string(),
                        };
                        Ok(format!("__qflask_run(&({}), &({}), ({}) as i64)", o, host, port))
                    }
                    ("QThread", "start") => Ok(format!("({}).start()", o)),
                    ("QThread", "join") => Ok(format!("({}).join()", o)),
                    ("QThread", "is_alive") => Ok(format!("({}).is_alive()", o)),
                    ("QLock", "acquire") => Ok(format!("({}).acquire()", o)),
                    ("QLock", "release") => Ok(format!("({}).release()", o)),
                    ("QEvent", "set") => Ok(format!("({}).set()", o)),
                    ("QEvent", "clear") => Ok(format!("({}).clear()", o)),
                    ("QEvent", "is_set") => Ok(format!("({}).is_set()", o)),
                    ("QEvent", "wait") => Ok(format!("({}).wait()", o)),
                    ("QBsTag", "find") | ("QBsTag", "find_all") => {
                        let (name_code, filters) = self.gen_bs4_filters(args, kwargs)?;
                        if name == "find" {
                            Ok(format!("__qbs_find_one(&({}), &({}), &({}))", o, name_code, filters))
                        } else {
                            Ok(format!("__qbs_find_all(&({}), &({}), &({}))", o, name_code, filters))
                        }
                    }
                    ("QBsTag", "select") | ("QBsTag", "select_one") => {
                        if args.len() != 1 { return Err(format!("{}() takes one CSS selector", name)); }
                        let ct = self.expr_ty(&args[0])?;
                        let cc = self.gen_expr(&args[0])?;
                        let css = self.coerce_value(&Ty::Str, &ct, cc, "CSS selector")?;
                        if name == "select" {
                            Ok(format!("__qbs_select(&({}), &({}))", o, css))
                        } else {
                            Ok(format!("__qbs_select_one(&({}), &({}))", o, css))
                        }
                    }
                    ("QBsTag", "get_text") => {
                        let mut sep = "String::new()".to_string();
                        let mut strip = "false".to_string();
                        if !args.is_empty() {
                            if args.len() > 1 { return Err("get_text() takes at most one positional argument".to_string()); }
                            let st = self.expr_ty(&args[0])?;
                            let sc = self.gen_expr(&args[0])?;
                            sep = self.coerce_value(&Ty::Str, &st, sc, "get_text separator")?;
                        }
                        for (k, v) in kwargs {
                            match k.as_str() {
                                "separator" => {
                                    let vt = self.expr_ty(v)?;
                                    let vc = self.gen_expr(v)?;
                                    sep = self.coerce_value(&Ty::Str, &vt, vc, "get_text separator")?;
                                }
                                "strip" => {
                                    let vt = self.expr_ty(v)?;
                                    let vc = self.gen_expr(v)?;
                                    strip = self.coerce_value(&Ty::Bool, &vt, vc, "get_text strip")?;
                                }
                                other => return Err(format!("get_text() keyword '{}' is not supported", other)),
                            }
                        }
                        Ok(format!("__qbs_get_text(&({}), &({}), {})", o, sep, strip))
                    }
                    ("QBsTag", "get") => {
                        if args.len() != 1 { return Err("get() takes one attribute name".to_string()); }
                        let at = self.expr_ty(&args[0])?;
                        let ac = self.gen_expr(&args[0])?;
                        let attr = self.coerce_value(&Ty::Str, &at, ac, "attribute name")?;
                        Ok(format!("__qbs_get(&({}), &({}))", o, attr))
                    }
                    ("QBsTag", "has_attr") => {
                        if args.len() != 1 { return Err("has_attr() takes one attribute name".to_string()); }
                        let at = self.expr_ty(&args[0])?;
                        let ac = self.gen_expr(&args[0])?;
                        let attr = self.coerce_value(&Ty::Str, &at, ac, "attribute name")?;
                        Ok(format!("__qbs_has_attr(&({}), &({}))", o, attr))
                    }
                    _ => Err(format!("method '{}' is not supported on {}", name, shim)),
                }
            }
            Ty::ReqResponse => {
                let o = self.gen_expr(obj)?;
                match name {
                    "json" => Ok(format!("__qjson_parse(&(({}).text))", o)),
                    "raise_for_status" => Ok(format!(
                        "{{ if ({}).status >= 400 {{ __qraise(\"HTTPError\", format!(\"HTTP {{}}\", ({}).status)); }} }}",
                        o, o
                    )),
                    _ => Err(format!("method '{}' is not supported on a requests response", name)),
                }
            }
            Ty::ReqSession => {
                let o = self.gen_expr(obj)?;
                let mut idx = 0usize;
                let method_code = if name == "request" {
                    let a = args.get(0).ok_or_else(|| "Session.request() needs the HTTP method".to_string())?;
                    idx = 1;
                    format!("&({})", self.gen_expr(a)?)
                } else if matches!(name, "get" | "post" | "put" | "delete") {
                    format!("\"{}\"", name.to_ascii_uppercase())
                } else {
                    return Err(format!("method '{}' is not supported on requests Session", name));
                };
                let url_expr = args.get(idx).ok_or_else(|| format!("Session.{}() needs a URL", name))?;
                let url = self.gen_expr(url_expr)?;
                let (headers, params, json, data, timeout) = self.req_tail_parts(kwargs)?;
                Ok(format!("__qreq_session_do(&({}), {}, &({}), {}, {}, {}, {}, {})", o, method_code, url, headers, params, json, data, timeout))
            }
            Ty::RichConsole => match name {
                "print" => self.gen_rich_print_expr(args, kwargs, true),
                "rule" => {
                    let title = if args.is_empty() { "String::new()".to_string() } else { self.gen_expr(&args[0])? };
                    Ok(format!("{{ println!(\"{{}}\", __qrich_rule(&({}))); }}", title))
                }
                _ => Err(format!("method '{}' is not supported on rich Console", name)),
            },
            Ty::RichTable => {
                let o = self.gen_expr(obj)?;
                match name {
                    "add_column" => {
                        let mut items = Vec::new();
                        for a in args { items.push(self.render_value(a)?); }
                        Ok(format!("({}).borrow_mut().add_column(vec![{}])", o, items.join(", ")))
                    }
                    "add_row" => {
                        let mut items = Vec::new();
                        for a in args { items.push(self.render_value(a)?); }
                        Ok(format!("({}).borrow_mut().add_row(vec![{}])", o, items.join(", ")))
                    }
                    _ => Err(format!("method '{}' is not supported on rich Table", name)),
                }
            }
            other => Err(format!("method '{}' is not supported on {:?}", name, other)),
        }
    }

    pub(crate) fn push_value_str(&mut self, e: &Expr, spec: Option<&str>, var: &str) -> Result<String, String> {
        let t = self.expr_ty(e)?;
        if let Ty::Class(cname) = &t {
            let cname = cname.clone();
            let code = self.class_str_expr(e, &cname)?;
            return Ok(format!("{}.push_str(&({}));", var, code));
        }
        let code = self.gen_expr(e)?;
        match spec {
            Some(sp) if sp.starts_with('.') && sp.ends_with('f') => {
                let n = &sp[1..sp.len() - 1];
                Ok(format!("{}.push_str(&format!(\"{{:.*}}\", {}, ({} as f64)));", var, n, code))
            }
            Some(sp) if sp == "f" => Ok(format!(
                "{}.push_str(&format!(\"{{:.*}}\", 6, ({} as f64)));",
                var, code
            )),
            Some("d") => Ok(format!("{}.push_str(&format!(\"{{}}\", {}));", var, code)),
            Some("s") | Some("") | None => match t {
                Ty::Str => Ok(format!("{}.push_str(&({}));", var, code)),
                Ty::Path => Ok(format!("{}.push_str(&({}).__str());", var, code)),
                Ty::Bool => Ok(format!("{}.push_str(__qb({}));", var, code)),
                Ty::Float => Ok(format!("{}.push_str(&__qf({}));", var, code)),
                Ty::Int => Ok(format!("{}.push_str(&format!(\"{{}}\", {}));", var, code)),
                Ty::Json => Ok(format!("{}.push_str(&__qjson_py(&({})));", var, code)),
                Ty::QVal => Ok(format!("{}.push_str(&__qval_str(&({})));", var, code)),
                _ => Ok(format!("{}.push_str(&__qrepr(&({})));", var, code)),
            },
            Some(sp) => {
                let helper = match t {
                    Ty::Int => format!("__qfmt_i(({}) as i64, {:?})", code, sp),
                    Ty::Bool => format!(
                        "__qfmt_i(if {} {{ 1i64 }} else {{ 0i64 }}, {:?})",
                        code, sp
                    ),
                    Ty::Float => format!("__qfmt_f(({}) as f64, {:?})", code, sp),
                    Ty::Str => format!("__qfmt_s(&({}), {:?})", code, sp),
                    Ty::Path => format!("__qfmt_s(&({}).__str(), {:?})", code, sp),
                    Ty::QVal => {
                        return Err(format!(
                            "format spec '{}' is not supported on dynamic values (QVal)",
                            sp
                        ))
                    }
                    _ => return Err(format!("unsupported format spec '{}'", sp)),
                };
                Ok(format!("{}.push_str(&{});", var, helper))
            }
        }
    }

    pub(crate) fn emit_format(&mut self, tmpl: &str, args: &[Expr], kwargs: &[(String, Expr)]) -> Result<String, String> {
        let var = self.fresh("__fmt");
        let mut out = format!("{{ let mut {} = String::new();", var);
        let chars: Vec<char> = tmpl.chars().collect();
        let mut i = 0usize;
        let mut auto_idx = 0usize;
        while i < chars.len() {
            let c = chars[i];
            if c == '{' {
                if i + 1 < chars.len() && chars[i + 1] == '{' {
                    out.push_str(&format!(" {}.push('{{');", var));
                    i += 2;
                    continue;
                }
                let mut j = i + 1;
                while j < chars.len() && chars[j] != '}' {
                    j += 1;
                }
                if j >= chars.len() {
                    return Err("format(): unmatched '{'".to_string());
                }
                let inside: String = chars[i + 1..j].iter().collect();
                let (field, spec) = match inside.find(':') {
                    Some(p) => (&inside[..p], Some(&inside[p + 1..])),
                    None => (inside.as_str(), None),
                };
                let expr: Expr = if field.is_empty() {
                    let a = args.get(auto_idx).cloned().ok_or_else(|| "format(): not enough arguments".to_string())?;
                    auto_idx += 1;
                    a
                } else if field.chars().all(|d| d.is_ascii_digit()) {
                    let idx: usize = field.parse().map_err(|_| "format(): bad index".to_string())?;
                    args.get(idx).cloned().ok_or_else(|| "format(): index out of range".to_string())?
                } else if let Some((_, v)) = kwargs.iter().find(|(k, _)| k == field) {
                    v.clone()
                } else {
                    return Err(format!("format(): unknown field '{}'", field));
                };
                let push = self.push_value_str(&expr, spec, &var)?;
                out.push(' ');
                out.push_str(&push);
                i = j + 1;
            } else if c == '}' {
                if i + 1 < chars.len() && chars[i + 1] == '}' {
                    out.push_str(&format!(" {}.push('}}');", var));
                    i += 2;
                    continue;
                }
                return Err("format(): unmatched '}'".to_string());
            } else {
                let mut lit = String::new();
                while i < chars.len() && chars[i] != '{' && chars[i] != '}' {
                    lit.push(chars[i]);
                    i += 1;
                }
                out.push_str(&format!(" {}.push_str({:?});", var, lit));
            }
        }
        out.push_str(&format!(" {} }}", var));
        Ok(out)
    }

    pub(crate) fn emit_percent_format(&mut self, tmpl: &str, rhs: &Expr) -> Result<String, String> {
        let list: Vec<Expr> = match rhs {
            Expr::Tuple(items) => items.clone(),
            other => vec![other.clone()],
        };
        let var = self.fresh("__pct");
        let mut out = format!("{{ let mut {} = String::new();", var);
        let chars: Vec<char> = tmpl.chars().collect();
        let mut i = 0usize;
        let mut used = 0usize;
        while i < chars.len() {
            if chars[i] == '%' && i + 1 < chars.len() {
                if chars[i + 1] == '%' {
                    out.push_str(&format!(" {}.push('%');", var));
                    i += 2;
                    continue;
                }
                let mut j = i + 1;
                while j < chars.len() && !chars[j].is_alphabetic() {
                    j += 1;
                }
                if j >= chars.len() {
                    return Err("% formatting: bad format string".to_string());
                }
                let spec: String = chars[i + 1..=j].iter().collect();
                let arg = list.get(used).cloned().ok_or_else(|| "% formatting: not enough arguments".to_string())?;
                used += 1;
                let push = match spec.as_str() {
                    "s" => self.push_value_str(&arg, Some("s"), &var)?,
                    "d" | "i" => self.push_value_str(&arg, Some("d"), &var)?,
                    "f" => self.push_value_str(&arg, Some("f"), &var)?,
                    other if other.starts_with('.') && other.ends_with('f') => {
                        self.push_value_str(&arg, Some(other), &var)?
                    }
                    other => return Err(format!("% formatting: unsupported spec '{}'", other)),
                };
                out.push(' ');
                out.push_str(&push);
                i = j + 1;
            } else {
                let mut lit = String::new();
                while i < chars.len() && chars[i] != '%' {
                    lit.push(chars[i]);
                    i += 1;
                }
                out.push_str(&format!(" {}.push_str({:?});", var, lit));
            }
        }
        if used < list.len() {
            return Err("% formatting: too many arguments".to_string());
        }
        out.push_str(&format!(" {} }}", var));
        Ok(out)
    }

    pub(crate) fn gen_str_method(&mut self, obj: &Expr, name: &str, args: &[Expr], kwargs: &[(String, Expr)]) -> Result<String, String> {
        let o = self.gen_expr(obj)?;
        match name {
            "upper" => Ok(format!("({}).to_uppercase()", o)),
            "lower" => Ok(format!("({}).to_lowercase()", o)),
            "encode" | "decode" => Ok(format!("({}).clone()", o)),
            "replace" => {
                let a = self.gen_expr(&args[0])?;
                let b = self.gen_expr(&args[1])?;
                Ok(format!(
                    "({}).replace(({}).as_str(), ({}).as_str())",
                    o, a, b
                ))
            }
            "split" => {
                if args.is_empty() {
                    Ok(format!(
                        "({}).split_whitespace().map(|__s| __s.to_string()).collect::<Vec<String>>()",
                        o
                    ))
                } else {
                    let sep = self.gen_expr(&args[0])?;
                    Ok(format!(
                        "({}).split(({}).as_str()).map(|__s| __s.to_string()).collect::<Vec<String>>()",
                        o, sep
                    ))
                }
            }
            "strip" | "lstrip" | "rstrip" => {
                if args.is_empty() {
                    let m = match name {
                        "strip" => "trim",
                        "lstrip" => "trim_start",
                        _ => "trim_end",
                    };
                    Ok(format!("({}).{}().to_string()", o, m))
                } else {
                    let chars = self.gen_expr(&args[0])?;
                    let m = match name {
                        "strip" => "trim_matches",
                        "lstrip" => "trim_start_matches",
                        _ => "trim_end_matches",
                    };
                    Ok(format!(
                        "({}).{}(|__c: char| ({}).contains(__c)).to_string()",
                        o, m, chars
                    ))
                }
            }
            "startswith" => {
                let a = self.gen_expr(&args[0])?;
                Ok(format!("({}).starts_with(({}).as_str())", o, a))
            }
            "endswith" => {
                let a = self.gen_expr(&args[0])?;
                Ok(format!("({}).ends_with(({}).as_str())", o, a))
            }
            "count" => {
                let a = self.gen_expr(&args[0])?;
                Ok(format!("({}).matches(({}).as_str()).count() as i64", o, a))
            }
            "find" => {
                let a = self.gen_expr(&args[0])?;
                Ok(format!(
                    "({}).find(({}).as_str()).map(|__i| __i as i64).unwrap_or(-1)",
                    o, a
                ))
            }
            "isdigit" => Ok(format!(
                "{{ let __s = ({}).clone(); !__s.is_empty() && __s.chars().all(|c| c.is_numeric()) }}",
                o
            )),
            "isalpha" => Ok(format!(
                "{{ let __s = ({}).clone(); !__s.is_empty() && __s.chars().all(|c| c.is_alphabetic()) }}",
                o
            )),
            "isalnum" => Ok(format!(
                "{{ let __s = ({}).clone(); !__s.is_empty() && __s.chars().all(|c| c.is_alphanumeric()) }}",
                o
            )),
            "isspace" => Ok(format!(
                "{{ let __s = ({}).clone(); !__s.is_empty() && __s.chars().all(|c| c.is_whitespace()) }}",
                o
            )),
            "title" => Ok(format!("__qtitle(&({}))", o)),
            "capitalize" => Ok(format!("__qcapitalize(&({}))", o)),
            "splitlines" => Ok(format!("({}).lines().map(|__l| __l.to_string()).collect::<Vec<String>>()", o)),
            "zfill" => {
                let w = self.gen_expr(&args[0])?;
                Ok(format!("__qzfill(&({}), {})", o, w))
            }
            "center" | "ljust" | "rjust" => {
                let w = self.gen_expr(&args[0])?;
                let fill = if args.len() == 2 {
                    let f = self.gen_expr(&args[1])?;
                    format!("({}).chars().next().unwrap_or(' ')", f)
                } else {
                    "' '".to_string()
                };
                let f = match name {
                    "center" => "__qcenter",
                    "ljust" => "__qljust",
                    _ => "__qrjust",
                };
                Ok(format!("{}(&({}), {}, {})", f, o, w, fill))
            }
            "format" => {
                let tmpl = match obj {
                    Expr::Str(s) => s.clone(),
                    _ => return Err("format() needs a literal format string".to_string()),
                };
                self.emit_format(&tmpl, args, kwargs)
            }
            "join" => {
                let a = self.gen_expr(&args[0])?;
                Ok(format!(
                    "{{ let __sep = ({}).clone(); let __parts = ({}).clone(); __parts.iter().map(|__s| __s.as_str()).collect::<Vec<&str>>().join(__sep.as_str()) }}",
                    o, a
                ))
            }
            "rsplit" => {
                let sep = if !args.is_empty() {
                    let a = self.gen_expr(&args[0])?;
                    format!("Some(({}).clone())", a)
                } else {
                    "None".to_string()
                };
                let ms = if args.len() == 2 {
                    let m = self.gen_expr(&args[1])?;
                    format!("({})", m)
                } else {
                    "-1i64".to_string()
                };
                Ok(format!("__qrsplit(&({}), {}, {})", o, sep, ms))
            }
            "partition" => {
                let a = self.gen_expr(&args[0])?;
                Ok(format!("__qpartition(&({}), &({}), false)", o, a))
            }
            "rpartition" => {
                let a = self.gen_expr(&args[0])?;
                Ok(format!("__qpartition(&({}), &({}), true)", o, a))
            }
            "swapcase" => Ok(format!("__qswapcase(&({}))", o)),
            "casefold" => Ok(format!("({}).to_lowercase()", o)),
            "expandtabs" => {
                let n = if args.is_empty() {
                    "8i64".to_string()
                } else {
                    let t = self.gen_expr(&args[0])?;
                    format!("({}) as i64", t)
                };
                Ok(format!("__qexpandtabs(&({}), {})", o, n))
            }
            "isupper" => Ok(format!("__qisupper(&({}))", o)),
            "islower" => Ok(format!("__qislower(&({}))", o)),
            "istitle" => Ok(format!("__qistitle(&({}))", o)),
            "isnumeric" => Ok(format!(
                "{{ let __s = ({}).clone(); !__s.is_empty() && __s.chars().all(|c| c.is_numeric()) }}",
                o
            )),
            "isdecimal" => Ok(format!(
                "{{ let __s = ({}).clone(); !__s.is_empty() && __s.chars().all(|c| c.is_numeric()) }}",
                o
            )),
            "removeprefix" => {
                let a = self.gen_expr(&args[0])?;
                Ok(format!("__qremoveprefix(&({}), &({}))", o, a))
            }
            "removesuffix" => {
                let a = self.gen_expr(&args[0])?;
                Ok(format!("__qremovesuffix(&({}), &({}))", o, a))
            }
            _ => Err(format!("method '{}' is not supported on strings", name)),
        }
    }

    pub(crate) fn gen_list_method(
        &mut self,
        obj: &Expr,
        inner: &Ty,
        name: &str,
        args: &[Expr],
        kwargs: &[(String, Expr)],
    ) -> Result<String, String> {
        let var = match obj {
            Expr::Name(n) => n.clone(),
            _ => {
                return Err(format!(
                    "list method '{}()' needs a list variable",
                    name
                ))
            }
        };
        match name {
            "append" => {
                let at = self.expr_ty(&args[0])?;
                let a = self.gen_expr(&args[0])?;
                let v = self.coerce_value(inner, &at, a, "list item")?;
                Ok(format!("{{ {}.push({}); }}", var, v))
            }
            "pop" => {
                if args.is_empty() {
                    Ok(format!(
                        "{}.pop().unwrap_or_else(|| panic!(\"pop from empty list\"))",
                        var
                    ))
                } else {
                    let i = self.gen_expr(&args[0])?;
                    Ok(format!(
                        "{{ let __i = __qidx({}.len(), {}); {}.remove(__i) }}",
                        var, i, var
                    ))
                }
            }
            "remove" => {
                let at = self.expr_ty(&args[0])?;
                let a = self.gen_expr(&args[0])?;
                let v = self.coerce_value(inner, &at, a, "list item")?;
                Ok(format!(
                    "{{ let __v = {}; let __p = {}.iter().position(|__e| *__e == __v).unwrap_or_else(|| panic!(\"value not in list\")); {}.remove(__p); }}",
                    v, var, var
                ))
            }
            "extend" => {
                let a = self.gen_expr(&args[0])?;
                let at = self.expr_ty(&args[0])?;
                match at {
                    Ty::Set(_) => Ok(format!("{{ {}.extend(({}).iter().cloned()); }}", var, a)),
                    _ => Ok(format!("{{ {}.extend(({}).clone()); }}", var, a)),
                }
            }
            "insert" => {
                let i = self.gen_expr(&args[0])?;
                let at = self.expr_ty(&args[1])?;
                let a = self.gen_expr(&args[1])?;
                let v = self.coerce_value(inner, &at, a, "list item")?;
                Ok(format!(
                    "{{ let __i = __qinsert_idx({}.len(), {}); let __v = {}; {}.insert(__i, __v); }}",
                    var, i, v, var
                ))
            }
            "sort" => {
                let mut key_expr: Option<Expr> = None;
                let mut reverse_code: Option<String> = None;
                for (k, v) in kwargs {
                    match k.as_str() {
                        "reverse" => {
                            if self.expr_ty(v)? != Ty::Bool {
                                return Err("sort(reverse=...) needs a bool".to_string());
                            }
                            reverse_code = Some(self.gen_expr(v)?);
                        }
                        "key" => key_expr = Some(v.clone()),
                        other => return Err(format!("sort() keyword '{}' is not supported", other)),
                    }
                }
                let rev_setup = match &reverse_code {
                    Some(c) => format!("let __rev: bool = {};", c),
                    None => "let __rev: bool = false;".to_string(),
                };
                let cmp_body = if let Some(ke) = key_expr {
                    let ka = self.key_expr_for(&ke, inner, "__a.clone()")?;
                    let kb = self.key_expr_for(&ke, inner, "__b.clone()")?;
                    format!(
                        "let __ka = {{ {} }}; let __kb = {{ {} }}; let __c = __ka.partial_cmp(&__kb).unwrap_or(std::cmp::Ordering::Equal); if __rev {{ __c.reverse() }} else {{ __c }}",
                        ka, kb
                    )
                } else {
                    "let __c = __a.partial_cmp(__b).unwrap_or(std::cmp::Ordering::Equal); if __rev { __c.reverse() } else { __c }".to_string()
                };
                Ok(format!(
                    "{{ {} {}.sort_by(|__a, __b| {{ {} }}); }}",
                    rev_setup, var, cmp_body
                ))
            }
            "reverse" => Ok(format!("{{ {}.reverse(); }}", var)),
            "clear" => Ok(format!("{{ {}.clear(); }}", var)),
            "copy" => Ok(format!("({}).clone()", var)),
            "index" => {
                let at = self.expr_ty(&args[0])?;
                let a = self.gen_expr(&args[0])?;
                let v = self.coerce_value(inner, &at, a, "list item")?;
                Ok(format!(
                    "{{ let __v = {}; {}.iter().position(|__e| *__e == __v).unwrap_or_else(|| panic!(\"value not in list\")) as i64 }}",
                    v, var
                ))
            }
            "count" => {
                let at = self.expr_ty(&args[0])?;
                let a = self.gen_expr(&args[0])?;
                let v = self.coerce_value(inner, &at, a, "list item")?;
                Ok(format!(
                    "{{ let __v = {}; {}.iter().filter(|__e| **__e == __v).count() as i64 }}",
                    v, var
                ))
            }
            _ => Err(format!("method '{}' is not supported on lists", name)),
        }
    }

    pub(crate) fn gen_dict_method(
        &mut self,
        obj: &Expr,
        kty: &Ty,
        vty: &Ty,
        name: &str,
        args: &[Expr],
        is_default: bool,
        counter_key: Option<&Box<Ty>>,
    ) -> Result<String, String> {
        let o = self.gen_expr(obj)?;
        let counter = counter_key.is_some();
        let var = match obj {
            Expr::Name(n) => Some(n.clone()),
            _ => None,
        };
        match name {
            "keys" => {
                let d = self.fresh("__d");
                Ok(format!(
                    "{{ let {} = ({}).clone(); let mut __ks: Vec<{}> = {}.keys().cloned().collect(); __ks.sort(); __ks }}",
                    d, o, kty.rust(), d
                ))
            }
            "values" => {
                let d = self.fresh("__d");
                Ok(format!(
                    "{{ let {} = ({}).clone(); let mut __ks: Vec<{}> = {}.keys().cloned().collect(); __ks.sort(); __ks.into_iter().map(|__k| {}.get(&__k).unwrap().clone()).collect::<Vec<{}>>() }}",
                    d, o, kty.rust(), d, d, vty.rust()
                ))
            }
            "items" => {
                let d = self.fresh("__d");
                Ok(format!(
                    "{{ let {} = ({}).clone(); let mut __ks: Vec<{}> = {}.keys().cloned().collect(); __ks.sort(); __ks.into_iter().map(|__k| {{ let __v = {}.get(&__k).unwrap().clone(); (__k, __v) }}).collect::<Vec<({}, {})>>() }}",
                    d, o, kty.rust(), d, d, kty.rust(), vty.rust()
                ))
            }
            "get" => {
                let key = self.gen_expr(&args[0])?;
                if args.len() == 1 {
                    return Ok(format!("({}).get(&({})).cloned().unwrap_or_default()", o, key));
                }
                let def = self.gen_expr(&args[1])?;
                let v = self.copy_val(vty, def);
                if is_default {
                    let _ = is_default;
                }
                Ok(format!(
                    "({}).get(&({})).cloned().unwrap_or({})",
                    o, key, v
                ))
            }
            "update" => {
                let v = var.ok_or_else(|| "update() needs a dict variable".to_string())?;
                let a = self.gen_expr(&args[0])?;
                Ok(format!("{{ {}.extend(({}).clone()); }}", v, a))
            }
            "pop" => {
                let v = var.ok_or_else(|| "pop() needs a dict variable".to_string())?;
                let key = self.gen_expr(&args[0])?;
                if args.len() == 2 {
                    let d = self.gen_expr(&args[1])?;
                    let dc = self.copy_val(vty, d);
                    Ok(format!("{}.remove(&({})).unwrap_or({})", v, key, dc))
                } else {
                    Ok(format!(
                        "{}.remove(&({})).unwrap_or_else(|| panic!(\"key not found\"))",
                        v, key
                    ))
                }
            }
            "setdefault" => {
                let v = var.ok_or_else(|| "setdefault() needs a dict variable".to_string())?;
                let key = self.gen_expr(&args[0])?;
                let kc = self.copy_val(kty, key);
                let def = if args.len() == 2 {
                    let d = self.gen_expr(&args[1])?;
                    self.copy_val(vty, d)
                } else {
                    vty.default_rust()
                        .ok_or_else(|| "setdefault() without default needs a 2nd argument".to_string())?
                };
                Ok(format!(
                    "{{ let __sk = {}; let __sd = {}; match {}.get(&__sk) {{ Some(__sv) => __sv.clone(), None => {{ {}.insert(__sk, __sd.clone()); __sd }} }} }}",
                    kc, def, v, v
                ))
            }
            "clear" => {
                let v = var.ok_or_else(|| "clear() needs a dict variable".to_string())?;
                Ok(format!("{{ {}.clear(); }}", v))
            }
            "copy" => Ok(format!("({}).clone()", o)),
            "most_common" => {
                let d = self.fresh("__d");
                let limit = if args.is_empty() {
                    "usize::MAX".to_string()
                } else {
                    let n = self.gen_expr(&args[0])?;
                    format!("(({}) as usize)", n)
                };
                let kt = if counter {
                    kty.rust()
                } else {
                    kty.rust()
                };
                Ok(format!(
                    "{{ let {}: HashMap<{}, i64> = ({}).clone(); let mut __v: Vec<({}, i64)> = {}.into_iter().collect(); __v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))); __v.truncate({}); __v }}",
                    d, kt, o, kt, d, limit
                ))
            }
            _ => {
                let _ = (is_default, counter);
                Err(format!("method '{}' is not supported on dicts", name))
            }
        }
    }

    pub(crate) fn gen_set_method(
        &mut self,
        obj: &Expr,
        inner: &Ty,
        name: &str,
        args: &[Expr],
    ) -> Result<String, String> {
        let var = match obj {
            Expr::Name(n) => n.clone(),
            _ => return Err(format!("set method '{}()' needs a set variable", name)),
        };
        match name {
            "add" => {
                let a = self.gen_expr(&args[0])?;
                let v = self.copy_val(inner, a);
                Ok(format!("{{ {}.insert({}); }}", var, v))
            }
            "remove" => {
                let a = self.gen_expr(&args[0])?;
                let v = self.copy_val(inner, a);
                Ok(format!(
                    "{{ if !{}.remove(&({})) {{ panic!(\"set element not found\"); }} }}",
                    var, v
                ))
            }
            "discard" => {
                let a = self.gen_expr(&args[0])?;
                let v = self.copy_val(inner, a);
                Ok(format!("{{ {}.remove(&({})); }}", var, v))
            }
            "clear" => Ok(format!("{{ {}.clear(); }}", var)),
            "copy" => Ok(format!("({}).clone()", var)),
            "union" => {
                let a = self.gen_expr(&args[0])?;
                Ok(format!("{{ let mut __su = ({}).clone(); __su.extend(({}).iter().cloned()); __su }}", var, a))
            }
            "intersection" => {
                let a = self.gen_expr(&args[0])?;
                Ok(format!("{{ let __so = ({}).clone(); let mut __su = ({}).clone(); __su.retain(|__x| __so.contains(__x)); __su }}", a, var))
            }
            "difference" => {
                let a = self.gen_expr(&args[0])?;
                Ok(format!("{{ let __so = ({}).clone(); let mut __su = ({}).clone(); __su.retain(|__x| !__so.contains(__x)); __su }}", a, var))
            }
            _ => Err(format!("method '{}' is not supported on sets", name)),
        }
    }

    pub(crate) fn gen_deque_method(
        &mut self,
        obj: &Expr,
        inner: &Ty,
        name: &str,
        args: &[Expr],
    ) -> Result<String, String> {
        let var = match obj {
            Expr::Name(n) => n.clone(),
            _ => return Err(format!("deque method '{}()' needs a deque variable", name)),
        };
        match name {
            "append" => {
                let a = self.gen_expr(&args[0])?;
                let v = self.copy_val(inner, a);
                Ok(format!("{{ {}.push_back({}); }}", var, v))
            }
            "appendleft" => {
                let a = self.gen_expr(&args[0])?;
                let v = self.copy_val(inner, a);
                Ok(format!("{{ {}.push_front({}); }}", var, v))
            }
            "pop" => Ok(format!(
                "{}.pop_back().unwrap_or_else(|| panic!(\"pop from empty deque\"))",
                var
            )),
            "popleft" => Ok(format!(
                "{}.pop_front().unwrap_or_else(|| panic!(\"pop from empty deque\"))",
                var
            )),
            "extend" => {
                let a = self.gen_expr(&args[0])?;
                Ok(format!("{{ {}.extend(({}).clone()); }}", var, a))
            }
            "clear" => Ok(format!("{{ {}.clear(); }}", var)),
            "rotate" => {
                let a = self.gen_expr(&args[0])?;
                Ok(format!(
                    "{{ let __n = {}; let __len = {}.len() as i64; if __len > 0 {{ let __r = (((__n % __len) + __len) % __len) as usize; {}.rotate_right(__r); }} }}",
                    a, var, var
                ))
            }
            _ => Err(format!("method '{}' is not supported on deque", name)),
        }
    }
}

impl Gen {
    fn gen_sql_params(&mut self, e: &Expr) -> Result<String, String> {
        let ty = self.expr_ty(e)?;
        let val = self.gen_expr(e)?;
        match ty {
            Ty::List(inner) => {
                let conv = match *inner {
                    Ty::Int => "qint((__x).clone())",
                    Ty::Float => "qfloat((__x).clone())",
                    Ty::Str => "qstr(__x)",
                    Ty::Bool => "qbool((__x).clone())",
                    Ty::QVal => "(__x).clone()",
                    _ => return Err("execute() params list elements must be int, float, str, bool or QVal".to_string()),
                };
                Ok(format!("{{ let __qp = ({}); let mut __qv: Vec<QVal> = Vec::new(); for __x in __qp.iter() {{ __qv.push({}); }} __qv }}", val, conv))
            }
            Ty::Tuple(ts) => {
                let mut parts = Vec::new();
                for (i, t) in ts.iter().enumerate() {
                    let f = format!("__qp.{}", i);
                    let conv = match t {
                        Ty::Int => format!("qint({})", f),
                        Ty::Float => format!("qfloat({})", f),
                        Ty::Str => format!("qstr(&({}))", f),
                        Ty::Bool => format!("qbool({})", f),
                        Ty::QVal => f,
                        _ => return Err("execute() params tuple elements must be int, float, str, bool or QVal".to_string()),
                    };
                    parts.push(conv);
                }
                Ok(format!("{{ let __qp = ({}); vec![{}] }}", val, parts.join(", ")))
            }
            _ => Err("execute() params must be a list or tuple".to_string()),
        }
    }
}
