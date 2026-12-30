//! Typed Rust code generator for the Go subset (v0.29.0).
//!
//! Go is statically typed, so the generated Rust keeps real types
//! (int -> i64, float64 -> f64, string -> String, []T -> Vec<T>,
//! map[K]V -> HashMap<K, V>, structs -> owned Rust structs).

use std::collections::HashMap;

use crate::go::ast::*;

const PRELUDE: &str = r#"
pub trait GoStr {
    fn go_str(&self) -> String;
}
impl GoStr for i64 {
    fn go_str(&self) -> String { format!("{}", self) }
}
impl GoStr for f64 {
    fn go_str(&self) -> String { format!("{}", self) }
}
impl GoStr for bool {
    fn go_str(&self) -> String { format!("{}", self) }
}
impl GoStr for String {
    fn go_str(&self) -> String { self.clone() }
}
impl GoStr for str {
    fn go_str(&self) -> String { self.to_string() }
}
impl GoStr for char {
    fn go_str(&self) -> String { self.to_string() }
}
impl<T: GoStr, const N: usize> GoStr for [T; N] {
    fn go_str(&self) -> String {
        let mut s = String::from("[");
        for (i, x) in self.iter().enumerate() {
            if i > 0 {
                s.push(' ');
            }
            s.push_str(&x.go_str());
        }
        s.push(']');
        s
    }
}
impl<T: GoStr> GoStr for Vec<T> {
    fn go_str(&self) -> String {
        let mut s = String::from("[");
        for (i, x) in self.iter().enumerate() {
            if i > 0 {
                s.push(' ');
            }
            s.push_str(&x.go_str());
        }
        s.push(']');
        s
    }
}
"#;

#[derive(Clone)]
pub(crate) struct FuncSig {
    pub(crate) params: Vec<Type>,
    pub(crate) ret: Type,
}

#[derive(Clone)]
pub(crate) struct MethodSig {
    pub(crate) params: Vec<Type>,
    pub(crate) ret: Type,
    pub(crate) ptr_recv: bool,
}

/// The Rust result type for a Go result list: nothing, one value, or a tuple.
pub(crate) fn ret_of_rets(rets: &[Type]) -> Type {
    match rets.len() {
        0 => Type::Void,
        1 => rets[0].clone(),
        _ => Type::Tuple(rets.to_vec()),
    }
}

pub fn generate(prog: &Program) -> Result<String, String> {
    let mut g = Codegen {
        self_name: None,
        loop_post: None,
        struct_map: HashMap::new(),
        funcs: HashMap::new(),
        methods: HashMap::new(),
        consts: HashMap::new(),
        scopes: Vec::new(),
        out: String::new(),
        indent: 0,
        cur_ret: Type::Void,
        cur_rets: Vec::new(),
        defers: Vec::new(),
        in_loop: false,
        in_switch: false,
        tmp: 0,
    };
    for s in &prog.structs {
        g.struct_map.insert(s.name.clone(), s.fields.clone());
    }
    for f in &prog.funcs {
        let params: Vec<Type> = f.params.iter().map(|p| p.ty.clone()).collect();
        let ret = ret_of_rets(&f.rets);
        match &f.receiver {
            Some((_, rty)) => {
                if let Some(sn) = struct_name_of(rty) {
                    let mut entry = g.methods.get(&sn).cloned().unwrap_or_default();
                    entry.insert(
                        f.name.clone(),
                        MethodSig {
                            params,
                            ret,
                            ptr_recv: matches!(rty, Type::Ptr(_)),
                        },
                    );
                    g.methods.insert(sn, entry);
                }
            }
            None => {
                g.funcs.insert(f.name.clone(), FuncSig { params, ret });
            }
        }
    }
    g.emit_program(prog)
}

pub(crate) fn struct_name_of(t: &Type) -> Option<String> {
    match t {
        Type::Struct(n) => Some(n.clone()),
        Type::Ptr(inner) => match inner.as_ref() {
            Type::Struct(n) => Some(n.clone()),
            _ => None,
        },
        _ => None,
    }
}

pub(crate) struct Codegen {
    pub(crate) self_name: Option<String>,
    pub(crate) loop_post: Option<String>,
    pub(crate) struct_map: HashMap<String, Vec<(String, Type)>>,
    pub(crate) funcs: HashMap<String, FuncSig>,
    pub(crate) methods: HashMap<String, HashMap<String, MethodSig>>,
    pub(crate) consts: HashMap<String, (Type, bool)>,
    pub(crate) scopes: Vec<HashMap<String, Type>>,
    pub(crate) out: String,
    pub(crate) indent: usize,
    pub(crate) cur_ret: Type,
    pub(crate) cur_rets: Vec<Type>,
    pub(crate) defers: Vec<Vec<String>>,
    pub(crate) in_loop: bool,
    pub(crate) in_switch: bool,
    pub(crate) tmp: usize,
}

impl Codegen {
    pub(crate) fn err_at(&self, line: usize, col: usize, msg: &str) -> String {
        format!("line {}:{}: {}", line, col, msg)
    }

    pub(crate) fn line(&mut self, s: &str) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
        self.out.push_str(s);
        self.out.push('\n');
    }

    pub(crate) fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub(crate) fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    pub(crate) fn define(&mut self, name: &str, ty: Type) {
        if let Some(s) = self.scopes.last_mut() {
            s.insert(name.to_string(), ty);
        }
    }

    pub(crate) fn next_tmp(&mut self) -> usize {
        self.tmp += 1;
        self.tmp
    }

    pub(crate) fn local_type(&self, name: &str) -> Option<Type> {
        for s in self.scopes.iter().rev() {
            if let Some(t) = s.get(name) {
                return Some(t.clone());
            }
        }
        None
    }

    pub(crate) fn lookup(&self, name: &str) -> Option<Type> {
        if let Some(t) = self.local_type(name) {
            return Some(t);
        }
        match self.consts.get(name) {
            Some((t, _)) => Some(t.clone()),
            None => None,
        }
    }

    pub(crate) fn emit_program(&mut self, prog: &Program) -> Result<String, String> {
        let mut head = String::new();
        head.push_str("#![allow(dead_code, unused_variables, unused_mut, unused_imports, unused_parens, unused_assignments, non_snake_case, non_upper_case_globals, unused_must_use)]\n");
        head.push_str("use std::collections::HashMap;\n");
        head.push_str(PRELUDE);
        head.push('\n');
        for s in &prog.structs {
            head.push_str("#[derive(Clone, Debug)]\n");
            head.push_str(&format!("pub struct {} {{\n", s.name));
            for (fname, fty) in &s.fields {
                head.push_str(&format!("    pub {}: {},\n", fname, fty.rust()));
            }
            head.push_str("}\n\n");
        }
        self.out = head;
        for c in &prog.consts {
            self.gen_const(c)?;
        }
        if !prog.consts.is_empty() {
            self.out.push('\n');
        }
        let mut order: Vec<String> = Vec::new();
        for f in &prog.funcs {
            if let Some((_, rty)) = &f.receiver {
                if let Some(sn) = struct_name_of(rty) {
                    if !order.contains(&sn) {
                        order.push(sn);
                    }
                }
            }
        }
        for sn in &order {
            self.out.push_str(&format!("impl {} {{\n", sn));
            for f in &prog.funcs {
                if let Some((_, rty)) = &f.receiver {
                    if struct_name_of(rty).as_deref() == Some(sn.as_str()) {
                        self.gen_func(f, true)?;
                    }
                }
            }
            self.out.push_str("}\n\n");
        }
        for f in &prog.funcs {
            if f.receiver.is_none() {
                self.gen_func(f, false)?;
            }
        }
        Ok(self.out.clone())
    }

    pub(crate) fn gen_const(&mut self, c: &ConstDecl) -> Result<(), String> {
        let (code, vty) = self.gen_expr(&c.value)?;
        let ty = match &c.ty {
            Some(t) => t.clone(),
            None => vty.clone(),
        };
        if ty == Type::Str {
            match &c.value.kind {
                ExprKind::Str(s) => {
                    self.out
                        .push_str(&format!("const {}: &str = {:?};\n", c.name, s));
                    self.consts.insert(c.name.clone(), (Type::Str, true));
                    return Ok(());
                }
                _ => {
                    return Err(self.err_at(
                        c.value.line,
                        c.value.col,
                        "a string const must be a string literal",
                    ))
                }
            }
        }
        let code2 = self.coerce(code, &vty, &ty, c.value.line, c.value.col)?;
        self.out
            .push_str(&format!("const {}: {} = {};\n", c.name, ty.rust(), code2));
        self.consts.insert(c.name.clone(), (ty, false));
        Ok(())
    }

    pub(crate) fn gen_func(&mut self, f: &FuncDecl, is_method: bool) -> Result<(), String> {
        let saved_ret = self.cur_ret.clone();
        let saved_rets = self.cur_rets.clone();
        let ret = ret_of_rets(&f.rets);
        self.cur_ret = ret.clone();
        self.cur_rets = f.rets.clone();
        self.scopes.clear();
        if is_method {
            self.out.push_str("    fn ");
        } else {
            self.out.push_str("fn ");
        }
        self.out.push_str(&f.name);
        if is_method {
            self.out.push_str("(&mut self");
        } else {
            self.out.push('(');
        }
        let mut scope: HashMap<String, Type> = HashMap::new();
        if is_method {
            if let Some((rname, rty)) = &f.receiver {
                scope.insert(rname.clone(), rty.clone());
            }
        }
        for (i, p) in f.params.iter().enumerate() {
            if is_method || i > 0 {
                self.out.push_str(", ");
            }
            self.out
                .push_str(&format!("mut {}: {}", p.name, p.ty.rust()));
            scope.insert(p.name.clone(), p.ty.clone());
        }
        self.out.push(')');
        if ret != Type::Void {
            self.out.push_str(&format!(" -> {}", ret.rust()));
        }
        self.out.push_str(" {\n");
        self.indent = if is_method { 2 } else { 1 };
        self.scopes.push(scope);
        let saved_self = self.self_name.clone();
        match (&f.receiver, is_method) {
            (Some((rname, _)), true) => {
                self.self_name = Some(rname.clone());
            }
            _ => {
                self.self_name = None;
            }
        }
        self.defers.push(Vec::new());
        for s in &f.body {
            self.gen_stmt(s)?;
        }
        if let Some(ds) = self.defers.pop() {
            for code in ds.iter().rev() {
                self.line(&format!("{};", code));
            }
        }
        self.self_name = saved_self;
        self.scopes.pop();
        self.indent = 0;
        if is_method {
            self.out.push_str("    }\n");
        } else {
            self.out.push_str("}\n\n");
        }
        self.cur_ret = saved_ret;
        self.cur_rets = saved_rets;
        Ok(())
    }

    pub(crate) fn zero(&self, t: &Type, line: usize, col: usize) -> Result<String, String> {
        match t {
            Type::Int => Ok("0".to_string()),
            Type::Float => Ok("0.0".to_string()),
            Type::Bool => Ok("false".to_string()),
            Type::Str => Ok("String::new()".to_string()),
            Type::Error => Ok("String::new()".to_string()),
            Type::Rune => Ok("'\\0'".to_string()),
            Type::Slice(inner) => Ok(format!("Vec::<{}>::new()", inner.rust())),
            Type::Map(k, v) => Ok(format!(
                "std::collections::HashMap::<{}, {}>::new()",
                k.rust(),
                v.rust()
            )),
            Type::Ptr(_) => Err(self.err_at(line, col, "nil / zero pointer values are not supported")),
            Type::Void => Err(self.err_at(line, col, "this type has no value")),
            Type::Array(inner, _) => {
                let z = self.zero(inner, line, col)?;
                Ok(format!("std::array::from_fn(|_| {})", z))
            }
            Type::Tuple(ts) => {
                let mut parts: Vec<String> = Vec::new();
                for inner in ts {
                    parts.push(self.zero(inner, line, col)?);
                }
                Ok(format!("({})", parts.join(", ")))
            }
            Type::Struct(name) => {
                let fields = match self.struct_map.get(name) {
                    Some(f) => f.clone(),
                    None => {
                        return Err(self.err_at(
                            line,
                            col,
                            &format!("unknown struct type '{}'", name),
                        ))
                    }
                };
                let mut parts: Vec<String> = Vec::new();
                for (fname, fty) in &fields {
                    let z = self.zero(fty, line, col)?;
                    parts.push(format!("{}: {}", fname, z));
                }
                Ok(format!("{} {{ {} }}", name, parts.join(", ")))
            }
        }
    }

    pub(crate) fn coerce(
        &self,
        code: String,
        from: &Type,
        to: &Type,
        line: usize,
        col: usize,
    ) -> Result<String, String> {
        if from == to {
            return Ok(code);
        }
        match (from, to) {
            (Type::Int, Type::Float) => Ok(format!("(({}) as f64)", code)),
            (Type::Float, Type::Int) => Ok(format!("(({}) as i64)", code)),
            (Type::Rune, Type::Int) => Ok(format!("(({}) as i64)", code)),
            (Type::Int, Type::Rune) => Ok(format!(
                "char::from_u32(({}) as u32).unwrap_or('\\u{{fffd}}')",
                code
            )),
            (Type::Error, Type::Str) | (Type::Str, Type::Error) => Ok(code),
            _ => Err(self.err_at(
                line,
                col,
                &format!(
                    "cannot use a value of type {} as {}",
                    from.display(),
                    to.display()
                ),
            )),
        }
    }

    pub(crate) fn unify_pair(
        &self,
        lc: String,
        lt: &Type,
        rc: String,
        rt: &Type,
        l: &Expr,
        r: &Expr,
    ) -> Result<(String, String, Type), String> {
        if lt == rt {
            return Ok((lc, rc, lt.clone()));
        }
        if *lt == Type::Int && *rt == Type::Float {
            return Ok((format!("(({}) as f64)", lc), rc, Type::Float));
        }
        if *lt == Type::Float && *rt == Type::Int {
            return Ok((lc, format!("(({}) as f64)", rc), Type::Float));
        }
        if *lt == Type::Rune && *rt == Type::Int {
            return Ok((format!("(({}) as i64)", lc), rc, Type::Int));
        }
        if *lt == Type::Int && *rt == Type::Rune {
            return Ok((lc, format!("(({}) as i64)", rc), Type::Int));
        }
        Err(self.err_at(
            l.line,
            l.col,
            &format!(
                "type mismatch: cannot combine {} with {}",
                lt.display(),
                rt.display()
            ),
        ))
    }

    pub(crate) fn emit_binding(
        &mut self,
        name: &str,
        ty: &Type,
        code: &str,
        is_const: bool,
    ) -> Result<(), String> {
        if name == "_" {
            self.line(&format!("let _ = {};", code));
            return Ok(());
        }
        let m = if is_const { "" } else { "mut " };
        self.line(&format!("let {}{}: {} = {};", m, name, ty.rust(), code));
        self.define(name, ty.clone());
        Ok(())
    }

    pub(crate) fn assign_name_lvalue(
        &self,
        name: &str,
        line: usize,
        col: usize,
    ) -> Result<(String, Type), String> {
        match self.lookup(name) {
            Some(t) => Ok((name.to_string(), t)),
            None => Err(self.err_at(line, col, &format!("undefined: {}", name))),
        }
    }

    pub(crate) fn store_or_discard(
        &mut self,
        name: &str,
        code: String,
        ty: &Type,
        line: usize,
        col: usize,
    ) -> Result<(), String> {
        if name == "_" {
            self.line(&format!("let _ = {};", code));
            return Ok(());
        }
        let (l, t) = self.assign_name_lvalue(name, line, col)?;
        let c = self.coerce(code, ty, &t, line, col)?;
        self.line(&format!("{} = {};", l, c));
        Ok(())
    }

    pub(crate) fn gen_two_value(
        &mut self,
        st: &Stmt,
        names: &[String],
        value: &Expr,
        is_short: bool,
    ) -> Result<(), String> {
        if let ExprKind::Call(fname, args) = &value.kind {
            let f = fname.as_str();
            if f == "strconv.Atoi" || f == "strconv.ParseInt" || f == "strconv.ParseFloat" {
                if args.is_empty() {
                    return Err(self.err_at(value.line, value.col, "strconv call needs an argument"));
                }
                let (acode, _) = self.gen_expr(&args[0])?;
                let is_float = f == "strconv.ParseFloat";
                let rt = if is_float { "f64" } else { "i64" };
                let zero = if is_float { "0.0" } else { "0" };
                let ty = if is_float { Type::Float } else { Type::Int };
                let n = self.next_tmp();
                self.line(&format!(
                    "let (__v{}a, __v{}b): ({}, bool) = match (({}).trim().parse::<{}>()) {{ Ok(v) => (v, true), Err(_) => ({}, false) }};",
                    n, n, rt, acode, rt, zero
                ));
                let first = format!("__v{}a", n);
                let second = format!("__v{}b", n);
                if is_short {
                    self.emit_binding(&names[0], &ty, &first, false)?;
                    self.emit_binding(&names[1], &Type::Bool, &second, false)?;
                } else {
                    self.store_or_discard(&names[0], first, &ty, st.line, st.col)?;
                    self.store_or_discard(&names[1], second, &Type::Bool, st.line, st.col)?;
                }
                return Ok(());
            }
        }
        if let ExprKind::Index(base, key) = &value.kind {
            let (bcode, bty) = self.lvalue(base)?;
            let (kty, vty) = match &bty {
                Type::Map(k, v) => ((**k).clone(), (**v).clone()),
                _ => {
                    return Err(self.err_at(
                        st.line,
                        st.col,
                        "two variables need a map lookup or a strconv conversion",
                    ))
                }
            };
            let (kcode, kt) = self.gen_expr(key)?;
            let kcode = self.coerce(kcode, &kt, &kty, key.line, key.col)?;
            let z = self.zero(&vty, st.line, st.col)?;
            let n = self.next_tmp();
            self.line(&format!("let __k{} = {};", n, kcode));
            let get_expr = format!("{}.get(&__k{}).cloned().unwrap_or({})", bcode, n, z);
            let has_expr = format!("{}.contains_key(&__k{})", bcode, n);
            if is_short {
                self.emit_binding(&names[0], &vty, &get_expr, false)?;
                self.emit_binding(&names[1], &Type::Bool, &has_expr, false)?;
            } else {
                self.store_or_discard(&names[0], get_expr, &vty, st.line, st.col)?;
                self.store_or_discard(&names[1], has_expr, &Type::Bool, st.line, st.col)?;
            }
            return Ok(());
        }
        Err(self.err_at(
            st.line,
            st.col,
            "two variables need a map lookup or a strconv conversion",
        ))
    }

    pub(crate) fn lvalue(&mut self, e: &Expr) -> Result<(String, Type), String> {
        match &e.kind {
            ExprKind::Ident(name) => {
                let t = match self.lookup(name) {
                    Some(t) => t,
                    None => return Err(self.err_at(e.line, e.col, &format!("undefined: {}", name))),
                };
                if self.self_name.as_deref() == Some(name.as_str()) {
                    return Ok(("self".to_string(), t));
                }
                Ok((name.clone(), t))
            }
            ExprKind::Field(base, fname) => {
                let (bcode, bty) = self.lvalue(base)?;
                let sname = match struct_name_of(&bty) {
                    Some(n) => n,
                    None => {
                        return Err(self.err_at(
                            e.line,
                            e.col,
                            "field assignment needs a struct value",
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
                    Some(t) => Ok((format!("{}.{}", bcode, fname), t)),
                    None => Err(self.err_at(
                        e.line,
                        e.col,
                        &format!("struct '{}' has no field '{}'", sname, fname),
                    )),
                }
            }
            ExprKind::Index(base, idx) => {
                let (bcode, bty) = self.lvalue(base)?;
                match bty {
                    Type::Slice(elem) | Type::Array(elem, _) => {
                        let (icode, ity) = self.gen_expr(idx)?;
                        let icode = self.coerce(icode, &ity, &Type::Int, idx.line, idx.col)?;
                        Ok((format!("{}[({}) as usize]", bcode, icode), *elem))
                    }
                    _ => Err(self.err_at(
                        e.line,
                        e.col,
                        "this index cannot be assigned to",
                    )),
                }
            }
            ExprKind::Deref(inner) => {
                let (c, t) = self.gen_expr(inner)?;
                match t {
                    Type::Ptr(inner_t) => Ok((format!("(*{})", c), *inner_t)),
                    _ => Err(self.err_at(e.line, e.col, "cannot dereference a non-pointer")),
                }
            }
            _ => Err(self.err_at(e.line, e.col, "invalid assignment target")),
        }
    }
}
