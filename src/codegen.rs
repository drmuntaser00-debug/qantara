use std::collections::{HashMap, HashSet};

use crate::ast::{BinOp, BoolOp, CmpOp, Expr, FStrPart, Pattern, Stmt, UnOp};
use crate::types::{
    bind_call, collect_program, BoundArg, BoundCall, elem_type_of_iter, infer_ty, module_attr_ty, path_name,
    stmts_have_yield, ArgDefault, ClassInfo, FuncSig, MethodInfo, ModuleEnv, Ty,
};

#[derive(Clone)]
struct PartialDef {
    fname: String,
    bound: Vec<String>,
    params: Vec<Ty>,
}

struct Gen {
    env: HashMap<String, Ty>,
    declared: HashSet<String>,
    funcs: HashMap<String, FuncSig>,
    classes: HashMap<String, ClassInfo>,
    class_order: Vec<String>,
    modules: ModuleEnv,
    out: String,
    indent: usize,
    tmp: usize,
    cur_ret: Ty,
    cur_class: Option<String>,
    init_field_values: Option<HashMap<String, String>>,
    uses_try: bool,
    partials: HashMap<String, PartialDef>,
    cur_def_class: Option<String>,
    gen_buf: Option<String>,
    gen_elem: Option<Ty>,
    exc_stack: Vec<String>,
}

pub fn generate(stmts: &[Stmt]) -> Result<String, String> {
    let info = collect_program(stmts)?;
    let mut g = Gen {
        env: HashMap::new(),
        declared: HashSet::new(),
        funcs: info.funcs,
        classes: info.classes,
        class_order: info.class_order,
        modules: info.modules,
        out: String::new(),
        indent: 0,
        tmp: 0,
        cur_ret: Ty::Unit,
        cur_class: None,
        init_field_values: None,
        uses_try: false,
        partials: HashMap::new(),
        cur_def_class: None,
        gen_buf: None,
        gen_elem: None,
        exc_stack: Vec::new(),
    };
    g.uses_try = stmts.iter().any(stmt_has_try) || {
        fn func_has_try(s: &Stmt) -> bool {
            match s {
                Stmt::FuncDef { body, .. } => body.iter().any(stmt_has_try),
                Stmt::ClassDef { body, .. } => body.iter().any(func_has_try),
                _ => false,
            }
        }
        stmts.iter().any(func_has_try)
    };
    g.out
        .push_str("#![allow(unused_mut, unused_variables, dead_code, unused_imports, non_snake_case, unreachable_patterns, unused_parens)]\n\n");
    g.out
        .push_str("use std::collections::{HashMap, BTreeSet, VecDeque};\n");
    g.out.push_str("use std::rc::Rc;\nuse std::cell::RefCell;\n");
    g.out.push_str("use std::io::Write;\n\n");
    g.out.push_str(HELPERS);
    g.out.push('\n');
    let order = g.class_order.clone();
    for cname in &order {
        let info = g.classes.get(cname).cloned().unwrap();
        g.gen_class(&info)?;
    }
    for s in stmts {
        if let Stmt::FuncDef { .. } = s {
            g.gen_stmt(s)?;
        }
    }
    g.out.push_str("fn main() {\n");
    g.indent = 1;
    g.declared.clear();
    g.env.clear();
    if g.uses_try {
        g.line("std::panic::set_hook(Box::new(|_| {}));");
    }
    for s in stmts {
        match s {
            Stmt::FuncDef { .. } | Stmt::ClassDef { .. } | Stmt::Import { .. }
            | Stmt::FromImport { .. } => {}
            _ => g.gen_stmt(s)?,
        }
    }
    g.out.push_str("}\n");
    Ok(g.out)
}

fn stmt_has_try(s: &Stmt) -> bool {
    match s {
        Stmt::Try { .. } => true,
        Stmt::Match { cases, .. } => cases.iter().any(|c| c.body.iter().any(stmt_has_try)),
        Stmt::If { body, orelse, .. } => {
            body.iter().any(stmt_has_try) || orelse.iter().any(stmt_has_try)
        }
        Stmt::While { body, .. } => body.iter().any(stmt_has_try),
        Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => body.iter().any(stmt_has_try),
        Stmt::With { body, .. } => body.iter().any(stmt_has_try),
        _ => false,
    }
}

fn is_num_arith(t: &Ty) -> bool {
    matches!(t, Ty::Int | Ty::Float | Ty::Bool)
}

fn as_f64_code(ty: &Ty, code: &str) -> String {
    match ty {
        Ty::Float => format!("(({}) as f64)", code),
        Ty::Bool => format!("((({}) as i64) as f64)", code),
        _ => format!("(({}) as f64)", code),
    }
}

fn arith_kind_int(t: &Ty) -> bool {
    matches!(t, Ty::Int | Ty::Bool)
}

fn as_i64_code(ty: &Ty, code: &str) -> String {
    match ty {
        Ty::Bool => format!("(({}) as i64)", code),
        _ => format!("({})", code),
    }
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
        BinOp::BitOr => "|",
        BinOp::BitAnd => "&",
        BinOp::BitXor => "^",
    }
}

fn has_yield(stmts: &[Stmt]) -> bool {
    stmts_have_yield(stmts)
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
            Stmt::Try { body, handlers, .. } => {
                if !handlers.is_empty()
                    && always_returns(body)
                    && handlers.iter().all(|h| always_returns(&h.body))
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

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

    fn expr_ty(&self, e: &Expr) -> Result<Ty, String> {
        infer_ty(e, &self.env, &self.funcs, &self.classes, &self.modules)
    }

    fn copy_val(&self, ty: &Ty, code: String) -> String {
        if ty.needs_clone() {
            format!("({}).clone()", code)
        } else {
            code
        }
    }

    fn class_str_expr(&mut self, e: &Expr, cname: &str) -> Result<String, String> {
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

    fn gen_cond(&mut self, e: &Expr) -> Result<String, String> {
        let t = self.expr_ty(e)?;
        if t == Ty::Unit {
            return Err("condition has no value".to_string());
        }
        let code = self.gen_expr(e)?;
        if t == Ty::Bool {
            Ok(code)
        } else {
            Ok(format!("__qtruthy(&({}))", code))
        }
    }

    fn bind_var_line(&mut self, nm: &str, t: &Ty, val: String) -> Result<String, String> {
        if self.declared.contains(nm) {
            let old = self.env.get(nm).cloned().unwrap_or(Ty::Int);
            if old != *t {
                return Err(format!(
                    "variable '{}' changes type ({:?} -> {:?}); needs manual review",
                    nm, old, t
                ));
            }
            Ok(format!("{} = {};", nm, val))
        } else {
            self.env.insert(nm.to_string(), t.clone());
            self.declared.insert(nm.to_string());
            Ok(format!("let mut {}: {} = {};", nm, t.rust(), val))
        }
    }

    fn gen_pattern(
        &mut self,
        p: &Pattern,
        sty: &Ty,
        acc: &str,
    ) -> Result<(String, Vec<String>), String> {
        match p {
            Pattern::Wildcard => Ok(("true".to_string(), Vec::new())),
            Pattern::Capture(nm) => {
                let line = self.bind_var_line(nm, sty, format!("({}).clone()", acc))?;
                Ok(("true".to_string(), vec![line]))
            }
            Pattern::Int(v) => {
                if *sty != Ty::Int {
                    return Err(format!(
                        "match pattern type mismatch: subject is {:?}, pattern is int",
                        sty
                    ));
                }
                Ok((format!("(({}) == {}i64)", acc, v), Vec::new()))
            }
            Pattern::Float(v) => {
                if *sty != Ty::Float && *sty != Ty::Int {
                    return Err(format!(
                        "match pattern type mismatch: subject is {:?}, pattern is float",
                        sty
                    ));
                }
                Ok((
                    format!("((({}) as f64) == {:?}f64)", acc, v),
                    Vec::new(),
                ))
            }
            Pattern::Str(s) => {
                if *sty != Ty::Str {
                    return Err(format!(
                        "match pattern type mismatch: subject is {:?}, pattern is str",
                        sty
                    ));
                }
                Ok((
                    format!("(({}).as_str() == \"{}\")", acc, escape_str_lit(s)),
                    Vec::new(),
                ))
            }
            Pattern::Bool(b) => {
                if *sty != Ty::Bool {
                    return Err(format!(
                        "match pattern type mismatch: subject is {:?}, pattern is bool",
                        sty
                    ));
                }
                Ok((
                    format!("(({}) == {})", acc, if *b { "true" } else { "false" }),
                    Vec::new(),
                ))
            }
            Pattern::None => Ok((format!("__qis_none(&({}))", acc), Vec::new())),
            Pattern::Seq(items) => match sty {
                Ty::List(inner) => {
                    let mut conds: Vec<String> = vec![format!("(({}).len() == {})", acc, items.len())];
                    let mut binds: Vec<String> = Vec::new();
                    for (i, p2) in items.iter().enumerate() {
                        let (c, b) =
                            self.gen_pattern(p2, inner, &format!("({})[{}].clone()", acc, i))?;
                        conds.push(c);
                        binds.extend(b);
                    }
                    Ok((format!("({})", conds.join(" && ")), binds))
                }
                Ty::Tuple(ts) => {
                    if ts.len() != items.len() {
                        return Err(format!(
                            "match pattern has {} element(s) but subject tuple has {}; tuple patterns must have the same length",
                            items.len(),
                            ts.len()
                        ));
                    }
                    let mut conds: Vec<String> = Vec::new();
                    let mut binds: Vec<String> = Vec::new();
                    for (i, p2) in items.iter().enumerate() {
                        let (c, b) =
                            self.gen_pattern(p2, &ts[i], &format!("({}).{}.clone()", acc, i))?;
                        conds.push(c);
                        binds.extend(b);
                    }
                    let cond = if conds.is_empty() {
                        "true".to_string()
                    } else {
                        format!("({})", conds.join(" && "))
                    };
                    Ok((cond, binds))
                }
                _ => Err(format!(
                    "match pattern type mismatch: subject is {:?}, pattern is a sequence",
                    sty
                )),
            },
            Pattern::Class { name, fields } => match sty {
                Ty::Class(cname) => {
                    let mut ok = cname == name;
                    if !ok {
                        let mut cur = self
                            .classes
                            .get(cname)
                            .and_then(|i| i.base.clone());
                        while let Some(b) = cur {
                            if &b == name {
                                ok = true;
                                break;
                            }
                            cur = self.classes.get(&b).and_then(|i| i.base.clone());
                        }
                    }
                    if !ok {
                        return Err(format!(
                            "match pattern class '{}' does not match subject class '{}'",
                            name, cname
                        ));
                    }
                    let info = self
                        .classes
                        .get(cname)
                        .cloned()
                        .ok_or_else(|| format!("unknown class '{}'", cname))?;
                    let mut conds: Vec<String> = Vec::new();
                    let mut binds: Vec<String> = Vec::new();
                    for (fname, p2) in fields {
                        let fty = info
                            .fields
                            .iter()
                            .find(|(n, _)| n == fname)
                            .map(|(_, t)| t.clone())
                            .ok_or_else(|| {
                                format!(
                                    "class '{}' has no field '{}' for class pattern",
                                    cname, fname
                                )
                            })?;
                        let (c, b) = self.gen_pattern(
                            p2,
                            &fty,
                            &format!("({}).borrow().{}.clone()", acc, fname),
                        )?;
                        conds.push(c);
                        binds.extend(b);
                    }
                    let cond = if conds.is_empty() {
                        "true".to_string()
                    } else {
                        format!("({})", conds.join(" && "))
                    };
                    Ok((cond, binds))
                }
                _ => Err(format!(
                    "match pattern type mismatch: subject is {:?}, pattern is class '{}'",
                    sty, name
                )),
            },
        }
    }

    fn gen_bound(&mut self, params: &[Ty], bound: &BoundCall) -> Result<Vec<String>, String> {
        let mut parts: Vec<String> = Vec::new();
        for (i, slot) in bound.slots.iter().enumerate() {
            match slot {
                BoundArg::One(e) => {
                    let t = params[i].clone();
                    let code = self.gen_expr(e)?;
                    parts.push(self.copy_val(&t, code));
                }
                BoundArg::Many(es) => {
                    let et = params[i].clone();
                    let mut items: Vec<String> = Vec::new();
                    for e in es {
                        let code = self.gen_expr(e)?;
                        items.push(self.copy_val(&et, code));
                    }
                    parts.push(format!("vec![{}]", items.join(", ")));
                }
                BoundArg::Kw(pairs, kt) => {
                    let mut body = format!(
                        "{{ let mut __qkw: HashMap<String, {}> = HashMap::new();",
                        kt.rust()
                    );
                    for (k, v) in pairs {
                        let code = self.gen_expr(v)?;
                        let val = self.copy_val(kt, code);
                        body.push_str(&format!(
                            " __qkw.insert(\"{}\".to_string(), {});",
                            escape_str_lit(k),
                            val
                        ));
                    }
                    body.push_str(" __qkw }");
                    parts.push(body);
                }
            }
        }
        Ok(parts)
    }

    fn gen_args_typed(&mut self, args: &[Expr], tys: &[Ty]) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let at = if i < tys.len() {
                tys[i].clone()
            } else {
                self.expr_ty(a)?
            };
            let code = self.gen_expr(a)?;
            out.push(self.copy_val(&at, code));
        }
        Ok(out)
    }

    fn to_vec_expr(&mut self, e: &Expr, t: &Ty) -> Result<String, String> {
        let code = self.gen_expr(e)?;
        match t {
            Ty::List(inner) => Ok(format!("({}).clone()", code)),
            Ty::Set(inner) => Ok(format!(
                "({}).iter().cloned().collect::<Vec<{}>>()",
                code,
                inner.rust()
            )),
            Ty::Deque(inner) => Ok(format!(
                "({}).iter().cloned().collect::<Vec<{}>>()",
                code,
                inner.rust()
            )),
            Ty::Str => Ok(format!(
                "({}).chars().map(|__c| __c.to_string()).collect::<Vec<String>>()",
                code
            )),
            Ty::Dict(k, _) | Ty::DefaultDict(k, _) | Ty::Counter(k) => Ok(format!(
                "{{ let mut __ks: Vec<{}> = ({}.clone()).keys().cloned().collect(); __ks.sort(); __ks }}",
                k.rust(),
                code
            )),
            Ty::File => Ok(format!("({}).__lines()", code)),
            Ty::Tuple(ts) => {
                if ts.is_empty() {
                    return Err("for loop over an empty tuple has no element type".to_string());
                }
                let first = &ts[0];
                if !ts.iter().all(|x| x == first) {
                    return Err("for loop over a mixed tuple is not supported".to_string());
                }
                let mut parts = Vec::new();
                for i in 0..ts.len() {
                    parts.push(format!("({}).{}.clone()", code, i));
                }
                Ok(format!("vec![{}]", parts.join(", ")))
            }
            _ => Err(format!("for loop over this type is not supported: {:?}", t)),
        }
    }

    fn gen_class(&mut self, info: &ClassInfo) -> Result<(), String> {
        let mut fl = Vec::new();
        for (fname, fty) in &info.fields {
            fl.push(format!("{}: {}", fname, fty.rust()));
        }
        if fl.is_empty() {
            self.line(&format!("struct {} {{}}", info.name));
        } else {
            self.line(&format!("struct {} {{ {} }}", info.name, fl.join(", ")));
        }
        self.indent += 1;
        // constructor
        let params: Vec<String> = info
            .init_params
            .iter()
            .zip(info.init_args.iter())
            .enumerate()
            .map(|(i, (n, t))| {
                if Some(i) == info.init_vararg {
                    format!("mut {}: Vec<{}>", n, t.rust())
                } else if Some(i) == info.init_varkw {
                    format!("mut {}: HashMap<String, {}>", n, t.rust())
                } else {
                    format!("mut {}: {}", n, t.rust())
                }
            })
            .collect();
        self.line(&format!("impl {} {{", info.name));
        self.indent += 1;
        self.line(&format!(
            "fn new({}) -> Self {{",
            params.join(", ")
        ));
        self.indent += 1;
        let saved_env = std::mem::take(&mut self.env);
        let saved_decl = std::mem::take(&mut self.declared);
        let saved_class = self.cur_class.clone();
        let saved_inits = self.init_field_values.clone();
        self.cur_class = Some(info.name.clone());
        for (i, (n, t)) in info.init_params.iter().zip(info.init_args.iter()).enumerate() {
            let pt = if Some(i) == info.init_vararg {
                Ty::List(Box::new(t.clone()))
            } else if Some(i) == info.init_varkw {
                Ty::Dict(Box::new(Ty::Str), Box::new(t.clone()))
            } else {
                t.clone()
            };
            self.env.insert(n.clone(), pt);
            self.declared.insert(n.clone());
        }
        let mut computed: HashMap<String, String> = HashMap::new();
        self.init_field_values = Some(HashMap::new());
        let mut field_codes: Vec<(String, String)> = Vec::new();
        let inits = info.field_inits.clone();
        for (fname, init_e) in &inits {
            let fty = info
                .fields
                .iter()
                .find(|(n, _)| n == fname)
                .map(|(_, t)| t.clone())
                .ok_or_else(|| format!("class '{}': unknown field '{}'", info.name, fname))?;
            let et = self.expr_ty(init_e)?;
            if et != fty {
                return Err(format!(
                    "class '{}': field '{}' is initialized with {:?}, expected {:?}",
                    info.name, fname, et, fty
                ));
            }
            let raw = self.gen_expr(init_e)?;
            let val = self.copy_val(&fty, raw);
            computed.insert(fname.clone(), val.clone());
            self.init_field_values = Some(computed.clone());
            if let Some(pos) = field_codes.iter().position(|(n, _)| n == fname) {
                field_codes[pos].1 = val;
            } else {
                field_codes.push((fname.clone(), val));
            }
        }
        for (fname, _) in &info.fields {
            if !field_codes.iter().any(|(n, _)| n == fname) {
                return Err(format!(
                    "class '{}': field '{}' is not assigned in __init__",
                    info.name, fname
                ));
            }
        }
        let ordered: Vec<(String, String)> = info
            .fields
            .iter()
            .map(|(n, _)| {
                let v = field_codes
                    .iter()
                    .find(|(fnm, _)| fnm == n)
                    .map(|(_, v)| v.clone())
                    .unwrap();
                (n.clone(), v)
            })
            .collect();
        let init_text: Vec<String> = ordered
            .iter()
            .map(|(n, v)| format!("{}: {}", n, v))
            .collect();
        self.line(&format!("{} {{ {} }}", info.name, init_text.join(", ")));
        self.indent -= 1;
        self.line("}");
        self.env = saved_env;
        self.declared = saved_decl;
        self.cur_class = saved_class;
        self.init_field_values = saved_inits;

        // methods
        let mut mnames: Vec<String> = info.methods.keys().cloned().collect();
        mnames.sort();
        for mname in mnames {
            let owner = if info.own_methods.iter().any(|x| x == &mname) {
                info.name.clone()
            } else {
                let mut o = info.name.clone();
                let mut cur = info.base.clone();
                while let Some(b) = cur {
                    if let Some(bi) = self.classes.get(&b).cloned() {
                        if bi.own_methods.iter().any(|x| x == &mname) {
                            o = b.clone();
                            break;
                        }
                        cur = bi.base.clone();
                    } else {
                        break;
                    }
                }
                o
            };
            let mi = self
                .classes
                .get(&owner)
                .and_then(|ci| ci.methods.get(&mname))
                .cloned()
                .or_else(|| info.methods.get(&mname).cloned())
                .unwrap();
            self.gen_one_method(&info.name, &owner, &mname, &mi)?;
        }
        let mut ancestors: Vec<String> = Vec::new();
        let mut cur = info.base.clone();
        while let Some(b) = cur {
            if ancestors.contains(&b) { break; }
            ancestors.push(b.clone());
            cur = self.classes.get(&b).and_then(|ci| ci.base.clone());
        }
        for anc in &ancestors {
            if let Some(ai) = self.classes.get(anc).cloned() {
                let mut am: Vec<String> = ai.own_methods.clone();
                am.sort();
                for m in am {
                    if let Some(mi) = ai.methods.get(&m).cloned() {
                        let alias = format!("__super_{}_{}", anc, m);
                        self.gen_one_method(&info.name, anc, &alias, &mi)?;
                    }
                }
            }
        }
        self.indent -= 1;
        self.line("}");
        self.indent -= 1;
        Ok(())
    }

    fn gen_one_method(
        &mut self,
        struct_class: &str,
        owner_class: &str,
        emit_name: &str,
        mi: &MethodInfo,
    ) -> Result<(), String> {
        let is_gen = has_yield(&mi.def.body);
        let mut ps: Vec<String> = Vec::new();
        if !mi.is_static {
            let self_param = if mi.is_property {
                "&self"
            } else if mi.mutates {
                "&mut self"
            } else {
                "&self"
            };
            ps.push(self_param.to_string());
        }
        for (i, (n, t)) in mi.def.params.iter().zip(mi.params.iter()).enumerate() {
            if Some(i) == mi.def.vararg {
                ps.push(format!("mut {}: Vec<{}>", n, t.rust()));
            } else if Some(i) == mi.def.varkw {
                ps.push(format!("mut {}: HashMap<String, {}>", n, t.rust()));
            } else {
                ps.push(format!("mut {}: {}", n, t.rust()));
            }
        }
        self.line(&format!("fn {}({}) -> {} {{", emit_name, ps.join(", "), mi.ret.rust()));
        self.indent += 1;
        let saved_env = std::mem::take(&mut self.env);
        let saved_decl = std::mem::take(&mut self.declared);
        let saved_ret = self.cur_ret.clone();
        let saved_class = self.cur_class.clone();
        let saved_def = self.cur_def_class.clone();
        let saved_inits = self.init_field_values.clone();
        let saved_gen_buf = self.gen_buf.clone();
        let saved_gen_elem = self.gen_elem.clone();
        let saved_exc = std::mem::take(&mut self.exc_stack);
        self.cur_ret = mi.ret.clone();
        self.cur_class = Some(struct_class.to_string());
        self.cur_def_class = Some(owner_class.to_string());
        self.init_field_values = None;
        if !mi.is_static {
            self.env.insert("self".to_string(), Ty::Class(struct_class.to_string()));
        }
        for (i, (n, t)) in mi.def.params.iter().zip(mi.params.iter()).enumerate() {
            let pt = if Some(i) == mi.def.vararg {
                Ty::List(Box::new(t.clone()))
            } else if Some(i) == mi.def.varkw {
                Ty::Dict(Box::new(Ty::Str), Box::new(t.clone()))
            } else {
                t.clone()
            };
            self.env.insert(n.clone(), pt);
            self.declared.insert(n.clone());
        }
        if is_gen {
            let elem = match &mi.ret {
                Ty::List(inner) => (**inner).clone(),
                _ => Ty::Int,
            };
            let buf = self.fresh("__gen");
            self.line(&format!("let mut {}: Vec<{}> = Vec::new();", buf, elem.rust()));
            self.gen_buf = Some(buf);
            self.gen_elem = Some(elem);
        } else if mi.ret != Ty::Unit && !always_returns(&mi.def.body) {
            return Err(format!(
                "method '{}.{}' may finish without returning a value; add a return on every path",
                struct_class, emit_name
            ));
        }
        for st in &mi.def.body {
            self.gen_stmt(st)?;
        }
        if is_gen {
            let buf = self.gen_buf.clone().unwrap_or_else(|| "__gen".to_string());
            self.line(&format!("return {};", buf));
        }
        self.indent -= 1;
        self.env = saved_env;
        self.declared = saved_decl;
        self.cur_ret = saved_ret;
        self.cur_class = saved_class;
        self.cur_def_class = saved_def;
        self.init_field_values = saved_inits;
        self.gen_buf = saved_gen_buf;
        self.gen_elem = saved_gen_elem;
        self.exc_stack = saved_exc;
        self.line("}");
        Ok(())
    }

    fn try_gen_partial(&mut self, name: &str, value: &Expr) -> Result<bool, String> {
        let (cname, args) = match value {
            Expr::Call { name, args, kwargs } if kwargs.is_empty() => (name.clone(), args.clone()),
            _ => return Ok(false),
        };
        let is_partial = match self.modules.resolve_call(&cname) {
            Some((m, sym)) => m == "functools" && sym == "partial",
            None => false,
        };
        if !is_partial {
            return Ok(false);
        }
        if args.len() != 2 {
            return Err(
                "functools.partial() takes a function and one bound argument".to_string(),
            );
        }
        let fname = match &args[0] {
            Expr::Name(n) => n.clone(),
            _ => {
                return Err(
                    "functools.partial() needs the name of a top-level function".to_string(),
                )
            }
        };
        let sig = self
            .funcs
            .get(&fname)
            .cloned()
            .ok_or_else(|| format!("partial(): unknown function '{}'", fname))?;
        if sig.params.len() != 2 {
            return Err(
                "functools.partial() supports two-argument functions only".to_string(),
            );
        }
        let ty = sig.params[0].clone();
        let code = self.gen_expr(&args[1])?;
        let val = self.copy_val(&ty, code);
        let vname = self.fresh("__qpartial");
        self.line(&format!("let {}: {} = {};", vname, ty.rust(), val));
        self.partials.insert(
            name.to_string(),
            PartialDef {
                fname: fname.clone(),
                bound: vec![vname],
                params: sig.params.clone(),
            },
        );
        self.env.insert(name.to_string(), Ty::Partial(fname, 1));
        self.declared.insert(name.to_string());
        Ok(true)
    }

    fn gen_stmt(&mut self, s: &Stmt) -> Result<(), String> {
        match s {
            Stmt::Assign { name, value } => {
                if self.try_gen_partial(name, value)? {
                    return Ok(());
                }
                let ty = self.expr_ty(value)?;
                if ty == Ty::Unit {
                    return Err(format!("assignment to '{}' has no value", name));
                }
                let raw = self.gen_expr(value)?;
                let val = self.copy_val(&ty, raw);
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
            Stmt::TupleAssign { targets, value } => {
                let ty = self.expr_ty(value)?;
                let ts = match ty {
                    Ty::Tuple(ts) => ts,
                    _ => return Err("tuple unpacking needs a tuple value".to_string()),
                };
                if ts.len() != targets.len() {
                    return Err(format!(
                        "cannot unpack {} values into {} targets",
                        ts.len(),
                        targets.len()
                    ));
                }
                let raw = self.gen_expr(value)?;
                let tmp = self.fresh("__unpack");
                self.line(&format!("let {} = {};", tmp, raw));
                for (i, (tgt, t)) in targets.iter().zip(ts.iter()).enumerate() {
                    if self.declared.contains(tgt) {
                        let old = self.env.get(tgt).cloned().unwrap_or(Ty::Int);
                        if old != *t {
                            return Err(format!(
                                "variable '{}' changes type ({:?} -> {:?}); needs manual review",
                                tgt, old, t
                            ));
                        }
                        self.line(&format!("{} = {}.{};", tgt, tmp, i));
                    } else {
                        self.env.insert(tgt.clone(), t.clone());
                        self.declared.insert(tgt.clone());
                        self.line(&format!(
                            "let mut {}: {} = {}.{};",
                            tgt,
                            t.rust(),
                            tmp,
                            i
                        ));
                    }
                }
                Ok(())
            }
            Stmt::AttrAssign { obj, attr, value } => {
                let vty = self.expr_ty(value)?;
                if vty == Ty::Unit {
                    return Err("assignment value has no value".to_string());
                }
                let raw = self.gen_expr(value)?;
                let val = self.copy_val(&vty, raw);
                if matches!(obj, Expr::Name(n) if n == "self") {
                    let cname = self
                        .cur_class
                        .clone()
                        .ok_or_else(|| "'self' can only be used inside a class method".to_string())?;
                    let info = self
                        .classes
                        .get(&cname)
                        .cloned()
                        .ok_or_else(|| format!("unknown class '{}'", cname))?;
                    if info.methods.get(attr).map(|m| m.is_property).unwrap_or(false) {
                        return Err(format!("property '{}.{}' is read-only", cname, attr));
                    }
                    let fty = info
                        .fields
                        .iter()
                        .find(|(n, _)| n == attr)
                        .map(|(_, t)| t.clone())
                        .ok_or_else(|| format!("class '{}' has no attribute '{}'", cname, attr))?;
                    if fty != vty {
                        return Err(format!(
                            "attribute '{}' expects {:?}, got {:?}",
                            attr, fty, vty
                        ));
                    }
                    self.line(&format!("self.{} = {};", attr, val));
                    return Ok(());
                }
                let oty = self.expr_ty(obj)?;
                let cname = match oty {
                    Ty::Class(c) => c,
                    _ => return Err("attribute assignment is only supported on class objects".to_string()),
                };
                let info = self
                    .classes
                    .get(&cname)
                    .cloned()
                    .ok_or_else(|| format!("unknown class '{}'", cname))?;
                if info.methods.get(attr).map(|m| m.is_property).unwrap_or(false) {
                    return Err(format!("property '{}.{}' is read-only", cname, attr));
                }
                let fty = info
                    .fields
                    .iter()
                    .find(|(n, _)| n == attr)
                    .map(|(_, t)| t.clone())
                    .ok_or_else(|| format!("class '{}' has no attribute '{}'", cname, attr))?;
                if fty != vty {
                    return Err(format!(
                        "attribute '{}' expects {:?}, got {:?}",
                        attr, fty, vty
                    ));
                }
                let ocode = self.gen_expr(obj)?;
                let l = format!("({}).borrow_mut().{} = {};", ocode, attr, val);
                self.line(&l);
                Ok(())
            }
            Stmt::IndexAssign { obj, idx, value } => {
                let name = match obj {
                    Expr::Name(n) => n.clone(),
                    _ => return Err("index assignment needs a variable on the left".to_string()),
                };
                let obj_ty = self
                    .env
                    .get(&name)
                    .cloned()
                    .ok_or_else(|| format!("unknown variable '{}'", name))?;
                let k_ty = self.expr_ty(idx)?;
                let v_ty = self.expr_ty(value)?;
                let raw_v = self.gen_expr(value)?;
                let v_code = self.copy_val(&v_ty, raw_v);
                match obj_ty {
                    Ty::Dict(k, v) | Ty::DefaultDict(k, v) => {
                        if k_ty != *k {
                            return Err("dict key type mismatch".to_string());
                        }
                        if v_ty != *v {
                            return Err("dict value type mismatch".to_string());
                        }
                        let raw_k = self.gen_expr(idx)?;
                        let k_code = self.copy_val(&k_ty, raw_k);
                        let l = format!("{}.insert({}, {});", name, k_code, v_code);
                        self.line(&l);
                        Ok(())
                    }
                    Ty::Counter(k) => {
                        if k_ty != *k {
                            return Err("counter key type mismatch".to_string());
                        }
                        if v_ty != Ty::Int {
                            return Err("counter values must be ints".to_string());
                        }
                        let raw_k = self.gen_expr(idx)?;
                        let k_code = self.copy_val(&k_ty, raw_k);
                        let l = format!("{}.insert({}, {});", name, k_code, v_code);
                        self.line(&l);
                        Ok(())
                    }
                    Ty::List(inner) => {
                        if k_ty != Ty::Int {
                            return Err("list index must be an integer".to_string());
                        }
                        if v_ty != *inner {
                            return Err("list element type mismatch".to_string());
                        }
                        let raw_i = self.gen_expr(idx)?;
                        let i_name = self.fresh("__i");
                        self.line(&format!(
                            "{{ let {}: usize = __qidx({}.len(), {}); {}[{}] = {}; }}",
                            i_name, name, raw_i, name, i_name, v_code
                        ));
                        Ok(())
                    }
                    Ty::Json => {
                        if k_ty != Ty::Str {
                            return Err("json index assignment needs a string key".to_string());
                        }
                        let raw_k = self.gen_expr(idx)?;
                        self.line(&format!("{}.__set(&({}), {});", name, raw_k, v_code));
                        Ok(())
                    }
                    _ => Err("index assignment is only supported for dicts and lists".to_string()),
                }
            }
            Stmt::AugAssign { target, op, value } => self.gen_aug_assign(target, *op, value),
            Stmt::If { cond, body, orelse } => {
                let c = self.gen_cond(cond)?;
                self.line(&format!("if {} {{", c));
                self.block(body)?;
                if !orelse.is_empty() {
                    self.line("} else {");
                    self.block(orelse)?;
                }
                self.line("}");
                Ok(())
            }
            Stmt::While { cond, body } => {
                let c = self.gen_cond(cond)?;
                self.line(&format!("while {} {{", c));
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
                let old_var = self.env.get(var).cloned();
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
                            self.line(&format!("for {} in {}..{} {{", var, a, b));
                        } else if n > 0 {
                            self.line(&format!(
                                "for {} in ({}..{}).step_by({}usize) {{",
                                var, a, b, n as usize
                            ));
                        } else {
                            let mag = (-n) as usize;
                            if mag == 1 {
                                self.line(&format!("for {} in (({} + 1)..=({})).rev() {{", var, b, a));
                            } else {
                                self.line(&format!(
                                    "for {} in (({} + 1)..=({})).rev().step_by({}usize) {{",
                                    var, b, a, mag
                                ));
                            }
                        }
                        self.block(body)?;
                        self.line("}");
                    } else {
                        let s_expr = self.gen_expr(st)?;
                        let i_name = self.fresh("__i");
                        let e_name = self.fresh("__end");
                        let s_name = self.fresh("__step");
                        self.line(&format!("let mut {}: i64 = {};", i_name, a));
                        self.line(&format!("let {}: i64 = {};", e_name, b));
                        self.line(&format!("let {}: i64 = {};", s_name, s_expr));
                        self.line(&format!(
                            "if {} == 0 {{ panic!(\"range() step cannot be zero\"); }}",
                            s_name
                        ));
                        self.line(&format!(
                            "while (({} > 0 && {} < {}) || ({} < 0 && {} > {})) {{",
                            s_name, i_name, e_name, s_name, i_name, e_name
                        ));
                        self.indent += 1;
                        self.env.insert(var.clone(), Ty::Int);
                        self.line(&format!("let {}: i64 = {};", var, i_name));
                        self.line(&format!("{} += {};", i_name, s_name));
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
                    self.line(&format!("for {} in {}..{} {{", var, a, b));
                    self.block(body)?;
                    self.line("}");
                }
                match old_var {
                    Some(t) => {
                        self.env.insert(var.clone(), t);
                    }
                    None => {
                        self.env.remove(var);
                    }
                }
                Ok(())
            }
            Stmt::ForIn { vars, iter, body } => {
                let ity = self.expr_ty(iter)?;
                let vec_code = self.to_vec_expr(iter, &ity)?;
                let elem = elem_type_of_iter(&ity)
                    .ok_or_else(|| "for loop: unsupported iterable type".to_string())?;
                let old_vars: Vec<(String, Option<Ty>)> = vars
                    .iter()
                    .map(|v| (v.clone(), self.env.get(v).cloned()))
                    .collect();
                if vars.len() == 1 {
                    self.env.insert(vars[0].clone(), elem);
                    self.line(&format!("for {} in {} {{", vars[0], vec_code));
                    self.block(body)?;
                    self.line("}");
                } else {
                    let ts = match &elem {
                        Ty::Tuple(ts) if ts.len() == vars.len() => ts.clone(),
                        _ => {
                            return Err(
                                "tuple unpacking in a for loop needs a list of tuples with the same length"
                                    .to_string(),
                            )
                        }
                    };
                    for (v, t) in vars.iter().zip(ts.iter()) {
                        self.env.insert(v.clone(), t.clone());
                    }
                    let pat: Vec<String> =
                        vars.iter().map(|v| format!("mut {}", v)).collect();
                    self.line(&format!(
                        "for ({}) in {} {{",
                        pat.join(", "),
                        vec_code
                    ));
                    self.block(body)?;
                    self.line("}");
                }
                for (v, old) in old_vars {
                    match old {
                        Some(t) => {
                            self.env.insert(v, t);
                        }
                        None => {
                            self.env.remove(&v);
                        }
                    }
                }
                Ok(())
            }
            Stmt::FuncDef { name, params, body, .. } => {
                let sig = self
                    .funcs
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("missing signature for '{}'", name))?;
                let is_gen = has_yield(body);
                if !is_gen && sig.ret != Ty::Unit && !always_returns(body) {
                    return Err(format!(
                        "function '{}' may finish without returning a value; add a return on every path",
                        name
                    ));
                }
                if params.len() != sig.params.len() {
                    return Err(format!("function '{}': parameter count mismatch", name));
                }
                let ps: Vec<String> = params
                    .iter()
                    .zip(sig.params.iter())
                    .map(|(p, t)| {
                        if p.vararg {
                            format!("mut {}: Vec<{}>", p.name, t.rust())
                        } else if p.varkw {
                            format!("mut {}: HashMap<String, {}>", p.name, t.rust())
                        } else {
                            format!("mut {}: {}", p.name, t.rust())
                        }
                    })
                    .collect();
                self.line(&format!("fn {}({}) -> {} {{", name, ps.join(", "), sig.ret.rust()));
                let saved_env = std::mem::take(&mut self.env);
                let saved_decl = std::mem::take(&mut self.declared);
                let old_ret = self.cur_ret.clone();
                let old_class = self.cur_class.clone();
                let old_def = self.cur_def_class.clone();
                let saved_gen_buf = self.gen_buf.clone();
                let saved_gen_elem = self.gen_elem.clone();
                let saved_exc = std::mem::take(&mut self.exc_stack);
                self.cur_ret = sig.ret.clone();
                self.cur_class = None;
                self.cur_def_class = None;
                for (p, t) in params.iter().zip(sig.params.iter()) {
                    let pt = if p.vararg {
                        Ty::List(Box::new(t.clone()))
                    } else if p.varkw {
                        Ty::Dict(Box::new(Ty::Str), Box::new(t.clone()))
                    } else {
                        t.clone()
                    };
                    self.env.insert(p.name.clone(), pt);
                    self.declared.insert(p.name.clone());
                }
                self.indent += 1;
                if is_gen {
                    let elem = match &sig.ret {
                        Ty::List(inner) => (**inner).clone(),
                        _ => Ty::Int,
                    };
                    let buf = self.fresh("__gen");
                    self.line(&format!("let mut {}: Vec<{}> = Vec::new();", buf, elem.rust()));
                    self.gen_buf = Some(buf);
                    self.gen_elem = Some(elem);
                }
                for st in body {
                    self.gen_stmt(st)?;
                }
                if is_gen {
                    let buf = self.gen_buf.clone().unwrap_or_else(|| "__gen".to_string());
                    self.line(&format!("return {};", buf));
                }
                self.indent -= 1;
                self.env = saved_env;
                self.declared = saved_decl;
                self.cur_ret = old_ret;
                self.cur_class = old_class;
                self.cur_def_class = old_def;
                self.gen_buf = saved_gen_buf;
                self.gen_elem = saved_gen_elem;
                self.exc_stack = saved_exc;
                self.line("}");
                Ok(())
            }
            Stmt::Yield(e) => {
                let buf = self
                    .gen_buf
                    .clone()
                    .ok_or_else(|| "yield is only supported inside a function".to_string())?;
                let elem = self
                    .gen_elem
                    .clone()
                    .ok_or_else(|| "yield is only supported inside a generator function".to_string())?;
                let t = self.expr_ty(e)?;
                if t != elem {
                    return Err(format!(
                        "yield value has type {:?}, expected {:?}",
                        t, elem
                    ));
                }
                let raw = self.gen_expr(e)?;
                let val = self.copy_val(&t, raw);
                self.line(&format!("{}.push({});", buf, val));
                Ok(())
            }
            Stmt::AnnAssign { .. } => {
                Err("annotated assignment is only supported inside @dataclass classes".to_string())
            }
            Stmt::ClassDef { .. } => Err("classes can only be defined at module top level".to_string()),
            Stmt::Import { .. } | Stmt::FromImport { .. } => {
                Err("imports are only supported at module top level".to_string())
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
                    self.line(&format!("return {};", v));
                    Ok(())
                }
                None => {
                    if self.cur_ret != Ty::Unit {
                        return Err(
                            "return without a value in a function that returns a value".to_string()
                        );
                    }
                    self.line("return;");
                    Ok(())
                }
            },
            Stmt::ExprStmt(e) => self.gen_expr_stmt(e),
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
            Stmt::Try { body, handlers, orelse, finally } => {
                self.check_try_body(body, &HashSet::new())?;
                for h in handlers {
                    self.check_try_body(&h.body, &HashSet::new())?;
                }
                self.check_try_body(orelse, &HashSet::new())?;
                self.check_try_body(finally, &HashSet::new())?;
                let tmp = self.fresh("__try");
                self.line(&format!(
                    "let {} = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {{",
                    tmp
                ));
                self.indent += 1;
                for st in body {
                    self.gen_stmt(st)?;
                }
                self.indent -= 1;
                self.line("}));");
                let needs_finally = !finally.is_empty();
                let perr = self.fresh("__perr");
                let pend = self.fresh("__pending");
                if needs_finally {
                    self.line(&format!(
                        "let mut {}: Option<Box<dyn std::any::Any + Send>> = None;",
                        pend
                    ));
                }
                self.line(&format!("if let Err({}) = {} {{", perr, tmp));
                self.indent += 1;
                let qerr = self.fresh("__qerr");
                self.line(&format!("let {} = __qerror_of(&{});", qerr, perr));
                let mut first = true;
                for h in handlers {
                    let cond = if h.kinds.is_empty() {
                        "true".to_string()
                    } else {
                        let parts: Vec<String> = h
                            .kinds
                            .iter()
                            .map(|k| format!("__qmatch(&{}, \"{}\")", qerr, escape_str_lit(k)))
                            .collect();
                        format!("({})", parts.join(" || "))
                    };
                    if first {
                        self.line(&format!("if {} {{", cond));
                        first = false;
                    } else {
                        self.line(&format!("}} else if {} {{", cond));
                    }
                    self.indent += 1;
                    self.exc_stack.push(qerr.clone());
                    if let Some(nm) = &h.name {
                        self.env.insert(nm.clone(), Ty::Str);
                        self.declared.insert(nm.clone());
                        self.line(&format!("let mut {}: String = {}.msg.clone();", nm, qerr));
                    }
                    for st in &h.body {
                        self.gen_stmt(st)?;
                    }
                    self.exc_stack.pop();
                    self.indent -= 1;
                }
                if !first {
                    self.line("} else {");
                    self.indent += 1;
                    if needs_finally {
                        self.line(&format!("{} = Some({});", pend, perr));
                    } else {
                        self.line(&format!("std::panic::resume_unwind({});", perr));
                    }
                    self.indent -= 1;
                    self.line("}");
                } else {
                    if needs_finally {
                        self.line(&format!("{} = Some({});", pend, perr));
                    } else {
                        self.line(&format!("std::panic::resume_unwind({});", perr));
                    }
                }
                self.indent -= 1;
                self.line("} else {");
                self.indent += 1;
                for st in orelse {
                    self.gen_stmt(st)?;
                }
                self.indent -= 1;
                self.line("}");
                if needs_finally {
                    for st in finally {
                        self.gen_stmt(st)?;
                    }
                    let pp = self.fresh("__pend");
                    self.line(&format!("if let Some({}) = {} {{", pp, pend));
                    self.indent += 1;
                    self.line(&format!("std::panic::resume_unwind({});", pp));
                    self.indent -= 1;
                    self.line("}");
                }
                Ok(())
            }
            Stmt::Match { subject, cases } => {
                let sty = self.expr_ty(subject)?;
                if sty == Ty::Unit {
                    return Err("match subject has no value".to_string());
                }
                let scode = self.gen_expr(subject)?;
                let tmp = self.fresh("__match");
                let init = self.copy_val(&sty, scode);
                self.line(&format!("let {}: {} = {};", tmp, sty.rust(), init));
                for (ci, c) in cases.iter().enumerate() {
                    let is_plain_capture =
                        c.patterns.len() == 1 && matches!(c.patterns[0], Pattern::Capture(_));
                    if is_plain_capture && ci + 1 != cases.len() {
                        return Err(
                            "capture pattern 'case name:' must be the last case".to_string()
                        );
                    }
                    let mut captured: Vec<String> = Vec::new();
                    for p in &c.patterns {
                        pattern_captures(p, &mut captured);
                    }
                    let saved: Vec<(String, Option<Ty>, bool)> = captured
                        .iter()
                        .map(|n| {
                            (
                                n.clone(),
                                self.env.get(n).cloned(),
                                self.declared.contains(n),
                            )
                        })
                        .collect();
                    let mut cond_parts: Vec<String> = Vec::new();
                    let mut bind_lines: Vec<String> = Vec::new();
                    for p in &c.patterns {
                        let (cond, binds) = self.gen_pattern(p, &sty, &tmp)?;
                        cond_parts.push(cond);
                        if c.patterns.len() > 1 && !binds.is_empty() {
                            return Err("OR patterns cannot bind variables".to_string());
                        }
                        bind_lines.extend(binds);
                    }
                    let mut base = format!("({})", cond_parts.join(" || "));
                    let guard_code = match &c.guard {
                        Some(g) => Some(self.gen_cond(g)?),
                        None => None,
                    };
                    if let Some(gc) = &guard_code {
                        if bind_lines.is_empty() {
                            base = format!("({}) && ({})", base, gc);
                        }
                    }
                    if ci == 0 {
                        self.line(&format!("if {} {{", base));
                    } else {
                        self.line(&format!("}} else if {} {{", base));
                    }
                    self.indent += 1;
                    for b in &bind_lines {
                        self.line(b);
                    }
                    if let Some(gc) = guard_code.as_ref().filter(|_| !bind_lines.is_empty()) {
                        self.line(&format!("if {} {{", gc));
                        self.indent += 1;
                        for st in &c.body {
                            self.gen_stmt(st)?;
                        }
                        self.indent -= 1;
                        self.line("}");
                    } else {
                        for st in &c.body {
                            self.gen_stmt(st)?;
                        }
                    }
                    self.indent -= 1;
                    for (n, old_env, old_decl) in saved {
                        match old_env {
                            Some(t) => {
                                self.env.insert(n.clone(), t);
                            }
                            None => {
                                self.env.remove(&n);
                            }
                        }
                        if old_decl {
                            self.declared.insert(n);
                        } else {
                            self.declared.remove(&n);
                        }
                    }
                }
                self.line("}");
                Ok(())
            }
            Stmt::Raise { kind, msg } => {
                match kind {
                    None => {
                        let qerr = self
                            .exc_stack
                            .last()
                            .cloned()
                            .ok_or_else(|| "bare raise is only valid inside an except block".to_string())?;
                        self.line(&format!("__qraise(&{}.kind, {}.msg.clone());", qerr, qerr));
                    }
                    Some(k) => {
                        let mcode = match msg {
                            Some(e) => {
                                let t = self.expr_ty(e)?;
                                if t != Ty::Str {
                                    return Err("raise message must be a string".to_string());
                                }
                                self.gen_expr(e)?
                            }
                            None => "String::new()".to_string(),
                        };
                        self.line(&format!("__qraise(\"{}\", {});", escape_str_lit(k), mcode));
                    }
                }
                Ok(())
            }
            Stmt::With { path, mode, as_name, body } => {
                let mode_str = match mode {
                    None => "r".to_string(),
                    Some(Expr::Str(s)) => s.clone(),
                    Some(_) => return Err("open() mode must be a string literal".to_string()),
                };
                if !matches!(mode_str.as_str(), "r" | "w" | "a") {
                    return Err(format!(
                        "file mode '{}' is not supported (use \"r\", \"w\" or \"a\")",
                        mode_str
                    ));
                }
                let pt = self.expr_ty(path)?;
                if pt != Ty::Str {
                    return Err("open() path must be a string".to_string());
                }
                let pcode = self.gen_expr(path)?;
                self.env.insert(as_name.clone(), Ty::File);
                self.declared.insert(as_name.clone());
                self.line(&format!(
                    "let mut {}: QFile = QFile::open(({}).as_str(), \"{}\");",
                    as_name, pcode, mode_str
                ));
                self.block(body)?;
                Ok(())
            }
            Stmt::Assert(e) => {
                let (cond_e, msg_e) = match e {
                    Expr::Tuple(items) if items.len() == 2 => (&items[0], Some(&items[1])),
                    _ => (e, None),
                };
                let c = self.gen_cond(cond_e)?;
                let mcode = match msg_e {
                    Some(me) => {
                        let t = self.expr_ty(me)?;
                        if t != Ty::Str {
                            return Err("assert message must be a string".to_string());
                        }
                        self.gen_expr(me)?
                    }
                    None => "String::new()".to_string(),
                };
                self.line(&format!(
                    "if !({}) {{ __qraise(\"AssertionError\", {}); }}",
                    c, mcode
                ));
                Ok(())
            }
        }
    }

    fn check_try_body(
        &self,
        stmts: &[Stmt],
        local_vars: &HashSet<String>,
    ) -> Result<(), String> {
        for s in stmts {
            match s {
                Stmt::Assign { name, .. } => {
                    if !local_vars.contains(name)
                        && !(self.declared.contains(name) && self.env.contains_key(name))
                    {
                        return Err(format!(
                            "try block assigns '{}' which must be assigned before the try block",
                            name
                        ));
                    }
                }
                Stmt::TupleAssign { targets, .. } => {
                    for name in targets {
                        if !local_vars.contains(name)
                            && !(self.declared.contains(name) && self.env.contains_key(name))
                        {
                            return Err(format!(
                                "try block assigns '{}' which must be assigned before the try block",
                                name
                            ));
                        }
                    }
                }
                Stmt::AugAssign { target, .. } => {
                    if let Expr::Name(name) = target {
                        if !local_vars.contains(name)
                            && !(self.declared.contains(name) && self.env.contains_key(name))
                        {
                            return Err(format!(
                                "try block assigns '{}' which must be assigned before the try block",
                                name
                            ));
                        }
                    }
                }
                Stmt::Return(_) | Stmt::Break | Stmt::Continue => {
                    return Err("return/break/continue inside try is not supported yet".to_string())
                }
                Stmt::FuncDef { .. } | Stmt::ClassDef { .. } => {
                    return Err("functions/classes inside try are not supported".to_string())
                }
                Stmt::If { body, orelse, .. } => {
                    self.check_try_body(body, local_vars)?;
                    self.check_try_body(orelse, local_vars)?;
                }
                Stmt::While { body, .. } => self.check_try_body(body, local_vars)?,
                Stmt::ForRange { var, body, .. } => {
                    let mut lv = local_vars.clone();
                    lv.insert(var.clone());
                    self.check_try_body(body, &lv)?;
                }
                Stmt::ForIn { vars, body, .. } => {
                    let mut lv = local_vars.clone();
                    for v in vars {
                        lv.insert(v.clone());
                    }
                    self.check_try_body(body, &lv)?;
                }
                Stmt::Try { body, handlers, orelse, finally } => {
                    self.check_try_body(body, local_vars)?;
                    for h in handlers {
                        self.check_try_body(&h.body, local_vars)?;
                    }
                    self.check_try_body(orelse, local_vars)?;
                    self.check_try_body(finally, local_vars)?;
                }
                Stmt::Match { cases, .. } => {
                    for c in cases {
                        self.check_try_body(&c.body, local_vars)?;
                    }
                }
                Stmt::Yield(_) | Stmt::AnnAssign { .. } => {}
                Stmt::With { as_name, body, .. } => {
                    let mut lv = local_vars.clone();
                    lv.insert(as_name.clone());
                    self.check_try_body(body, &lv)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn gen_aug_assign(&mut self, target: &Expr, op: BinOp, value: &Expr) -> Result<(), String> {
        let vty = self.expr_ty(value)?;
        let raw_rhs = self.gen_expr(value)?;
        match target {
            Expr::Name(name) => {
                let cur_ty = self
                    .env
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("unknown variable '{}'", name))?;
                let combined = self.aug_combine(op, &cur_ty, name, value, &vty, &raw_rhs)?;
                let l = format!("{} = {};", name, combined);
                self.line(&l);
                Ok(())
            }
            Expr::Index { obj, idx } => {
                let name = match &**obj {
                    Expr::Name(n) => n.clone(),
                    _ => return Err("augmented assignment to an index needs a variable".to_string()),
                };
                let obj_ty = self
                    .env
                    .get(&name)
                    .cloned()
                    .ok_or_else(|| format!("unknown variable '{}'", name))?;
                let k_ty = self.expr_ty(idx)?;
                let raw_idx = self.gen_expr(idx)?;
                match obj_ty {
                    Ty::Dict(k, v) => {
                        if k_ty != *k {
                            return Err("dict key type mismatch".to_string());
                        }
                        if vty != *v {
                            return Err("dict value type mismatch".to_string());
                        }
                        let k_code = self.copy_val(&k_ty, raw_idx);
                        let combined =
                            self.aug_combine(op, &v, "(*__e)", value, &vty, &raw_rhs)?;
                        let l = format!(
                            "{{ let __k = {}; let __e = {}.get_mut(&__k).unwrap_or_else(|| panic!(\"key not found\")); *__e = {}; }}",
                            k_code, name, combined
                        );
                        self.line(&l);
                        Ok(())
                    }
                    Ty::DefaultDict(k, v) => {
                        if k_ty != *k {
                            return Err("defaultdict key type mismatch".to_string());
                        }
                        if vty != *v {
                            return Err("defaultdict value type mismatch".to_string());
                        }
                        let k_code = self.copy_val(&k_ty, raw_idx);
                        let default = v
                            .default_rust()
                            .ok_or_else(|| "defaultdict value has no default".to_string())?;
                        let combined =
                            self.aug_combine(op, &v, "(*__e)", value, &vty, &raw_rhs)?;
                        let l = format!(
                            "{{ let __k = {}; let __e = {}.entry(__k).or_insert({}); *__e = {}; }}",
                            k_code, name, default, combined
                        );
                        self.line(&l);
                        Ok(())
                    }
                    Ty::Counter(k) => {
                        if k_ty != *k {
                            return Err("counter key type mismatch".to_string());
                        }
                        if vty != Ty::Int {
                            return Err("counter value type mismatch".to_string());
                        }
                        let k_code = self.copy_val(&k_ty, raw_idx);
                        let combined =
                            self.aug_combine(op, &Ty::Int, "(*__e)", value, &vty, &raw_rhs)?;
                        let l = format!(
                            "{{ let __k = {}; let __e = {}.entry(__k).or_insert(0i64); *__e = {}; }}",
                            k_code, name, combined
                        );
                        self.line(&l);
                        Ok(())
                    }
                    Ty::List(inner) => {
                        if k_ty != Ty::Int {
                            return Err("list index must be an integer".to_string());
                        }
                        if vty != *inner {
                            return Err("list element type mismatch".to_string());
                        }
                        let combined =
                            self.aug_combine(op, &inner, "(*__e)", value, &vty, &raw_rhs)?;
                        let l = format!(
                            "{{ let __i = __qidx({}.len(), {}); let __e = &mut {}[__i]; *__e = {}; }}",
                            name, raw_idx, name, combined
                        );
                        self.line(&l);
                        Ok(())
                    }
                    _ => Err("augmented assignment to this index type is not supported".to_string()),
                }
            }
            Expr::Attr { obj, name: attr } => {
                if matches!(&**obj, Expr::Name(n) if n == "self") {
                    let cname = self
                        .cur_class
                        .clone()
                        .ok_or_else(|| "'self' can only be used inside a class method".to_string())?;
                    let info = self
                        .classes
                        .get(&cname)
                        .cloned()
                        .ok_or_else(|| format!("unknown class '{}'", cname))?;
                    let fty = info
                        .fields
                        .iter()
                        .find(|(n, _)| n == attr)
                        .map(|(_, t)| t.clone())
                        .ok_or_else(|| format!("class '{}' has no attribute '{}'", cname, attr))?;
                    if vty != fty {
                        return Err(format!(
                            "attribute '{}' expects {:?}, got {:?}",
                            attr, fty, vty
                        ));
                    }
                    let cur_code = format!("self.{}", attr);
                    let combined = self.aug_combine(op, &fty, &cur_code, value, &vty, &raw_rhs)?;
                    self.line(&format!("self.{} = {};", attr, combined));
                    return Ok(());
                }
                let oty = self.expr_ty(obj)?;
                let cname = match oty {
                    Ty::Class(c) => c,
                    _ => return Err("augmented attribute assignment needs a class object".to_string()),
                };
                let info = self
                    .classes
                    .get(&cname)
                    .cloned()
                    .ok_or_else(|| format!("unknown class '{}'", cname))?;
                let fty = info
                    .fields
                    .iter()
                    .find(|(n, _)| n == attr)
                    .map(|(_, t)| t.clone())
                    .ok_or_else(|| format!("class '{}' has no attribute '{}'", cname, attr))?;
                if vty != fty {
                    return Err(format!(
                        "attribute '{}' expects {:?}, got {:?}",
                        attr, fty, vty
                    ));
                }
                let ocode = self.gen_expr(obj)?;
                let combined = self.aug_combine(op, &fty, "__cur", value, &vty, &raw_rhs)?;
                let l = format!(
                    "{{ let __cur = ({o}).borrow().{a}.clone(); ({o}).borrow_mut().{a} = {v}; }}",
                    o = ocode,
                    a = attr,
                    v = combined
                );
                self.line(&l);
                Ok(())
            }
            _ => Err("unsupported augmented assignment target".to_string()),
        }
    }

    fn aug_combine(
        &mut self,
        op: BinOp,
        cur_ty: &Ty,
        cur_code: &str,
        value: &Expr,
        vty: &Ty,
        raw_rhs: &str,
    ) -> Result<String, String> {
        let rhs = if *vty != *cur_ty
            && (cur_ty.numeric() || vty.numeric())
            && !(cur_ty.numeric() && vty.numeric())
        {
            return Err(format!("augmented assignment type mismatch {:?} {:?}", cur_ty, vty));
        } else {
            raw_rhs.to_string()
        };
        match (cur_ty, op) {
            (Ty::Int, BinOp::Add) | (Ty::Int, BinOp::Sub) | (Ty::Int, BinOp::Mul) => {
                if *vty != Ty::Int {
                    return Err("integer augmented assignment needs an int".to_string());
                }
                let helper = match op {
                    BinOp::Add => "__qadd",
                    BinOp::Sub => "__qsub",
                    _ => "__qmul",
                };
                Ok(format!("{}({}, {})", helper, cur_code, rhs))
            }
            (Ty::Int, BinOp::FloorDiv) => {
                if *vty != Ty::Int {
                    return Err("integer //= needs an int".to_string());
                }
                Ok(format!("__qfloordiv({}, {})", cur_code, rhs))
            }
            (Ty::Int, BinOp::Mod) => {
                if *vty != Ty::Int {
                    return Err("integer %= needs an int".to_string());
                }
                Ok(format!("__qmod({}, {})", cur_code, rhs))
            }
            (Ty::Int, BinOp::Pow) => {
                if *vty != Ty::Int {
                    return Err("integer **= needs an int".to_string());
                }
                Ok(format!("__qpow({}, {})", cur_code, rhs))
            }
            (Ty::Int, BinOp::Div) => {
                if !vty.numeric() {
                    return Err("/= needs a number".to_string());
                }
                Err("augmented division on an int variable would change its type".to_string())
            }
            (Ty::Float, BinOp::Add)
            | (Ty::Float, BinOp::Sub)
            | (Ty::Float, BinOp::Mul)
            | (Ty::Float, BinOp::Div) => {
                if !vty.numeric() {
                    return Err("float augmented assignment needs a number".to_string());
                }
                let r = if *vty == Ty::Int {
                    format!("({} as f64)", rhs)
                } else {
                    format!("({})", rhs)
                };
                if op == BinOp::Div {
                    Ok(format!("__qdiv({}, {})", cur_code, r))
                } else {
                    Ok(format!("({} {} {})", cur_code, bin_sym(op), r))
                }
            }
            (Ty::Float, BinOp::Pow) => {
                if !vty.numeric() {
                    return Err("float **= needs a number".to_string());
                }
                let r = if *vty == Ty::Int {
                    format!("({} as f64)", rhs)
                } else {
                    rhs
                };
                Ok(format!("(({}).powf({}))", cur_code, r))
            }
            (Ty::Float, BinOp::Mod) => {
                if !vty.numeric() {
                    return Err("float %= needs a number".to_string());
                }
                let r = if *vty == Ty::Int {
                    format!("({} as f64)", rhs)
                } else {
                    rhs
                };
                Ok(format!("__qmodf({}, {})", cur_code, r))
            }
            (Ty::Set(inner), BinOp::Sub) => {
                let other = match vty {
                    Ty::Set(x) => x,
                    _ => return Err("set -= needs a set".to_string()),
                };
                if other != inner {
                    return Err("set -= needs a set of the same type".to_string());
                }
                Ok(format!(
                    "{{ let __soth = ({}).clone(); let mut __scur = ({}).clone(); __scur.retain(|__x| !__soth.contains(__x)); __scur }}",
                    rhs, cur_code
                ))
            }
            (Ty::Set(inner), BinOp::BitOr)
            | (Ty::Set(inner), BinOp::BitAnd)
            | (Ty::Set(inner), BinOp::BitXor) => {
                let other = match vty {
                    Ty::Set(x) => x,
                    _ => return Err("set augmented assignment needs a set".to_string()),
                };
                if other != inner {
                    return Err("set augmented assignment needs a set of the same type".to_string());
                }
                let svar = "__scur";
                let bvar = "__soth";
                let body = match op {
                    BinOp::BitOr => format!("__scur.extend({}.iter().cloned());", bvar),
                    BinOp::BitAnd => format!("{}.retain(|__x| {}.contains(__x));", svar, bvar),
                    _ => format!(
                        "let mut __sdiff = __scur.clone(); __sdiff.retain(|__x| !{}.contains(__x)); __scur.retain(|__x| {}.contains(__x)); __scur.extend(__sdiff.into_iter());",
                        bvar, bvar
                    ),
                };
                Ok(format!(
                    "{{ let {} = ({}).clone(); let mut {} = ({}).clone(); {} {} }}",
                    bvar, rhs, svar, cur_code, body, svar
                ))
            }
            (Ty::Str, BinOp::Add) => {
                if *vty != Ty::Str {
                    return Err("string += needs a string".to_string());
                }
                Ok(format!("format!(\"{{}}{{}}\", {}, {})", cur_code, rhs))
            }
            (Ty::List(inner), BinOp::Add) => {
                let other = match vty {
                    Ty::List(x) => x,
                    _ => return Err("list += needs a list".to_string()),
                };
                if other != inner {
                    return Err("list += needs a list of the same element type".to_string());
                }
                Ok(format!(
                    "{{ let mut __l = ({}).clone(); __l.extend(({}).clone()); __l }}",
                    cur_code, rhs
                ))
            }
            (Ty::Date, BinOp::Add) | (Ty::DateTime, BinOp::Add) => {
                if *vty != Ty::TimeDelta {
                    return Err("date += needs a timedelta".to_string());
                }
                let f = if *cur_ty == Ty::Date { "__qdate_add" } else { "__qdt_add" };
                Ok(format!("{}({}, {})", f, cur_code, rhs))
            }
            (Ty::Date, BinOp::Sub) | (Ty::DateTime, BinOp::Sub) => {
                if *vty != Ty::TimeDelta {
                    return Err("date -= needs a timedelta".to_string());
                }
                let f = if *cur_ty == Ty::Date { "__qdate_sub_td" } else { "__qdt_sub_td" };
                Ok(format!("{}({}, {})", f, cur_code, rhs))
            }
            (Ty::TimeDelta, BinOp::Add) => {
                if *vty != Ty::TimeDelta {
                    return Err("timedelta += needs a timedelta".to_string());
                }
                Ok(format!("__qtd_add({}, {})", cur_code, rhs))
            }
            (Ty::TimeDelta, BinOp::Sub) => {
                if *vty != Ty::TimeDelta {
                    return Err("timedelta -= needs a timedelta".to_string());
                }
                Ok(format!("__qtd_sub({}, {})", cur_code, rhs))
            }
            _ => Err(format!(
                "unsupported augmented assignment ({:?} {:?})",
                cur_ty, op
            )),
        }
    }

    fn gen_expr_stmt(&mut self, e: &Expr) -> Result<(), String> {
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
                let mut parts = Vec::new();
                for a in args {
                    parts.push(self.render_value(a)?);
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
                        other => return Err(format!("print() keyword '{}' is not supported", other)),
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

    fn render_value(&mut self, e: &Expr) -> Result<String, String> {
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
        let code = self.gen_expr(e)?;
        if t == Ty::Str {
            Ok(code)
        } else if t == Ty::Json {
            Ok(format!("__qjson_py(&({}))", code))
        } else {
            Ok(format!("__qrepr(&({}))", code))
        }
    }

    fn str_of_expr(&mut self, e: &Expr) -> Result<String, String> {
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
            Ty::Str => Ok(format!("({}).clone()", code)),
            Ty::Bool => Ok(format!("String::from(__qb({}))", code)),
            Ty::Float => Ok(format!("__qf({})", code)),
            Ty::Json => Ok(format!("__qjson_py(&({}))", code)),
            _ => Ok(format!("__qrepr(&({}))", code)),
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
            Expr::None => Err("None is only supported in 'is None' comparisons".to_string()),
            Expr::Name(n) => {
                if n == "self" && self.cur_class.is_some() {
                    return Err("'self' must be used with an attribute or method".to_string());
                }
                if !self.env.contains_key(n) {
                    if let Some((module, symbol)) = self.modules.symbols.get(n).cloned() {
                        if module_attr_ty(&module, &symbol).is_ok() {
                            return self.module_attr_code(&module, &symbol);
                        }
                    }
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
                            let t = self.expr_ty(expr)?;
                            if let Ty::Class(cname) = &t {
                                if spec.is_some() {
                                    return Err(
                                        "f-string format spec on a class instance is not supported"
                                            .to_string(),
                                    );
                                }
                                let cname = cname.clone();
                                let sc = self.class_str_expr(expr, &cname)?;
                                out.push_str(&format!(" {}.push_str(&({}));", tmp, sc));
                                continue;
                            }
                            let code = self.gen_expr(expr)?;
                            let push = match spec {
                                Some(sp) if sp.starts_with('.') && sp.ends_with('f') => {
                                    let n = &sp[1..sp.len() - 1];
                                    format!(
                                        "{}.push_str(&format!(\"{{:.*}}\", {}, ({} as f64)));",
                                        tmp, n, code
                                    )
                                }
                                Some(sp) if sp == "d" || sp == "s" => {
                                    format!("{}.push_str(&format!(\"{{}}\", {}));", tmp, code)
                                }
                                _ => match t {
                                    Ty::Str => format!("{}.push_str(&({}));", tmp, code),
                                    Ty::Path => format!("{}.push_str(&({}).__str());", tmp, code),
                                    Ty::Bool => format!("{}.push_str(__qb({}));", tmp, code),
                                    Ty::Float => {
                                        format!("{}.push_str(&__qf({}));", tmp, code)
                                    }
                                    Ty::Int => {
                                        format!("{}.push_str(&format!(\"{{}}\", {}));", tmp, code)
                                    }
                                    Ty::Json => {
                                        format!(
                                            "{}.push_str(&__qjson_py(&({})));",
                                            tmp, code
                                        )
                                    }
                                    Ty::Class(_) => {
                                        return Err("f-string cannot format a class instance".to_string())
                                    }
                                    _ => format!(
                                        "{}.push_str(&__qrepr(&({})));",
                                        tmp, code
                                    ),
                                },
                            };
                            out.push(' ');
                            out.push_str(&push);
                        }
                    }
                }
                out.push_str(&format!(" {} }}", tmp));
                Ok(out)
            }
            Expr::Tuple(items) => {
                let mut parts = Vec::new();
                for it in items {
                    parts.push(self.gen_expr(it)?);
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
                let mut parts = Vec::new();
                for it in items {
                    let code = self.gen_expr(it)?;
                    parts.push(self.copy_val(&inner, code));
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
                    let kc = self.gen_expr(k)?;
                    let vc = self.gen_expr(v)?;
                    let kk = self.copy_val(&kt, kc);
                    let vv = self.copy_val(&vt, vc);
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
                let old = self.env.get(var).cloned();
                self.env.insert(var.clone(), elem_ty.clone());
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
                match old {
                    Some(t) => {
                        self.env.insert(var.clone(), t);
                    }
                    None => {
                        self.env.remove(var);
                    }
                }
                let lc = self.fresh("__lc");
                Ok(format!(
                    "{{ let mut {}: Vec<{}> = Vec::new(); for {} in {} {{ {} {}.push({}); }} {} }}",
                    lc,
                    elem_ty_out.rust(),
                    var,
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
                match op {
                    BinOp::Div => {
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
                    BinOp::BitOr | BinOp::BitAnd | BinOp::BitXor => {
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
                    let a = self.gen_expr(l)?;
                    let b = self.gen_expr(r)?;
                    let a = self.copy_val(&out_ty, a);
                    let b = self.copy_val(&out_ty, b);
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
                    let v = self.gen_expr(e)?;
                    match t {
                        Ty::Bool => Ok(format!("(-(({}) as i64))", v)),
                        Ty::Int => Ok(format!("__qneg({})", v)),
                        _ => Ok(format!("(-({}))", v)),
                    }
                }
            },
            Expr::Compare { op, l, r } => self.gen_compare(*op, l, r),
            Expr::Index { obj, idx } => {
                let ot = self.expr_ty(obj)?;
                let it = self.expr_ty(idx)?;
                let o = self.gen_expr(obj)?;
                match ot {
                    Ty::List(_) => {
                        let i = self.gen_expr(idx)?;
                        let tname = self.fresh("__ix");
                        Ok(format!(
                            "{{ let {} = &({}); (*{})[__qidx({}.len(), {})].clone() }}",
                            tname, o, tname, tname, i
                        ))
                    }
                    Ty::Deque(_) => {
                        let i = self.gen_expr(idx)?;
                        let d = self.fresh("__dq");
                        Ok(format!(
                            "{{ let {} = ({}).clone(); {}[__qidx({}.len(), {})].clone() }}",
                            d, o, d, d, i
                        ))
                    }
                    Ty::Dict(_, _) => {
                        let k = self.gen_expr(idx)?;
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
                    Ty::Str => {
                        let i = self.gen_expr(idx)?;
                        let s = self.fresh("__sv");
                        Ok(format!(
                            "{{ let {}: Vec<char> = ({}) .chars().collect(); {}[__qidx({}.len(), {})].to_string() }}",
                            s, o, s, s, i
                        ))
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
                                return Ok(format!("self.{}()", name));
                            }
                            return Err(format!("'{}' is a method; call it with ()", name));
                        }
                        if !info.fields.iter().any(|(n, _)| n == name) {
                            return Err(format!(
                                "class '{}' has no attribute '{}'",
                                cname, name
                            ));
                        }
                        return Ok(format!("self.{}.clone()", name));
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
                                return Ok(format!("({}).{}().{}()", o, borrow, name));
                            }
                            return Err(format!("'{}' is a method; call it with ()", name));
                        }
                        if !info.fields.iter().any(|(n, _)| n == name) {
                            return Err(format!(
                                "class '{}' has no attribute '{}'",
                                cname, name
                            ));
                        }
                        Ok(format!("({}).borrow().{}.clone()", o, name))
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
                        _ => Err(format!("Path has no attribute '{}' in this subset", name)),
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
                    _ => Err(format!("attribute '{}' is not supported here", name)),
                }
            }
            Expr::MethodCall { obj, name, args, kwargs } => {
                self.gen_method_call(obj, name, args, kwargs)
            }
            Expr::Call { name, args, kwargs } => self.gen_call(name, args, kwargs),
        }
    }

    fn gen_compare(&mut self, op: CmpOp, l: &Expr, r: &Expr) -> Result<String, String> {
        match op {
            CmpOp::Is | CmpOp::IsNot => {
                let other = if matches!(r, Expr::None) {
                    l
                } else if matches!(l, Expr::None) {
                    r
                } else {
                    return Err("'is' / 'is not' is only supported against None".to_string());
                };
                let code = self.gen_expr(other)?;
                let base = format!("__qis_none(&({}))", code);
                if op == CmpOp::IsNot {
                    Ok(format!("(!{})", base))
                } else {
                    Ok(base)
                }
            }
            CmpOp::In | CmpOp::NotIn => {
                let rt = self.expr_ty(r)?;
                let a = self.gen_expr(l)?;
                let b = self.gen_expr(r)?;
                let inner = match rt {
                    Ty::List(_) | Ty::Set(_) | Ty::Deque(_) => {
                        format!("{}.contains(&({}))", b, a)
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
                if matches!(op, CmpOp::Eq | CmpOp::Ne) {
                    if let (Ty::Class(c1), Ty::Class(c2)) = (&lt, &rt) {
                        if c1 == c2 {
                            let cname = c1.clone();
                            if let Some(info) = self.classes.get(&cname).cloned() {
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

    fn module_attr_code(&self, module: &str, symbol: &str) -> Result<String, String> {
        match (module, symbol) {
            ("math", "pi") => Ok("std::f64::consts::PI".to_string()),
            ("math", "e") => Ok("std::f64::consts::E".to_string()),
            ("math", "tau") => Ok("std::f64::consts::TAU".to_string()),
            ("sys", "argv") => Ok("__qargv()".to_string()),
            ("os.path", "sep") | ("os.path", "pathsep") => {
                Ok("String::from(std::path::MAIN_SEPARATOR.to_string())".to_string())
            }
            ("string", "ascii_letters") => Ok(
                "String::from(\"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ\")".to_string(),
            ),
            ("string", "ascii_lowercase") => {
                Ok("String::from(\"abcdefghijklmnopqrstuvwxyz\")".to_string())
            }
            ("string", "ascii_uppercase") => {
                Ok("String::from(\"ABCDEFGHIJKLMNOPQRSTUVWXYZ\")".to_string())
            }
            ("string", "digits") => Ok("String::from(\"0123456789\")".to_string()),
            ("string", "punctuation") => Ok(
                "String::from(\"!\\\"#$%&'()*+,-./:;<=>?@[\\\\]^_`{|}~\")".to_string(),
            ),
            ("string", "whitespace") => {
                Ok("String::from(\" \\t\\n\\r\\x0b\\x0c\")".to_string())
            }
            ("string", "hexdigits") => {
                Ok("String::from(\"0123456789abcdefABCDEF\")".to_string())
            }
            _ => Err(format!(
                "unsupported attribute '{}' on module '{}'",
                symbol, module
            )),
        }
    }

    fn gen_call(
        &mut self,
        name: &str,
        args: &[Expr],
        kwargs: &[(String, Expr)],
    ) -> Result<String, String> {
        if let Some(pd) = self.partials.get(name).cloned() {
            if name != "len" || !args.is_empty() {
                let rest = pd.params[pd.bound.len()..].to_vec();
                let parts = self.gen_args_typed(args, &rest)?;
                let mut all = pd.bound.clone();
                all.extend(parts);
                return Ok(format!("{}({})", pd.fname, all.join(", ")));
            }
        }
        if let Some((module, symbol)) = self.modules.symbols.get(name).cloned() {
            return self.module_call_code(&module, &symbol, args, kwargs);
        }
        if let Some(info) = self.classes.get(name).cloned() {
            let ctx = format!("class '{}'", name);
            let bound = bind_call(
                &ctx,
                &info.init_params,
                &info.init_args,
                &info.init_defaults,
                info.init_vararg,
                info.init_varkw,
                &info.init_kwonly,
                args,
                kwargs,
                &self.env,
                &self.funcs,
                &self.classes,
                &self.modules,
            )?;
            let parts = self.gen_bound(&info.init_args, &bound)?;
            return Ok(format!(
                "Rc::new(RefCell::new({}::new({})))",
                name,
                parts.join(", ")
            ));
        }
        match name {
            "print" => Err("print() cannot be used inside an expression".to_string()),
            "len" => {
                let t = self.expr_ty(&args[0])?;
                let a = self.gen_expr(&args[0])?;
                match t {
                    Ty::Str => Ok(format!("({}).chars().count() as i64", a)),
                    Ty::Tuple(ts) => Ok(format!("{}i64", ts.len())),
                    Ty::Json => Ok(format!("__qjson_len(&({}))", a)),
                    _ => Ok(format!("({}.len() as i64)", a)),
                }
            }
            "str" => {
                let t = self.expr_ty(&args[0])?;
                if let Ty::Class(cname) = &t {
                    let cname = cname.clone();
                    return self.class_str_expr(&args[0], &cname);
                }
                let a = self.gen_expr(&args[0])?;
                match t {
                    Ty::Str => Ok(format!("({}).clone()", a)),
                    Ty::Bool => Ok(format!("String::from(__qb({}))", a)),
                    Ty::Float => Ok(format!("__qf({})", a)),
                    Ty::Int => Ok(format!("format!(\"{{}}\", {})", a)),
                    Ty::Json => Ok(format!("__qjson_py(&({}))", a)),
                    Ty::Path => Ok(format!("({}).__str()", a)),
                    _ => Ok(format!("__qrepr(&({}))", a)),
                }
            }
            "int" => {
                let t = self.expr_ty(&args[0])?;
                let a = self.gen_expr(&args[0])?;
                match t {
                    Ty::Str => Ok(format!(
                        "({}).trim().parse::<i64>().unwrap_or_else(|_| __qraise(\"ValueError\", \"invalid literal for int()\".to_string()))",
                        a
                    )),
                    Ty::Float => Ok(format!("({} as i64)", a)),
                    Ty::Bool => Ok(format!("(if {} {{ 1i64 }} else {{ 0i64 }})", a)),
                    Ty::Json => Ok(format!("({}).__as_i64()", a)),
                    _ => Ok(a),
                }
            }
            "float" => {
                let t = self.expr_ty(&args[0])?;
                let a = self.gen_expr(&args[0])?;
                match t {
                    Ty::Str => Ok(format!(
                        "({}).trim().parse::<f64>().unwrap_or_else(|_| __qraise(\"ValueError\", \"could not convert string to float\".to_string()))",
                        a
                    )),
                    Ty::Bool => Ok(format!("(if {} {{ 1.0 }} else {{ 0.0 }})", a)),
                    Ty::Json => Ok(format!("({}).__as_f64()", a)),
                    _ => Ok(format!("({} as f64)", a)),
                }
            }
            "bool" => {
                let a = self.gen_expr(&args[0])?;
                Ok(format!("__qtruthy(&({}))", a))
            }
            "abs" => {
                let t = self.expr_ty(&args[0])?;
                let a = self.gen_expr(&args[0])?;
                match t {
                    Ty::Int => Ok(format!("__qabs({})", a)),
                    _ => Ok(format!("((({}) as f64).abs())", a)),
                }
            }
            "sum" => {
                let t = self.expr_ty(&args[0])?;
                let a = self.gen_expr(&args[0])?;
                let inner = match t {
                    Ty::List(inner) => (*inner).clone(),
                    Ty::Set(inner) => (*inner).clone(),
                    _ => return Err("sum() needs a list of numbers".to_string()),
                };
                if inner == Ty::Int || inner == Ty::Bool {
                    let elem_cast = if inner == Ty::Bool {
                        "if *__x { 1i64 } else { 0i64 }"
                    } else {
                        "*__x"
                    };
                    if args.len() == 2 {
                        let st = self.gen_expr(&args[1])?;
                        Ok(format!(
                            "({a}).iter().fold((({st}) as i64), |__acc, __x| __qadd(__acc, {elem_cast}))",
                            a = a,
                            st = st,
                            elem_cast = elem_cast
                        ))
                    } else {
                        Ok(format!(
                            "({a}).iter().fold(0i64, |__acc, __x| __qadd(__acc, {elem_cast}))",
                            a = a,
                            elem_cast = elem_cast
                        ))
                    }
                } else if args.len() == 2 {
                    let st = self.gen_expr(&args[1])?;
                    Ok(format!(
                        "(({}) + ({a}).iter().sum::<{it}>())",
                        st,
                        a = a,
                        it = inner.rust()
                    ))
                } else {
                    Ok(format!("({}).iter().sum::<{}>()", a, inner.rust()))
                }
            }
            "min" | "max" => self.gen_minmax(name == "max", args, kwargs),
            "sorted" => self.gen_sorted(args, kwargs),
            "enumerate" => {
                let t = self.expr_ty(&args[0])?;
                let elem = elem_type_of_iter(&t)
                    .ok_or_else(|| "enumerate() needs an iterable".to_string())?;
                let v = self.to_vec_expr(&args[0], &t)?;
                Ok(format!(
                    "{{ let __ev: Vec<{e}> = {v}; __ev.into_iter().enumerate().map(|(__i, __x)| (__i as i64, __x)).collect::<Vec<(i64, {e})>>() }}",
                    e = elem.rust(),
                    v = v
                ))
            }
            "zip" => {
                if args.len() != 2 {
                    return Err("zip() supports exactly two iterables".to_string());
                }
                let ta = self.expr_ty(&args[0])?;
                let tb = self.expr_ty(&args[1])?;
                let ea = elem_type_of_iter(&ta)
                    .ok_or_else(|| "zip() needs iterables".to_string())?;
                let eb = elem_type_of_iter(&tb)
                    .ok_or_else(|| "zip() needs iterables".to_string())?;
                let va = self.to_vec_expr(&args[0], &ta)?;
                let vb = self.to_vec_expr(&args[1], &tb)?;
                Ok(format!(
                    "{{ let __za: Vec<{ea}> = {va}; let __zb: Vec<{eb}> = {vb}; let __zn = std::cmp::min(__za.len(), __zb.len()); let mut __zc: Vec<({ea}, {eb})> = Vec::new(); for __i in 0..__zn {{ __zc.push((__za[__i].clone(), __zb[__i].clone())); }} __zc }}",
                    ea = ea.rust(),
                    eb = eb.rust(),
                    va = va,
                    vb = vb
                ))
            }
            "any" | "all" => {
                let t = self.expr_ty(&args[0])?;
                let elem = elem_type_of_iter(&t)
                    .ok_or_else(|| format!("{}() needs an iterable", name))?;
                let v = self.to_vec_expr(&args[0], &t)?;
                let scan = if name == "any" { "any" } else { "all" };
                Ok(format!(
                    "{{ let __av: Vec<{e}> = {v}; __av.into_iter().{scan}(|__x| __qtruthy(&__x)) }}",
                    e = elem.rust(),
                    v = v,
                    scan = scan
                ))
            }
            "round" => {
                let t = self.expr_ty(&args[0])?;
                let a = self.gen_expr(&args[0])?;
                if args.len() == 1 {
                    match t {
                        Ty::Int => Ok(format!("({}).clone()", a)),
                        _ => Ok(format!("(__qround_even(({}) as f64, 0) as i64)", a)),
                    }
                } else {
                    let n = self.gen_expr(&args[1])?;
                    match t {
                        Ty::Int => Ok(format!(
                            "{{ let __rn = {n}; if __rn >= 0 {{ ({a}).clone() }} else {{ __qround_even(({a}) as f64, __rn) as i64 }} }}",
                            n = n,
                            a = a
                        )),
                        _ => Ok(format!("__qround_even(({}) as f64, {})", a, n)),
                    }
                }
            }
            "isinstance" => {
                let t = self.expr_ty(&args[0])?;
                let tn = match &args[1] {
                    Expr::Name(n) => n.clone(),
                    _ => return Err("isinstance() type must be a simple name".to_string()),
                };
                let res = match tn.as_str() {
                    "int" => matches!(t, Ty::Int | Ty::Bool),
                    "float" => t == Ty::Float,
                    "str" => t == Ty::Str,
                    "bool" => t == Ty::Bool,
                    "list" => matches!(t, Ty::List(_)),
                    "dict" => matches!(t, Ty::Dict(_, _) | Ty::DefaultDict(_, _) | Ty::Counter(_)),
                    _ => return Err(format!("isinstance() type '{}' is not supported", tn)),
                };
                Ok(if res { "true".to_string() } else { "false".to_string() })
            }
            "chr" => {
                let a = self.gen_expr(&args[0])?;
                Ok(format!("__qchr({})", a))
            }
            "ord" => {
                let a = self.gen_expr(&args[0])?;
                Ok(format!("__qord(&({}))", a))
            }
            "repr" => {
                let t = self.expr_ty(&args[0])?;
                if let Ty::Class(cname) = &t {
                    let cname = cname.clone();
                    let info = self.classes.get(&cname).cloned().unwrap();
                    if info.methods.contains_key("__repr__") {
                        let e = self.gen_expr(&args[0])?;
                        return Ok(format!("({}).borrow().__repr__()", e));
                    }
                    return self.class_str_expr(&args[0], &cname);
                }
                let a = self.gen_expr(&args[0])?;
                Ok(format!("__qrepr(&({}))", a))
            }
            "list" => {
                let t = self.expr_ty(&args[0])?;
                match t {
                    Ty::List(_) => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).clone()", a))
                    }
                    Ty::Str => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!(
                            "({}).chars().map(|__c| __c.to_string()).collect::<Vec<String>>()",
                            a
                        ))
                    }
                    Ty::Set(inner) | Ty::Deque(inner) => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!(
                            "({}).iter().cloned().collect::<Vec<{}>>()",
                            a,
                            inner.rust()
                        ))
                    }
                    Ty::Tuple(ts) => {
                        let a = self.gen_expr(&args[0])?;
                        let tmp = self.fresh("__tg");
                        let mut parts = Vec::new();
                        for i in 0..ts.len() {
                            parts.push(format!("{}.{}.clone()", tmp, i));
                        }
                        Ok(format!(
                            "{{ let {} = {}; vec![{}] }}",
                            tmp,
                            a,
                            parts.join(", ")
                        ))
                    }
                    _ => Err("list() needs an iterable".to_string()),
                }
            }
            "set" => {
                let t = self.expr_ty(&args[0])?;
                let a = self.gen_expr(&args[0])?;
                let elem = elem_type_of_iter(&t)
                    .ok_or_else(|| "set() needs a list, set or string".to_string())?;
                let v = self.to_vec_expr(&args[0], &t)?;
                let _ = a;
                let s = self.fresh("__s");
                Ok(format!(
                    "{{ let {}: Vec<{}> = {}; let mut __s: BTreeSet<{}> = BTreeSet::new(); for __x in {} {{ __s.insert(__x); }} __s }}",
                    s, elem.rust(), v, elem.rust(), s
                ))
            }
            "map" => self.gen_map_filter(false, args),
            "filter" => self.gen_map_filter(true, args),
            "input" => Err(
                "input() is not supported: qantara translates non-interactive programs".to_string(),
            ),
            "range" => {
                if args.is_empty() || args.len() > 3 {
                    return Err("range() takes 1 to 3 integer arguments".to_string());
                }
                let a = if args.len() == 1 {
                    "0i64".to_string()
                } else {
                    self.gen_expr(&args[0])?
                };
                let b = if args.len() == 1 {
                    self.gen_expr(&args[0])?
                } else {
                    self.gen_expr(&args[1])?
                };
                let st = if args.len() == 3 {
                    self.gen_expr(&args[2])?
                } else {
                    "1i64".to_string()
                };
                Ok(format!("__qrange({}, {}, {})", a, b, st))
            }
            "open" => Err("open() is only supported directly in 'with open(...) as name:'".to_string()),
            "type" => Err(format!("{}() is not supported", name)),
            _ => match self.funcs.get(name).cloned() {
                Some(sig) => {
                    let ctx = format!("function '{}'", name);
                    let bound = bind_call(
                        &ctx,
                        &sig.param_names,
                        &sig.params,
                        &sig.defaults,
                        sig.vararg,
                        sig.varkw,
                        &sig.kwonly,
                        args,
                        kwargs,
                        &self.env,
                        &self.funcs,
                        &self.classes,
                        &self.modules,
                    )?;
                    let parts = self.gen_bound(&sig.params, &bound)?;
                    Ok(format!("{}({})", name, parts.join(", ")))
                }
                None => Err(format!("unknown function '{}'", name)),
            },
        }
    }

    fn key_expr_for(&mut self, key: &Expr, elem: &Ty, arg: &str) -> Result<String, String> {
        match key {
            Expr::Lambda { params, body } => {
                let pname = params
                    .iter()
                    .next()
                    .cloned()
                    .ok_or_else(|| "lambda needs one parameter".to_string())?;
                let old = self.env.get(&pname).cloned();
                self.env.insert(pname.clone(), elem.clone());
                let key_code = self.gen_expr(body)?;
                match old {
                    Some(tt) => {
                        self.env.insert(pname.clone(), tt);
                    }
                    None => {
                        self.env.remove(&pname);
                    }
                }
                Ok(format!("{{ let {} = {}; {} }}", pname, arg, key_code))
            }
            Expr::Name(fname) => {
                if self.funcs.contains_key(fname) {
                    Ok(format!("{}({})", fname, arg))
                } else {
                    match fname.as_str() {
                        "len" => {
                            if *elem == Ty::Str {
                                Ok(format!("(({}).chars().count() as i64)", arg))
                            } else {
                                Ok(format!("(({}).len() as i64)", arg))
                            }
                        }
                        "abs" => Ok(format!("((({}) as f64).abs())", arg)),
                        "ord" => Ok(format!("__qord(&({}))", arg)),
                        _ => Err(format!("key=: unknown function '{}'", fname)),
                    }
                }
            }
            _ => Err("key= supports a lambda or a named function".to_string()),
        }
    }

    fn gen_minmax(
        &mut self,
        is_max: bool,
        args: &[Expr],
        kwargs: &[(String, Expr)],
    ) -> Result<String, String> {
        let cmp = if is_max { ">" } else { "<" };
        let key = kwargs
            .iter()
            .find(|(k, _)| k == "key")
            .map(|(_, v)| v.clone());
        if args.len() == 1 {
            let t = self.expr_ty(&args[0])?;
            let elem = elem_type_of_iter(&t)
                .or_else(|| match &t {
                    Ty::Dict(k, _) | Ty::DefaultDict(k, _) | Ty::Counter(k) => Some((**k).clone()),
                    _ => None,
                })
                .ok_or_else(|| "min()/max() needs a list".to_string())?;
            let vec_code = self.to_vec_expr(&args[0], &t)?;
            if let Some(ke) = key {
                let k_a = self.key_expr_for(&ke, &elem, "__x.clone()")?;
                return Ok(format!(
                    "{{ let __mv: Vec<{et}> = {v}; let mut __it = __mv.into_iter(); let mut __m = __it.next().unwrap_or_else(|| panic!(\"empty sequence\")); let __mk0 = |__x: {et}| {{ {k} }}; let mut __mk = __mk0(__m.clone()); for __x in __it {{ let __k = __mk0(__x.clone()); if __k {cmp} __mk {{ __mk = __k; __m = __x; }} }} __m }}",
                    et = elem.rust(),
                    v = vec_code,
                    k = k_a,
                    cmp = cmp
                ));
            }
            return Ok(format!(
                "{{ let __mv: Vec<{et}> = {v}; let mut __it = __mv.into_iter(); let mut __m = __it.next().unwrap_or_else(|| panic!(\"empty sequence\")); for __x in __it {{ if __x {cmp} __m {{ __m = __x; }} }} __m }}",
                et = elem.rust(),
                v = vec_code,
                cmp = cmp
            ));
        } else {
            let t = self.expr_ty(&args[0])?;
            let mut parts = Vec::new();
            for a in args {
                let c = self.gen_expr(a)?;
                parts.push(self.copy_val(&t, c));
            }
            Ok(format!(
                "{{ let __arr = [{}]; let mut __m = __arr[0].clone(); for __x in __arr.iter().skip(1) {{ if *__x {} __m {{ __m = __x.clone(); }} }} __m }}",
                parts.join(", "),
                cmp
            ))
        }
    }

    fn gen_sorted(
        &mut self,
        args: &[Expr],
        kwargs: &[(String, Expr)],
    ) -> Result<String, String> {
        let t = self.expr_ty(&args[0])?;
        let elem = elem_type_of_iter(&t)
            .ok_or_else(|| "sorted() needs an iterable".to_string())?;
        let vec_expr = self.to_vec_expr(&args[0], &t)?;
        let mut key_expr: Option<Expr> = None;
        let mut reverse_code: Option<String> = None;
        for (k, v) in kwargs {
            match k.as_str() {
                "reverse" => {
                    if self.expr_ty(v)? != Ty::Bool {
                        return Err("sorted(reverse=...) needs a bool".to_string());
                    }
                    reverse_code = Some(self.gen_expr(v)?);
                }
                "key" => {
                    key_expr = Some(v.clone());
                }
                other => return Err(format!("sorted() keyword '{}' is not supported", other)),
            }
        }
        let rev_setup = match &reverse_code {
            Some(c) => format!("let __rev: bool = {};", c),
            None => "let __rev: bool = false;".to_string(),
        };
        let cmp_body = if let Some(ke) = key_expr {
            let ka = self.key_expr_for(&ke, &elem, "__a.clone()")?;
            let kb = self.key_expr_for(&ke, &elem, "__b.clone()")?;
            format!(
                "let __ka = {{ {} }}; let __kb = {{ {} }}; let __c = __ka.partial_cmp(&__kb).unwrap_or(std::cmp::Ordering::Equal); if __rev {{ __c.reverse() }} else {{ __c }}",
                ka, kb
            )
        } else {
            "let __c = __a.partial_cmp(__b).unwrap_or(std::cmp::Ordering::Equal); if __rev { __c.reverse() } else { __c }".to_string()
        };
        Ok(format!(
            "{{ let mut __v: Vec<{}> = {}; {} __v.sort_by(|__a, __b| {{ {} }}); __v }}",
            elem.rust(),
            vec_expr,
            rev_setup,
            cmp_body
        ))
    }

    fn gen_map_filter(&mut self, is_filter: bool, args: &[Expr]) -> Result<String, String> {
        let iter_ty = self.expr_ty(&args[1])?;
        let elem = elem_type_of_iter(&iter_ty)
            .ok_or_else(|| "map()/filter() need an iterable".to_string())?;
        let vec_expr = self.to_vec_expr(&args[1], &iter_ty)?;
        match &args[0] {
            Expr::Name(fname) => {
                let fname = fname.clone();
                if !self.funcs.contains_key(&fname) {
                    if is_filter {
                        return Err(format!("filter(): unknown function '{}'", fname));
                    }
                    let (out_ty, expr) = match fname.as_str() {
                        "len" => {
                            if elem == Ty::Str {
                                (Ty::Int, "(__p.chars().count() as i64)".to_string())
                            } else {
                                (Ty::Int, "(__p.len() as i64)".to_string())
                            }
                        }
                        "abs" => (elem.clone(), "(__p.abs())".to_string()),
                        "str" => {
                            let e = match &elem {
                                Ty::Str => "__p.clone()".to_string(),
                                Ty::Bool => "String::from(__qb(__p))".to_string(),
                                Ty::Float => "__qf(__p)".to_string(),
                                Ty::Int => "format!(\"{}\", __p)".to_string(),
                                _ => "__qrepr(&__p)".to_string(),
                            };
                            (Ty::Str, e)
                        }
                        "int" => {
                            let e = match &elem {
                                Ty::Str => "__p.trim().parse::<i64>().unwrap_or_else(|_| panic!(\"invalid literal for int()\"))".to_string(),
                                Ty::Float => "(__p as i64)".to_string(),
                                Ty::Bool => "(if __p { 1i64 } else { 0i64 })".to_string(),
                                _ => "__p.clone()".to_string(),
                            };
                            (Ty::Int, e)
                        }
                        "float" => {
                            let e = match &elem {
                                Ty::Str => "__p.trim().parse::<f64>().unwrap_or_else(|_| panic!(\"could not convert string to float\"))".to_string(),
                                _ => "(__p as f64)".to_string(),
                            };
                            (Ty::Float, e)
                        }
                        _ => return Err(format!("map(): unknown function '{}'", fname)),
                    };
                    let out = self.fresh("__out");
                    return Ok(format!(
                        "{{ let mut {out}: Vec<{et}> = Vec::new(); for __p in {v} {{ let __x = {e}; {out}.push(__x); }} {out} }}",
                        out = out,
                        et = out_ty.rust(),
                        v = vec_expr,
                        e = expr
                    ));
                }
                let sig = self
                    .funcs
                    .get(&fname)
                    .cloned()
                    .ok_or_else(|| format!("unknown function '{}'", fname))?;
                if sig.params.len() != 1 || sig.params[0] != elem {
                    return Err(format!(
                        "'{}' must take one {:?}",
                        fname, elem
                    ));
                }
                if is_filter {
                    let out = self.fresh("__out");
                    return Ok(format!(
                        "{{ let mut {out}: Vec<{et}> = Vec::new(); for __p in {v} {{ if {f}(__p.clone()) {{ {out}.push(__p); }} }} {out} }}",
                        out = out,
                        et = elem.rust(),
                        v = vec_expr,
                        f = fname
                    ));
                }
                let out_ty = sig.ret.clone();
                if out_ty == Ty::Unit {
                    return Err("map() function returns nothing".to_string());
                }
                let out = self.fresh("__out");
                let pushed = self.copy_val(&out_ty, format!("{}(__p)", fname));
                return Ok(format!(
                    "{{ let mut {out}: Vec<{et}> = Vec::new(); for __p in {v} {{ {out}.push({x}); }} {out} }}",
                    out = out,
                    et = out_ty.rust(),
                    v = vec_expr,
                    x = pushed
                ));
            }
            Expr::Lambda { params, body } => {
                let pname = params
                    .iter()
                    .next()
                    .cloned()
                    .ok_or_else(|| "lambda needs one parameter".to_string())?;
                let old = self.env.get(&pname).cloned();
                self.env.insert(pname.clone(), elem.clone());
                if is_filter {
                    let cond = self.gen_cond(body)?;
                    match old {
                        Some(tt) => {
                            self.env.insert(pname.clone(), tt);
                        }
                        None => {
                            self.env.remove(&pname);
                        }
                    }
                    let out = self.fresh("__out");
                    Ok(format!(
                        "{{ let mut {out}: Vec<{et}> = Vec::new(); for {p} in {v} {{ if {c} {{ {out}.push({p}); }} }} {out} }}",
                        out = out,
                        et = elem.rust(),
                        p = pname,
                        v = vec_expr,
                        c = cond
                    ))
                } else {
                    let out_ty = self.expr_ty(body)?;
                    if out_ty == Ty::Unit {
                        return Err("map() lambda has no value".to_string());
                    }
                    let code = self.gen_expr(body)?;
                    let pushed = self.copy_val(&out_ty, code);
                    match old {
                        Some(tt) => {
                            self.env.insert(pname.clone(), tt);
                        }
                        None => {
                            self.env.remove(&pname);
                        }
                    }
                    let out = self.fresh("__out");
                    Ok(format!(
                        "{{ let mut {out}: Vec<{et}> = Vec::new(); for {p} in {v} {{ {out}.push({x}); }} {out} }}",
                        out = out,
                        et = out_ty.rust(),
                        p = pname,
                        v = vec_expr,
                        x = pushed
                    ))
                }
            }
            _ => Err("map()/filter() support a lambda or a named function".to_string()),
        }
    }

    fn gen_method_call(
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
                let parts = self.gen_bound(&m.params, &bound)?;
                return Ok(format!(
                    "self.__super_{}_{}({})",
                    owner,
                    name,
                    parts.join(", ")
                ));
            }
        }
        if let Some(path) = path_name(obj) {
            let full = format!("{}.{}", path, name);
            if let Some((module, symbol)) = self.modules.resolve_call(&full) {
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
                        let parts = self.gen_bound(&m.params, &bound)?;
                        return Ok(format!("{}::{}({})", cn, name, parts.join(", ")));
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
                let m = info
                    .methods
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("class '{}' has no method '{}'", cname, name))?;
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
                let parts = self.gen_bound(&m.params, &bound)?;
                if m.is_static {
                    return Ok(format!("{}::{}({})", cname, name, parts.join(", ")));
                }
                if matches!(obj, Expr::Name(n) if n == "self") {
                    return Ok(format!("self.{}({})", name, parts.join(", ")));
                }
                let o = self.gen_expr(obj)?;
                let borrow = if m.mutates { "borrow_mut" } else { "borrow" };
                Ok(format!(
                    "({}).{}().{}({})",
                    o,
                    borrow,
                    name,
                    parts.join(", ")
                ))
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
                    _ => Err(format!("method '{}' is not supported on date", name)),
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
                        Ok(format!("({}).mkdir({})", o, exist_ok))
                    }
                    "unlink" => Ok(format!("({}).unlink()", o)),
                    "resolve" => Ok(format!("({}).resolve()", o)),
                    "iterdir" => Ok(format!("({}).iterdir()", o)),
                    "glob" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).glob(&({}))", o, a))
                    }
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
            other => Err(format!("method '{}' is not supported on {:?}", name, other)),
        }
    }

    fn push_value_str(&mut self, e: &Expr, spec: Option<&str>, var: &str) -> Result<String, String> {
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
                _ => Ok(format!("{}.push_str(&__qrepr(&({})));", var, code)),
            },
            Some(other) => Err(format!("unsupported format spec '{}'", other)),
        }
    }

    fn emit_format(&mut self, tmpl: &str, args: &[Expr], kwargs: &[(String, Expr)]) -> Result<String, String> {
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

    fn emit_percent_format(&mut self, tmpl: &str, rhs: &Expr) -> Result<String, String> {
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

    fn gen_str_method(&mut self, obj: &Expr, name: &str, args: &[Expr], kwargs: &[(String, Expr)]) -> Result<String, String> {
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
            _ => Err(format!("method '{}' is not supported on strings", name)),
        }
    }

    fn gen_list_method(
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
                let a = self.gen_expr(&args[0])?;
                let v = self.copy_val(inner, a);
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
                let a = self.gen_expr(&args[0])?;
                let v = self.copy_val(inner, a);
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
                let a = self.gen_expr(&args[1])?;
                let v = self.copy_val(inner, a);
                Ok(format!(
                    "{{ let __i = __qinsert_idx({}.len(), {}); {}.insert(__i, {}); }}",
                    var, i, var, v
                ))
            }
            "sort" => {
                let vec_expr = format!("{}.clone()", var);
                let t = Ty::List(Box::new(inner.clone()));
                let mut key_lambda: Option<(String, Expr)> = None;
                let mut reverse_code: Option<String> = None;
                for (k, v) in kwargs {
                    match k.as_str() {
                        "reverse" => {
                            if self.expr_ty(v)? != Ty::Bool {
                                return Err("sort(reverse=...) needs a bool".to_string());
                            }
                            reverse_code = Some(self.gen_expr(v)?);
                        }
                        "key" => match v {
                            Expr::Lambda { params, body } => {
                                let p = params
                                    .first()
                                    .cloned()
                                    .ok_or_else(|| "lambda needs one parameter".to_string())?;
                                key_lambda = Some((p, (**body).clone()));
                            }
                            _ => return Err("sort(key=...) only supports a lambda".to_string()),
                        },
                        other => return Err(format!("sort() keyword '{}' is not supported", other)),
                    }
                }
                let _ = t;
                let rev_setup = match &reverse_code {
                    Some(c) => format!("let __rev: bool = {};", c),
                    None => "let __rev: bool = false;".to_string(),
                };
                let cmp_body = if let Some((pname, body)) = key_lambda {
                    let old = self.env.get(&pname).cloned();
                    self.env.insert(pname.clone(), inner.clone());
                    let key_code = self.gen_expr(&body)?;
                    match old {
                        Some(tt) => {
                            self.env.insert(pname.clone(), tt);
                        }
                        None => {
                            self.env.remove(&pname);
                        }
                    }
                    format!(
                        "let __ka = {{ let {p} = __a.clone(); {k} }}; let __kb = {{ let {p} = __b.clone(); {k} }}; let __c = __ka.partial_cmp(&__kb).unwrap_or(std::cmp::Ordering::Equal); if __rev {{ __c.reverse() }} else {{ __c }}",
                        p = pname,
                        k = key_code
                    )
                } else {
                    "let __c = __a.partial_cmp(__b).unwrap_or(std::cmp::Ordering::Equal); if __rev { __c.reverse() } else { __c }".to_string()
                };
                let _ = vec_expr;
                Ok(format!(
                    "{{ {} {}.sort_by(|__a, __b| {{ {} }}); }}",
                    rev_setup, var, cmp_body
                ))
            }
            "reverse" => Ok(format!("{{ {}.reverse(); }}", var)),
            "clear" => Ok(format!("{{ {}.clear(); }}", var)),
            "copy" => Ok(format!("({}).clone()", var)),
            "index" => {
                let a = self.gen_expr(&args[0])?;
                let v = self.copy_val(inner, a);
                Ok(format!(
                    "{{ let __v = {}; {}.iter().position(|__e| *__e == __v).unwrap_or_else(|| panic!(\"value not in list\")) as i64 }}",
                    v, var
                ))
            }
            "count" => {
                let a = self.gen_expr(&args[0])?;
                let v = self.copy_val(inner, a);
                Ok(format!(
                    "{{ let __v = {}; {}.iter().filter(|__e| **__e == __v).count() as i64 }}",
                    v, var
                ))
            }
            _ => Err(format!("method '{}' is not supported on lists", name)),
        }
    }

    fn gen_dict_method(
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

    fn gen_set_method(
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

    fn gen_deque_method(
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

    fn module_call_code(
        &mut self,
        module: &str,
        symbol: &str,
        args: &[Expr],
        kwargs: &[(String, Expr)],
    ) -> Result<String, String> {
        let symbol = if module == "datetime" {
            symbol.strip_prefix("datetime.").unwrap_or(symbol)
        } else {
            symbol
        };
        match module {
            "math" => {
                let a0 = if !args.is_empty() {
                    let c = self.gen_expr(&args[0])?;
                    Some(format!("({} as f64)", c))
                } else {
                    None
                };
                match symbol {
                    "gcd" => {
                        let b = self.gen_expr(&args[1])?;
                        Ok(format!("__qgcd(({}), ({}))", self.gen_expr(&args[0])?, b))
                    }
                    "lcm" => {
                        let b = self.gen_expr(&args[1])?;
                        Ok(format!("__qlcm(({}), ({}))", self.gen_expr(&args[0])?, b))
                    }
                    "factorial" => Ok(format!("__qfactorial({})", self.gen_expr(&args[0])?)),
                    "isnan" => Ok(format!("(({}) as f64).is_nan()", self.gen_expr(&args[0])?)),
                    "sqrt" => Ok(format!("({}).sqrt()", a0.ok_or("sqrt needs an argument")?)),
                    "sin" => Ok(format!("({}).sin()", a0.ok_or("sin needs an argument")?)),
                    "cos" => Ok(format!("({}).cos()", a0.ok_or("cos needs an argument")?)),
                    "tan" => Ok(format!("({}).tan()", a0.ok_or("tan needs an argument")?)),
                    "exp" => Ok(format!("({}).exp()", a0.ok_or("exp needs an argument")?)),
                    "fabs" => Ok(format!("({}).abs()", a0.ok_or("fabs needs an argument")?)),
                    "floor" => Ok(format!("({}).floor() as i64", a0.ok_or("floor needs an argument")?)),
                    "ceil" => Ok(format!("({}).ceil() as i64", a0.ok_or("ceil needs an argument")?)),
                    "pow" => {
                        let a1 = self.gen_expr(&args[1])?;
                        Ok(format!("({}).powf({} as f64)", a0.unwrap(), a1))
                    }
                    "log" => {
                        if args.len() == 2 {
                            let a1 = self.gen_expr(&args[1])?;
                            Ok(format!("({}).log({} as f64)", a0.unwrap(), a1))
                        } else {
                            Ok(format!("({}).ln()", a0.unwrap()))
                        }
                    }
                    _ => Err(format!("math.{}() is not supported", symbol)),
                }
            }
            "random" => match symbol {
                "random" => Ok("__qrand_float()".to_string()),
                "randint" => {
                    let a = self.gen_expr(&args[0])?;
                    let b = self.gen_expr(&args[1])?;
                    Ok(format!("__qrand_int({}, {})", a, b))
                }
                "choice" => {
                    let t = self.expr_ty(&args[0])?;
                    let a = self.gen_expr(&args[0])?;
                    match t {
                        Ty::List(_) | Ty::Deque(_) => Ok(format!(
                            "{{ let __c = ({}).clone(); if __c.is_empty() {{ panic!(\"cannot choose from an empty sequence\"); }} let __i = __qrand_int(0, (__c.len() as i64) - 1) as usize; __c[__i].clone() }}",
                            a
                        )),
                        _ => Err("random.choice() needs a list".to_string()),
                    }
                }
                "shuffle" => {
                    let var = match &args[0] {
                        Expr::Name(n) => n.clone(),
                        _ => return Err("random.shuffle() needs a list variable".to_string()),
                    };
                    Ok(format!(
                        "{{ let __n = {}.len(); for __i in (1..__n).rev() {{ let __j = __qrand_int(0, __i as i64) as usize; {}.swap(__i, __j); }} }}",
                        var, var
                    ))
                }
                "seed" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("{{ __qrand_seed({}); }}", a))
                }
                _ => Err(format!("random.{}() is not supported", symbol)),
            },
            "datetime" => match symbol {
                "now" | "utcnow" => Ok("QDateTime::now()".to_string()),
                "today" => Ok("QDate::today()".to_string()),
                "date" => {
                    let y = self.gen_expr(&args[0])?;
                    let m = self.gen_expr(&args[1])?;
                    let d = self.gen_expr(&args[2])?;
                    Ok(format!("QDate::from_ymd({}, {}, {})", y, m, d))
                }
                "datetime" => {
                    let y = self.gen_expr(&args[0])?;
                    let mo = self.gen_expr(&args[1])?;
                    let d = self.gen_expr(&args[2])?;
                    let h = if args.len() > 3 {
                        self.gen_expr(&args[3])?
                    } else {
                        "0i64".to_string()
                    };
                    let mi = if args.len() > 4 {
                        self.gen_expr(&args[4])?
                    } else {
                        "0i64".to_string()
                    };
                    let s = if args.len() > 5 {
                        self.gen_expr(&args[5])?
                    } else {
                        "0i64".to_string()
                    };
                    Ok(format!(
                        "QDateTime::from_ymd_hms({}, {}, {}, {}, {}, {})",
                        y, mo, d, h, mi, s
                    ))
                }
                "timedelta" => {
                    let days_code = if !args.is_empty() {
                        self.gen_expr(&args[0])?
                    } else if let Some((_, v)) = kwargs.iter().find(|(k, _)| k == "days") {
                        self.gen_expr(v)?
                    } else {
                        "0i64".to_string()
                    };
                    Ok(format!("QTimeDelta::new_days({})", days_code))
                }
                _ => Err(format!("datetime.{}() is not supported", symbol)),
            },
            "collections" => match symbol {
                "Counter" => {
                    let t = self.expr_ty(&args[0])?;
                    let elem = elem_type_of_iter(&t)
                        .ok_or_else(|| "Counter() needs a list, set or string".to_string())?;
                    let iter_code = match &t {
                        Ty::Str => {
                            let a = self.gen_expr(&args[0])?;
                            format!("({}).chars().map(|__c| __c.to_string())", a)
                        }
                        _ => {
                            let a = self.gen_expr(&args[0])?;
                            format!("({}).clone().into_iter()", a)
                        }
                    };
                    Ok(format!(
                        "{{ let mut __c: HashMap<{}, i64> = HashMap::new(); for __v in {} {{ *__c.entry(__v).or_insert(0i64) += 1; }} __c }}",
                        elem.rust(),
                        iter_code
                    ))
                }
                "defaultdict" => Ok("HashMap::new()".to_string()),
                "deque" => {
                    if args.is_empty() {
                        Ok("VecDeque::new()".to_string())
                    } else {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("VecDeque::from(({}).clone())", a))
                    }
                }
                _ => Err(format!("collections.{} is not supported", symbol)),
            },
            "json" => match symbol {
                "dumps" => {
                    let a = self.gen_expr(&args[0])?;
                    if let Some((_, v)) = kwargs.iter().find(|(k, _)| k == "indent") {
                        let n = self.gen_expr(v)?;
                        return Ok(format!("__qjson_dumps_indent(&({}), ({} as usize))", a, n));
                    }
                    Ok(format!("__qjson_dumps(&({}))", a))
                }
                "loads" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qjson_parse(&({}))", a))
                }
                "load" => {
                    let f = self.gen_expr(&args[0])?;
                    Ok(format!("__qjson_parse(&({}).read())", f))
                }
                "dump" => {
                    let obj = self.gen_expr(&args[0])?;
                    let f = self.gen_expr(&args[1])?;
                    Ok(format!(
                        "{{ let __jd = __qjson_dumps(&({})); ({}).write(__jd.as_str()) }}",
                        obj, f
                    ))
                }
                _ => Err(format!("json.{}() is not supported", symbol)),
            },
            "re" => match symbol {
                "findall" => {
                    let a = self.gen_expr(&args[0])?;
                    let b = self.gen_expr(&args[1])?;
                    Ok(format!("__qre_findall(&({}), &({}))", a, b))
                }
                "search" => {
                    let a = self.gen_expr(&args[0])?;
                    let b = self.gen_expr(&args[1])?;
                    Ok(format!("__qre_search(&({}), &({}))", a, b))
                }
                "match" => {
                    let a = self.gen_expr(&args[0])?;
                    let b = self.gen_expr(&args[1])?;
                    Ok(format!("__qre_match_start(&({}), &({}))", a, b))
                }
                "finditer" => {
                    let a = self.gen_expr(&args[0])?;
                    let b = self.gen_expr(&args[1])?;
                    Ok(format!("__qre_finditer(&({}), &({}))", a, b))
                }
                "sub" => {
                    let p = self.gen_expr(&args[0])?;
                    let r = self.gen_expr(&args[1])?;
                    let t = self.gen_expr(&args[2])?;
                    let c = if args.len() == 4 {
                        self.gen_expr(&args[3])?
                    } else {
                        "0i64".to_string()
                    };
                    Ok(format!("__qre_sub(&({}), &({}), &({}), {})", p, r, t, c))
                }
                "split" => {
                    let p = self.gen_expr(&args[0])?;
                    let t = self.gen_expr(&args[1])?;
                    let m = if args.len() == 3 {
                        self.gen_expr(&args[2])?
                    } else {
                        "0i64".to_string()
                    };
                    Ok(format!("__qre_split(&({}), &({}), {})", p, t, m))
                }
                _ => Err(format!("re.{}() is not supported", symbol)),
            },
            "sys" => match symbol {
                "exit" => {
                    let code = if args.is_empty() {
                        "0i32".to_string()
                    } else {
                        format!("(({}) as i32)", self.gen_expr(&args[0])?)
                    };
                    Ok(format!(
                        "{{ let __code: i32 = {}; let _ = std::io::stdout().flush(); std::process::exit(__code) }}",
                        code
                    ))
                }
                "stderr.write" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qstderr_write(&({}))", a))
                }
                _ => Err(format!("sys.{}() is not supported", symbol)),
            },
            "os.path" => match symbol {
                "join" => {
                    let mut parts = Vec::new();
                    for a in args {
                        let c = self.gen_expr(a)?;
                        parts.push(format!("({}).as_str()", c));
                    }
                    Ok(format!("__qpath_join(&[{}])", parts.join(", ")))
                }
                "exists" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qpath_exists(&({}))", a))
                }
                "basename" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qpath_basename(&({}))", a))
                }
                "dirname" | "abspath" => {
                    let a = self.gen_expr(&args[0])?;
                    let f = if symbol == "dirname" { "__qpath_dirname" } else { "__qpath_abspath" };
                    Ok(format!("{}(&({}))", f, a))
                }
                "isfile" | "isdir" => {
                    let a = self.gen_expr(&args[0])?;
                    let f = if symbol == "isfile" { "__qpath_isfile" } else { "__qpath_isdir" };
                    Ok(format!("{}(&({}))", f, a))
                }
                "splitext" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qpath_splitext(&({}))", a))
                }
                _ => Err(format!("os.path.{}() is not supported", symbol)),
            },
            "itertools" => match symbol {
                "chain" => {
                    let t = self.expr_ty(&args[0])?;
                    let elem = elem_type_of_iter(&t)
                        .ok_or_else(|| "itertools.chain() needs iterables".to_string())?;
                    let mut out = format!(
                        "{{ let mut __c: Vec<{}> = Vec::new();",
                        elem.rust()
                    );
                    for a in args {
                        let at = self.expr_ty(a)?;
                        let v = self.to_vec_expr(a, &at)?;
                        out.push_str(&format!(" __c.extend({});", v));
                    }
                    out.push_str(" __c }");
                    Ok(out)
                }
                "product" => {
                    let ta = self.expr_ty(&args[0])?;
                    let tb = self.expr_ty(&args[1])?;
                    let ea = elem_type_of_iter(&ta)
                        .ok_or_else(|| "itertools.product() needs iterables".to_string())?;
                    let eb = elem_type_of_iter(&tb)
                        .ok_or_else(|| "itertools.product() needs iterables".to_string())?;
                    let va = self.to_vec_expr(&args[0], &ta)?;
                    let vb = self.to_vec_expr(&args[1], &tb)?;
                    Ok(format!(
                        "{{ let __a: Vec<{}> = {}; let __b: Vec<{}> = {}; let mut __p: Vec<({}, {})> = Vec::new(); for __x in __a.iter() {{ for __y in __b.iter() {{ __p.push((__x.clone(), __y.clone())); }} }} __p }}",
                        ea.rust(), va, eb.rust(), vb, ea.rust(), eb.rust()
                    ))
                }
                "combinations" => {
                    let ta = self.expr_ty(&args[0])?;
                    let ea = elem_type_of_iter(&ta)
                        .ok_or_else(|| "itertools.combinations() needs an iterable".to_string())?;
                    let r = match &args[1] {
                        Expr::Int(n) => *n as usize,
                        _ => {
                            return Err(
                                "itertools.combinations() needs a literal int r".to_string()
                            )
                        }
                    };
                    let va = self.to_vec_expr(&args[0], &ta)?;
                    if r == 2 {
                        Ok(format!(
                            "{{ let __cv: Vec<{}> = {}; __qcombinations(&__cv, 2).into_iter().map(|__c| (__c[0].clone(), __c[1].clone())).collect::<Vec<({}, {})>>() }}",
                            ea.rust(), va, ea.rust(), ea.rust()
                        ))
                    } else {
                        Ok(format!(
                            "{{ let __cv: Vec<{}> = {}; __qcombinations(&__cv, 3).into_iter().map(|__c| (__c[0].clone(), __c[1].clone(), __c[2].clone())).collect::<Vec<({}, {}, {})>>() }}",
                            ea.rust(), va, ea.rust(), ea.rust(), ea.rust()
                        ))
                    }
                }
                "accumulate" => {
                    let ta = self.expr_ty(&args[0])?;
                    let ea = elem_type_of_iter(&ta)
                        .ok_or_else(|| "itertools.accumulate() needs an iterable".to_string())?;
                    let va = self.to_vec_expr(&args[0], &ta)?;
                    Ok(format!(
                        "{{ let __av: Vec<{}> = {}; __qaccumulate(&__av) }}",
                        ea.rust(),
                        va
                    ))
                }
                "repeat" => {
                    let t = self.expr_ty(&args[0])?;
                    let a = self.gen_expr(&args[0])?;
                    let n = self.gen_expr(&args[1])?;
                    let a = self.copy_val(&t, a);
                    Ok(format!("{{ let __rv = {}; let __rn = ({}) as usize; vec![__rv; __rn] }}", a, n))
                }
                "islice" => {
                    let ta = self.expr_ty(&args[0])?;
                    let ea = elem_type_of_iter(&ta)
                        .ok_or_else(|| "itertools.islice() needs an iterable".to_string())?;
                    let va = self.to_vec_expr(&args[0], &ta)?;
                    let (st, sp) = if args.len() == 2 {
                        ("0i64".to_string(), self.gen_expr(&args[1])?)
                    } else {
                        (self.gen_expr(&args[1])?, self.gen_expr(&args[2])?)
                    };
                    Ok(format!(
                        "{{ let __iv: Vec<{}> = {}; __qislice(__iv, {}, {}) }}",
                        ea.rust(), va, st, sp
                    ))
                }
                "groupby" => {
                    let ta = self.expr_ty(&args[0])?;
                    let ea = elem_type_of_iter(&ta)
                        .ok_or_else(|| "itertools.groupby() needs an iterable".to_string())?;
                    let va = self.to_vec_expr(&args[0], &ta)?;
                    Ok(format!(
                        "{{ let __gv: Vec<{e}> = {v}; let mut __g: Vec<({e}, Vec<{e}>)> = Vec::new(); for __x in __gv {{ let mut __same = false; if let Some(__last) = __g.last_mut() {{ if __last.0 == __x {{ __last.1.push(__x.clone()); __same = true; }} }} if !__same {{ __g.push((__x.clone(), vec![__x])); }} }} __g }}",
                        e = ea.rust(), v = va
                    ))
                }
                _ => Err(format!("itertools.{}() is not supported", symbol)),
            },
            "pathlib" => match symbol {
                "Path" => {
                    let t = self.expr_ty(&args[0])?;
                    let c = self.gen_expr(&args[0])?;
                    if t == Ty::Path {
                        Ok(format!("({}).clone()", c))
                    } else {
                        Ok(format!("QPath::new(&({}))", c))
                    }
                }
                _ => Err(format!("pathlib.{} is not supported", symbol)),
            },
            "csv" => match symbol {
                "reader" => {
                    let var = match &args[0] {
                        Expr::Name(n) => n.clone(),
                        _ => return Err("csv.reader() needs a file variable".to_string()),
                    };
                    Ok(format!("__qcsv_read(&mut {})", var))
                }
                "DictReader" => {
                    let var = match &args[0] {
                        Expr::Name(n) => n.clone(),
                        _ => return Err("csv.DictReader() needs a file variable".to_string()),
                    };
                    Ok(format!("__qcsv_dict_read(&mut {})", var))
                }
                "writer" => {
                    let c = self.gen_expr(&args[0])?;
                    Ok(format!("__qcsv_writer(&({}))", c))
                }
                "DictWriter" => {
                    let var = match &args[0] {
                        Expr::Name(n) => n.clone(),
                        _ => return Err("csv.DictWriter() needs a file variable".to_string()),
                    };
                    let fa = if args.len() == 2 {
                        &args[1]
                    } else if let Some((_, v)) = kwargs.iter().find(|(k, _)| k == "fieldnames") {
                        v
                    } else {
                        return Err("csv.DictWriter() needs fieldnames".to_string());
                    };
                    let ft = self.expr_ty(fa)?;
                    let fv = self.to_vec_expr(fa, &ft)?;
                    Ok(format!("__qcsv_dict_writer(&{}, &({}))", var, fv))
                }
                _ => Err(format!("csv.{} is not supported", symbol)),
            },
            "functools" => match symbol {
                "reduce" => {
                    let it = self.expr_ty(&args[1])?;
                    let elem = elem_type_of_iter(&it)
                        .ok_or_else(|| "functools.reduce() needs an iterable".to_string())?;
                    let vec_code = self.to_vec_expr(&args[1], &it)?;
                    let acc = self.fresh("__acc");
                    let xv = self.fresh("__x");
                    let vv = self.fresh("__v");
                    let step = match &args[0] {
                        Expr::Lambda { params, body } => {
                            let p0 = params[0].clone();
                            let p1 = params[1].clone();
                            let old0 = self.env.get(&p0).cloned();
                            let old1 = self.env.get(&p1).cloned();
                            self.env.insert(p0.clone(), elem.clone());
                            self.env.insert(p1.clone(), elem.clone());
                            let bcode = self.gen_expr(body)?;
                            match old0 {
                                Some(t) => {
                                    self.env.insert(p0.clone(), t);
                                }
                                None => {
                                    self.env.remove(&p0);
                                }
                            }
                            match old1 {
                                Some(t) => {
                                    self.env.insert(p1.clone(), t);
                                }
                                None => {
                                    self.env.remove(&p1);
                                }
                            }
                            format!(
                                "{{ let {} = {}.clone(); let {} = {}.clone(); {} }}",
                                p0, acc, p1, xv, bcode
                            )
                        }
                        Expr::Name(fname) => {
                            let sig = self
                                .funcs
                                .get(fname)
                                .cloned()
                                .ok_or_else(|| format!("unknown function '{}'", fname))?;
                            if sig.params.len() != 2 {
                                return Err(format!(
                                    "reduce() needs a two-argument function, '{}' takes {}",
                                    fname,
                                    sig.params.len()
                                ));
                            }
                            format!("{}({}.clone(), {}.clone())", fname, acc, xv)
                        }
                        _ => {
                            return Err(
                                "reduce() needs a lambda or a top-level function".to_string()
                            )
                        }
                    };
                    if args.len() == 3 {
                        let init = self.gen_expr(&args[2])?;
                        let init = self.copy_val(&elem, init);
                        Ok(format!(
                            "{{ let {}: Vec<{}> = {}; let mut {}: {} = {}; for {} in {}.iter().cloned() {{ {} = {}; }} {} }}",
                            vv,
                            elem.rust(),
                            vec_code,
                            acc,
                            elem.rust(),
                            init,
                            xv,
                            vv,
                            acc,
                            step,
                            acc
                        ))
                    } else {
                        Ok(format!(
                            "{{ let {}: Vec<{}> = {}; if {}.is_empty() {{ __qraise(\"TypeError\", \"reduce() of empty sequence with no initial value\".to_string()); }} let mut {}: {} = {}[0].clone(); for {} in {}.iter().skip(1).cloned() {{ {} = {}; }} {} }}",
                            vv,
                            elem.rust(),
                            vec_code,
                            vv,
                            acc,
                            elem.rust(),
                            vv,
                            xv,
                            vv,
                            acc,
                            step,
                            acc
                        ))
                    }
                }
                _ => Err(format!("functools.{} is not supported", symbol)),
            },
            "time" => match symbol {
                "sleep" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!(
                        "std::thread::sleep(std::time::Duration::from_secs_f64(({}) as f64))",
                        a
                    ))
                }
                "time" | "monotonic" | "perf_counter" => Ok("__qtime_now()".to_string()),
                _ => Err(format!("time.{} is not supported", symbol)),
            },
            "statistics" => {
                let t = self.expr_ty(&args[0])?;
                let elem = elem_type_of_iter(&t)
                    .ok_or_else(|| "statistics needs a list of numbers".to_string())?;
                let a = self.gen_expr(&args[0])?;
                let to_f = if elem == Ty::Int {
                    format!(
                        "({}).iter().map(|__z| *__z as f64).collect::<Vec<f64>>()",
                        a
                    )
                } else {
                    format!("({}).iter().cloned().collect::<Vec<f64>>()", a)
                };
                match symbol {
                    "mean" => Ok(format!(
                        "{{ let __sd: Vec<f64> = {}; __qstat_mean(&__sd) }}",
                        to_f
                    )),
                    "median" => Ok(format!(
                        "{{ let mut __sd: Vec<f64> = {}; __qstat_median(&mut __sd) }}",
                        to_f
                    )),
                    "stdev" => Ok(format!(
                        "{{ let __sd: Vec<f64> = {}; __qstat_stdev(&__sd) }}",
                        to_f
                    )),
                    _ => Err(format!("statistics.{} is not supported", symbol)),
                }
            }
            "argparse" => match symbol {
                "ArgumentParser" => Ok("QArgParser::new()".to_string()),
                _ => Err(format!("argparse.{} is not supported", symbol)),
            },
            "hashlib" => match symbol {
                "sha256" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qhash_sha256(&({}))", a))
                }
                "md5" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qhash_md5(&({}))", a))
                }
                _ => Err(format!("hashlib.{} is not supported", symbol)),
            },
            "base64" => match symbol {
                "b64encode" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qb64encode(&({}))", a))
                }
                "b64decode" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qb64decode(&({}))", a))
                }
                _ => Err(format!("base64.{} is not supported", symbol)),
            },
            "os" => match symbol {
                "getcwd" => Ok("__qgetcwd()".to_string()),
                "listdir" => {
                    let t = if args.is_empty() {
                        Ty::Str
                    } else {
                        self.expr_ty(&args[0])?
                    };
                    let c = if args.is_empty() {
                        "\".\"".to_string()
                    } else {
                        let raw = self.gen_expr(&args[0])?;
                        if t == Ty::Path {
                            format!("({}).__str()", raw)
                        } else {
                            raw
                        }
                    };
                    Ok(format!("__qlistdir(&({}))", c))
                }
                "makedirs" => {
                    let t = self.expr_ty(&args[0])?;
                    let raw = self.gen_expr(&args[0])?;
                    let c = if t == Ty::Path {
                        format!("({}).__str()", raw)
                    } else {
                        raw
                    };
                    let exist_ok = match kwargs.iter().find(|(k, _)| k == "exist_ok") {
                        Some((_, v)) => self.gen_expr(v)?,
                        None => "false".to_string(),
                    };
                    Ok(format!("__qmakedirs(&({}), {})", c, exist_ok))
                }
                "remove" => {
                    let t = self.expr_ty(&args[0])?;
                    let raw = self.gen_expr(&args[0])?;
                    let c = if t == Ty::Path {
                        format!("({}).__str()", raw)
                    } else {
                        raw
                    };
                    Ok(format!("__qremove(&({}))", c))
                }
                "environ.get" => {
                    let k = self.gen_expr(&args[0])?;
                    let d = if args.len() >= 2 {
                        self.gen_expr(&args[1])?
                    } else {
                        "String::new()".to_string()
                    };
                    Ok(format!("__qenviron_get(&({}), &({}))", k, d))
                }
                _ => Err(format!("os.{} is not supported", symbol)),
            },
            _ => Err(format!("unsupported module '{}'", module)),
        }
    }
}

fn escape_str_lit(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

fn escape_fmt(s: &str) -> String {
    s.replace('{', "{{").replace('}', "}}")
}

const HELPERS: &str = r##"
fn __qf(x: f64) -> String {
    if x.is_nan() { return "nan".to_string(); }
    if x.is_infinite() { return if x > 0.0 { "inf".to_string() } else { "-inf".to_string() }; }
    let s = format!("{}", x);
    if s.contains('.') || s.contains('e') || s.contains('E') { s } else { format!("{}.0", s) }
}

fn __qb(b: bool) -> &'static str { if b { "True" } else { "False" } }

#[derive(Clone)]
struct QError { kind: String, msg: String }
fn __qraise(kind: &str, msg: String) -> ! {
    std::panic::panic_any(QError { kind: kind.to_string(), msg })
}
fn __qerror_of(p: &Box<dyn std::any::Any + Send>) -> QError {
    if let Some(e) = p.downcast_ref::<QError>() { return e.clone(); }
    if let Some(s) = p.downcast_ref::<String>() {
        return QError { kind: "Exception".to_string(), msg: s.clone() };
    }
    if let Some(s) = p.downcast_ref::<&str>() {
        return QError { kind: "Exception".to_string(), msg: s.to_string() };
    }
    QError { kind: "Exception".to_string(), msg: "unknown error".to_string() }
}
fn __qmatch(err: &QError, kind: &str) -> bool { kind == "Exception" || err.kind == kind }

fn __qidx(len: usize, i: i64) -> usize {
    let r = if i < 0 { len as i64 + i } else { i };
    if r < 0 || r as usize >= len {
        std::panic::panic_any(QError { kind: "IndexError".to_string(), msg: "index out of range".to_string() });
    }
    r as usize
}

fn __qinsert_idx(len: usize, i: i64) -> usize {
    if i < 0 {
        let r = len as i64 + i;
        if r < 0 { 0 } else { r as usize }
    } else if i as usize > len {
        len
    } else {
        i as usize
    }
}

fn __qadd(a: i64, b: i64) -> i64 {
    match a.checked_add(b) {
        Some(v) => v,
        None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()),
    }
}

fn __qsub(a: i64, b: i64) -> i64 {
    match a.checked_sub(b) {
        Some(v) => v,
        None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()),
    }
}

fn __qmul(a: i64, b: i64) -> i64 {
    match a.checked_mul(b) {
        Some(v) => v,
        None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()),
    }
}

fn __qneg(a: i64) -> i64 {
    match a.checked_neg() {
        Some(v) => v,
        None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()),
    }
}

fn __qabs(a: i64) -> i64 {
    match a.checked_abs() {
        Some(v) => v,
        None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()),
    }
}

fn __qdiv(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        __qraise("ZeroDivisionError", "float division by zero".to_string());
    }
    a / b
}

fn __qfloordiv(a: i64, b: i64) -> i64 {
    if b == 0 {
        __qraise("ZeroDivisionError", "integer division or modulo by zero".to_string());
    }
    let q = match a.checked_div(b) {
        Some(v) => v,
        None => __qraise("OverflowError", "integer division overflow".to_string()),
    };
    let r = a.checked_rem(b).unwrap_or(0);
    if r != 0 && ((r < 0) != (b < 0)) {
        match q.checked_sub(1) {
            Some(v) => v,
            None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()),
        }
    } else {
        q
    }
}

fn __qmod(a: i64, b: i64) -> i64 {
    if b == 0 {
        __qraise("ZeroDivisionError", "integer division or modulo by zero".to_string());
    }
    let r = a.checked_rem(b).unwrap_or(0);
    if r != 0 && ((r < 0) != (b < 0)) {
        match r.checked_add(b) {
            Some(v) => v,
            None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()),
        }
    } else {
        r
    }
}

fn __qmodf(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        __qraise("ZeroDivisionError", "float modulo".to_string());
    }
    let r = a % b;
    if r != 0.0 && ((r < 0.0) != (b < 0.0)) { r + b } else { r }
}

fn __qpow(a: i64, b: i64) -> i64 {
    if b < 0 {
        __qraise("ValueError", "negative exponent for integer power".to_string());
    }
    if b > u32::MAX as i64 {
        __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string());
    }
    match a.checked_pow(b as u32) {
        Some(v) => v,
        None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()),
    }
}

fn __qslice(len: usize, start: Option<i64>, stop: Option<i64>, step: Option<i64>) -> Vec<usize> {
    let step = step.unwrap_or(1);
    if step == 0 { panic!("slice step cannot be zero"); }
    let len_i = len as i64;
    let mut out: Vec<usize> = Vec::new();
    if step > 0 {
        let mut st = start.unwrap_or(0);
        if st < 0 { st += len_i; }
        if st < 0 { st = 0; }
        let mut sp = stop.unwrap_or(len_i);
        if sp < 0 { sp += len_i; }
        if sp > len_i { sp = len_i; }
        if sp < 0 { sp = 0; }
        let mut i = st;
        while i < sp {
            if i >= 0 && i < len_i { out.push(i as usize); }
            i += step;
        }
    } else {
        let mut st = start.unwrap_or(len_i - 1);
        if st < 0 { st += len_i; }
        if st >= len_i { st = len_i - 1; }
        let mut sp = match stop {
            Some(x) => {
                let mut v = x;
                if v < 0 { v += len_i; }
                v
            }
            None => -len_i - 1,
        };
        if sp >= len_i { sp = len_i - 1; }
        let mut i = st;
        while i > sp {
            if i >= 0 && i < len_i { out.push(i as usize); }
            i += step;
        }
    }
    out
}

fn __qround_even(x: f64, n: i64) -> f64 {
    let scale = 10f64.powi(n as i32);
    let v = x * scale;
    let f = v.floor();
    let frac = v - f;
    let r = if (frac - 0.5).abs() < 1e-9 {
        if (f as i64) % 2 == 0 { f } else { f + 1.0 }
    } else {
        v.round()
    };
    r / scale
}
fn __qchr(n: i64) -> String {
    let c = char::from_u32(n as u32).unwrap_or_else(|| panic!("chr() arg not in range"));
    c.to_string()
}
fn __qord(s: &str) -> i64 {
    let mut it = s.chars();
    let c = it.next().unwrap_or_else(|| panic!("ord() expected a character"));
    if it.next().is_some() { panic!("ord() expected a character, but string of length > 1 found"); }
    c as i64
}
fn __qstr_repeat(s: &str, n: i64) -> String {
    if n <= 0 { String::new() } else { s.repeat(n as usize) }
}

fn __qlist_repeat<T: Clone>(v: &[T], n: i64) -> Vec<T> {
    if n <= 0 { return Vec::new(); }
    let mut out = Vec::new();
    for _ in 0..n {
        out.extend(v.iter().cloned());
    }
    out
}

fn __qrepr_str(s: &str) -> String {
    let mut out = String::from("'");
    for c in s.chars() {
        match c {
            '\'' => out.push_str("\\'"),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out.push('\'');
    out
}

trait QRepr { fn qrepr(&self) -> String; }
impl QRepr for i64 { fn qrepr(&self) -> String { format!("{}", self) } }
impl QRepr for f64 { fn qrepr(&self) -> String { __qf(*self) } }
impl QRepr for bool { fn qrepr(&self) -> String { __qb(*self).to_string() } }
impl QRepr for String { fn qrepr(&self) -> String { __qrepr_str(self) } }
impl QRepr for () { fn qrepr(&self) -> String { "()".to_string() } }
impl<T: QRepr> QRepr for Vec<T> {
    fn qrepr(&self) -> String {
        let parts: Vec<String> = self.iter().map(|x| x.qrepr()).collect();
        format!("[{}]", parts.join(", "))
    }
}
impl<T: QRepr> QRepr for VecDeque<T> {
    fn qrepr(&self) -> String {
        let parts: Vec<String> = self.iter().map(|x| x.qrepr()).collect();
        format!("deque([{}])", parts.join(", "))
    }
}
impl<T: QRepr + Ord> QRepr for BTreeSet<T> {
    fn qrepr(&self) -> String {
        if self.is_empty() { return "set()".to_string(); }
        let parts: Vec<String> = self.iter().map(|x| x.qrepr()).collect();
        format!("{{{}}}", parts.join(", "))
    }
}
impl<A: QRepr> QRepr for (A,) {
    fn qrepr(&self) -> String { format!("({},)", self.0.qrepr()) }
}
impl<A: QRepr, B: QRepr> QRepr for (A, B) {
    fn qrepr(&self) -> String { format!("({}, {})", self.0.qrepr(), self.1.qrepr()) }
}
impl<A: QRepr, B: QRepr, C: QRepr> QRepr for (A, B, C) {
    fn qrepr(&self) -> String { format!("({}, {}, {})", self.0.qrepr(), self.1.qrepr(), self.2.qrepr()) }
}
impl<A: QRepr, B: QRepr, C: QRepr, D: QRepr> QRepr for (A, B, C, D) {
    fn qrepr(&self) -> String { format!("({}, {}, {}, {})", self.0.qrepr(), self.1.qrepr(), self.2.qrepr(), self.3.qrepr()) }
}
fn __qrepr<T: QRepr + ?Sized>(v: &T) -> String { v.qrepr() }
impl<K: QRepr + Ord + std::hash::Hash + Eq, V: QRepr> QRepr for HashMap<K, V> {
    fn qrepr(&self) -> String {
        let mut ks: Vec<&K> = self.keys().collect();
        ks.sort();
        let parts: Vec<String> = ks.iter().map(|k| format!("{}: {}", k.qrepr(), self.get(*k).unwrap().qrepr())).collect();
        format!("{{{}}}", parts.join(", "))
    }
}


trait QTruth { fn qtruthy(&self) -> bool; }
impl QTruth for bool { fn qtruthy(&self) -> bool { *self } }
impl QTruth for i64 { fn qtruthy(&self) -> bool { *self != 0 } }
impl QTruth for f64 { fn qtruthy(&self) -> bool { *self != 0.0 } }
impl QTruth for String { fn qtruthy(&self) -> bool { !self.is_empty() } }
impl<T> QTruth for Vec<T> { fn qtruthy(&self) -> bool { !self.is_empty() } }
impl<T> QTruth for VecDeque<T> { fn qtruthy(&self) -> bool { !self.is_empty() } }
impl<K, V> QTruth for HashMap<K, V> { fn qtruthy(&self) -> bool { !self.is_empty() } }
impl<T: Ord> QTruth for BTreeSet<T> { fn qtruthy(&self) -> bool { !self.is_empty() } }
fn __qtruthy<T: QTruth + ?Sized>(v: &T) -> bool { v.qtruthy() }

trait QIsNone { fn qis_none(&self) -> bool; }
impl QIsNone for i64 { fn qis_none(&self) -> bool { false } }
impl QIsNone for f64 { fn qis_none(&self) -> bool { false } }
impl QIsNone for bool { fn qis_none(&self) -> bool { false } }
impl QIsNone for String { fn qis_none(&self) -> bool { false } }
impl<T> QIsNone for Vec<T> { fn qis_none(&self) -> bool { false } }
impl<T> QIsNone for VecDeque<T> { fn qis_none(&self) -> bool { false } }
impl<K, V> QIsNone for HashMap<K, V> { fn qis_none(&self) -> bool { false } }
impl<T: Ord> QIsNone for BTreeSet<T> { fn qis_none(&self) -> bool { false } }
impl<T> QIsNone for Rc<RefCell<T>> { fn qis_none(&self) -> bool { false } }
impl QIsNone for QDate { fn qis_none(&self) -> bool { false } }
impl QIsNone for QDateTime { fn qis_none(&self) -> bool { false } }
impl QIsNone for QTimeDelta { fn qis_none(&self) -> bool { false } }
fn __qis_none<T: QIsNone + ?Sized>(v: &T) -> bool { v.qis_none() }

// ---------------- JSON ----------------
#[derive(Clone, Debug, PartialEq)]
enum QJson { Null, Bool(bool), Int(i64), Float(f64), Str(String), List(Vec<QJson>), Dict(Vec<(String, QJson)>) }

trait QToJson { fn qtojson(&self) -> QJson; }
impl QToJson for i64 { fn qtojson(&self) -> QJson { QJson::Int(*self) } }
impl QToJson for f64 { fn qtojson(&self) -> QJson { QJson::Float(*self) } }
impl QToJson for bool { fn qtojson(&self) -> QJson { QJson::Bool(*self) } }
impl QToJson for String { fn qtojson(&self) -> QJson { QJson::Str(self.clone()) } }
impl QToJson for QJson { fn qtojson(&self) -> QJson { self.clone() } }
impl<T: QToJson> QToJson for Vec<T> {
    fn qtojson(&self) -> QJson { QJson::List(self.iter().map(|x| x.qtojson()).collect()) }
}
impl<T: QToJson + Ord> QToJson for BTreeSet<T> {
    fn qtojson(&self) -> QJson { QJson::List(self.iter().map(|x| x.qtojson()).collect()) }
}
impl<T: QToJson> QToJson for HashMap<String, T> {
    fn qtojson(&self) -> QJson {
        let mut keys: Vec<String> = self.keys().cloned().collect();
        keys.sort();
        let pairs: Vec<(String, QJson)> = keys.into_iter().map(|k| {
            let v = self.get(&k).unwrap().qtojson();
            (k, v)
        }).collect();
        QJson::Dict(pairs)
    }
}
impl<T: QToJson> QToJson for HashMap<i64, T> {
    fn qtojson(&self) -> QJson {
        let mut keys: Vec<i64> = self.keys().cloned().collect();
        keys.sort();
        let pairs: Vec<(String, QJson)> = keys.into_iter().map(|k| {
            let v = self.get(&k).unwrap().qtojson();
            (format!("{}", k), v)
        }).collect();
        QJson::Dict(pairs)
    }
}
impl<A: QToJson, B: QToJson> QToJson for (A, B) {
    fn qtojson(&self) -> QJson { QJson::List(vec![self.0.qtojson(), self.1.qtojson()]) }
}

fn __qjson_escape(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if (c as u32) < 0x7f => out.push(c),
            c => {
                let cp = c as u32;
                if cp <= 0xffff {
                    out.push_str(&format!("\\u{:04x}", cp));
                } else {
                    let v = cp - 0x10000;
                    let hi = 0xd800 + (v >> 10);
                    let lo = 0xdc00 + (v & 0x3ff);
                    out.push_str(&format!("\\u{:04x}\\u{:04x}", hi, lo));
                }
            }
        }
    }
    out.push('"');
    out
}

fn __qjson_ser(v: &QJson) -> String {
    match v {
        QJson::Null => "null".to_string(),
        QJson::Bool(b) => if *b { "true".to_string() } else { "false".to_string() },
        QJson::Int(i) => format!("{}", i),
        QJson::Float(f) => __qf(*f),
        QJson::Str(s) => __qjson_escape(s),
        QJson::List(items) => {
            let parts: Vec<String> = items.iter().map(__qjson_ser).collect();
            format!("[{}]", parts.join(", "))
        }
        QJson::Dict(pairs) => {
            let parts: Vec<String> = pairs.iter().map(|(k, v)| format!("{}: {}", __qjson_escape(k), __qjson_ser(v))).collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

fn __qjson_dumps<T: QToJson>(v: &T) -> String { __qjson_ser(&v.qtojson()) }
fn __qjson_ser_indent(v: &QJson, level: usize, ind: usize) -> String {
    let pad = " ".repeat(level * ind);
    let pad2 = " ".repeat((level + 1) * ind);
    match v {
        QJson::List(items) => {
            if items.is_empty() { return "[]".to_string(); }
            let parts: Vec<String> = items.iter().map(|x| format!("{}{}", pad2, __qjson_ser_indent(x, level + 1, ind))).collect();
            format!("[\n{}\n{}]", parts.join(",\n"), pad)
        }
        QJson::Dict(pairs) => {
            if pairs.is_empty() { return "{}".to_string(); }
            let parts: Vec<String> = pairs.iter().map(|(k, val)| format!("{}{}: {}", pad2, __qjson_escape(k), __qjson_ser_indent(val, level + 1, ind))).collect();
            format!("{{\n{}\n{}}}", parts.join(",\n"), pad)
        }
        other => __qjson_ser(other),
    }
}
fn __qjson_dumps_indent<T: QToJson>(v: &T, ind: usize) -> String {
    __qjson_ser_indent(&v.qtojson(), 0, ind)
}


struct QJsonParser { chars: Vec<char>, pos: usize }
impl QJsonParser {
    fn new(s: &str) ->Self { QJsonParser { chars: s.chars().collect(), pos: 0 } }
    fn skip_ws(&mut self) {
        while self.pos < self.chars.len() && self.chars[self.pos].is_whitespace() { self.pos += 1; }
    }
    fn peek(&self) -> Option<char> { self.chars.get(self.pos).cloned() }
    fn parse_value(&mut self) -> QJson {
        self.skip_ws();
        match self.peek() {
            Some('{') => self.parse_object(),
            Some('[') => self.parse_array(),
            Some('"') => QJson::Str(self.parse_string()),
            Some('t') => { self.expect_word("true"); QJson::Bool(true) }
            Some('f') => { self.expect_word("false"); QJson::Bool(false) }
            Some('n') => { self.expect_word("null"); QJson::Null }
            Some(c) if c == '-' || c.is_ascii_digit() => self.parse_number(),
            _ => panic!("json: invalid input"),
        }
    }
    fn expect_word(&mut self, w: &str) {
        for ch in w.chars() {
            if self.peek() != Some(ch) { panic!("json: invalid literal"); }
            self.pos += 1;
        }
    }
    fn parse_array(&mut self) -> QJson {
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(']') { self.pos += 1; return QJson::List(items); }
        loop {
            items.push(self.parse_value());
            self.skip_ws();
            match self.peek() {
                Some(',') => { self.pos += 1; }
                Some(']') => { self.pos += 1; break; }
                _ => panic!("json: invalid array"),
            }
        }
        QJson::List(items)
    }
    fn parse_object(&mut self) -> QJson {
        self.pos += 1;
        let mut pairs = Vec::new();
        self.skip_ws();
        if self.peek() == Some('}') { self.pos += 1; return QJson::Dict(pairs); }
        loop {
            self.skip_ws();
            if self.peek() != Some('"') { panic!("json: object key must be a string"); }
            let key = self.parse_string();
            self.skip_ws();
            if self.peek() != Some(':') { panic!("json: expected ':'"); }
            self.pos += 1;
            let val = self.parse_value();
            pairs.push((key, val));
            self.skip_ws();
            match self.peek() {
                Some(',') => { self.pos += 1; }
                Some('}') => { self.pos += 1; break; }
                _ => panic!("json: invalid object"),
            }
        }
        QJson::Dict(pairs)
    }
    fn parse_string(&mut self) -> String {
        self.pos += 1;
        let mut out = String::new();
        loop {
            let ch = match self.peek() { Some(c) => c, None => panic!("json: unterminated string") };
            self.pos += 1;
            if ch == '"' { break; }
            if ch == '\\' {
                let e = match self.peek() { Some(c) => c, None => panic!("json: bad escape") };
                self.pos += 1;
                match e {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\u{08}'),
                    'f' => out.push('\u{0c}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let hi = self.read_hex4();
                        if (0xD800..=0xDBFF).contains(&hi) {
                            if self.peek() == Some('\\') {
                                self.pos += 1;
                                if self.peek() == Some('u') { self.pos += 1; }
                                let lo = self.read_hex4();
                                let cp = 0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00);
                                out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                            } else {
                                out.push('\u{fffd}');
                            }
                        } else {
                            out.push(char::from_u32(hi).unwrap_or('\u{fffd}'));
                        }
                    }
                    _ => panic!("json: bad escape"),
                }
            } else {
                out.push(ch);
            }
        }
        out
    }
    fn read_hex4(&mut self) -> u32 {
        let mut v: u32 = 0;
        for _ in 0..4 {
            let c = match self.peek() { Some(c) => c, None => panic!("json: bad unicode escape") };
            self.pos += 1;
            let d = c.to_digit(16).unwrap_or_else(|| panic!("json: bad unicode escape"));
            v = v * 16 + d;
        }
        v
    }
    fn parse_number(&mut self) -> QJson {
        let start = self.pos;
        if self.peek() == Some('-') { self.pos += 1; }
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() { self.pos += 1; } else { break; }
        }
        let mut is_float = false;
        if self.peek() == Some('.') {
            is_float = true;
            self.pos += 1;
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() { self.pos += 1; } else { break; }
            }
        }
        if matches!(self.peek(), Some('e') | Some('E')) {
            is_float = true;
            self.pos += 1;
            if matches!(self.peek(), Some('+') | Some('-')) { self.pos += 1; }
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() { self.pos += 1; } else { break; }
            }
        }
        let text: String = self.chars[start..self.pos].iter().collect();
        if is_float {
            QJson::Float(text.parse::<f64>().unwrap_or_else(|_| panic!("json: bad number")))
        } else {
            QJson::Int(text.parse::<i64>().unwrap_or_else(|_| panic!("json: bad number")))
        }
    }
}

fn __qjson_parse(s: &str) -> QJson {
    let mut p = QJsonParser::new(s);
    let v = p.parse_value();
    p.skip_ws();
    if p.pos < p.chars.len() { panic!("json: trailing data"); }
    v
}

impl QJson {
    fn __get(&self, key: &str) -> QJson {
        match self {
            QJson::Dict(pairs) => {
                for (k, v) in pairs { if k == key { return v.clone(); } }
                QJson::Null
            }
            QJson::Null => QJson::Null,
            _ => panic!("json: not an object"),
        }
    }
    fn __geti(&self, i: i64) -> QJson {
        match self {
            QJson::List(items) => items[__qidx(items.len(), i)].clone(),
            _ => panic!("json: not a list"),
        }
    }
    fn __set(&mut self, key: &str, val: QJson) {
        match self {
            QJson::Dict(pairs) => {
                for (k, v) in pairs.iter_mut() {
                    if k == key { *v = val; return; }
                }
                pairs.push((key.to_string(), val));
            }
            _ => panic!("json: not an object"),
        }
    }
    fn __contains(&self, key: &str) -> bool {
        match self {
            QJson::Dict(pairs) => pairs.iter().any(|(k, _)| k == key),
            _ => false,
        }
    }
    fn __keys(&self) -> Vec<String> {
        match self {
            QJson::Dict(pairs) => pairs.iter().map(|(k, _)| k.clone()).collect(),
            _ => panic!("json: not an object"),
        }
    }
    fn __truthy(&self) -> bool {
        match self {
            QJson::Null => false,
            QJson::Bool(b) => *b,
            QJson::Int(i) => *i != 0,
            QJson::Float(f) => *f != 0.0,
            QJson::Str(s) => !s.is_empty(),
            QJson::List(v) => !v.is_empty(),
            QJson::Dict(p) => !p.is_empty(),
        }
    }
    fn __as_i64(&self) -> i64 {
        match self {
            QJson::Int(i) => *i,
            QJson::Float(f) => *f as i64,
            QJson::Bool(b) => if *b { 1 } else { 0 },
            QJson::Str(s) => s.trim().parse::<i64>().unwrap_or_else(|_| panic!("invalid literal for int()")),
            QJson::Null => 0,
            _ => panic!("json: not a number"),
        }
    }
    fn __as_f64(&self) -> f64 {
        match self {
            QJson::Int(i) => *i as f64,
            QJson::Float(f) => *f,
            QJson::Bool(b) => if *b { 1.0 } else { 0.0 },
            QJson::Str(s) => s.trim().parse::<f64>().unwrap_or_else(|_| panic!("could not convert string to float")),
            QJson::Null => 0.0,
            _ => panic!("json: not a number"),
        }
    }
    fn __as_str(&self) -> String {
        match self {
            QJson::Str(s) => s.clone(),
            QJson::Int(i) => format!("{}", i),
            QJson::Float(f) => __qf(*f),
            QJson::Bool(b) => __qb(*b).to_string(),
            QJson::Null => "None".to_string(),
            _ => panic!("json: not a string"),
        }
    }
    fn __repr(&self) -> String {
        match self {
            QJson::Null => "None".to_string(),
            QJson::Bool(b) => __qb(*b).to_string(),
            QJson::Int(i) => format!("{}", i),
            QJson::Float(f) => __qf(*f),
            QJson::Str(s) => __qrepr_str(s),
            QJson::List(items) => {
                let parts: Vec<String> = items.iter().map(|x| x.__repr()).collect();
                format!("[{}]", parts.join(", "))
            }
            QJson::Dict(pairs) => {
                let parts: Vec<String> = pairs.iter().map(|(k, v)| format!("{}: {}", __qrepr_str(k), v.__repr())).collect();
                format!("{{{}}}", parts.join(", "))
            }
        }
    }
    fn __py(&self) -> String {
        match self {
            QJson::Str(s) => s.clone(),
            _ => self.__repr(),
        }
    }
}

fn __qjson_len(v: &QJson) -> i64 {
    match v {
        QJson::List(items) => items.len() as i64,
        QJson::Dict(pairs) => pairs.len() as i64,
        QJson::Str(s) => s.chars().count() as i64,
        _ => panic!("json value has no length"),
    }
}

fn __qjson_eq<T: QToJson>(j: &QJson, v: &T) -> bool { j == &v.qtojson() }
fn __qjson_py(v: &QJson) -> String { v.__py() }

impl QTruth for QJson { fn qtruthy(&self) -> bool { self.__truthy() } }
impl QIsNone for QJson { fn qis_none(&self) -> bool { matches!(self, QJson::Null) } }
impl QRepr for QJson { fn qrepr(&self) -> String { self.__py() } }

// ---------------- random (deterministic) ----------------
struct QRandom { state: u64 }
impl QRandom {
    fn new(seed: u64) -> QRandom { QRandom { state: if seed == 0 { 1 } else { seed } } }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }
    fn float(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) / ((1u64 << 53) as f64)
    }
    fn randint(&mut self, a: i64, b: i64) -> i64 {
        if b < a { panic!("empty range for randint"); }
        let span = (b - a + 1) as u64;
        a + (self.next_u64() % span) as i64
    }
}
thread_local! {
    static __QRNG: RefCell<QRandom> = RefCell::new(QRandom::new(0x9E3779B97F4A7C15));
}
fn __qrand_float() -> f64 { __QRNG.with(|r| r.borrow_mut().float()) }
fn __qrand_int(a: i64, b: i64) -> i64 { __QRNG.with(|r| r.borrow_mut().randint(a, b)) }
fn __qrand_seed(s: i64) {
    __QRNG.with(|r| {
        let mut g = r.borrow_mut();
        let st = (s as u64).wrapping_add(0x9E3779B97F4A7C15);
        g.state = if st == 0 { 1 } else { st };
    });
}

// ---------------- datetime ----------------
fn __qdays_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
fn __qcivil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct QDate { days: i64 }
impl QDate {
    fn from_ymd(y: i64, m: i64, d: i64) -> QDate {
        if m < 1 || m > 12 || d < 1 || d > 31 { panic!("invalid date"); }
        let days = __qdays_from_civil(y, m, d);
        let (yy, mm, dd) = __qcivil_from_days(days);
        if yy != y || mm != m || dd != d { panic!("invalid date"); }
        QDate { days }
    }
    fn today() -> QDate {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        QDate { days: secs.div_euclid(86400) }
    }
    fn year(&self) -> i64 { __qcivil_from_days(self.days).0 }
    fn month(&self) -> i64 { __qcivil_from_days(self.days).1 }
    fn day(&self) -> i64 { __qcivil_from_days(self.days).2 }
    fn weekday(&self) -> i64 { (self.days + 3).rem_euclid(7) }
    fn isoformat(&self) -> String {
        let (y, m, d) = __qcivil_from_days(self.days);
        format!("{:04}-{:02}-{:02}", y, m, d)
    }
}
impl QDate {
    fn strftime(&self, fmt: &str) -> String {
        QDateTime { secs: self.days * 86400 }.strftime(fmt)
    }
}
impl QRepr for QDate { fn qrepr(&self) -> String { self.isoformat() } }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct QTimeDelta { total_seconds: i64 }
impl QTimeDelta {
    fn new_days(d: i64) -> QTimeDelta { QTimeDelta { total_seconds: d * 86400 } }
    fn from_seconds(s: i64) -> QTimeDelta { QTimeDelta { total_seconds: s } }
    fn total_seconds(&self) -> i64 { self.total_seconds }
    fn days(&self) -> i64 { self.total_seconds.div_euclid(86400) }
    fn seconds(&self) -> i64 { self.total_seconds.rem_euclid(86400) }
}
impl QRepr for QTimeDelta {
    fn qrepr(&self) -> String {
        let d = self.days();
        let s = self.seconds();
        let h = s / 3600;
        let m = (s % 3600) / 60;
        let sec = s % 60;
        if d == 0 {
            format!("{}:{:02}:{:02}", h, m, sec)
        } else {
            format!("{} day{}, {}:{:02}:{:02}", d, if d == 1 || d == -1 { "" } else { "s" }, h, m, sec)
        }
    }
}
impl QTruth for QTimeDelta { fn qtruthy(&self) -> bool { self.total_seconds != 0 } }
fn __qdate_add(d: QDate, td: QTimeDelta) -> QDate { QDate { days: d.days + td.total_seconds().div_euclid(86400) } }
fn __qdate_sub_td(d: QDate, td: QTimeDelta) -> QDate { QDate { days: d.days - td.total_seconds().div_euclid(86400) } }
fn __qdate_diff(a: QDate, b: QDate) -> QTimeDelta { QTimeDelta::from_seconds((a.days - b.days) * 86400) }
fn __qtd_add(a: QTimeDelta, b: QTimeDelta) -> QTimeDelta { QTimeDelta::from_seconds(a.total_seconds() + b.total_seconds()) }
fn __qtd_sub(a: QTimeDelta, b: QTimeDelta) -> QTimeDelta { QTimeDelta::from_seconds(a.total_seconds() - b.total_seconds()) }
fn __qtd_mul(a: QTimeDelta, n: i64) -> QTimeDelta { QTimeDelta::from_seconds(a.total_seconds() * n) }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct QDateTime { secs: i64 }
impl QDateTime {
    fn from_ymd_hms(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> QDateTime {
        let date = QDate::from_ymd(y, mo, d);
        if h < 0 || h > 23 || mi < 0 || mi > 59 || s < 0 || s > 59 { panic!("invalid time"); }
        QDateTime { secs: date.days * 86400 + h * 3600 + mi * 60 + s }
    }
    fn now() -> QDateTime {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        QDateTime { secs }
    }
    fn date(&self) -> QDate { QDate { days: self.secs.div_euclid(86400) } }
    fn day_secs(&self) -> i64 { self.secs.rem_euclid(86400) }
    fn year(&self) -> i64 { self.date().year() }
    fn month(&self) -> i64 { self.date().month() }
    fn day(&self) -> i64 { self.date().day() }
    fn hour(&self) -> i64 { self.day_secs() / 3600 }
    fn minute(&self) -> i64 { (self.day_secs() % 3600) / 60 }
    fn second(&self) -> i64 { self.day_secs() % 60 }
    fn strftime(&self, fmt: &str) -> String {
        let mut out = String::new();
        let chars: Vec<char> = fmt.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '%' && i + 1 < chars.len() {
                match chars[i + 1] {
                    'Y' => out.push_str(&format!("{:04}", self.year())),
                    'm' => out.push_str(&format!("{:02}", self.month())),
                    'd' => out.push_str(&format!("{:02}", self.day())),
                    'H' => out.push_str(&format!("{:02}", self.hour())),
                    'M' => out.push_str(&format!("{:02}", self.minute())),
                    'S' => out.push_str(&format!("{:02}", self.second())),
                    'j' => {
                        let y = self.year();
                        let start = __qdays_from_civil(y, 1, 1);
                        out.push_str(&format!("{:03}", self.date().days - start + 1));
                    }
                    '%' => out.push('%'),
                    other => { out.push('%'); out.push(other); }
                }
                i += 2;
            } else {
                out.push(chars[i]);
                i += 1;
            }
        }
        out
    }
}
impl QRepr for QDateTime {
    fn qrepr(&self) -> String {
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", self.year(), self.month(), self.day(), self.hour(), self.minute(), self.second())
    }
}
fn __qdt_add(dt: QDateTime, td: QTimeDelta) -> QDateTime { QDateTime { secs: dt.secs + td.total_seconds() } }
fn __qdt_sub_td(dt: QDateTime, td: QTimeDelta) -> QDateTime { QDateTime { secs: dt.secs - td.total_seconds() } }
fn __qdt_diff(a: QDateTime, b: QDateTime) -> QTimeDelta { QTimeDelta::from_seconds(a.secs - b.secs) }

// ---------------- files ----------------
struct QFile { path: String, mode: char, content: String, pos: usize }
impl QFile {
    fn open(path: &str, mode: &str) -> QFile {
        let m = mode.chars().next().unwrap_or('r');
        match m {
            'r' => {
                let content = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read file {}: {}", path, e));
                QFile { path: path.to_string(), mode: 'r', content, pos: 0 }
            }
            'w' => {
                std::fs::write(path, "").unwrap_or_else(|e| panic!("cannot write file {}: {}", path, e));
                QFile { path: path.to_string(), mode: 'w', content: String::new(), pos: 0 }
            }
            'a' => {
                let _ = std::fs::OpenOptions::new().create(true).append(true).open(path);
                QFile { path: path.to_string(), mode: 'a', content: String::new(), pos: 0 }
            }
            _ => panic!("unsupported file mode '{}'", mode),
        }
    }
    fn read(&mut self) -> String {
        if self.pos >= self.content.len() { return String::new(); }
        let s = self.content[self.pos..].to_string();
        self.pos = self.content.len();
        s
    }
    fn readline(&mut self) -> String {
        if self.pos >= self.content.len() { return String::new(); }
        let rest = &self.content[self.pos..];
        match rest.find('\n') {
            Some(i) => {
                let line = rest[..=i].to_string();
                self.pos += i + 1;
                line
            }
            None => {
                let line = rest.to_string();
                self.pos = self.content.len();
                line
            }
        }
    }
    fn readlines(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        loop {
            let l = self.readline();
            if l.is_empty() { break; }
            out.push(l);
        }
        out
    }
    fn __lines(&self) -> Vec<String> {
        self.content.split_inclusive('\n').map(|s| s.to_string()).collect()
    }
    fn write(&mut self, s: &str) {
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&self.path).unwrap_or_else(|e| panic!("cannot write file {}: {}", self.path, e));
        f.write_all(s.as_bytes()).unwrap();
    }
    fn close(&mut self) {}
}

// ---------------- os.path ----------------
fn __qpath_join(parts: &[&str]) -> String {
    let mut out = String::new();
    for p in parts {
        if p.is_empty() { continue; }
        if out.is_empty() || p.starts_with('/') {
            out = p.to_string();
        } else {
            out = format!("{}/{}", out.trim_end_matches('/'), p.trim_start_matches('/'));
        }
    }
    out
}
fn __qpath_isfile(p: &str) -> bool { std::path::Path::new(p).is_file() }
fn __qpath_isdir(p: &str) -> bool { std::path::Path::new(p).is_dir() }
fn __qpath_abspath(p: &str) -> String {
    match std::fs::canonicalize(p) {
        Ok(x) => x.to_string_lossy().to_string(),
        Err(_) => std::env::current_dir().map(|d| d.join(p).to_string_lossy().to_string()).unwrap_or_else(|_| p.to_string()),
    }
}
fn __qpath_splitext(p: &str) -> (String, String) {
    let name = std::path::Path::new(p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    match name.rfind('.') {
        Some(i) if i > 0 => {
            let dir_len = p.len() - name.len();
            let cut = dir_len + i;
            (p[..cut].to_string(), p[cut..].to_string())
        }
        _ => (p.to_string(), String::new()),
    }
}
fn __qpath_exists(p: &str) -> bool { std::path::Path::new(p).exists() }
fn __qpath_basename(p: &str) -> String {
    std::path::Path::new(p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}
fn __qpath_dirname(p: &str) -> String {
    match std::path::Path::new(p).parent() {
        Some(x) => if x.as_os_str().is_empty() { String::new() } else { x.to_string_lossy().to_string() },
        None => String::new(),
    }
}

fn __qargv() -> Vec<String> { std::env::args().collect() }
fn __qrange(a: i64, b: i64, step: i64) -> Vec<i64> {
    if step == 0 { panic!("range() step cannot be zero"); }
    let mut out = Vec::new();
    let mut i = a;
    if step > 0 {
        while i < b { out.push(i); i += step; }
    } else {
        while i > b { out.push(i); i += step; }
    }
    out
}

fn __qzfill(s: &str, width: i64) -> String {
    let n = s.chars().count() as i64;
    if n >= width { return s.to_string(); }
    let pad = (width - n) as usize;
    if s.starts_with('-') || s.starts_with('+') {
        format!("{}{}{}", &s[..1], "0".repeat(pad), &s[1..])
    } else {
        format!("{}{}", "0".repeat(pad), s)
    }
}
fn __qcenter(s: &str, width: i64, fill: char) -> String {
    let n = s.chars().count() as i64;
    if n >= width { return s.to_string(); }
    let marg = width - n;
    let left = marg / 2 + (marg & width & 1);
    let right = marg - left;
    format!("{}{}{}", fill.to_string().repeat(left as usize), s, fill.to_string().repeat(right as usize))
}
fn __qljust(s: &str, width: i64, fill: char) -> String {
    let n = s.chars().count() as i64;
    if n >= width { return s.to_string(); }
    format!("{}{}", s, fill.to_string().repeat((width - n) as usize))
}
fn __qrjust(s: &str, width: i64, fill: char) -> String {
    let n = s.chars().count() as i64;
    if n >= width { return s.to_string(); }
    format!("{}{}", fill.to_string().repeat((width - n) as usize), s)
}
fn __qtitle(s: &str) -> String {
    let mut out = String::new();
    let mut start = true;
    for c in s.chars() {
        if c.is_alphabetic() {
            if start { for u in c.to_uppercase() { out.push(u); } } else { for l in c.to_lowercase() { out.push(l); } }
            start = false;
        } else {
            out.push(c);
            start = true;
        }
    }
    out
}
fn __qcapitalize(s: &str) -> String {
    let mut out = String::new();
    let mut first = true;
    for c in s.chars() {
        if first && c.is_alphabetic() {
            for u in c.to_uppercase() { out.push(u); }
            first = false;
        } else {
            for l in c.to_lowercase() { out.push(l); }
        }
    }
    out
}

// ---------------- simple regex engine ----------------
#[derive(Clone)]
enum QReNode {
    Lit(char),
    Any,
    Class(bool, Vec<(char, char)>),
    Start,
    End,
    Seq(Vec<QReNode>),
    Alt(Vec<QReNode>),
    Repeat(Box<QReNode>, usize, Option<usize>),
    Group(usize, Box<QReNode>),
}

struct QReParser { chars: Vec<char>, pos: usize, groups: usize }
impl QReParser {
    fn new(p: &str) -> QReParser { QReParser { chars: p.chars().collect(), pos: 0, groups: 0 } }
    fn peek(&self) -> Option<char> { self.chars.get(self.pos).cloned() }
    fn parse(&mut self) -> QReNode {
        let n = self.parse_alt();
        if self.pos < self.chars.len() { panic!("invalid regex"); }
        n
    }
    fn parse_alt(&mut self) -> QReNode {
        let mut alts = vec![self.parse_seq()];
        while self.peek() == Some('|') {
            self.pos += 1;
            alts.push(self.parse_seq());
        }
        if alts.len() == 1 { alts.remove(0) } else { QReNode::Alt(alts) }
    }
    fn parse_seq(&mut self) -> QReNode {
        let mut items = Vec::new();
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' { break; }
            let atom = self.parse_atom();
            let node = self.parse_quant(atom);
            items.push(node);
        }
        if items.len() == 1 { items.remove(0) } else { QReNode::Seq(items) }
    }
    fn parse_quant(&mut self, atom: QReNode) -> QReNode {
        let mut node = atom;
        loop {
            match self.peek() {
                Some('*') => { self.pos += 1; if self.peek() == Some('?') { self.pos += 1; } node = QReNode::Repeat(Box::new(node), 0, None); }
                Some('+') => { self.pos += 1; if self.peek() == Some('?') { self.pos += 1; } node = QReNode::Repeat(Box::new(node), 1, None); }
                Some('?') => { self.pos += 1; if self.peek() == Some('?') { self.pos += 1; } node = QReNode::Repeat(Box::new(node), 0, Some(1)); }
                _ => break,
            }
        }
        node
    }
    fn parse_atom(&mut self) -> QReNode {
        let c = match self.peek() { Some(c) => c, None => return QReNode::Seq(Vec::new()) };
        self.pos += 1;
        match c {
            '.' => QReNode::Any,
            '^' => QReNode::Start,
            '$' => QReNode::End,
            '(' => {
                let mut cap_idx: Option<usize> = None;
                if self.peek() == Some('?') {
                    self.pos += 1;
                    if self.peek() == Some(':') { self.pos += 1; }
                } else {
                    self.groups += 1;
                    cap_idx = Some(self.groups);
                }
                let inner = self.parse_alt();
                if self.peek() == Some(')') { self.pos += 1; } else { panic!("invalid regex: missing ')'"); }
                match cap_idx {
                    Some(idx) => QReNode::Group(idx, Box::new(inner)),
                    None => inner,
                }
            }
            '[' => self.parse_class(),
            '\\' => {
                let e = match self.peek() { Some(c) => c, None => panic!("invalid regex: trailing backslash") };
                self.pos += 1;
                match e {
                    'd' => QReNode::Class(false, vec![('0', '9')]),
                    'D' => QReNode::Class(true, vec![('0', '9')]),
                    'w' => QReNode::Class(false, vec![('a', 'z'), ('A', 'Z'), ('0', '9'), ('_', '_')]),
                    'W' => QReNode::Class(true, vec![('a', 'z'), ('A', 'Z'), ('0', '9'), ('_', '_')]),
                    's' => QReNode::Class(false, vec![(' ', ' '), ('\t', '\t'), ('\n', '\n'), ('\r', '\r')]),
                    'S' => QReNode::Class(true, vec![(' ', ' '), ('\t', '\t'), ('\n', '\n'), ('\r', '\r')]),
                    other => QReNode::Lit(other),
                }
            }
            other => QReNode::Lit(other),
        }
    }
    fn parse_class(&mut self) -> QReNode {
        let mut neg = false;
        if self.peek() == Some('^') { neg = true; self.pos += 1; }
        let mut ranges = Vec::new();
        let mut first = true;
        loop {
            let c = match self.peek() { Some(c) => c, None => panic!("invalid regex: unterminated class") };
            self.pos += 1;
            if c == ']' && !first { break; }
            first = false;
            let lo = if c == '\\' {
                let e = match self.peek() { Some(c) => c, None => panic!("invalid regex: bad class escape") };
                self.pos += 1;
                match e {
                    'd' => { ranges.push(('0', '9')); continue; }
                    'w' => { ranges.push(('a', 'z')); ranges.push(('A', 'Z')); ranges.push(('0', '9')); ranges.push(('_', '_')); continue; }
                    's' => { ranges.push((' ', ' ')); ranges.push(('\t', '\t')); ranges.push(('\n', '\n')); ranges.push(('\r', '\r')); continue; }
                    other => other,
                }
            } else { c };
            if self.peek() == Some('-') && self.chars.get(self.pos + 1).cloned().map(|x| x != ']').unwrap_or(false) {
                self.pos += 1;
                let hi = match self.peek() { Some(x) => x, None => panic!("invalid regex: bad range") };
                self.pos += 1;
                ranges.push((lo, hi));
            } else {
                ranges.push((lo, lo));
            }
        }
        QReNode::Class(neg, ranges)
    }
}

fn qre_class_match(neg: bool, ranges: &[(char, char)], c: char) -> bool {
    let mut hit = false;
    for (a, b) in ranges {
        if c >= *a && c <= *b { hit = true; break; }
    }
    if neg { !hit } else { hit }
}

fn qre_ends(node: &QReNode, cs: &[char], pos: usize) -> Vec<usize> {
    match node {
        QReNode::Lit(c) => if pos < cs.len() && cs[pos] == *c { vec![pos + 1] } else { Vec::new() },
        QReNode::Any => if pos < cs.len() && cs[pos] != '\n' { vec![pos + 1] } else { Vec::new() },
        QReNode::Class(neg, ranges) => if pos < cs.len() && qre_class_match(*neg, ranges, cs[pos]) { vec![pos + 1] } else { Vec::new() },
        QReNode::Start => if pos == 0 { vec![pos] } else { Vec::new() },
        QReNode::End => if pos == cs.len() { vec![pos] } else { Vec::new() },
        QReNode::Seq(items) => {
            let mut positions = vec![pos];
            for it in items {
                let mut next = Vec::new();
                for p in positions {
                    for e in qre_ends(it, cs, p) {
                        if !next.contains(&e) { next.push(e); }
                    }
                }
                positions = next;
                if positions.is_empty() { break; }
            }
            positions
        }
        QReNode::Alt(alts) => {
            let mut out = Vec::new();
            for a in alts {
                for e in qre_ends(a, cs, pos) {
                    if !out.contains(&e) { out.push(e); }
                }
            }
            out
        }
        QReNode::Group(_, inner) => qre_ends(inner, cs, pos),
        QReNode::Repeat(inner, min, max) => {
            let mut out: Vec<usize> = Vec::new();
            let mut frontier = vec![pos];
            let mut count = 0usize;
            if *min == 0 { out.push(pos); }
            loop {
                if let Some(mx) = max {
                    if count >= *mx { break; }
                }
                let mut next = Vec::new();
                for p in &frontier {
                    for e in qre_ends(inner, cs, *p) {
                        if !next.contains(&e) { next.push(e); }
                    }
                }
                if next.is_empty() { break; }
                count += 1;
                if count >= *min {
                    for e in &next {
                        if !out.contains(e) { out.push(*e); }
                    }
                }
                if next.iter().any(|e| *e == pos) && count > cs.len() + 1 { break; }
                if count > cs.len() + 1 { break; }
                frontier = next;
            }
            out
        }
    }
}

fn qre_find_at(node: &QReNode, cs: &[char], start: usize) -> Option<(usize, usize)> {
    if start > cs.len() { return None; }
    let ends = qre_ends(node, cs, start);
    if ends.is_empty() { return None; }
    let end = *ends.iter().max().unwrap();
    Some((start, end))
}

#[derive(Clone)]
struct QMatch { matched: bool, start: i64, text: String, groups: Vec<String> }

fn qre_build_match(cs: &[char], start: usize, end: usize, caps: &Vec<Option<(usize, usize)>>) -> QMatch {
    let mut groups = Vec::new();
    for c in caps.iter() {
        match c {
            Some((a, b)) => groups.push(cs[*a..*b].iter().collect()),
            None => groups.push(String::new()),
        }
    }
    QMatch { matched: true, start: start as i64, text: cs[start..end].iter().collect(), groups }
}

fn qre_ends_caps(node: &QReNode, cs: &[char], pos: usize, caps: &Vec<Option<(usize, usize)>>) -> Vec<(usize, Vec<Option<(usize, usize)>>)> {
    match node {
        QReNode::Lit(c) => {
            if pos < cs.len() && cs[pos] == *c { vec![(pos + 1, caps.clone())] } else { Vec::new() }
        }
        QReNode::Any => {
            if pos < cs.len() && cs[pos] != '\n' { vec![(pos + 1, caps.clone())] } else { Vec::new() }
        }
        QReNode::Class(neg, ranges) => {
            if pos < cs.len() && qre_class_match(*neg, ranges, cs[pos]) { vec![(pos + 1, caps.clone())] } else { Vec::new() }
        }
        QReNode::Start => { if pos == 0 { vec![(pos, caps.clone())] } else { Vec::new() } }
        QReNode::End => { if pos == cs.len() { vec![(pos, caps.clone())] } else { Vec::new() } }
        QReNode::Group(idx, inner) => {
            let mut out = Vec::new();
            for (e, mut c) in qre_ends_caps(inner, cs, pos, caps) {
                if *idx >= 1 && *idx <= c.len() {
                    c[*idx - 1] = Some((pos, e));
                }
                out.push((e, c));
            }
            out
        }
        QReNode::Seq(items) => {
            let mut states: Vec<(usize, Vec<Option<(usize, usize)>>)> = vec![(pos, caps.clone())];
            for it in items {
                let mut next: Vec<(usize, Vec<Option<(usize, usize)>>)> = Vec::new();
                for (p, c) in states {
                    for (e, c2) in qre_ends_caps(it, cs, p, &c) {
                        if !next.iter().any(|(ee, cc)| *ee == e && *cc == c2) {
                            next.push((e, c2));
                        }
                        if next.len() > 20000 { break; }
                    }
                    if next.len() > 20000 { break; }
                }
                states = next;
                if states.is_empty() { break; }
            }
            states
        }
        QReNode::Alt(alts) => {
            let mut out: Vec<(usize, Vec<Option<(usize, usize)>>)> = Vec::new();
            for a in alts {
                for (e, c) in qre_ends_caps(a, cs, pos, caps) {
                    if !out.iter().any(|(ee, cc)| *ee == e && *cc == c) {
                        out.push((e, c));
                    }
                    if out.len() > 20000 { break; }
                }
            }
            out
        }
        QReNode::Repeat(inner, min, max) => {
            let mut out: Vec<(usize, Vec<Option<(usize, usize)>>)> = Vec::new();
            let mut frontier: Vec<(usize, Vec<Option<(usize, usize)>>)> = vec![(pos, caps.clone())];
            let mut count = 0usize;
            if *min == 0 { out.push((pos, caps.clone())); }
            loop {
                if let Some(mx) = max { if count >= *mx { break; } }
                let mut next: Vec<(usize, Vec<Option<(usize, usize)>>)> = Vec::new();
                for (p, c) in &frontier {
                    for (e, c2) in qre_ends_caps(inner, cs, *p, c) {
                        if !next.iter().any(|(ee, cc)| *ee == e && *cc == c2) {
                            next.push((e, c2));
                        }
                        if next.len() > 20000 { break; }
                    }
                    if next.len() > 20000 { break; }
                }
                if next.is_empty() { break; }
                count += 1;
                if count >= *min {
                    for (e, c) in &next {
                        if !out.iter().any(|(ee, cc)| ee == e && cc == c) {
                            out.push((*e, c.clone()));
                        }
                        if out.len() > 20000 { break; }
                    }
                }
                if next.iter().any(|(e, _)| *e == pos) && count > cs.len() + 1 { break; }
                if count > cs.len() + 1 { break; }
                frontier = next;
            }
            out
        }
    }
}

fn qre_find_caps_at(ast: &QReNode, cs: &[char], start: usize, ngroups: usize) -> Option<(usize, Vec<Option<(usize, usize)>>)> {
    if start > cs.len() { return None; }
    let caps: Vec<Option<(usize, usize)>> = vec![None; ngroups];
    let ends = qre_ends_caps(ast, cs, start, &caps);
    if ends.is_empty() { return None; }
    let mut best = 0usize;
    for i in 1..ends.len() {
        if ends[i].0 > ends[best].0 { best = i; }
    }
    Some((ends[best].0, ends[best].1.clone()))
}

fn qre_parse(pat: &str) -> (QReNode, usize) {
    let mut p = QReParser::new(pat);
    let ast = p.parse();
    (ast, p.groups)
}

fn __qre_search(pat: &str, text: &str) -> QMatch {
    let (ast, ng) = qre_parse(pat);
    let cs: Vec<char> = text.chars().collect();
    for start in 0..=cs.len() {
        if let Some((e, caps)) = qre_find_caps_at(&ast, &cs, start, ng) {
            return qre_build_match(&cs, start, e, &caps);
        }
    }
    QMatch { matched: false, start: -1, text: String::new(), groups: Vec::new() }
}

fn __qre_match_start(pat: &str, text: &str) -> QMatch {
    let (ast, ng) = qre_parse(pat);
    let cs: Vec<char> = text.chars().collect();
    if let Some((e, caps)) = qre_find_caps_at(&ast, &cs, 0, ng) {
        qre_build_match(&cs, 0, e, &caps)
    } else {
        QMatch { matched: false, start: -1, text: String::new(), groups: Vec::new() }
    }
}

fn __qre_findall(pat: &str, text: &str) -> Vec<String> {
    let (ast, ng) = qre_parse(pat);
    let cs: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos <= cs.len() {
        let mut found = None;
        for start in pos..=cs.len() {
            if let Some((e, caps)) = qre_find_caps_at(&ast, &cs, start, ng) {
                found = Some((start, e, caps));
                break;
            }
        }
        match found {
            Some((s, e, caps)) => {
                let m = qre_build_match(&cs, s, e, &caps);
                if ng == 1 { out.push(m.groupn(1)); } else { out.push(m.text.clone()); }
                if e == s { if s >= cs.len() { break; } pos = s + 1; } else { pos = e; }
            }
            None => break,
        }
    }
    out
}

fn __qre_finditer(pat: &str, text: &str) -> Vec<QMatch> {
    let (ast, ng) = qre_parse(pat);
    let cs: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos <= cs.len() {
        let mut found = None;
        for start in pos..=cs.len() {
            if let Some((e, caps)) = qre_find_caps_at(&ast, &cs, start, ng) {
                found = Some((start, e, caps));
                break;
            }
        }
        match found {
            Some((s, e, caps)) => {
                out.push(qre_build_match(&cs, s, e, &caps));
                if e == s { if s >= cs.len() { break; } pos = s + 1; } else { pos = e; }
            }
            None => break,
        }
    }
    out
}

fn qre_expand_repl(repl: &str, m: &QMatch) -> String {
    let chars: Vec<char> = repl.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit() {
            let idx = chars[i + 1].to_digit(10).unwrap_or(0) as i64;
            out.push_str(&m.groupn(idx));
            i += 2;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn __qre_sub(pat: &str, repl: &str, text: &str, count: i64) -> String {
    let ms = __qre_finditer(pat, text);
    let cs: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut last = 0usize;
    let mut done = 0i64;
    for m in ms {
        if count > 0 && done >= count { break; }
        let s = m.start as usize;
        out.extend(cs[last..s].iter().copied());
        out.push_str(&qre_expand_repl(repl, &m));
        let e = s + m.text.chars().count();
        last = e;
        done += 1;
        if count > 0 && done >= count { break; }
    }
    if last <= cs.len() { out.extend(cs[last..].iter().copied()); }
    out
}

fn __qre_split(pat: &str, text: &str, maxsplit: i64) -> Vec<String> {
    let ms = __qre_finditer(pat, text);
    let cs: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut last = 0usize;
    let mut splits = 0i64;
    for m in ms {
        if maxsplit > 0 && splits >= maxsplit { break; }
        let s = m.start as usize;
        out.push(cs[last..s].iter().collect());
        let e = s + m.text.chars().count();
        last = e;
        splits += 1;
    }
    out.push(cs[last..].iter().collect());
    out
}

impl QMatch {
    fn group(&self) -> String {
        if !self.matched { panic!("no match"); }
        self.text.clone()
    }
    fn groupn(&self, i: i64) -> String {
        if !self.matched { panic!("no match"); }
        if i == 0 { return self.text.clone(); }
        if i < 1 || (i as usize) > self.groups.len() {
            __qraise("IndexError", "no such group".to_string());
        }
        self.groups[(i - 1) as usize].clone()
    }
    fn start(&self) -> i64 { self.start }
}
impl QTruth for QMatch { fn qtruthy(&self) -> bool { self.matched } }
impl QIsNone for QMatch { fn qis_none(&self) -> bool { !self.matched } }
impl QRepr for QMatch { fn qrepr(&self) -> String { format!("<re.Match {}-{}>", self.start, self.start + self.text.chars().count() as i64) } }

// ---------------- hashlib / base64 ----------------
#[derive(Clone)]
struct QHash { hex: String }
impl QHash {
    fn hexdigest(&self) -> String { self.hex.clone() }
}
impl QRepr for QHash { fn qrepr(&self) -> String { format!("<hash {}>", self.hex) } }

fn __qhex_bytes(b: &[u8]) -> String {
    let mut s = String::new();
    for x in b { s.push_str(&format!("{:02x}", x)); }
    s
}

fn __qsha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 { msg.push(0); }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[4 * i..4 * i + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    __qhex_bytes(&out)
}

fn __qmd5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const KM: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];
    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 { msg.push(0); }
    msg.extend_from_slice(&bit_len.to_le_bytes());
    for chunk in msg.chunks(64) {
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let tmp = d;
            d = c;
            c = b;
            let x = a.wrapping_add(f).wrapping_add(KM[i]).wrapping_add(m[g]).rotate_left(S[i]);
            b = b.wrapping_add(x);
            a = tmp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    __qhex_bytes(&out)
}

fn __qhash_sha256(s: &str) -> QHash { QHash { hex: __qsha256_hex(s.as_bytes()) } }
fn __qhash_md5(s: &str) -> QHash { QHash { hex: __qmd5_hex(s.as_bytes()) } }

fn __qb64encode(s: &str) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = s.as_bytes();
    let mut out = String::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b0 = bytes[i] as u32;
        let b1 = if i + 1 < bytes.len() { bytes[i + 1] as u32 } else { 0 };
        let b2 = if i + 2 < bytes.len() { bytes[i + 2] as u32 } else { 0 };
        out.push(T[((b0 >> 2) & 63) as usize] as char);
        out.push(T[(((b0 & 3) << 4) | (b1 >> 4)) as usize] as char);
        if i + 1 < bytes.len() { out.push(T[(((b1 & 15) << 2) | (b2 >> 6)) as usize] as char); } else { out.push('='); }
        if i + 2 < bytes.len() { out.push(T[(b2 & 63) as usize] as char); } else { out.push('='); }
        i += 3;
    }
    out
}

fn __qb64decode(s: &str) -> String {
    let mut vals: Vec<u32> = Vec::new();
    for c in s.chars() {
        if c == '=' { continue; }
        let v = match c {
            'A'..='Z' => (c as u32) - ('A' as u32),
            'a'..='z' => (c as u32) - ('a' as u32) + 26,
            '0'..='9' => (c as u32) - ('0' as u32) + 52,
            '+' => 62,
            '/' => 63,
            _ => continue,
        };
        vals.push(v);
    }
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0usize;
    while i + 1 < vals.len() {
        let a = vals[i];
        let b = vals[i + 1];
        out.push(((a << 2) | (b >> 4)) as u8);
        if i + 2 < vals.len() {
            let c = vals[i + 2];
            out.push((((b & 15) << 4) | (c >> 2)) as u8);
            if i + 3 < vals.len() {
                let d = vals[i + 3];
                out.push((((c & 3) << 6) | d) as u8);
            }
        }
        i += 4;
    }
    String::from_utf8_lossy(&out).to_string()
}

// ---------------- math extras / misc ----------------
fn __qgcd(a: i64, b: i64) -> i64 {
    let mut x = a.abs();
    let mut y = b.abs();
    while y != 0 { let t = x % y; x = y; y = t; }
    x
}
fn __qlcm(a: i64, b: i64) -> i64 {
    if a == 0 || b == 0 { return 0; }
    ((a / __qgcd(a, b)) * b).abs()
}
fn __qfactorial(n: i64) -> i64 {
    if n < 0 { __qraise("ValueError", "factorial() not defined for negative values".to_string()); }
    let mut r: i64 = 1;
    let mut i: i64 = 2;
    while i <= n { r = r.wrapping_mul(i); i += 1; }
    r
}
fn __qenviron_get(key: &str, def: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| def.to_string())
}
fn __qstderr_write(s: &str) {
    let _ = std::io::stderr().write_all(s.as_bytes());
}

// ---------------- pathlib.Path ----------------
#[derive(Clone)]
struct QPath { p: String }
impl QPath {
    fn new(s: &str) -> QPath {
        let mut t = s.trim_end_matches('/').to_string();
        if t.is_empty() { t = "/".to_string(); }
        QPath { p: t }
    }
    fn __str(&self) -> String { self.p.clone() }
    fn read_text(&self) -> String {
        std::fs::read_to_string(&self.p).unwrap_or_else(|e| panic!("cannot read {}: {}", self.p, e))
    }
    fn write_text(&self, s: &str) -> i64 {
        std::fs::write(&self.p, s).unwrap_or_else(|e| panic!("cannot write {}: {}", self.p, e));
        s.chars().count() as i64
    }
    fn exists(&self) -> bool { std::path::Path::new(&self.p).exists() }
    fn is_file(&self) -> bool { std::path::Path::new(&self.p).is_file() }
    fn is_dir(&self) -> bool { std::path::Path::new(&self.p).is_dir() }
    fn mkdir(&self, exist_ok: bool) {
        let r = if exist_ok { std::fs::create_dir_all(&self.p) } else { std::fs::create_dir(&self.p) };
        r.unwrap_or_else(|e| panic!("cannot make directory {}: {}", self.p, e));
    }
    fn unlink(&self) {
        std::fs::remove_file(&self.p).unwrap_or_else(|e| panic!("cannot remove {}: {}", self.p, e));
    }
    fn resolve(&self) -> QPath {
        match std::fs::canonicalize(&self.p) {
            Ok(x) => QPath { p: x.to_string_lossy().to_string() },
            Err(_) => self.clone(),
        }
    }
    fn name(&self) -> String {
        std::path::Path::new(&self.p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
    }
    fn suffix(&self) -> String {
        let n = self.name();
        match n.rfind('.') {
            Some(i) if i > 0 => n[i..].to_string(),
            _ => String::new(),
        }
    }
    fn stem(&self) -> String {
        let n = self.name();
        match n.rfind('.') {
            Some(i) if i > 0 => n[..i].to_string(),
            _ => n,
        }
    }
    fn iterdir(&self) -> Vec<QPath> {
        let mut names: Vec<String> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&self.p) {
            for e in rd.flatten() {
                names.push(e.file_name().to_string_lossy().to_string());
            }
        }
        names.sort();
        names.into_iter().map(|n| {
            if self.p == "/" { QPath::new(&format!("/{}", n)) } else { QPath::new(&format!("{}/{}", self.p, n)) }
        }).collect()
    }
    fn glob(&self, pattern: &str) -> Vec<QPath> {
        let matches = |name: &str| -> bool {
            if let Some(suf) = pattern.strip_prefix('*') {
                name.ends_with(suf)
            } else if let Some(pre) = pattern.strip_suffix('*') {
                name.starts_with(pre)
            } else {
                name == pattern
            }
        };
        let mut out: Vec<QPath> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&self.p) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if matches(&n) {
                    if self.p == "/" { out.push(QPath::new(&format!("/{}", n))); }
                    else { out.push(QPath::new(&format!("{}/{}", self.p, n))); }
                }
            }
        }
        out.sort_by(|a, b| a.name().cmp(&b.name()));
        out
    }
    fn parent(&self) -> QPath {
        match std::path::Path::new(&self.p).parent() {
            Some(x) => {
                let xs = x.to_string_lossy().to_string();
                if xs.is_empty() { QPath::new(".") } else { QPath::new(&xs) }
            }
            None => QPath::new("."),
        }
    }
}
impl QRepr for QPath { fn qrepr(&self) -> String { format!("PosixPath('{}')", self.p) } }
impl QIsNone for QPath { fn qis_none(&self) -> bool { false } }
impl QTruth for QPath { fn qtruthy(&self) -> bool { true } }
fn __qpath_div(p: &QPath, s: &str) -> QPath {
    if s.starts_with('/') { return QPath::new(s); }
    QPath::new(&format!("{}/{}", p.p.trim_end_matches('/'), s.trim_start_matches('/')))
}

// ---------------- csv ----------------
fn __qcsv_read(f: &mut QFile) -> Vec<Vec<String>> {
    let content = f.read();
    let cs: Vec<char> = content.chars().collect();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut any = false;
    let mut i = 0usize;
    while i < cs.len() {
        let c = cs[i];
        if in_quotes {
            if c == '"' {
                if i + 1 < cs.len() && cs[i + 1] == '"' {
                    field.push('"');
                    i += 2;
                    continue;
                }
                in_quotes = false;
                i += 1;
                continue;
            }
            field.push(c);
            i += 1;
            continue;
        }
        match c {
            '"' if field.is_empty() => { in_quotes = true; any = true; i += 1; }
            ',' => { row.push(field.clone()); field.clear(); any = true; i += 1; }
            '\r' => { i += 1; }
            '\n' => {
                if any || !field.is_empty() || !row.is_empty() {
                    row.push(field.clone());
                    rows.push(row.clone());
                    row.clear();
                    field.clear();
                    any = false;
                }
                i += 1;
            }
            other => { field.push(other); any = true; i += 1; }
        }
    }
    if any || !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}
fn __qcsv_field(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}
fn __qcsv_dict_read(f: &mut QFile) -> Vec<HashMap<String, String>> {
    let rows = __qcsv_read(f);
    if rows.is_empty() { return Vec::new(); }
    let header = rows[0].clone();
    let mut out: Vec<HashMap<String, String>> = Vec::new();
    for r in rows.iter().skip(1) {
        let mut m: HashMap<String, String> = HashMap::new();
        for (i, h) in header.iter().enumerate() {
            m.insert(h.clone(), r.get(i).cloned().unwrap_or_default());
        }
        out.push(m);
    }
    out
}
struct QCsvDictWriter { path: String, fields: Vec<String> }
fn __qcsv_dict_writer(f: &QFile, fields: &Vec<String>) -> QCsvDictWriter {
    QCsvDictWriter { path: f.path.clone(), fields: fields.clone() }
}
impl QCsvDictWriter {
    fn __write(&self, row: &Vec<String>) {
        let line: Vec<String> = row.iter().map(|s| __qcsv_field(s)).collect();
        let mut out = line.join(",");
        out.push_str("\r\n");
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&self.path).unwrap_or_else(|e| panic!("cannot write {}: {}", self.path, e));
        f.write_all(out.as_bytes()).unwrap();
    }
    fn writeheader(&mut self) {
        self.__write(&self.fields.clone());
    }
    fn writerow(&mut self, row: &HashMap<String, String>) {
        let vals: Vec<String> = self.fields.iter().map(|k| row.get(k).cloned().unwrap_or_default()).collect();
        self.__write(&vals);
    }
}
struct QCsvWriter { path: String }
fn __qcsv_writer(f: &QFile) -> QCsvWriter { QCsvWriter { path: f.path.clone() } }
impl QCsvWriter {
    fn writerow(&mut self, row: &Vec<String>) {
        let line: Vec<String> = row.iter().map(|s| __qcsv_field(s)).collect();
        let mut out = line.join(",");
        out.push_str("\r\n");
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&self.path).unwrap_or_else(|e| panic!("cannot write {}: {}", self.path, e));
        f.write_all(out.as_bytes()).unwrap();
    }
}

// ---------------- time ----------------
fn __qtime_now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

// ---------------- statistics ----------------
fn __qstat_mean(v: &[f64]) -> f64 {
    if v.is_empty() { __qraise("StatisticsError", "mean requires at least one data point".to_string()); }
    v.iter().sum::<f64>() / (v.len() as f64)
}
fn __qstat_median(v: &mut Vec<f64>) -> f64 {
    if v.is_empty() { __qraise("StatisticsError", "median requires at least one data point".to_string()); }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}
fn __qstat_stdev(v: &[f64]) -> f64 {
    if v.len() < 2 { __qraise("StatisticsError", "variance requires at least two data points".to_string()); }
    let m = v.iter().sum::<f64>() / (v.len() as f64);
    let ss: f64 = v.iter().map(|x| (x - m) * (x - m)).sum();
    (ss / ((v.len() - 1) as f64)).sqrt()
}

// ---------------- os ----------------
fn __qgetcwd() -> String {
    std::env::current_dir().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|_| ".".to_string())
}
fn __qlistdir(p: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for e in std::fs::read_dir(p).unwrap_or_else(|e| panic!("cannot list {}: {}", p, e)) {
        if let Ok(en) = e {
            out.push(en.file_name().to_string_lossy().to_string());
        }
    }
    out
}
fn __qmakedirs(p: &str, exist_ok: bool) {
    let path = std::path::Path::new(p);
    if path.exists() {
        if !exist_ok { __qraise("FileExistsError", format!("[Errno 17] File exists: '{}'", p)); }
        return;
    }
    std::fs::create_dir_all(path).unwrap_or_else(|e| panic!("cannot create {}: {}", p, e));
}
fn __qremove(p: &str) {
    if let Err(e) = std::fs::remove_file(p) {
        __qraise("FileNotFoundError", format!("cannot remove {}: {}", p, e));
    }
}

// ---------------- itertools helpers ----------------
fn __qcombinations<T: Clone>(v: &[T], r: usize) -> Vec<Vec<T>> {
    let mut out: Vec<Vec<T>> = Vec::new();
    let n = v.len();
    if r == 0 || r > n { return out; }
    let mut idx: Vec<usize> = (0..r).collect();
    loop {
        out.push(idx.iter().map(|&i| v[i].clone()).collect());
        let mut i = r;
        let mut moved = false;
        while i > 0 {
            i -= 1;
            if idx[i] < n - r + i {
                idx[i] += 1;
                for j in (i + 1)..r { idx[j] = idx[j - 1] + 1; }
                moved = true;
                break;
            }
        }
        if !moved { break; }
    }
    out
}
fn __qislice<T: Clone>(v: Vec<T>, start: i64, stop: i64) -> Vec<T> {
    let len = v.len() as i64;
    let s = if start < 0 { 0 } else if start > len { len } else { start } as usize;
    let e = if stop < 0 { 0 } else if stop > len { len } else { stop } as usize;
    if s >= e { return Vec::new(); }
    v[s..e].to_vec()
}
fn __qaccumulate<T: Clone + std::ops::Add<Output = T>>(v: &[T]) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    if v.is_empty() { return out; }
    let mut acc = v[0].clone();
    out.push(acc.clone());
    for x in v.iter().skip(1) {
        acc = acc + x.clone();
        out.push(acc.clone());
    }
    out
}

// ---------------- argparse ----------------
struct QArgParser;
impl QArgParser { fn new() -> QArgParser { QArgParser } }
#[derive(Clone)]
struct QArgSpec { name: String, kind: String, default: String, flag: bool, positional: bool }
impl QArgSpec {
    fn new(name: &str, kind: &str, default: &str, flag: bool, positional: bool) -> QArgSpec {
        QArgSpec { name: name.to_string(), kind: kind.to_string(), default: default.to_string(), flag, positional }
    }
}
struct QArgs { values: HashMap<String, String> }
impl QArgs {
    fn parse(specs: &[QArgSpec]) -> QArgs {
        let argv: Vec<String> = std::env::args().skip(1).collect();
        let mut values: HashMap<String, String> = HashMap::new();
        for sp in specs { values.insert(sp.name.clone(), sp.default.clone()); }
        let mut pos_idx = 0usize;
        let mut i = 0usize;
        while i < argv.len() {
            let a = argv[i].clone();
            if a.starts_with("--") {
                let body = &a[2..];
                let (key, inline) = match body.find('=') {
                    Some(k) => (&body[..k], Some(body[k + 1..].to_string())),
                    None => (body, None),
                };
                if let Some(sp) = specs.iter().find(|sp| !sp.positional && sp.name == key) {
                    if sp.flag {
                        values.insert(sp.name.clone(), "1".to_string());
                    } else if let Some(v) = inline {
                        values.insert(sp.name.clone(), v);
                    } else if i + 1 < argv.len() {
                        i += 1;
                        values.insert(sp.name.clone(), argv[i].clone());
                    }
                }
            } else {
                let pos: Vec<&QArgSpec> = specs.iter().filter(|sp| sp.positional).collect();
                if pos_idx < pos.len() {
                    values.insert(pos[pos_idx].name.clone(), a.clone());
                    pos_idx += 1;
                }
            }
            i += 1;
        }
        QArgs { values }
    }
    fn get_str(&self, k: &str) -> String { self.values.get(k).cloned().unwrap_or_default() }
    fn get_int(&self, k: &str) -> i64 {
        self.values.get(k).map(|s| s.trim().parse::<i64>().unwrap_or_else(|_| __qraise("ValueError", format!("invalid int value for {}", k)))).unwrap_or(0)
    }
    fn get_float(&self, k: &str) -> f64 {
        self.values.get(k).map(|s| s.trim().parse::<f64>().unwrap_or_else(|_| __qraise("ValueError", format!("invalid float value for {}", k)))).unwrap_or(0.0)
    }
    fn get_bool(&self, k: &str) -> bool {
        self.values.get(k).map(|s| s == "1" || s == "true" || s == "True").unwrap_or(false)
    }
}
"##;

fn pattern_captures(p: &Pattern, out: &mut Vec<String>) {
    match p {
        Pattern::Capture(n) => out.push(n.clone()),
        Pattern::Seq(items) => {
            for it in items {
                pattern_captures(it, out);
            }
        }
        Pattern::Class { fields, .. } => {
            for (_, q) in fields {
                pattern_captures(q, out);
            }
        }
        _ => {}
    }
}
