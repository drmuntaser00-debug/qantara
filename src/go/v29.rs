//! Go frontend, part 5 (v0.29.0): multiple return values and error values,
//! `defer`, extra standard-library calls, conversions and deterministic
//! map ranges.
//!
//! Lowering choices:
//! * `error` is lowered to `String`; the empty string stands for `nil`.
//!   `errors.New`/`fmt.Errorf` produce the message, `err == nil` becomes
//!   `err.is_empty()`, `err.Error()` is the string itself and printing an
//!   error prints its message.
//! * a function with several results returns a Rust tuple `(T1, T2, ...)`
//!   (so `(int, error)` is `(i64, String)`); `a, b := f()` destructures it.
//! * `defer f(...)` records the call and emits it at every function exit in
//!   LIFO order. Arguments are evaluated at exit, not at the defer statement.

use crate::go::ast::*;
use crate::go::codegen::Codegen;

fn is_nil_sentinel(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Call(n, a) => n == "__go_nil" && a.is_empty(),
        _ => false,
    }
}

impl Codegen {
    /// Statements handled here: returns (to flush defers), defers and
    /// multi-value short declarations / assignments.
    /// Returns Ok(true) when the statement was emitted.
    pub(crate) fn gen_stmt_v29(&mut self, st: &Stmt) -> Result<bool, String> {
        match &st.kind {
            StmtKind::Defer(e) => {
                self.gen_defer_stmt(st, e)?;
                Ok(true)
            }
            StmtKind::Return(vals) => {
                self.gen_return_stmt(st, vals)?;
                Ok(true)
            }
            StmtKind::ShortDecl { names, values } => {
                if values.len() != 1 {
                    return Ok(false);
                }
                let v = &values[0];
                if names.len() == 1 {
                    if is_nil_sentinel(v) {
                        return Err(self.err_at(
                            st.line,
                            st.col,
                            "nil is only supported for error values (return, assignment to an error, or comparison)",
                        ));
                    }
                    if let Some(arity) = self.call_arity(v) {
                        if arity > 1 {
                            return Err(self.err_at(
                                st.line,
                                st.col,
                                "multiple return values in single-value context",
                            ));
                        }
                    }
                    return Ok(false);
                }
                self.gen_multi(st, names, v, true)?;
                Ok(true)
            }
            StmtKind::Assign { targets, values, op } => {
                if op.as_str() != "=" {
                    return Ok(false);
                }
                if values.len() == 1 && targets.len() == 1 && is_nil_sentinel(&values[0]) {
                    let (lc, lt) = self.lvalue(&targets[0])?;
                    let c = self.coerce(
                        "String::new()".to_string(),
                        &Type::Error,
                        &lt,
                        st.line,
                        st.col,
                    )?;
                    self.line(&format!("{} = {};", lc, c));
                    return Ok(true);
                }
                if values.len() == 1 && targets.len() > 1 {
                    let mut names: Vec<String> = Vec::new();
                    for t in targets {
                        match &t.kind {
                            ExprKind::Ident(n) => names.push(n.clone()),
                            _ => {
                                return Err(self.err_at(
                                    t.line,
                                    t.col,
                                    "multi-value assignment needs variable names on the left",
                                ))
                            }
                        }
                    }
                    self.gen_multi(st, &names, &values[0], false)?;
                    return Ok(true);
                }
                Ok(false)
            }
            _ => Ok(false),
        }
    }

    pub(crate) fn call_arity(&self, e: &Expr) -> Option<usize> {
        if let ExprKind::Call(fname, _args) = &e.kind {
            if let Some(sig) = self.funcs.get(fname) {
                return Some(match &sig.ret {
                    Type::Tuple(ts) => ts.len(),
                    Type::Void => 0,
                    _ => 1,
                });
            }
            if fname == "strconv.Atoi"
                || fname == "strconv.ParseInt"
                || fname == "strconv.ParseFloat"
            {
                return Some(2);
            }
        }
        None
    }

    pub(crate) fn flush_defers(&mut self) {
        let lines: Vec<String> = match self.defers.last() {
            Some(ds) => ds.iter().rev().cloned().collect(),
            None => Vec::new(),
        };
        for code in lines {
            self.line(&format!("{};", code));
        }
    }

    pub(crate) fn gen_defer_stmt(&mut self, st: &Stmt, e: &Expr) -> Result<(), String> {
        match &e.kind {
            ExprKind::Call(_, _) | ExprKind::MethodCall(_, _, _) => {}
            _ => return Err(self.err_at(st.line, st.col, "defer needs a function call")),
        }
        let (c, _t) = self.gen_expr(e)?;
        if let Some(ds) = self.defers.last_mut() {
            ds.push(c);
        }
        Ok(())
    }

    pub(crate) fn gen_expected(
        &mut self,
        x: &Expr,
        expected: &Type,
    ) -> Result<(String, Type), String> {
        if is_nil_sentinel(x) {
            if *expected == Type::Error {
                return Ok(("String::new()".to_string(), Type::Error));
            }
            return Err(self.err_at(
                x.line,
                x.col,
                &format!("nil cannot be used as {}", expected.display()),
            ));
        }
        self.gen_expr(x)
    }

    pub(crate) fn gen_return_stmt(&mut self, st: &Stmt, vals: &[Expr]) -> Result<(), String> {
        let rets = self.cur_rets.clone();
        if vals.is_empty() {
            if self.cur_ret != Type::Void {
                return Err(self.err_at(
                    st.line,
                    st.col,
                    "missing return value in a function that returns a value",
                ));
            }
            self.flush_defers();
            self.line("return;");
            return Ok(());
        }
        if rets.is_empty() {
            return Err(self.err_at(
                st.line,
                st.col,
                "return with a value in a function that returns nothing",
            ));
        }
        if rets.len() == 1 {
            let x = &vals[0];
            let (c, t) = self.gen_expected(x, &rets[0])?;
            let c = self.coerce(c, &t, &rets[0], x.line, x.col)?;
            self.flush_defers();
            self.line(&format!("return {};", c));
            return Ok(());
        }
        if vals.len() == 1 {
            if let ExprKind::Call(_, _) = &vals[0].kind {
                let x = &vals[0];
                let (c, t) = self.gen_expr(x)?;
                if let Type::Tuple(ts) = &t {
                    if ts.len() == rets.len() {
                        if *ts != rets {
                            return Err(self.err_at(
                                x.line,
                                x.col,
                                "returned values do not match the function's result types",
                            ));
                        }
                        self.flush_defers();
                        self.line(&format!("return {};", c));
                        return Ok(());
                    }
                }
                return Err(self.err_at(
                    x.line,
                    x.col,
                    &format!("return needs {} values, got 1", rets.len()),
                ));
            }
        }
        if vals.len() != rets.len() {
            return Err(self.err_at(
                st.line,
                st.col,
                &format!("return needs {} values, got {}", rets.len(), vals.len()),
            ));
        }
        let mut parts: Vec<String> = Vec::new();
        for (x, rt) in vals.iter().zip(rets.iter()) {
            let (c, t) = self.gen_expected(x, rt)?;
            let c = self.coerce(c, &t, rt, x.line, x.col)?;
            parts.push(c);
        }
        self.flush_defers();
        self.line(&format!("return ({});", parts.join(", ")));
        Ok(())
    }

    pub(crate) fn bind_tuple(
        &mut self,
        st: &Stmt,
        names: &[String],
        tys: &[Type],
        call_code: &str,
        is_short: bool,
    ) -> Result<(), String> {
        let n = self.next_tmp();
        if is_short {
            let mut pats: Vec<String> = Vec::new();
            let mut defs: Vec<(String, Type)> = Vec::new();
            for (nm, ty) in names.iter().zip(tys.iter()) {
                if nm == "_" {
                    pats.push("_".to_string());
                } else {
                    pats.push(format!("mut {}", nm));
                    defs.push((nm.clone(), ty.clone()));
                }
            }
            self.line(&format!("let ({}) = {};", pats.join(", "), call_code));
            for (nm, ty) in defs {
                self.define(&nm, ty);
            }
            return Ok(());
        }
        let mut pats: Vec<String> = Vec::new();
        for (i, nm) in names.iter().enumerate() {
            if nm == "_" {
                pats.push("_".to_string());
            } else {
                pats.push(format!("mut __mt{}_{}", n, i));
            }
        }
        self.line(&format!("let ({}) = {};", pats.join(", "), call_code));
        for (i, nm) in names.iter().enumerate() {
            if nm == "_" {
                continue;
            }
            let tmp = format!("__mt{}_{}", n, i);
            let (l, t) = self.assign_name_lvalue(nm, st.line, st.col)?;
            let c = self.coerce(tmp, &tys[i], &t, st.line, st.col)?;
            self.line(&format!("{} = {};", l, c));
        }
        Ok(())
    }

    pub(crate) fn gen_multi(
        &mut self,
        st: &Stmt,
        names: &[String],
        value: &Expr,
        is_short: bool,
    ) -> Result<(), String> {
        if is_nil_sentinel(value) {
            return Err(self.err_at(st.line, st.col, "nil is only supported for error values"));
        }
        if let ExprKind::Call(fname, args) = &value.kind {
            if let Some(sig) = self.funcs.get(fname).cloned() {
                if let Type::Tuple(rets) = sig.ret.clone() {
                    if rets.len() != names.len() {
                        return Err(self.err_at(
                            st.line,
                            st.col,
                            &format!(
                                "function '{}' returns {} values but {} variables were given",
                                fname,
                                rets.len(),
                                names.len()
                            ),
                        ));
                    }
                    let (call_code, _t) = self.gen_expr(value)?;
                    return self.bind_tuple(st, names, &rets, &call_code, is_short);
                }
                let _ = self.gen_expr(value)?;
                return Err(self.err_at(
                    st.line,
                    st.col,
                    &format!("function '{}' returns a single value", fname),
                ));
            }
            if fname == "strconv.Atoi"
                || fname == "strconv.ParseInt"
                || fname == "strconv.ParseFloat"
            {
                if names.len() != 2 {
                    return Err(self.err_at(
                        st.line,
                        st.col,
                        &format!("{} returns 2 values; use 2 variables", fname),
                    ));
                }
                return self.gen_strconv_two(st, names, value, fname, args, is_short);
            }
        }
        if let ExprKind::Index(_, _) = &value.kind {
            if names.len() != 2 {
                return Err(self.err_at(
                    st.line,
                    st.col,
                    "a map lookup returns 2 values; use 2 variables",
                ));
            }
            return self.gen_two_value(st, names, value, is_short);
        }
        if let ExprKind::Call(_, _) = &value.kind {
            let _ = self.gen_expr(value)?;
        }
        Err(self.err_at(
            st.line,
            st.col,
            "this expression returns a single value",
        ))
    }

    pub(crate) fn gen_strconv_two(
        &mut self,
        st: &Stmt,
        names: &[String],
        value: &Expr,
        fname: &str,
        args: &[Expr],
        is_short: bool,
    ) -> Result<(), String> {
        let n = self.next_tmp();
        if args.is_empty() {
            return Err(self.err_at(
                value.line,
                value.col,
                &format!("{} needs an argument", fname),
            ));
        }
        let (sc, stt) = self.gen_expr(&args[0])?;
        let sc = self.coerce(sc, &stt, &Type::Str, args[0].line, args[0].col)?;
        let rt: &str;
        let zero: &str;
        if fname == "strconv.ParseFloat" {
            rt = "f64";
            zero = "0.0";
        } else {
            rt = "i64";
            zero = "0";
        }
        let mut parse_expr = String::new();
        if fname == "strconv.ParseInt" {
            if args.len() != 3 {
                return Err(self.err_at(
                    value.line,
                    value.col,
                    "strconv.ParseInt expects (s, base, bitSize)",
                ));
            }
            let base = match &args[1].kind {
                ExprKind::Int(b) => *b,
                _ => {
                    return Err(self.err_at(
                        args[1].line,
                        args[1].col,
                        "ParseInt needs a literal base",
                    ))
                }
            };
            match base {
                10 | 0 => parse_expr.push_str(&format!("__ps{n}.trim().parse::<i64>()")),
                16 => parse_expr.push_str(&format!("i64::from_str_radix(__ps{n}.trim(), 16)")),
                8 => parse_expr.push_str(&format!("i64::from_str_radix(__ps{n}.trim(), 8)")),
                2 => parse_expr.push_str(&format!("i64::from_str_radix(__ps{n}.trim(), 2)")),
                _ => {
                    return Err(self.err_at(
                        args[1].line,
                        args[1].col,
                        "ParseInt supports base 0, 2, 8, 10 and 16",
                    ))
                }
            }
        } else if fname == "strconv.ParseFloat" {
            parse_expr.push_str(&format!("__ps{n}.trim().parse::<f64>()"));
        } else {
            parse_expr.push_str(&format!("__ps{n}.trim().parse::<i64>()"));
        }
        let mut l1 = String::new();
        l1.push_str("let __ps");
        l1.push_str(&n.to_string());
        l1.push_str(" = ");
        l1.push_str(&sc);
        l1.push(';');
        self.line(&l1);
        let mut l2 = String::new();
        l2.push_str("let (__va");
        l2.push_str(&n.to_string());
        l2.push_str(", __vb");
        l2.push_str(&n.to_string());
        l2.push_str("): (");
        l2.push_str(rt);
        l2.push_str(", String) = match (");
        l2.push_str(&parse_expr);
        l2.push_str(") { Ok(__v) => (__v, String::new()), Err(_) => (");
        l2.push_str(zero);
        l2.push_str(", format!(\"");
        l2.push_str(fname);
        l2.push_str(": parsing {:?}: invalid syntax\", __ps");
        l2.push_str(&n.to_string());
        l2.push_str(")) };");
        self.line(&l2);
        let first = format!("__va{}", n);
        let second = format!("__vb{}", n);
        let ty = if rt == "f64" { Type::Float } else { Type::Int };
        if is_short {
            self.emit_binding(&names[0], &ty, &first, false)?;
            self.emit_binding(&names[1], &Type::Error, &second, false)?;
        } else {
            self.store_or_discard(&names[0], first, &ty, st.line, st.col)?;
            self.store_or_discard(&names[1], second, &Type::Error, st.line, st.col)?;
        }
        Ok(())
    }

    pub(crate) fn gen_byte_slice_conv(
        &mut self,
        e: &Expr,
        args: &[Expr],
    ) -> Result<(String, Type), String> {
        if args.len() != 1 {
            return Err(self.err_at(e.line, e.col, "[]byte(...) expects 1 argument"));
        }
        let (c, t) = self.gen_expr(&args[0])?;
        match t {
            Type::Str => Ok((
                format!(
                    "(({}).as_bytes().iter().map(|__b| *__b as i64).collect::<Vec<i64>>())",
                    c
                ),
                Type::Slice(Box::new(Type::Int)),
            )),
            Type::Slice(inner) => {
                if *inner == Type::Int {
                    Ok((c, Type::Slice(Box::new(Type::Int))))
                } else {
                    Err(self.err_at(
                        args[0].line,
                        args[0].col,
                        "[]byte(...) needs a string or a byte slice",
                    ))
                }
            }
            other => Err(self.err_at(
                e.line,
                e.col,
                &format!("cannot convert {} to []byte", other.display()),
            )),
        }
    }

    pub(crate) fn gen_expr_v29(&mut self, e: &Expr) -> Result<Option<(String, Type)>, String> {
        match &e.kind {
            ExprKind::Call(name, args) => {
                if name == "__go_byte_slice" {
                    return Ok(Some(self.gen_byte_slice_conv(e, args)?));
                }
                if let Some(r) = self.gen_call_v29(e, name, args)? {
                    return Ok(Some(r));
                }
                Ok(None)
            }
            ExprKind::Binary(op, l, r) => {
                let o = op.as_str();
                if o == "==" || o == "!=" {
                    let l_nil = is_nil_sentinel(l);
                    let r_nil = is_nil_sentinel(r);
                    if l_nil || r_nil {
                        let other = if l_nil { r } else { l };
                        if is_nil_sentinel(other) {
                            return Err(self.err_at(e.line, e.col, "cannot compare nil with nil"));
                        }
                        let (c, t) = self.gen_expr(other)?;
                        if t != Type::Error {
                            return Err(self.err_at(
                                e.line,
                                e.col,
                                &format!(
                                    "cannot compare a value of type {} with nil",
                                    t.display()
                                ),
                            ));
                        }
                        let code = if o == "==" {
                            format!("({}).is_empty()", c)
                        } else {
                            format!("!({}).is_empty()", c)
                        };
                        return Ok(Some((code, Type::Bool)));
                    }
                }
                Ok(None)
            }
            ExprKind::Field(base, fname) => {
                if let ExprKind::Ident(pkg) = &base.kind {
                    if pkg == "os" && fname == "Args" {
                        return Ok(Some((
                            "std::env::args().collect::<Vec<String>>()".to_string(),
                            Type::Slice(Box::new(Type::Str)),
                        )));
                    }
                }
                Ok(None)
            }
            ExprKind::MethodCall(recv, name, args) => {
                if name == "Error" && args.is_empty() {
                    let (rc, rt) = self.gen_expr(recv)?;
                    if rt == Type::Error {
                        return Ok(Some((rc, Type::Str)));
                    }
                }
                Ok(None)
            }
            _ => Ok(None),
        }
    }

    pub(crate) fn gen_call_v29(
        &mut self,
        e: &Expr,
        name: &str,
        args: &[Expr],
    ) -> Result<Option<(String, Type)>, String> {
        match name {
            "__go_nil" => Err(self.err_at(
                e.line,
                e.col,
                "nil is only supported for error values (return, assignment to an error, or comparison)",
            )),
            "errors.New" => {
                let p = self.gen_args_typed(args, &[Type::Str], name, e)?;
                Ok(Some((format!("({}).to_string()", p[0]), Type::Error)))
            }
            "fmt.Errorf" => {
                let (c, _t) = self.gen_printf(args, e, true)?;
                Ok(Some((c, Type::Error)))
            }
            "rune" => {
                let a = self.one_arg(args, e, "rune")?;
                let (c, t) = self.gen_expr(a)?;
                match t {
                    Type::Rune => Ok(Some((c, Type::Rune))),
                    Type::Int => Ok(Some((
                        format!(
                            "char::from_u32(({}) as u32).unwrap_or('\\u{{fffd}}')",
                            c
                        ),
                        Type::Rune,
                    ))),
                    other => Err(self.err_at(
                        e.line,
                        e.col,
                        &format!("cannot convert {} to rune", other.display()),
                    )),
                }
            }
            "string" => {
                if args.len() == 1 {
                    let (c, t) = self.gen_expr(&args[0])?;
                    if let Type::Slice(inner) = &t {
                        if **inner == Type::Int {
                            return Ok(Some((
                                format!(
                                    "String::from_utf8_lossy(&({}).iter().map(|__x| *__x as u8).collect::<Vec<u8>>()).to_string()",
                                    c
                                ),
                                Type::Str,
                            )));
                        }
                    }
                }
                Ok(None)
            }
            "copy" => {
                if args.len() != 2 {
                    return Err(self.err_at(e.line, e.col, "copy expects 2 arguments"));
                }
                let (dc, dt) = self.lvalue(&args[0])?;
                let delem = match &dt {
                    Type::Slice(t) => (**t).clone(),
                    _ => {
                        return Err(self.err_at(args[0].line, args[0].col, "copy needs slices"))
                    }
                };
                let (sc, stt) = self.gen_expr(&args[1])?;
                let selem = match &stt {
                    Type::Slice(t) => (**t).clone(),
                    _ => {
                        return Err(self.err_at(args[1].line, args[1].col, "copy needs slices"))
                    }
                };
                if delem != selem {
                    return Err(self.err_at(
                        e.line,
                        e.col,
                        "copy needs slices with the same element type",
                    ));
                }
                let n = self.next_tmp().to_string();
                let mut code = String::new();
                code.push_str("{ let __cs");
                code.push_str(&n);
                code.push_str(" = (");
                code.push_str(&sc);
                code.push_str(").clone(); let __cn");
                code.push_str(&n);
                code.push_str(" = __cs");
                code.push_str(&n);
                code.push_str(".len().min((");
                code.push_str(&dc);
                code.push_str(").len()); for __ci");
                code.push_str(&n);
                code.push_str(" in 0..__cn");
                code.push_str(&n);
                code.push_str(" { ");
                code.push_str(&dc);
                code.push_str("[__ci");
                code.push_str(&n);
                code.push_str("] = __cs");
                code.push_str(&n);
                code.push_str("[__ci");
                code.push_str(&n);
                code.push_str("].clone(); } __cn");
                code.push_str(&n);
                code.push_str(" as i64 }");
                Ok(Some((code, Type::Int)))
            }
            "sort.Ints" | "sort.Strings" | "slices.Sort" => {
                if args.len() != 1 {
                    return Err(self.err_at(e.line, e.col, &format!("{} expects 1 argument", name)));
                }
                let (lc, lt) = self.lvalue(&args[0])?;
                let ok = match &lt {
                    Type::Slice(t) => **t == Type::Int || **t == Type::Str,
                    _ => false,
                };
                if !ok {
                    return Err(self.err_at(
                        args[0].line,
                        args[0].col,
                        &format!("{} needs a slice of int or string", name),
                    ));
                }
                Ok(Some((format!("{}.sort()", lc), Type::Void)))
            }
            "sort.Slice" | "sort.SliceStable" => Err(self.err_at(
                e.line,
                e.col,
                "sort.Slice is not supported in this Go subset (use sort.Ints or sort.Strings)",
            )),
            "slices.Contains" | "slices.Index" => {
                if args.len() != 2 {
                    return Err(self.err_at(e.line, e.col, &format!("{} expects 2 arguments", name)));
                }
                let (ac, at) = self.gen_expr(&args[0])?;
                let elem = match &at {
                    Type::Slice(t) => (**t).clone(),
                    _ => {
                        return Err(self.err_at(
                            args[0].line,
                            args[0].col,
                            &format!("{} needs a slice", name),
                        ))
                    }
                };
                let (vc, vt) = self.gen_expr(&args[1])?;
                let vc = self.coerce(vc, &vt, &elem, args[1].line, args[1].col)?;
                if name == "slices.Contains" {
                    Ok(Some((
                        format!("({}).iter().any(|__x| *__x == {})", ac, vc),
                        Type::Bool,
                    )))
                } else {
                    Ok(Some((
                        format!(
                            "({}).iter().position(|__x| *__x == {}).map(|__i| __i as i64).unwrap_or(-1)",
                            ac, vc
                        ),
                        Type::Int,
                    )))
                }
            }
            "strings.LastIndex" => {
                let p = self.gen_args_typed(args, &[Type::Str, Type::Str], name, e)?;
                Ok(Some((
                    format!(
                        "({}).rfind(({}).as_str()).map(|__i| __i as i64).unwrap_or(-1)",
                        p[0], p[1]
                    ),
                    Type::Int,
                )))
            }
            "strings.TrimPrefix" | "strings.TrimSuffix" => {
                let p = self.gen_args_typed(args, &[Type::Str, Type::Str], name, e)?;
                let m = if name == "strings.TrimPrefix" {
                    "strip_prefix"
                } else {
                    "strip_suffix"
                };
                Ok(Some((
                    format!(
                        "{{ let __tp = {}; let __tpre = {}; __tp.{}(__tpre.as_str()).unwrap_or(__tp.as_str()).to_string() }}",
                        p[0], p[1], m
                    ),
                    Type::Str,
                )))
            }
            "strings.ToTitle" => {
                let p = self.gen_args_typed(args, &[Type::Str], name, e)?;
                Ok(Some((format!("({}).to_uppercase()", p[0]), Type::Str)))
            }
            "strconv.FormatInt" => {
                if args.len() != 2 {
                    return Err(self.err_at(
                        e.line,
                        e.col,
                        "strconv.FormatInt expects 2 arguments",
                    ));
                }
                let (ic, it) = self.gen_expr(&args[0])?;
                let ic = self.coerce(ic, &it, &Type::Int, args[0].line, args[0].col)?;
                let base = match &args[1].kind {
                    ExprKind::Int(b) => *b,
                    _ => {
                        return Err(self.err_at(
                            args[1].line,
                            args[1].col,
                            "FormatInt needs a literal base",
                        ))
                    }
                };
                let code = match base {
                    10 => format!("({}).to_string()", ic),
                    16 => format!("format!(\"{{:x}}\", {})", ic),
                    8 => format!("format!(\"{{:o}}\", {})", ic),
                    2 => format!("format!(\"{{:b}}\", {})", ic),
                    _ => {
                        return Err(self.err_at(
                            args[1].line,
                            args[1].col,
                            "FormatInt supports base 2, 8, 10 and 16",
                        ))
                    }
                };
                Ok(Some((code, Type::Str)))
            }
            "strconv.Atoi" | "strconv.ParseInt" | "strconv.ParseFloat" => Err(self.err_at(
                e.line,
                e.col,
                &format!("{} returns two values: use `v, err := {}(...)`", name, name),
            )),
            "math.Mod" => {
                if args.len() != 2 {
                    return Err(self.err_at(e.line, e.col, "math.Mod expects 2 arguments"));
                }
                let (a, at) = self.gen_expr(&args[0])?;
                let (b, bt) = self.gen_expr(&args[1])?;
                let a2 = self.coerce(a, &at, &Type::Float, args[0].line, args[0].col)?;
                let b2 = self.coerce(b, &bt, &Type::Float, args[1].line, args[1].col)?;
                Ok(Some((format!("(({}) % ({}))", a2, b2), Type::Float)))
            }
            "math.Inf" => {
                let a = self.one_arg(args, e, "math.Inf")?;
                let (c, t) = self.gen_expr(a)?;
                let c = self.coerce(c, &t, &Type::Int, a.line, a.col)?;
                Ok(Some((
                    format!(
                        "(if ({}) >= 0 {{ f64::INFINITY }} else {{ f64::NEG_INFINITY }})",
                        c
                    ),
                    Type::Float,
                )))
            }
            "os.Exit" => {
                let a = self.one_arg(args, e, "os.Exit")?;
                let (c, t) = self.gen_expr(a)?;
                let c = self.coerce(c, &t, &Type::Int, a.line, a.col)?;
                Ok(Some((
                    format!("std::process::exit(({}) as i32)", c),
                    Type::Void,
                )))
            }
            _ => Ok(None),
        }
    }
}
