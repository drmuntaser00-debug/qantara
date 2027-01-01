use std::collections::{HashMap, HashSet};

use crate::ast::{BinOp, BoolOp, CmpOp, Expr, FStrPart, Pattern, Stmt, UnOp};
use crate::types::{
    bind_call, collect_program, BoundArg, BoundCall, elem_type_of_iter, infer_ty, module_attr_ty, path_name,
    stmts_have_yield, ArgDefault, ClassInfo, FuncSig, MethodInfo, ModuleEnv, Ty,
};

use super::*;

impl Gen {
    pub(crate) fn gen_call(
        &mut self,
        name: &str,
        args: &[Expr],
        kwargs: &[(String, Expr)],
    ) -> Result<String, String> {
        if name == "__qantara_raise_any" {
            return Ok("panic!(\"RuntimeError: raised exception\")".to_string());
        }
        if name == "__qantara_del" {
            let mut out = String::from("{ ");
            for a in args {
                match a {
                    Expr::Index { obj, idx } => {
                        let ot = self.expr_ty(obj)?;
                        let o = self.gen_expr(obj)?;
                        let i = self.gen_expr(idx)?;
                        match ot {
                            Ty::Class(ref cn) if self.classes.get(cn).map(|c| c.methods.contains_key("__delitem__")).unwrap_or(false) => {
                                let call = self.gen_method_call(obj, "__delitem__", &[ (**idx).clone() ], &[])?;
                                out.push_str(&format!("{}; ", call));
                            }
                            Ty::Dict(_, _) | Ty::DefaultDict(_, _) | Ty::Counter(_) => {
                                out.push_str(&format!("({}).remove(&({})); ", o, i));
                            }
                            Ty::List(_) => {
                                out.push_str(&format!(
                                    "{{ let __di = {}; if __di >= 0 && (__di as usize) < ({}).len() {{ ({}).remove(__di as usize); }} }} ",
                                    i, o, o
                                ));
                            }
                            _ => return Err("del does not support this index target".to_string()),
                        }
                    }
                    Expr::Name(n) => {
                        out.push_str(&format!("let _ = &{}; ", n));
                    }
                    _ => return Err("del target is not supported here".to_string()),
                }
            }
            out.push('}');
            return Ok(out);
        }
        if name == "__qantara_slice_assign" {
            if args.len() != 4 {
                return Err("slice assignment form is invalid".to_string());
            }
            let objt = self.expr_ty(&args[0])?;
            let o = self.gen_expr(&args[0])?;
            let start_code = if matches!(&args[1], Expr::None) {
                "0usize".to_string()
            } else {
                format!("(({}) as usize)", self.gen_expr(&args[1])?)
            };
            let stop_code = if matches!(&args[2], Expr::None) {
                format!("({}).len()", o)
            } else {
                format!("(({}) as usize)", self.gen_expr(&args[2])?)
            };
            let val = self.gen_expr(&args[3])?;
            return match objt {
                Ty::List(_) => Ok(format!(
                    "{{ let __sa_v: Vec<_> = ({}).clone(); ({}).splice({}..{}, __sa_v); }}",
                    val, o, start_code, stop_code
                )),
                _ => Err("slice assignment is only supported on lists".to_string()),
            };
        } else if let Some(pd) = self.partials.get(name).cloned() {
            if name != "len" || !args.is_empty() {
                let rest = pd.params[pd.bound.len()..].to_vec();
                let parts = self.gen_args_typed(args, &rest)?;
                let mut all = pd.bound.clone();
                all.extend(parts);
                return Ok(format!("{}({})", rust_ident(&pd.fname), all.join(", ")));
            }
        }
        if let Some((module, symbol)) = self.modules.symbols.get(name).cloned() {
            if let Some(r) = self.module_call_code2(&module, &symbol, args, kwargs)? {
                return Ok(r);
            }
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
                member_ident(name),
                parts.join(", ")
            ));
        }
        match name {
            "print" => Err("print() cannot be used inside an expression".to_string()),
            "len" => {
                let t = self.expr_ty(&args[0])?;
                let a = self.gen_expr(&args[0])?;
                match t {
                    Ty::Str => Ok(format!("(({}).chars().count() as i64)", a)),
                    Ty::Tuple(ts) => Ok(format!("{}i64", ts.len())),
                    Ty::Json => Ok(format!("__qjson_len(&({}))", a)),
                    Ty::QVal => Ok(format!("__qval_len(&({}))", a)),
                    _ => Ok(format!("(({}).len() as i64)", a)),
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
                    Ty::QVal => Ok(format!("__qval_str(&({}))", a)),
                    _ => Ok(format!("__qrepr(&({}))", a)),
                }
            }
            "int" => {
                if args.len() == 2 {
                    let a = self.gen_expr(&args[0])?;
                    let b = self.gen_expr(&args[1])?;
                    return Ok(format!("__qint_parse_base(&({}), ({} as i64))", a, b));
                }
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
                    Ty::QVal => Ok(format!("__qval_to_int(&({}))", a)),
                    _ => Ok(a),
                }
            }
            "bin" | "oct" | "hex" => {
                let a = self.gen_expr(&args[0])?;
                let (base, prefix) = match name {
                    "bin" => (2, "0b"),
                    "oct" => (8, "0o"),
                    _ => (16, "0x"),
                };
                Ok(format!("__qint_base(({}) as i64, {}, \"{}\")", a, base, prefix))
            }
            "divmod" => {
                let t = self.expr_ty(&args[0])?;
                let a = self.gen_expr(&args[0])?;
                let b = self.gen_expr(&args[1])?;
                if t == Ty::Float || self.expr_ty(&args[1])? == Ty::Float {
                    Ok(format!(
                        "{{ let __da: f64 = ({} as f64); let __db: f64 = ({} as f64); if __db == 0.0 {{ __qraise(\"ZeroDivisionError\", \"float divmod()\".to_string()); }} let __dq = (__da / __db).floor(); (__dq, __qmodf(__da, __db)) }}",
                        a, b
                    ))
                } else {
                    Ok(format!(
                        "{{ let __da: i64 = ({} as i64); let __db: i64 = ({} as i64); (__qfloordiv(__da, __db), __qmod(__da, __db)) }}",
                        a, b
                    ))
                }
            }
            "pow" => {
                let t0 = self.expr_ty(&args[0])?;
                let t1 = self.expr_ty(&args[1])?;
                let a = self.gen_expr(&args[0])?;
                let b = self.gen_expr(&args[1])?;
                if args.len() == 3 {
                    let m = self.gen_expr(&args[2])?;
                    Ok(format!(
                        "__qpowmod(({}) as i64, ({}) as i64, ({}) as i64)",
                        a, b, m
                    ))
                } else if t0 == Ty::Float || t1 == Ty::Float || crate::types::is_negative_int_literal(&args[1]) {
                    Ok(format!("(({} as f64).powf({} as f64))", a, b))
                } else {
                    Ok(format!("__qpow(({}) as i64, ({}) as i64)", a, b))
                }
            }
            "reversed" => {
                let t = self.expr_ty(&args[0])?;
                let elem = elem_type_of_iter(&t)
                    .ok_or_else(|| "reversed() needs an iterable".to_string())?;
                let v = self.to_vec_expr(&args[0], &t)?;
                Ok(format!(
                    "{{ let mut __rv: Vec<{}> = {}; __rv.reverse(); __rv }}",
                    elem.rust(), v
                ))
            }
            "slice" => {
                let mut parts = Vec::new();
                for a in args {
                    let c = self.gen_expr(a)?;
                    parts.push(format!("Some(({}))", c));
                }
                let (start, stop, step) = match parts.len() {
                    1 => ("None".to_string(), parts[0].clone(), "None".to_string()),
                    2 => (parts[0].clone(), parts[1].clone(), "None".to_string()),
                    _ => (parts[0].clone(), parts[1].clone(), parts[2].clone()),
                };
                Ok(format!(
                    "QSlice {{ start: {}, stop: {}, step: {} }}",
                    start, stop, step
                ))
            }
            "dict" => {
                let t = self.expr_ty(&args[0])?;
                let v = self.to_vec_expr(&args[0], &t)?;
                if let Ty::List(inner) = &t {
                    if let Ty::Tuple(ts) = &**inner {
                        let kt = &ts[0];
                        let vt = &ts[1];
                        return Ok(format!(
                            "{{ let mut __dm: HashMap<{}, {}> = HashMap::new(); for __kv in {} {{ __dm.insert((__kv.0).clone(), (__kv.1).clone()); }} __dm }}",
                            kt.rust(), vt.rust(), v
                        ));
                    }
                }
                Err("dict() needs a list of (key, value) pairs".to_string())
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
                    Ty::QVal => Ok(format!("__qval_to_float(&({}))", a)),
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
                let start = if args.len() == 2 {
                    self.gen_expr(&args[1])?
                } else {
                    match kwargs.iter().find(|(k, _)| k == "start") {
                        Some((_, e)) => self.gen_expr(e)?,
                        None => "0i64".to_string(),
                    }
                };
                Ok(format!(
                    "{{ let __ev: Vec<{e}> = {v}; let __es: i64 = {st}; __ev.into_iter().enumerate().map(|(__i, __x)| (__es + __i as i64, __x)).collect::<Vec<(i64, {e})>>() }}",
                    e = elem.rust(),
                    v = v,
                    st = start
                ))
            }
            "zip" => {
                if args.len() < 2 || args.len() > 3 {
                    return Err("zip() supports two or three iterables".to_string());
                }
                let mut elems: Vec<Ty> = Vec::new();
                let mut vecs: Vec<String> = Vec::new();
                for a in args {
                    let t = self.expr_ty(a)?;
                    elems.push(elem_type_of_iter(&t).ok_or_else(|| "zip() needs iterables".to_string())?);
                    vecs.push(self.to_vec_expr(a, &t)?);
                }
                if elems.len() == 2 {
                    Ok(format!(
                        "{{ let __za: Vec<{ea}> = {va}; let __zb: Vec<{eb}> = {vb}; let __zn = std::cmp::min(__za.len(), __zb.len()); let mut __zc: Vec<({ea}, {eb})> = Vec::new(); for __i in 0..__zn {{ __zc.push((__za[__i].clone(), __zb[__i].clone())); }} __zc }}",
                        ea = elems[0].rust(),
                        eb = elems[1].rust(),
                        va = vecs[0],
                        vb = vecs[1]
                    ))
                } else {
                    Ok(format!(
                        "{{ let __za: Vec<{ea}> = {va}; let __zb: Vec<{eb}> = {vb}; let __zc2: Vec<{ec}> = {vc}; let __zn = std::cmp::min(__za.len(), std::cmp::min(__zb.len(), __zc2.len())); let mut __zc: Vec<({ea}, {eb}, {ec})> = Vec::new(); for __i in 0..__zn {{ __zc.push((__za[__i].clone(), __zb[__i].clone(), __zc2[__i].clone())); }} __zc }}",
                        ea = elems[0].rust(),
                        eb = elems[1].rust(),
                        ec = elems[2].rust(),
                        va = vecs[0],
                        vb = vecs[1],
                        vc = vecs[2]
                    ))
                }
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
                if t == Ty::QVal {
                    return Ok(format!("__qval_repr(&({}))", a));
                }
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
                    let (parts, pre) = self.gen_bound_muts(&sig.params, &sig.mut_params, &bound)?;
                    let call = format!("{}({})", rust_ident(name), parts.join(", "));
                    if pre.is_empty() {
                        Ok(call)
                    } else {
                        Ok(format!("{{ {} {} }}", pre.join(" "), call))
                    }
                }
                None => Err(format!("unknown function '{}'", name)),
            },
        }
    }

    pub(crate) fn key_expr_for(&mut self, key: &Expr, elem: &Ty, arg: &str) -> Result<String, String> {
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
                    Ok(format!("{}({})", rust_ident(fname), arg))
                } else {
                    match fname.as_str() {
                        "len" => {
                            if *elem == Ty::Str {
                                Ok(format!("((({}).chars().count()) as i64)", arg))
                            } else {
                                Ok(format!("((({}).len()) as i64)", arg))
                            }
                        }
                        "abs" => Ok(format!("((({}) as f64).abs())", arg)),
                        "ord" => Ok(format!("__qord(&({}))", arg)),
                        _ => Err(format!("key=: unknown function '{}'", fname)),
                    }
                }
            }
            _ => {
                if let Some(idx) = self.itemgetter_key_index(key) {
                    match elem {
                        Ty::Tuple(ts) => {
                            let i = if idx < 0 { ts.len() as i64 + idx } else { idx };
                            if i < 0 || i as usize >= ts.len() {
                                return Err("itemgetter index out of range for tuple".to_string());
                            }
                            Ok(format!("({}).{}.clone()", arg, i as usize))
                        }
                        Ty::List(_) => Ok(format!(
                            "{{ let __e = ({}).clone(); __e[__qidx(__e.len(), {})].clone() }}",
                            arg, idx
                        )),
                        _ => Err("key=: operator.itemgetter needs tuple or list elements".to_string()),
                    }
                } else {
                    Err("key= supports a lambda or a named function".to_string())
                }
            }
        }
    }

    pub(crate) fn gen_minmax(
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

    pub(crate) fn gen_sorted(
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

    pub(crate) fn gen_map_filter(&mut self, is_filter: bool, args: &[Expr]) -> Result<String, String> {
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
                                (Ty::Int, "((__p.chars().count()) as i64)".to_string())
                            } else {
                                (Ty::Int, "((__p.len()) as i64)".to_string())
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
}
