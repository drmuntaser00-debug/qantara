//! Code generator, part 3: switches and expressions for the Go subset (v0.29.0).

use crate::go::ast::*;
use crate::go::codegen::{struct_name_of, Codegen};

impl Codegen {
    pub(crate) fn gen_switch(
        &mut self,
        st: &Stmt,
        init: &Option<Box<Stmt>>,
        tag: &Option<Expr>,
        cases: &[SwitchCase],
        default: &Option<Vec<Stmt>>,
    ) -> Result<(), String> {
        self.push_scope();
        if let Some(i) = init {
            self.gen_stmt(i)?;
        }
        let old_sw = self.in_switch;
        self.in_switch = true;
        match tag {
            Some(t) => {
                let (tc, tty) = self.gen_expr(t)?;
                let n = self.next_tmp();
                let mname = format!("__m{}", n);
                if tty == Type::Str {
                    self.line(&format!("let {} = {};", mname, tc));
                    self.line(&format!("match {}.as_str() {{", mname));
                } else {
                    self.line(&format!("let {} = {};", mname, tc));
                    self.line(&format!("match {} {{", mname));
                }
                self.indent += 1;
                for case in cases {
                    let mut pats: Vec<String> = Vec::new();
                    for e in &case.exprs {
                        pats.push(self.gen_pattern(e, &tty)?);
                    }
                    self.line(&format!("{} => {{", pats.join(" | ")));
                    self.indent += 1;
                    self.push_scope();
                    for s in &case.body {
                        self.gen_stmt(s)?;
                    }
                    self.pop_scope();
                    self.indent -= 1;
                    self.line("}");
                }
                match default {
                    Some(body) => {
                        self.line("_ => {");
                        self.indent += 1;
                        self.push_scope();
                        for s in body {
                            self.gen_stmt(s)?;
                        }
                        self.pop_scope();
                        self.indent -= 1;
                        self.line("}");
                    }
                    None => {
                        self.line("_ => {}");
                    }
                }
                self.indent -= 1;
                self.line("}");
            }
            None => {
                let mut first = true;
                for case in cases {
                    let mut conds: Vec<String> = Vec::new();
                    for e in &case.exprs {
                        let (ec, et) = self.gen_expr(e)?;
                        let ec = self.coerce(ec, &et, &Type::Bool, e.line, e.col)?;
                        conds.push(ec);
                    }
                    let cond = conds.join(" || ");
                    if first {
                        self.line(&format!("if {} {{", cond));
                        first = false;
                    } else {
                        self.line(&format!("}} else if {} {{", cond));
                    }
                    self.indent += 1;
                    self.push_scope();
                    for s in &case.body {
                        self.gen_stmt(s)?;
                    }
                    self.pop_scope();
                    self.indent -= 1;
                }
                match default {
                    Some(body) => {
                        if first {
                            self.line("{");
                        } else {
                            self.line("} else {");
                        }
                        self.indent += 1;
                        self.push_scope();
                        for s in body {
                            self.gen_stmt(s)?;
                        }
                        self.pop_scope();
                        self.indent -= 1;
                        self.line("}");
                    }
                    None => {
                        if !first {
                            self.line("}");
                        }
                    }
                }
            }
        }
        self.in_switch = old_sw;
        self.pop_scope();
        let _ = st;
        Ok(())
    }

    pub(crate) fn one_arg<'a>(&self, args: &'a [Expr], e: &Expr, name: &str) -> Result<&'a Expr, String> {
        if args.len() != 1 {
            return Err(self.err_at(
                e.line,
                e.col,
                &format!("{} expects exactly 1 argument", name),
            ));
        }
        Ok(&args[0])
    }

    pub(crate) fn gen_args_typed(
        &mut self,
        args: &[Expr],
        expected: &[Type],
        fname: &str,
        e: &Expr,
    ) -> Result<Vec<String>, String> {
        if args.len() != expected.len() {
            return Err(self.err_at(
                e.line,
                e.col,
                &format!(
                    "{} expects {} argument(s), got {}",
                    fname,
                    expected.len(),
                    args.len()
                ),
            ));
        }
        let mut out: Vec<String> = Vec::new();
        for (a, wt) in args.iter().zip(expected.iter()) {
            let (c, t) = self.gen_expr(a)?;
            let c = self.coerce(c, &t, wt, a.line, a.col)?;
            out.push(c);
        }
        Ok(out)
    }

    pub(crate) fn fmt_print(
        &mut self,
        args: &[Expr],
        newline: bool,
    ) -> Result<(String, Type), String> {
        let mut pieces: Vec<String> = Vec::new();
        for a in args {
            let (c, t) = self.gen_expr(a)?;
            if t == Type::Void {
                return Err(self.err_at(a.line, a.col, "cannot print a value with no value"));
            }
            if matches!(t, Type::Ptr(_)) {
                return Err(self.err_at(
                    a.line,
                    a.col,
                    "printing pointer values is not supported",
                ));
            }
            if matches!(t, Type::Struct(_)) {
                return Err(self.err_at(
                    a.line,
                    a.col,
                    "printing a struct value is not supported; print its fields instead",
                ));
            }
            pieces.push(format!("({}).go_str()", c));
        }
        let mac = if newline { "println!" } else { "print!" };
        if pieces.is_empty() {
            return Ok((format!("{}()", mac), Type::Void));
        }
        let joined = if newline { " " } else { "" };
        let mut code = String::new();
        code.push_str(mac);
        code.push_str("(\"{}\", vec![");
        code.push_str(&pieces.join(", "));
        code.push_str("].join(\"");
        code.push_str(joined);
        code.push_str("\"))");
        Ok((code, Type::Void))
    }

    pub(crate) fn gen_expr(&mut self, e: &Expr) -> Result<(String, Type), String> {
        if let Some(r) = self.gen_expr_v29(e)? {
            return Ok(r);
        }
        match &e.kind {
            ExprKind::Int(n) => Ok((n.to_string(), Type::Int)),
            ExprKind::Float(f) => Ok((format!("{:?}", f), Type::Float)),
            ExprKind::Str(s) => Ok((format!("{:?}.to_string()", s), Type::Str)),
            ExprKind::Rune(c) => Ok((format!("{:?}", c), Type::Rune)),
            ExprKind::Bool(b) => Ok((
                if *b { "true".to_string() } else { "false".to_string() },
                Type::Bool,
            )),
            ExprKind::Ident(name) => {
                if let Some(t) = self.local_type(name) {
                    if self.self_name.as_deref() == Some(name.as_str()) {
                        return Ok(("self".to_string(), t));
                    }
                    let code = if t.is_copy() || matches!(t, Type::Ptr(_)) {
                        name.clone()
                    } else {
                        format!("{}.clone()", name)
                    };
                    return Ok((code, t));
                }
                if let Some((ct, is_str)) = self.consts.get(name).cloned() {
                    if is_str && ct == Type::Str {
                        return Ok((format!("{}.to_string()", name), Type::Str));
                    }
                    return Ok((name.clone(), ct));
                }
                Err(self.err_at(e.line, e.col, &format!("undefined: {}", name)))
            }
            ExprKind::Binary(op, l, r) => {
                let (lc, lt) = self.gen_expr(l)?;
                let (rc, rt) = self.gen_expr(r)?;
                let o = op.as_str();
                if o == "&&" || o == "||" {
                    let lc2 = self.coerce(lc, &lt, &Type::Bool, l.line, l.col)?;
                    let rc2 = self.coerce(rc, &rt, &Type::Bool, r.line, r.col)?;
                    return Ok((format!("({} {} {})", lc2, o, rc2), Type::Bool));
                }
                if o == "==" || o == "!=" || o == "<" || o == "<=" || o == ">" || o == ">=" {
                    let (lc2, rc2, common) = self.unify_pair(lc, &lt, rc, &rt, l, r)?;
                    if common == Type::Str
                        || common == Type::Bool
                        || common == Type::Int
                        || common == Type::Float
                        || common == Type::Rune
                    {
                        return Ok((format!("({} {} {})", lc2, o, rc2), Type::Bool));
                    }
                    return Err(self.err_at(
                        e.line,
                        e.col,
                        &format!("cannot compare values of type {}", common.display()),
                    ));
                }
                if o == "+" && lt == Type::Str && rt == Type::Str {
                    let mut code = String::from("format!(\"{}{}\", ");
                    code.push_str(&lc);
                    code.push_str(", ");
                    code.push_str(&rc);
                    code.push(')');
                    return Ok((code, Type::Str));
                }
                let (lc2, rc2, common) = self.unify_pair(lc, &lt, rc, &rt, l, r)?;
                match o {
                    "+" | "-" | "*" | "/" => {
                        if common == Type::Rune {
                            return Err(self.err_at(
                                e.line,
                                e.col,
                                "arithmetic on rune values is not supported",
                            ));
                        }
                        if common != Type::Int && common != Type::Float {
                            return Err(self.err_at(
                                e.line,
                                e.col,
                                &format!("operator '{}' is not supported on {}", o, common.display()),
                            ));
                        }
                        Ok((format!("({} {} {})", lc2, o, rc2), common))
                    }
                    "%" => {
                        if common != Type::Int {
                            return Err(self.err_at(e.line, e.col, "'%' needs integer values"));
                        }
                        Ok((format!("({} % {})", lc2, rc2), Type::Int))
                    }
                    "&" | "|" | "^" => {
                        if common != Type::Int {
                            return Err(self.err_at(
                                e.line,
                                e.col,
                                &format!("'{}' needs integer values", o),
                            ));
                        }
                        Ok((format!("({} {} {})", lc2, o, rc2), Type::Int))
                    }
                    "<<" | ">>" => {
                        if common != Type::Int {
                            return Err(self.err_at(
                                e.line,
                                e.col,
                                &format!("'{}' needs integer values", o),
                            ));
                        }
                        Ok((format!("({} {} (({}) as u32))", lc2, o, rc2), Type::Int))
                    }
                    _ => Err(self.err_at(
                        e.line,
                        e.col,
                        &format!("unsupported operator '{}'", o),
                    )),
                }
            }
            ExprKind::Unary(op, inner) => {
                let (c, t) = self.gen_expr(inner)?;
                match op.as_str() {
                    "-" => {
                        if t == Type::Int || t == Type::Float {
                            Ok((format!("(-{})", c), t))
                        } else {
                            Err(self.err_at(e.line, e.col, "unary '-' needs a number"))
                        }
                    }
                    "!" => {
                        let c2 = self.coerce(c, &t, &Type::Bool, inner.line, inner.col)?;
                        Ok((format!("(!{})", c2), Type::Bool))
                    }
                    _ => Err(self.err_at(
                        e.line,
                        e.col,
                        &format!("unsupported unary operator '{}'", op),
                    )),
                }
            }
            ExprKind::Addr(inner) => {
                let lv_ok = matches!(
                    &inner.kind,
                    ExprKind::Ident(_)
                        | ExprKind::Field(_, _)
                        | ExprKind::Deref(_)
                        | ExprKind::Index(_, _)
                );
                if lv_ok {
                    let (lv, t) = self.lvalue(inner)?;
                    Ok((format!("(&mut {})", lv), Type::Ptr(Box::new(t))))
                } else {
                    let (c, t) = self.gen_expr(inner)?;
                    Ok((format!("(&mut ({}))", c), Type::Ptr(Box::new(t))))
                }
            }
            ExprKind::Deref(inner) => {
                let (c, t) = self.gen_expr(inner)?;
                match t {
                    Type::Ptr(inner_t) => Ok((format!("(*{})", c), *inner_t)),
                    _ => Err(self.err_at(e.line, e.col, "cannot dereference a non-pointer")),
                }
            }
            ExprKind::Field(base, fname) => {
                if let ExprKind::Ident(pkg) = &base.kind {
                    if pkg == "math" {
                        if fname == "Pi" {
                            return Ok(("std::f64::consts::PI".to_string(), Type::Float));
                        }
                        if fname == "E" {
                            return Ok(("std::f64::consts::E".to_string(), Type::Float));
                        }
                        return Err(self.err_at(
                            e.line,
                            e.col,
                            &format!("unsupported math constant '{}'", fname),
                        ));
                    }
                }
                let (bc, bt) = self.gen_expr(base)?;
                let sname = match struct_name_of(&bt) {
                    Some(n) => n,
                    None => {
                        return Err(self.err_at(
                            e.line,
                            e.col,
                            "field access on a non-struct value",
                        ))
                    }
                };
                let fields = match self.struct_map.get(&sname) {
                    Some(f) => f.clone(),
                    None => {
                        return Err(self.err_at(
                            e.line,
                            e.col,
                            &format!("unknown struct '{}'", sname),
                        ))
                    }
                };
                let mut fty: Option<Type> = None;
                for (n, t) in &fields {
                    if n == fname {
                        fty = Some(t.clone());
                    }
                }
                match fty {
                    Some(t) => {
                        let code = if t.is_copy() || matches!(t, Type::Ptr(_)) {
                            format!("({}).{}", bc, fname)
                        } else {
                            format!("({}).{}.clone()", bc, fname)
                        };
                        Ok((code, t))
                    }
                    None => Err(self.err_at(
                        e.line,
                        e.col,
                        &format!("struct '{}' has no field '{}'", sname, fname),
                    )),
                }
            }
            ExprKind::Index(base, idx) => {
                let (bc, bt) = self.gen_expr(base)?;
                let (ic, it) = self.gen_expr(idx)?;
                match bt {
                    Type::Slice(elem) | Type::Array(elem, _) => {
                        let ic = self.coerce(ic, &it, &Type::Int, idx.line, idx.col)?;
                        Ok((format!("({})[({}) as usize]", bc, ic), *elem))
                    }
                    Type::Map(k, v) => {
                        let ic = self.coerce(ic, &it, k.as_ref(), idx.line, idx.col)?;
                        let z = self.zero(&v, e.line, e.col)?;
                        Ok((
                            format!("({}).get(&({})).cloned().unwrap_or({})", bc, ic, z),
                            *v,
                        ))
                    }
                    Type::Str => {
                        let ic = self.coerce(ic, &it, &Type::Int, idx.line, idx.col)?;
                        Ok((
                            format!("(({}).as_bytes()[({}) as usize] as i64)", bc, ic),
                            Type::Int,
                        ))
                    }
                    other => Err(self.err_at(
                        e.line,
                        e.col,
                        &format!("cannot index a value of type {}", other.display()),
                    )),
                }
            }
            ExprKind::SliceExpr(base, lo, hi) => {
                let (bc, bt) = self.gen_expr(base)?;
                let is_str = bt == Type::Str;
                let elem = match &bt {
                    Type::Slice(t) => (**t).clone(),
                    Type::Array(t, _) => (**t).clone(),
                    Type::Str => Type::Str,
                    other => {
                        return Err(self.err_at(
                            e.line,
                            e.col,
                            &format!("cannot slice a value of type {}", other.display()),
                        ))
                    }
                };
                let lo_c = match lo {
                    Some(x) => {
                        let (c, t) = self.gen_expr(x)?;
                        self.coerce(c, &t, &Type::Int, x.line, x.col)?
                    }
                    None => "0".to_string(),
                };
                let hi_c = match hi {
                    Some(x) => {
                        let (c, t) = self.gen_expr(x)?;
                        self.coerce(c, &t, &Type::Int, x.line, x.col)?
                    }
                    None => format!("({}).len()", bc),
                };
                if is_str {
                    Ok((
                        format!(
                            "({})[({}) as usize..({}) as usize].to_string()",
                            bc, lo_c, hi_c
                        ),
                        Type::Str,
                    ))
                } else {
                    Ok((
                        format!(
                            "({})[({}) as usize..({}) as usize].to_vec()",
                            bc, lo_c, hi_c
                        ),
                        Type::Slice(Box::new(elem)),
                    ))
                }
            }
            ExprKind::SliceLit(ty, elems) => match ty {
                Type::Slice(inner) => {
                    if elems.is_empty() {
                        return Ok((format!("Vec::<{}>::new()", inner.rust()), ty.clone()));
                    }
                    let mut parts: Vec<String> = Vec::new();
                    for el in elems {
                        let (c, t) = self.gen_expr(el)?;
                        parts.push(self.coerce(c, &t, inner, el.line, el.col)?);
                    }
                    Ok((format!("vec![{}]", parts.join(", ")), ty.clone()))
                }
                Type::Array(inner, n) => {
                    if elems.len() != *n {
                        return Err(self.err_at(
                            e.line,
                            e.col,
                            &format!(
                                "array literal has {} elements but its type needs {}",
                                elems.len(),
                                n
                            ),
                        ));
                    }
                    let mut parts: Vec<String> = Vec::new();
                    for el in elems {
                        let (c, t) = self.gen_expr(el)?;
                        parts.push(self.coerce(c, &t, inner, el.line, el.col)?);
                    }
                    Ok((format!("[{}]", parts.join(", ")), ty.clone()))
                }
                _ => Err(self.err_at(e.line, e.col, "invalid composite literal type")),
            },
            ExprKind::MapLit(kty, vty, entries) => {
                let mty = Type::Map(Box::new(kty.clone()), Box::new(vty.clone()));
                if entries.is_empty() {
                    return Ok((
                        format!(
                            "std::collections::HashMap::<{}, {}>::new()",
                            kty.rust(),
                            vty.rust()
                        ),
                        mty,
                    ));
                }
                let mut parts: Vec<String> = Vec::new();
                for (k, v) in entries {
                    let (kc, kt) = self.gen_expr(k)?;
                    let kc = self.coerce(kc, &kt, kty, k.line, k.col)?;
                    let (vc, vt) = self.gen_expr(v)?;
                    let vc = self.coerce(vc, &vt, vty, v.line, v.col)?;
                    parts.push(format!("({}, {})", kc, vc));
                }
                Ok((
                    format!(
                        "[{}].into_iter().collect::<std::collections::HashMap<{}, {}>>()",
                        parts.join(", "),
                        kty.rust(),
                        vty.rust()
                    ),
                    mty,
                ))
            }
            ExprKind::StructLit(name, fields) => {
                let sfields = match self.struct_map.get(name) {
                    Some(f) => f.clone(),
                    None => {
                        return Err(self.err_at(
                            e.line,
                            e.col,
                            &format!("unknown struct type '{}'", name),
                        ))
                    }
                };
                for (fname, _) in fields {
                    if !sfields.iter().any(|(n, _)| n == fname) {
                        return Err(self.err_at(
                            e.line,
                            e.col,
                            &format!("struct '{}' has no field '{}'", name, fname),
                        ));
                    }
                }
                let mut parts: Vec<String> = Vec::new();
                for (sname, st) in &sfields {
                    let mut found: Option<&Expr> = None;
                    for (fnm, fe) in fields {
                        if fnm == sname {
                            found = Some(fe);
                        }
                    }
                    let val = match found {
                        Some(fe) => {
                            let (c, t) = self.gen_expr(fe)?;
                            self.coerce(c, &t, st, fe.line, fe.col)?
                        }
                        None => self.zero(st, e.line, e.col)?,
                    };
                    parts.push(format!("{}: {}", sname, val));
                }
                Ok((
                    format!("{} {{ {} }}", name, parts.join(", ")),
                    Type::Struct(name.clone()),
                ))
            }
            ExprKind::Make(ty, args) => match ty {
                Type::Slice(inner) => {
                    let len_code = match args.get(0) {
                        Some(a) => {
                            let (lc, lt) = self.gen_expr(a)?;
                            self.coerce(lc, &lt, &Type::Int, a.line, a.col)?
                        }
                        None => "0".to_string(),
                    };
                    if len_code == "0" {
                        Ok((format!("Vec::<{}>::new()", inner.rust()), ty.clone()))
                    } else {
                        let z = self.zero(inner, e.line, e.col)?;
                        Ok((
                            format!("vec![{}; ({}) as usize]", z, len_code),
                            ty.clone(),
                        ))
                    }
                }
                Type::Map(k, v) => Ok((
                    format!(
                        "std::collections::HashMap::<{}, {}>::new()",
                        k.rust(),
                        v.rust()
                    ),
                    ty.clone(),
                )),
                _ => Err(self.err_at(
                    e.line,
                    e.col,
                    "make only supports slices and maps",
                )),
            },
            ExprKind::MethodCall(recv, name, args) => {
                let (rc, rt) = self.gen_expr(recv)?;
                let sname = match struct_name_of(&rt) {
                    Some(n) => n,
                    None => {
                        return Err(self.err_at(
                            e.line,
                            e.col,
                            "method call on a non-struct value",
                        ))
                    }
                };
                let sig = match self.methods.get(&sname).and_then(|m| m.get(name)) {
                    Some(s) => s.clone(),
                    None => {
                        return Err(self.err_at(
                            e.line,
                            e.col,
                            &format!("unknown method '{}.{}'", sname, name),
                        ))
                    }
                };
                if args.len() != sig.params.len() {
                    return Err(self.err_at(
                        e.line,
                        e.col,
                        &format!(
                            "method '{}' expects {} argument(s), got {}",
                            name,
                            sig.params.len(),
                            args.len()
                        ),
                    ));
                }
                let mut rcode = rc;
                if sig.ptr_recv && !matches!(rt, Type::Ptr(_)) {
                    if let ExprKind::Ident(n) = &recv.kind {
                        if self.self_name.as_deref() == Some(n.as_str()) {
                            rcode = "self".to_string();
                        } else {
                            rcode = n.clone();
                        }
                    }
                }
                let mut parts: Vec<String> = Vec::new();
                for (a, wt) in args.iter().zip(sig.params.iter()) {
                    let (c, t) = self.gen_expr(a)?;
                    parts.push(self.coerce(c, &t, wt, a.line, a.col)?);
                }
                Ok((
                    format!("({}).{}({})", rcode, name, parts.join(", ")),
                    sig.ret,
                ))
            }
            ExprKind::Spread(_) => Err(self.err_at(
                e.line,
                e.col,
                "'...' is only supported inside append(...)",
            )),
            ExprKind::Range(_) => Err(self.err_at(
                e.line,
                e.col,
                "'range' is only valid in a for loop",
            )),
            ExprKind::Call(name, args) => self.gen_call(e, name, args),
        }
    }
}
