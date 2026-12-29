use std::collections::HashMap;

use crate::ast::{BinOp, CmpOp, Expr, FStrPart, Param, Pattern, Stmt, UnOp};

#[derive(Debug, Clone, PartialEq)]
pub enum ArgDefault {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArgSpec {
    pub name: String,
    pub ty: Ty,
    pub default: Option<ArgDefault>,
    pub flag: bool,
    pub positional: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ArgInfo {
    pub specs: Vec<ArgSpec>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ty {
    Int,
    Float,
    Str,
    Bool,
    Unit,
    List(Box<Ty>),
    Dict(Box<Ty>, Box<Ty>),
    Set(Box<Ty>),
    Tuple(Vec<Ty>),
    Deque(Box<Ty>),
    DefaultDict(Box<Ty>, Box<Ty>),
    Counter(Box<Ty>),
    Class(String),
    File,
    Json,
    Date,
    DateTime,
    TimeDelta,
    Match,
    Lambda,
    Path,
    CsvWriter,
    CsvDictWriter,
    Partial(String, usize),
    Hash,
    Environ,
    Stderr,
    ArgParser(ArgInfo),
    Args(ArgInfo),
}

impl Ty {
    pub fn rust(&self) -> String {
        match self {
            Ty::Int => "i64".to_string(),
            Ty::Float => "f64".to_string(),
            Ty::Str => "String".to_string(),
            Ty::Bool => "bool".to_string(),
            Ty::Unit => "()".to_string(),
            Ty::List(t) => format!("Vec<{}>", t.rust()),
            Ty::Dict(k, v) => format!("HashMap<{}, {}>", k.rust(), v.rust()),
            Ty::Set(t) => format!("BTreeSet<{}>", t.rust()),
            Ty::Tuple(ts) => {
                if ts.is_empty() {
                    "()".to_string()
                } else if ts.len() == 1 {
                    format!("({},)", ts[0].rust())
                } else {
                    let inner: Vec<String> = ts.iter().map(|t| t.rust()).collect();
                    format!("({})", inner.join(", "))
                }
            }
            Ty::Deque(t) => format!("VecDeque<{}>", t.rust()),
            Ty::DefaultDict(k, v) => format!("HashMap<{}, {}>", k.rust(), v.rust()),
            Ty::Counter(t) => format!("HashMap<{}, i64>", t.rust()),
            Ty::Class(name) => format!("Rc<RefCell<{}>>", name),
            Ty::File => "QFile".to_string(),
            Ty::Json => "QJson".to_string(),
            Ty::Date => "QDate".to_string(),
            Ty::DateTime => "QDateTime".to_string(),
            Ty::TimeDelta => "QTimeDelta".to_string(),
            Ty::Match => "QMatch".to_string(),
            Ty::Lambda => "()".to_string(),
            Ty::Path => "QPath".to_string(),
            Ty::CsvWriter => "QCsvWriter".to_string(),
            Ty::CsvDictWriter => "QCsvDictWriter".to_string(),
            Ty::Partial(_, _) => "()".to_string(),
            Ty::Hash => "QHash".to_string(),
            Ty::Environ => "QEnv".to_string(),
            Ty::Stderr => "QStderr".to_string(),
            Ty::ArgParser(_) => "QArgParser".to_string(),
            Ty::Args(_) => "QArgs".to_string(),
        }
    }

    pub fn numeric(&self) -> bool {
        matches!(self, Ty::Int | Ty::Float)
    }

    pub fn needs_clone(&self) -> bool {
        matches!(
            self,
            Ty::Str
                | Ty::List(_)
                | Ty::Dict(_, _)
                | Ty::Set(_)
                | Ty::Deque(_)
                | Ty::DefaultDict(_, _)
                | Ty::Counter(_)
                | Ty::Class(_)
                | Ty::Json
                | Ty::Match
                | Ty::Path
        ) || matches!(self, Ty::Tuple(ts) if ts.iter().any(|t| t.needs_clone()))
    }

    pub fn default_rust(&self) -> Option<String> {
        match self {
            Ty::Int => Some("0i64".to_string()),
            Ty::Float => Some("0.0".to_string()),
            Ty::Str => Some("String::new()".to_string()),
            Ty::Bool => Some("false".to_string()),
            Ty::List(_) => Some("Vec::new()".to_string()),
            Ty::Dict(_, _) | Ty::DefaultDict(_, _) | Ty::Counter(_) => {
                Some("HashMap::new()".to_string())
            }
            Ty::Set(_) => Some("BTreeSet::new()".to_string()),
            Ty::Deque(_) => Some("VecDeque::new()".to_string()),
            Ty::Json => Some("QJson::Null".to_string()),
            Ty::Path => Some("QPath::new(\".\")".to_string()),
            Ty::Tuple(ts) => {
                let mut parts = Vec::new();
                for t in ts {
                    parts.push(t.default_rust()?);
                }
                if parts.is_empty() {
                    Some("()".to_string())
                } else if parts.len() == 1 {
                    Some(format!("({},)", parts[0]))
                } else {
                    Some(format!("({})", parts.join(", ")))
                }
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum DefVal {
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
}

#[derive(Clone)]
pub struct FuncSig {
    pub params: Vec<Ty>,
    pub ret: Ty,
    pub param_names: Vec<String>,
    pub defaults: Vec<Option<DefVal>>,
    pub vararg: Option<usize>,
    pub varkw: Option<usize>,
    pub kwonly: Vec<bool>,
}

#[derive(Debug, Clone, Default)]
pub struct ModuleEnv {
    /// alias -> canonical module name
    pub aliases: HashMap<String, String>,
    /// imported name -> (canonical module, symbol)
    pub symbols: HashMap<String, (String, String)>,
}

pub const SUPPORTED_MODULES: &[&str] = &[
    "math",
    "random",
    "datetime",
    "collections",
    "json",
    "re",
    "sys",
    "os.path",
    "os",
    "itertools",
    "pathlib",
    "csv",
    "functools",
    "time",
    "statistics",
    "string",
    "hashlib",
    "base64",
    "dataclasses",
    "argparse",
];

pub const SUPPORTED_MODULES_TEXT: &str = "math, random, datetime, collections, json, re, sys, os, os.path, itertools, pathlib, csv, functools, time, statistics, string, hashlib, base64, dataclasses, argparse";

impl ModuleEnv {
    pub fn add_import(&mut self, module: &str, alias: Option<&str>) -> Result<(), String> {
        if !SUPPORTED_MODULES.contains(&module) {
            return Err(format!(
                "unsupported import '{}': supported modules are {}",
                module, SUPPORTED_MODULES_TEXT
            ));
        }
        if module == "os" {
            let key = match alias {
                Some(a) => a.to_string(),
                None => "os".to_string(),
            };
            self.aliases.insert(key, "os".to_string());
            return Ok(());
        }
        let key = match alias {
            Some(a) => a.to_string(),
            None => module.to_string(),
        };
        self.aliases.insert(key, module.to_string());
        Ok(())
    }

    pub fn add_from(
        &mut self,
        module: &str,
        names: &[(String, Option<String>)],
    ) -> Result<(), String> {
        if !SUPPORTED_MODULES.contains(&module) {
            return Err(format!(
                "unsupported import '{}': supported modules are {}",
                module, SUPPORTED_MODULES_TEXT
            ));
        }
        for (n, alias) in names {
            let local = alias.clone().unwrap_or_else(|| n.clone());
            self.symbols
                .insert(local, (module.to_string(), n.clone()));
        }
        Ok(())
    }

    /// Resolve a call path that may start with a from-imported name, e.g. "datetime.datetime.now".
    pub fn resolve_call(&self, path: &str) -> Option<(String, String)> {
        if let Some(r) = self.resolve(path) {
            return Some(r);
        }
        let mut parts = path.splitn(2, '.');
        let root = parts.next().unwrap_or("");
        let rest = parts.next().unwrap_or("");
        if let Some((module, symbol)) = self.symbols.get(root) {
            let full_symbol = if rest.is_empty() {
                symbol.clone()
            } else {
                format!("{}.{}", symbol, rest)
            };
            return Some((module.clone(), full_symbol));
        }
        None
    }

    /// Resolve a dotted path like "math.sqrt" or "os.path.join" to (module, symbol).
    pub fn resolve(&self, path: &str) -> Option<(String, String)> {
        let mut best: Option<(&str, &str)> = None;
        for (alias, canonical) in &self.aliases {
            if path == *alias {
                let cand = (alias.as_str(), "");
                if best.map(|(k, _)| k.len() < alias.len()).unwrap_or(true) {
                    best = Some(cand);
                }
            } else if path.starts_with(alias.as_str()) && path[alias.len()..].starts_with('.') {
                let rest = &path[alias.len() + 1..];
                if best.map(|(k, _)| k.len() < alias.len()).unwrap_or(true) {
                    best = Some((alias.as_str(), rest));
                }
            }
            let _ = canonical;
        }
        let (alias, rest) = best?;
        let canonical = self.aliases.get(alias)?.clone();
        if canonical == "os" && rest.starts_with("path.") {
            return Some(("os.path".to_string(), rest[5..].to_string()));
        }
        if canonical == "os" && rest == "path" {
            return Some(("os".to_string(), "path".to_string()));
        }
        Some((canonical, rest.to_string()))
    }
}

#[derive(Debug, Clone)]
pub struct MethodDef {
    pub name: String,
    pub params: Vec<String>,
    pub defaults: Vec<Option<DefVal>>,
    pub vararg: Option<usize>,
    pub varkw: Option<usize>,
    pub kwonly: Vec<bool>,
    pub body: Vec<Stmt>,
    pub is_property: bool,
}

#[derive(Debug, Clone)]
pub struct MethodInfo {
    pub params: Vec<Ty>,
    pub ret: Ty,
    pub mutates: bool,
    pub is_static: bool,
    pub is_property: bool,
    pub def: MethodDef,
}

#[derive(Debug, Clone)]
pub struct ClassInfo {
    pub name: String,
    pub base: Option<String>,
    pub field_order: Vec<String>,
    pub fields: Vec<(String, Ty)>,
    pub methods: HashMap<String, MethodInfo>,
    pub init_params: Vec<String>,
    pub init_args: Vec<Ty>,
    pub init_defaults: Vec<Option<DefVal>>,
    pub init_vararg: Option<usize>,
    pub init_varkw: Option<usize>,
    pub init_kwonly: Vec<bool>,
    pub field_inits: Vec<(String, Expr)>,
    pub own_methods: Vec<String>,
    pub consts: Vec<(String, Ty, Expr)>,
}

pub struct ProgramInfo {
    pub funcs: HashMap<String, FuncSig>,
    pub classes: HashMap<String, ClassInfo>,
    pub modules: ModuleEnv,
    pub class_order: Vec<String>,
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

pub fn annotation_ty(annot: &str) -> Result<Ty, String> {
    match annot {
        "int" => Ok(Ty::Int),
        "float" => Ok(Ty::Float),
        "str" => Ok(Ty::Str),
        "bool" => Ok(Ty::Bool),
        other => Err(format!(
            "unsupported type annotation '{}' (supported: int, float, str, bool)",
            other
        )),
    }
}

pub fn parse_arg_spec(args: &[Expr], kwargs: &[(String, Expr)]) -> Result<ArgSpec, String> {
    if args.is_empty() {
        return Err("add_argument() needs an argument name".to_string());
    }
    let raw_name = match &args[0] {
        Expr::Str(s) => s.clone(),
        _ => return Err("add_argument() name must be a string literal".to_string()),
    };
    let positional = !raw_name.starts_with('-');
    let name = raw_name.trim_start_matches('-').to_string();
    if name.is_empty() || name.contains('-') {
        return Err(format!("unsupported argument name '{}'", raw_name));
    }
    let mut ty: Option<Ty> = None;
    let mut default: Option<ArgDefault> = None;
    let mut flag = false;
    for (k, v) in kwargs {
        match k.as_str() {
            "type" => {
                let tname = match v {
                    Expr::Name(n) => n.clone(),
                    _ => return Err("add_argument(type=...) must be int, str, float or bool".to_string()),
                };
                ty = Some(match tname.as_str() {
                    "int" => Ty::Int,
                    "str" => Ty::Str,
                    "float" => Ty::Float,
                    "bool" => Ty::Bool,
                    _ => return Err(format!("unsupported add_argument type '{}'", tname)),
                });
            }
            "default" => {
                default = Some(match v {
                    Expr::Str(x) => ArgDefault::Str(x.clone()),
                    Expr::Int(n) => ArgDefault::Int(*n),
                    Expr::Float(f) => ArgDefault::Float(*f),
                    Expr::Bool(b) => ArgDefault::Bool(*b),
                    _ => return Err("add_argument(default=...) must be a literal".to_string()),
                });
            }
            "action" => {
                match v {
                    Expr::Str(s) if s == "store_true" => flag = true,
                    _ => return Err("add_argument(action=...) only supports store_true".to_string()),
                }
            }
            other => return Err(format!("add_argument() keyword '{}' is not supported", other)),
        }
    }
    if flag && ty.is_none() {
        ty = Some(Ty::Bool);
    }
    if ty.is_none() {
        if let Some(d) = &default {
            ty = Some(match d {
                ArgDefault::Str(_) => Ty::Str,
                ArgDefault::Int(_) => Ty::Int,
                ArgDefault::Float(_) => Ty::Float,
                ArgDefault::Bool(_) => Ty::Bool,
            });
        } else {
            ty = Some(Ty::Str);
        }
    }
    let t = ty.unwrap();
    if let Some(d) = &default {
        let ok = matches!(
            (&t, d),
            (Ty::Str, ArgDefault::Str(_))
                | (Ty::Int, ArgDefault::Int(_))
                | (Ty::Float, ArgDefault::Float(_))
                | (Ty::Bool, ArgDefault::Bool(_))
        );
        if !ok {
            return Err(format!("add_argument default does not match type for '{}'", name));
        }
    }
    Ok(ArgSpec { name, ty: t, default, flag, positional })
}

fn find_super_method(
    classes: &HashMap<String, ClassInfo>,
    cname: &str,
    mname: &str,
) -> Result<(String, MethodInfo), String> {
    let mut cur = classes
        .get(cname)
        .and_then(|i| i.base.clone())
        .ok_or_else(|| "super() is only valid in a class that has a base class".to_string())?;
    let mut guard = 0usize;
    loop {
        guard += 1;
        if guard > 64 {
            return Err("cyclic class inheritance".to_string());
        }
        let info = classes
            .get(&cur)
            .ok_or_else(|| format!("unknown class '{}'", cur))?;
        if info.own_methods.iter().any(|x| x == mname) {
            if let Some(m) = info.methods.get(mname) {
                return Ok((cur, m.clone()));
            }
        }
        match &info.base {
            Some(b) => cur = b.clone(),
            None => {
                return Err(format!(
                    "super().{}() was not found in any base class of '{}'",
                    mname, cname
                ))
            }
        }
    }
}

pub fn is_builtin_exception(name: &str) -> bool {
    matches!(
        name,
        "Exception"
            | "ValueError"
            | "KeyError"
            | "IndexError"
            | "TypeError"
            | "ZeroDivisionError"
            | "RuntimeError"
            | "OverflowError"
            | "NotImplementedError"
            | "AttributeError"
            | "FileNotFoundError"
            | "OSError"
            | "StopIteration"
            | "ArithmeticError"
            | "LookupError"
            | "NameError"
    )
}

pub fn elem_type_of_iter(t: &Ty) -> Option<Ty> {
    match t {
        Ty::List(inner) => Some((**inner).clone()),
        Ty::Set(inner) => Some((**inner).clone()),
        Ty::Deque(inner) => Some((**inner).clone()),
        Ty::Str => Some(Ty::Str),
        Ty::Dict(k, _) => Some((**k).clone()),
        Ty::DefaultDict(k, _) => Some((**k).clone()),
        Ty::Counter(k) => Some((**k).clone()),
        Ty::File => Some(Ty::Str),
        _ => None,
    }
}

fn need_args(name: &str, args: &[Expr], n: usize) -> Result<(), String> {
    if args.len() != n {
        Err(format!("{}() expects {} argument(s), got {}", name, n, args.len()))
    } else {
        Ok(())
    }
}

fn no_kwargs(name: &str, kwargs: &[(String, Expr)]) -> Result<(), String> {
    if !kwargs.is_empty() {
        Err(format!("{}() does not support keyword arguments here", name))
    } else {
        Ok(())
    }
}

pub fn def_val_of(e: &Expr) -> Result<DefVal, String> {
    match e {
        Expr::Int(n) => Ok(DefVal::Int(*n)),
        Expr::Float(f) => Ok(DefVal::Float(*f)),
        Expr::Str(s) => Ok(DefVal::Str(s.clone())),
        Expr::Bool(b) => Ok(DefVal::Bool(*b)),
        Expr::Unary { op: UnOp::Neg, e } => match &**e {
            Expr::Int(n) => Ok(DefVal::Int(-*n)),
            Expr::Float(f) => Ok(DefVal::Float(-*f)),
            _ => Err(
                "default argument values must be simple literals (int, float, str, bool)"
                    .to_string(),
            ),
        },
        _ => Err(
            "default argument values must be simple literals (int, float, str, bool)".to_string(),
        ),
    }
}

pub fn def_val_ty(d: &DefVal) -> Ty {
    match d {
        DefVal::Int(_) => Ty::Int,
        DefVal::Float(_) => Ty::Float,
        DefVal::Str(_) => Ty::Str,
        DefVal::Bool(_) => Ty::Bool,
    }
}

pub fn def_val_to_expr(d: &DefVal) -> Expr {
    match d {
        DefVal::Int(n) => Expr::Int(*n),
        DefVal::Float(f) => Expr::Float(*f),
        DefVal::Str(s) => Expr::Str(s.clone()),
        DefVal::Bool(b) => Expr::Bool(*b),
    }
}

pub enum BoundArg {
    One(Expr),
    Many(Vec<Expr>),
    Kw(Vec<(String, Expr)>, Ty),
}

pub struct BoundCall {
    pub slots: Vec<BoundArg>,
}

#[allow(clippy::too_many_arguments)]
pub fn bind_call(
    ctx: &str,
    param_names: &[String],
    params: &[Ty],
    defaults: &[Option<DefVal>],
    vararg: Option<usize>,
    varkw: Option<usize>,
    kwonly: &[bool],
    args: &[Expr],
    kwargs: &[(String, Expr)],
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> Result<BoundCall, String> {
    let n = params.len();
    let is_kwonly = |i: usize| kwonly.get(i).copied().unwrap_or(false);
    let mut slots: Vec<Option<Expr>> = vec![None; n];
    let mut extras: Vec<Expr> = Vec::new();
    let mut kw_pairs: Vec<(String, Expr)> = Vec::new();
    let mut i_arg = 0usize;
    for a in args {
        while i_arg < n
            && (Some(i_arg) == vararg || Some(i_arg) == varkw || is_kwonly(i_arg))
        {
            i_arg += 1;
        }
        if i_arg < n {
            slots[i_arg] = Some(a.clone());
            i_arg += 1;
        } else if vararg.is_some() {
            extras.push(a.clone());
        } else {
            let fixed_n = (0..n)
                .filter(|i| Some(*i) != vararg && Some(*i) != varkw && !is_kwonly(*i))
                .count();
            return Err(format!(
                "{} expects at most {} argument(s), got {}",
                ctx,
                fixed_n,
                args.len()
            ));
        }
    }
    for (k, v) in kwargs {
        let found = (0..n).find(|i| {
            Some(*i) != vararg
                && Some(*i) != varkw
                && param_names.get(*i).map(|x| x == k).unwrap_or(false)
        });
        if let Some(j) = found {
            if slots[j].is_some() {
                return Err(format!(
                    "{}: multiple values for argument '{}'",
                    ctx, k
                ));
            }
            slots[j] = Some(v.clone());
        } else if varkw.is_some() {
            kw_pairs.push((k.clone(), v.clone()));
        } else {
            return Err(format!(
                "{} got an unexpected keyword argument '{}'",
                ctx, k
            ));
        }
    }
    let mut out: Vec<BoundArg> = Vec::with_capacity(n);
    for i in 0..n {
        if Some(i) == vararg {
            out.push(BoundArg::Many(extras.clone()));
            continue;
        }
        if Some(i) == varkw {
            let mut kt: Option<Ty> = None;
            for (_, v) in &kw_pairs {
                let t = infer_ty(v, env, funcs, classes, modules)?;
                match &kt {
                    Some(prev) if *prev != t => {
                        return Err(format!(
                            "{}: **kwargs values must share one type, got {:?} and {:?}",
                            ctx, prev, t
                        ));
                    }
                    _ => kt = Some(t),
                }
            }
            let kt = kt.unwrap_or_else(|| params[i].clone());
            if kt != params[i] {
                return Err(format!(
                    "{}: **kwargs values have type {:?}, expected {:?}",
                    ctx, kt, params[i]
                ));
            }
            out.push(BoundArg::Kw(kw_pairs.clone(), kt));
            continue;
        }
        let e = match &slots[i] {
            Some(e) => e.clone(),
            None => {
                if let Some(Some(d)) = defaults.get(i) {
                    def_val_to_expr(d)
                } else if is_kwonly(i) {
                    return Err(format!(
                        "{} is missing required keyword-only argument '{}'",
                        ctx, param_names[i]
                    ));
                } else {
                    return Err(format!(
                        "{} is missing required argument '{}'",
                        ctx, param_names[i]
                    ));
                }
            }
        };
        let t = infer_ty(&e, env, funcs, classes, modules)?;
        if t != params[i] {
            return Err(format!(
                "argument '{}' to {} has type {:?}, expected {:?}",
                param_names[i], ctx, t, params[i]
            ));
        }
        out.push(BoundArg::One(e));
    }
    if let Some(vi) = vararg {
        let vt = &params[vi];
        for a in &extras {
            let t = infer_ty(a, env, funcs, classes, modules)?;
            if t != *vt {
                return Err(format!(
                    "extra argument to {} has type {:?}, expected {:?} (all *{} values must share one type)",
                    ctx, t, vt, param_names[vi]
                ));
            }
        }
    }
    Ok(BoundCall { slots: out })
}

fn key_fn_ty(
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
        _ => Err("key= supports a lambda or a named function".to_string()),
    }
}

fn infer_lambda_body(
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

fn arith_kind(t: &Ty) -> Option<Ty> {
    match t {
        Ty::Int | Ty::Bool => Some(Ty::Int),
        Ty::Float => Some(Ty::Float),
        _ => None,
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
            if let Some(t) = env.get(n) {
                return Ok(t.clone());
            }
            if let Some((module, symbol)) = modules.symbols.get(n) {
                if let Ok(t) = module_attr_ty(module, symbol) {
                    return Ok(t);
                }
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
                        let ok = sp.is_empty()
                            || sp == "d"
                            || sp == "s"
                            || (sp.starts_with('.')
                                && sp.ends_with('f')
                                && sp[1..sp.len() - 1].chars().all(|c| c.is_ascii_digit())
                                && sp.len() > 2);
                        if !ok {
                            return Err(format!(
                                "unsupported f-string format spec ':{}' (supported: :.Nf, :d, :s)",
                                sp
                            ));
                        }
                        if sp.ends_with('f') && !t.numeric() {
                            return Err("f-string ':f' format needs a number".to_string());
                        }
                        if sp == "d" && t != Ty::Int {
                            return Err("f-string ':d' format needs an int".to_string());
                        }
                    }
                }
            }
            Ok(Ty::Str)
        }
        Expr::Bin { op, l, r } => {
            let a = infer_ty(l, env, funcs, classes, modules)?;
            let b = infer_ty(r, env, funcs, classes, modules)?;
            match op {
                BinOp::Div => {
                    if a == Ty::Path && (b == Ty::Str || b == Ty::Path) {
                        Ok(Ty::Path)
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
                        if a == Ty::Float || b == Ty::Float {
                            Ok(Ty::Float)
                        } else {
                            Ok(Ty::Int)
                        }
                    } else {
                        Err("power ** needs numbers".to_string())
                    }
                }
                BinOp::Add => {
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
                        _ => Err("bitwise operators are only supported on sets of the same type".to_string()),
                    }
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
                    if t == Ty::Bool {
                        Ok(Ty::Int)
                    } else if t.numeric() {
                        Ok(t)
                    } else {
                        Err("unary minus needs a number".to_string())
                    }
                }
            }
        }
        Expr::Compare { op, l, r } => match op {
            CmpOp::Is | CmpOp::IsNot => {
                let other = if matches!(&**r, Expr::None) {
                    l
                } else if matches!(&**l, Expr::None) {
                    r
                } else {
                    return Err(
                        "'is' / 'is not' is only supported against None in this subset".to_string(),
                    );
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
                        if lt != **inner {
                            return Err("'in' list element type mismatch".to_string());
                        }
                    }
                    Ty::Set(inner) => {
                        if lt != **inner {
                            return Err("'in' set element type mismatch".to_string());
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
                        let ordered = (a.numeric() && b.numeric())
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
                return Err("empty list literal is not supported yet (add at least one item)".to_string());
            }
            let first = infer_ty(&items[0], env, funcs, classes, modules)?;
            if first == Ty::Unit {
                return Err("list items have no value".to_string());
            }
            for it in &items[1..] {
                let t = infer_ty(it, env, funcs, classes, modules)?;
                if t != first {
                    return Err("list items have different types".to_string());
                }
            }
            Ok(Ty::List(Box::new(first)))
        }
        Expr::Set(items) => {
            if items.is_empty() {
                return Err("empty set literal is not supported yet (add at least one item)".to_string());
            }
            let first = infer_ty(&items[0], env, funcs, classes, modules)?;
            if first == Ty::Unit {
                return Err("set items have no value".to_string());
            }
            if !matches!(first, Ty::Int | Ty::Str | Ty::Bool) {
                return Err("sets only support int, string or bool items".to_string());
            }
            for it in &items[1..] {
                let t = infer_ty(it, env, funcs, classes, modules)?;
                if t != first {
                    return Err("set items have different types".to_string());
                }
            }
            Ok(Ty::Set(Box::new(first)))
        }
        Expr::Tuple(items) => {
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
                return Err(
                    "empty dict literal is not supported yet (add at least one key)".to_string(),
                );
            }
            let (k0, v0) = &pairs[0];
            let kt = infer_ty(k0, env, funcs, classes, modules)?;
            if kt != Ty::Str && kt != Ty::Int {
                return Err("dict keys must be strings or ints in this subset".to_string());
            }
            let vt = infer_ty(v0, env, funcs, classes, modules)?;
            if vt == Ty::Unit {
                return Err("dict value has no value".to_string());
            }
            for (k, v) in &pairs[1..] {
                let k2 = infer_ty(k, env, funcs, classes, modules)?;
                if k2 != kt {
                    return Err("dict keys have different types".to_string());
                }
                let v2 = infer_ty(v, env, funcs, classes, modules)?;
                if v2 != vt {
                    return Err("dict values have different types".to_string());
                }
            }
            Ok(Ty::Dict(Box::new(kt), Box::new(vt)))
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
            lenv.insert(var.clone(), elem_ty);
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
                    if i != *k {
                        return Err("dict key type mismatch".to_string());
                    }
                    Ok(*v)
                }
                Ty::DefaultDict(k, v) => {
                    if i != *k {
                        return Err("defaultdict key type mismatch".to_string());
                    }
                    Ok(*v)
                }
                Ty::Counter(k) => {
                    if i != *k {
                        return Err("counter key type mismatch".to_string());
                    }
                    Ok(Ty::Int)
                }
                Ty::Str => {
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
                Ty::Json => match i {
                    Ty::Str | Ty::Int => Ok(Ty::Json),
                    _ => Err("json index must be a string key or int index".to_string()),
                },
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
                    _ => Err(format!("Path has no attribute '{}' in this subset", name)),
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

pub fn module_attr_ty(module: &str, symbol: &str) -> Result<Ty, String> {
    match (module, symbol) {
        ("math", "pi") | ("math", "e") | ("math", "tau") => Ok(Ty::Float),
        ("sys", "argv") => Ok(Ty::List(Box::new(Ty::Str))),
        ("sys", "stderr") => Ok(Ty::Stderr),
        ("os", "environ") => Ok(Ty::Environ),
        ("os.path", "sep") | ("os.path", "pathsep") => Ok(Ty::Str),
        ("string", "ascii_letters")
        | ("string", "ascii_lowercase")
        | ("string", "ascii_uppercase")
        | ("string", "digits")
        | ("string", "punctuation")
        | ("string", "whitespace")
        | ("string", "hexdigits") => Ok(Ty::Str),
        _ => Err(format!(
            "unsupported attribute '{}' on module '{}'",
            symbol, module
        )),
    }
}

pub fn module_call_ty(
    module: &str,
    symbol: &str,
    args: &[Expr],
    kwargs: &[(String, Expr)],
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> Result<Ty, String> {
    let symbol = if module == "datetime" {
        symbol.strip_prefix("datetime.").unwrap_or(symbol)
    } else {
        symbol
    };
    let arg = |i: usize| -> Result<Ty, String> {
        let a = args
            .get(i)
            .ok_or_else(|| format!("{}.{}() is missing argument {}", module, symbol, i + 1))?;
        infer_ty(a, env, funcs, classes, modules)
    };
    match module {
        "math" => {
            no_kwargs(&format!("math.{}", symbol), kwargs)?;
            match symbol {
                "sqrt" | "sin" | "cos" | "tan" | "exp" | "fabs" => {
                    need_args(symbol, args, 1)?;
                    let t = arg(0)?;
                    if !t.numeric() {
                        return Err(format!("math.{}() needs a number", symbol));
                    }
                    Ok(Ty::Float)
                }
                "log" => {
                    if args.is_empty() || args.len() > 2 {
                        return Err("math.log() takes 1 or 2 arguments".to_string());
                    }
                    let t = arg(0)?;
                    if !t.numeric() {
                        return Err("math.log() needs a number".to_string());
                    }
                    if args.len() == 2 && !arg(1)?.numeric() {
                        return Err("math.log() base must be a number".to_string());
                    }
                    Ok(Ty::Float)
                }
                "pow" => {
                    need_args(symbol, args, 2)?;
                    if !arg(0)?.numeric() || !arg(1)?.numeric() {
                        return Err("math.pow() needs numbers".to_string());
                    }
                    Ok(Ty::Float)
                }
                "floor" | "ceil" => {
                    need_args(symbol, args, 1)?;
                    if !arg(0)?.numeric() {
                        return Err(format!("math.{}() needs a number", symbol));
                    }
                    Ok(Ty::Int)
                }
                "gcd" | "lcm" => {
                    need_args(symbol, args, 2)?;
                    if arg(0)? != Ty::Int || arg(1)? != Ty::Int {
                        return Err(format!("math.{}() needs two integers", symbol));
                    }
                    Ok(Ty::Int)
                }
                "factorial" => {
                    need_args(symbol, args, 1)?;
                    if arg(0)? != Ty::Int {
                        return Err("math.factorial() needs an integer".to_string());
                    }
                    Ok(Ty::Int)
                }
                "isnan" => {
                    need_args(symbol, args, 1)?;
                    if !arg(0)?.numeric() {
                        return Err("math.isnan() needs a number".to_string());
                    }
                    Ok(Ty::Bool)
                }
                _ => Err(format!("math.{}() is not supported yet", symbol)),
            }
        }
        "random" => {
            no_kwargs(&format!("random.{}", symbol), kwargs)?;
            match symbol {
                "random" => {
                    need_args(symbol, args, 0)?;
                    Ok(Ty::Float)
                }
                "randint" => {
                    need_args(symbol, args, 2)?;
                    if arg(0)? != Ty::Int || arg(1)? != Ty::Int {
                        return Err("random.randint() needs integer bounds".to_string());
                    }
                    Ok(Ty::Int)
                }
                "choice" => {
                    need_args(symbol, args, 1)?;
                    let t = arg(0)?;
                    match t {
                        Ty::List(inner) | Ty::Deque(inner) => Ok(*inner),
                        Ty::Tuple(ts) if !ts.is_empty() => {
                            if ts.iter().all(|x| *x == ts[0]) {
                                Ok(ts[0].clone())
                            } else {
                                Err("random.choice() needs a sequence with one element type".to_string())
                            }
                        }
                        _ => Err("random.choice() needs a list".to_string()),
                    }
                }
                "shuffle" => {
                    need_args(symbol, args, 1)?;
                    let t = arg(0)?;
                    if !matches!(t, Ty::List(_)) {
                        return Err("random.shuffle() needs a list".to_string());
                    }
                    Ok(Ty::Unit)
                }
                "seed" => {
                    need_args(symbol, args, 1)?;
                    if arg(0)? != Ty::Int {
                        return Err("random.seed() needs an integer".to_string());
                    }
                    Ok(Ty::Unit)
                }
                _ => Err(format!("random.{}() is not supported yet", symbol)),
            }
        }
        "datetime" => match symbol {
            "now" | "utcnow" => {
                need_args(symbol, args, 0)?;
                Ok(Ty::DateTime)
            }
            "today" => {
                need_args(symbol, args, 0)?;
                Ok(Ty::Date)
            }
            "date" => {
                if kwargs.is_empty() && args.len() == 3 {
                    for i in 0..3 {
                        if arg(i)? != Ty::Int {
                            return Err("date() needs integer year, month, day".to_string());
                        }
                    }
                    Ok(Ty::Date)
                } else {
                    Err("date() takes exactly 3 integer arguments (year, month, day)".to_string())
                }
            }
            "datetime" => {
                if !kwargs.is_empty() {
                    return Err("datetime() does not support keyword arguments here".to_string());
                }
                if args.len() < 3 || args.len() > 6 {
                    return Err("datetime() takes 3 to 6 integer arguments".to_string());
                }
                for i in 0..args.len() {
                    if arg(i)? != Ty::Int {
                        return Err("datetime() arguments must be integers".to_string());
                    }
                }
                Ok(Ty::DateTime)
            }
            "timedelta" => {
                let mut day_ty: Option<Ty> = None;
                if kwargs.len() == 1 && args.is_empty() {
                    if kwargs[0].0 == "days" || kwargs[0].0 == "seconds" {
                        let t = infer_ty(&kwargs[0].1, env, funcs, classes, modules)?;
                        if t != Ty::Int {
                            return Err("timedelta() needs integer values".to_string());
                        }
                        day_ty = Some(Ty::Int);
                    } else {
                        return Err(format!(
                            "timedelta keyword '{}' is not supported (use days=)",
                            kwargs[0].0
                        ));
                    }
                } else if kwargs.is_empty() && args.len() == 1 {
                    if arg(0)? != Ty::Int {
                        return Err("timedelta() needs integer days".to_string());
                    }
                    day_ty = Some(Ty::Int);
                } else if kwargs.is_empty() && args.is_empty() {
                    day_ty = Some(Ty::Int);
                } else {
                    return Err("timedelta() supports timedelta(days=N) only".to_string());
                }
                if day_ty.is_none() {
                    return Err("timedelta() supports timedelta(days=N) only".to_string());
                }
                Ok(Ty::TimeDelta)
            }
            _ => Err(format!("datetime.{}() is not supported yet", symbol)),
        },
        "collections" => match symbol {
            "Counter" => {
                no_kwargs("Counter", kwargs)?;
                need_args("Counter", args, 1)?;
                let t = arg(0)?;
                match t {
                    Ty::List(inner) => Ok(Ty::Counter(inner)),
                    Ty::Str => Ok(Ty::Counter(Box::new(Ty::Str))),
                    Ty::Set(inner) => Ok(Ty::Counter(inner)),
                    _ => Err("Counter() needs a list, set or string".to_string()),
                }
            }
            "defaultdict" => {
                no_kwargs("defaultdict", kwargs)?;
                need_args("defaultdict", args, 1)?;
                let factory = match &args[0] {
                    Expr::Name(n) => n.clone(),
                    _ => {
                        return Err(
                            "defaultdict() needs a simple type like int, str or list".to_string()
                        )
                    }
                };
                let vty = match factory.as_str() {
                    "int" => Ty::Int,
                    "float" => Ty::Float,
                    "str" => Ty::Str,
                    "bool" => Ty::Bool,
                    "list" => Ty::List(Box::new(Ty::Int)),
                    _ => {
                        return Err(
                            "defaultdict() only supports int, float, str, bool or list".to_string()
                        )
                    }
                };
                Ok(Ty::DefaultDict(Box::new(Ty::Str), Box::new(vty)))
            }
            "deque" => {
                no_kwargs("deque", kwargs)?;
                if args.is_empty() {
                    Ok(Ty::Deque(Box::new(Ty::Int)))
                } else if args.len() == 1 {
                    let t = arg(0)?;
                    match t {
                        Ty::List(inner) => Ok(Ty::Deque(inner)),
                        _ => Err("deque() needs a list argument".to_string()),
                    }
                } else {
                    Err("deque() takes at most 1 argument".to_string())
                }
            }
            _ => Err(format!("collections.{} is not supported yet", symbol)),
        },
        "json" => {
            match symbol {
                "dumps" => {
                    need_args("json.dumps", args, 1)?;
                    for (k, v) in kwargs {
                        if k == "indent" {
                            if infer_ty(v, env, funcs, classes, modules)? != Ty::Int {
                                return Err("json.dumps(indent=...) needs an int".to_string());
                            }
                        } else {
                            return Err(format!("json.dumps() keyword '{}' is not supported", k));
                        }
                    }
                    let t = arg(0)?;
                    match t {
                        Ty::Int
                        | Ty::Float
                        | Ty::Str
                        | Ty::Bool
                        | Ty::Json
                        | Ty::List(_)
                        | Ty::Dict(_, _)
                        | Ty::DefaultDict(_, _)
                        | Ty::Counter(_) => Ok(Ty::Str),
                        _ => Err("json.dumps() does not support this value type".to_string()),
                    }
                }
                "loads" => {
                    no_kwargs("json.loads", kwargs)?;
                    need_args("json.loads", args, 1)?;
                    if arg(0)? != Ty::Str {
                        return Err("json.loads() needs a string".to_string());
                    }
                    Ok(Ty::Json)
                }
                "load" => {
                    no_kwargs("json.load", kwargs)?;
                    need_args("json.load", args, 1)?;
                    if arg(0)? != Ty::File {
                        return Err("json.load() needs a file opened for reading".to_string());
                    }
                    Ok(Ty::Json)
                }
                "dump" => {
                    no_kwargs("json.dump", kwargs)?;
                    need_args("json.dump", args, 2)?;
                    let t = arg(0)?;
                    let ok = matches!(
                        t,
                        Ty::Int
                            | Ty::Float
                            | Ty::Str
                            | Ty::Bool
                            | Ty::Json
                            | Ty::List(_)
                            | Ty::Dict(_, _)
                            | Ty::DefaultDict(_, _)
                            | Ty::Counter(_)
                    );
                    if !ok {
                        return Err("json.dump() does not support this value type".to_string());
                    }
                    if arg(1)? != Ty::File {
                        return Err("json.dump() needs a file opened for writing".to_string());
                    }
                    Ok(Ty::Unit)
                }
                _ => Err(format!("json.{}() is not supported yet", symbol)),
            }
        }
        "re" => {
            no_kwargs(&format!("re.{}", symbol), kwargs)?;
            match symbol {
                "findall" => {
                    need_args("re.findall", args, 2)?;
                    if arg(0)? != Ty::Str || arg(1)? != Ty::Str {
                        return Err("re.findall() needs two strings".to_string());
                    }
                    Ok(Ty::List(Box::new(Ty::Str)))
                }
                "search" | "match" => {
                    need_args(symbol, args, 2)?;
                    if arg(0)? != Ty::Str || arg(1)? != Ty::Str {
                        return Err(format!("re.{}() needs two strings", symbol));
                    }
                    Ok(Ty::Match)
                }
                "finditer" => {
                    need_args("re.finditer", args, 2)?;
                    if arg(0)? != Ty::Str || arg(1)? != Ty::Str {
                        return Err("re.finditer() needs two strings".to_string());
                    }
                    Ok(Ty::List(Box::new(Ty::Match)))
                }
                "sub" => {
                    if args.len() < 3 || args.len() > 4 {
                        return Err("re.sub() takes 3 or 4 arguments".to_string());
                    }
                    for i in 0..3 {
                        if arg(i)? != Ty::Str {
                            return Err("re.sub() first three arguments must be strings".to_string());
                        }
                    }
                    if args.len() == 4 && arg(3)? != Ty::Int {
                        return Err("re.sub() count must be an integer".to_string());
                    }
                    Ok(Ty::Str)
                }
                "split" => {
                    if args.len() < 2 || args.len() > 3 {
                        return Err("re.split() takes 2 or 3 arguments".to_string());
                    }
                    if arg(0)? != Ty::Str || arg(1)? != Ty::Str {
                        return Err("re.split() needs two strings".to_string());
                    }
                    if args.len() == 3 && arg(2)? != Ty::Int {
                        return Err("re.split() maxsplit must be an integer".to_string());
                    }
                    Ok(Ty::List(Box::new(Ty::Str)))
                }
                _ => Err(format!("re.{}() is not supported yet", symbol)),
            }
        }
        "sys" => {
            no_kwargs(&format!("sys.{}", symbol), kwargs)?;
            match symbol {
                "exit" => {
                    if args.len() > 1 {
                        return Err("sys.exit() takes at most one argument".to_string());
                    }
                    if !args.is_empty() && arg(0)? != Ty::Int {
                        return Err("sys.exit() needs an integer code".to_string());
                    }
                    Ok(Ty::Unit)
                }
                "stderr.write" => {
                    need_args("sys.stderr.write", args, 1)?;
                    if arg(0)? != Ty::Str {
                        return Err("sys.stderr.write() needs a string".to_string());
                    }
                    Ok(Ty::Unit)
                }
                _ => Err(format!("sys.{}() is not supported", symbol)),
            }
        }
        "os.path" => {
            no_kwargs(&format!("os.path.{}", symbol), kwargs)?;
            match symbol {
                "join" => {
                    if args.is_empty() {
                        return Err("os.path.join() needs at least one argument".to_string());
                    }
                    for i in 0..args.len() {
                        if arg(i)? != Ty::Str {
                            return Err("os.path.join() arguments must be strings".to_string());
                        }
                    }
                    Ok(Ty::Str)
                }
                "exists" => {
                    need_args("os.path.exists", args, 1)?;
                    if arg(0)? != Ty::Str {
                        return Err("os.path.exists() needs a string path".to_string());
                    }
                    Ok(Ty::Bool)
                }
                "basename" | "dirname" | "abspath" => {
                    need_args(symbol, args, 1)?;
                    if arg(0)? != Ty::Str {
                        return Err(format!("os.path.{}() needs a string path", symbol));
                    }
                    Ok(Ty::Str)
                }
                "isfile" | "isdir" => {
                    need_args(symbol, args, 1)?;
                    if arg(0)? != Ty::Str {
                        return Err(format!("os.path.{}() needs a string path", symbol));
                    }
                    Ok(Ty::Bool)
                }
                "splitext" => {
                    need_args(symbol, args, 1)?;
                    if arg(0)? != Ty::Str {
                        return Err("os.path.splitext() needs a string path".to_string());
                    }
                    Ok(Ty::Tuple(vec![Ty::Str, Ty::Str]))
                }
                _ => Err(format!("os.path.{}() is not supported yet", symbol)),
            }
        }
        "itertools" => {
            no_kwargs(&format!("itertools.{}", symbol), kwargs)?;
            match symbol {
                "chain" => {
                    if args.len() < 2 {
                        return Err("itertools.chain() needs at least two iterables".to_string());
                    }
                    let first_iter = arg(0)?;
                    let elem = elem_type_of_iter(&first_iter)
                        .ok_or_else(|| "itertools.chain() needs iterables".to_string())?;
                    for i in 1..args.len() {
                        let t = arg(i)?;
                        let e = elem_type_of_iter(&t)
                            .ok_or_else(|| "itertools.chain() needs iterables".to_string())?;
                        if e != elem {
                            return Err("itertools.chain() iterables must share an element type".to_string());
                        }
                    }
                    Ok(Ty::List(Box::new(elem)))
                }
                "product" => {
                    need_args("itertools.product", args, 2)?;
                    let a = arg(0)?;
                    let b = arg(1)?;
                    let ea = elem_type_of_iter(&a)
                        .ok_or_else(|| "itertools.product() needs iterables".to_string())?;
                    let eb = elem_type_of_iter(&b)
                        .ok_or_else(|| "itertools.product() needs iterables".to_string())?;
                    Ok(Ty::List(Box::new(Ty::Tuple(vec![ea, eb]))))
                }
                "combinations" => {
                    need_args("itertools.combinations", args, 2)?;
                    let it = arg(0)?;
                    let elem = elem_type_of_iter(&it)
                        .ok_or_else(|| "itertools.combinations() needs an iterable".to_string())?;
                    let r = match &args[1] {
                        Expr::Int(n) => *n,
                        _ => return Err("itertools.combinations() needs a literal int r".to_string()),
                    };
                    if r < 2 || r > 3 {
                        return Err("itertools.combinations() supports r = 2 or 3 in this subset".to_string());
                    }
                    Ok(Ty::List(Box::new(Ty::Tuple(vec![elem; r as usize]))))
                }
                "accumulate" => {
                    need_args("itertools.accumulate", args, 1)?;
                    let it = arg(0)?;
                    let elem = elem_type_of_iter(&it)
                        .ok_or_else(|| "itertools.accumulate() needs an iterable".to_string())?;
                    if !elem.numeric() {
                        return Err("itertools.accumulate() supports lists of numbers".to_string());
                    }
                    Ok(Ty::List(Box::new(elem)))
                }
                "repeat" => {
                    if args.len() != 2 {
                        return Err("itertools.repeat() needs (value, times)".to_string());
                    }
                    let t = arg(0)?;
                    if arg(1)? != Ty::Int {
                        return Err("itertools.repeat() times must be an int".to_string());
                    }
                    Ok(Ty::List(Box::new(t)))
                }
                "islice" => {
                    if args.len() != 2 && args.len() != 3 {
                        return Err("itertools.islice() takes (iterable, stop) or (iterable, start, stop)".to_string());
                    }
                    let it = arg(0)?;
                    let elem = elem_type_of_iter(&it)
                        .ok_or_else(|| "itertools.islice() needs an iterable".to_string())?;
                    for i in 1..args.len() {
                        if arg(i)? != Ty::Int {
                            return Err("itertools.islice() bounds must be ints".to_string());
                        }
                    }
                    Ok(Ty::List(Box::new(elem)))
                }
                "groupby" => {
                    if args.len() != 1 {
                        return Err("itertools.groupby() takes one iterable".to_string());
                    }
                    let it = arg(0)?;
                    let elem = elem_type_of_iter(&it)
                        .ok_or_else(|| "itertools.groupby() needs an iterable".to_string())?;
                    if !matches!(elem, Ty::Int | Ty::Str | Ty::Bool) {
                        return Err("itertools.groupby() supports lists of int, str or bool".to_string());
                    }
                    Ok(Ty::List(Box::new(Ty::Tuple(vec![elem.clone(), Ty::List(Box::new(elem))]))))
                }
                _ => Err(format!("itertools.{}() is not supported yet", symbol)),
            }
        }
        "pathlib" => {
            no_kwargs("pathlib.Path", kwargs)?;
            match symbol {
                "Path" => {
                    need_args("Path", args, 1)?;
                    match arg(0)? {
                        Ty::Str | Ty::Path => Ok(Ty::Path),
                        _ => Err("Path() needs a string or another Path".to_string()),
                    }
                }
                _ => Err(format!("pathlib.{} is not supported yet", symbol)),
            }
        }
        "csv" => {
            match symbol {
                "reader" | "DictReader" => {
                    no_kwargs(&format!("csv.{}", symbol), kwargs)?;
                    need_args("csv.reader", args, 1)?;
                    if arg(0)? != Ty::File {
                        return Err("csv.reader() needs a file opened for reading".to_string());
                    }
                    if symbol == "DictReader" {
                        return Ok(Ty::List(Box::new(Ty::Dict(Box::new(Ty::Str), Box::new(Ty::Str)))));
                    }
                    Ok(Ty::List(Box::new(Ty::List(Box::new(Ty::Str)))))
                }
                "writer" => {
                    no_kwargs("csv.writer", kwargs)?;
                    need_args("csv.writer", args, 1)?;
                    if arg(0)? != Ty::File {
                        return Err("csv.writer() needs a file opened for writing".to_string());
                    }
                    Ok(Ty::CsvWriter)
                }
                "DictWriter" => {
                    if args.is_empty() || args.len() > 2 {
                        return Err("csv.DictWriter() takes (file, fieldnames)".to_string());
                    }
                    if arg(0)? != Ty::File {
                        return Err("csv.DictWriter() needs a file opened for writing".to_string());
                    }
                    let fields_arg: Option<&Expr> = if args.len() == 2 {
                        Some(&args[1])
                    } else {
                        kwargs.iter().find(|(k, _)| k == "fieldnames").map(|(_, v)| v)
                    };
                    for (k, _) in kwargs {
                        if k != "fieldnames" {
                            return Err(format!("csv.DictWriter() keyword '{}' is not supported", k));
                        }
                    }
                    let fa = fields_arg.ok_or_else(|| "csv.DictWriter() needs fieldnames".to_string())?;
                    match infer_ty(fa, env, funcs, classes, modules)? {
                        Ty::List(inner) if *inner == Ty::Str => {}
                        _ => return Err("csv.DictWriter() fieldnames must be a list of strings".to_string()),
                    }
                    Ok(Ty::CsvDictWriter)
                }
                _ => Err(format!("csv.{} is not supported yet", symbol)),
            }
        }
        "functools" => match symbol {
            "reduce" => {
                if !kwargs.is_empty() {
                    return Err("reduce() does not support keyword arguments".to_string());
                }
                if args.len() < 2 || args.len() > 3 {
                    return Err("functools.reduce() takes 2 or 3 arguments".to_string());
                }
                let it = arg(1)?;
                let elem = elem_type_of_iter(&it)
                    .ok_or_else(|| "functools.reduce() needs an iterable".to_string())?;
                match &args[0] {
                    Expr::Lambda { params, body } => {
                        if params.len() != 2 {
                            return Err("reduce() lambda needs two parameters".to_string());
                        }
                        let out = infer_lambda_body(
                            params,
                            body,
                            &[elem.clone(), elem.clone()],
                            env,
                            funcs,
                            classes,
                            modules,
                        )?;
                        if out != elem {
                            return Err(
                                "reduce() lambda must return the same type as the list items"
                                    .to_string(),
                            );
                        }
                    }
                    Expr::Name(fname) => {
                        let sig = funcs
                            .get(fname)
                            .ok_or_else(|| format!("reduce(): unknown function '{}'", fname))?;
                        if sig.params.len() != 2
                            || sig.params[0] != elem
                            || sig.params[1] != elem
                            || sig.ret != elem
                        {
                            return Err(format!(
                                "reduce() needs a two-argument function {} ({:?}, {:?}) -> {:?}",
                                fname, elem, elem, elem
                            ));
                        }
                    }
                    _ => {
                        return Err(
                            "reduce() needs a lambda or the name of a top-level function"
                                .to_string(),
                        )
                    }
                }
                if args.len() == 3 && arg(2)? != elem {
                    return Err("reduce() initial value type does not match".to_string());
                }
                Ok(elem)
            }
            "partial" => {
                no_kwargs("partial", kwargs)?;
                need_args("partial", args, 2)?;
                let fname = match &args[0] {
                    Expr::Name(n) => n.clone(),
                    _ => {
                        return Err(
                            "functools.partial() needs the name of a top-level function"
                                .to_string(),
                        )
                    }
                };
                let sig = funcs
                    .get(&fname)
                    .ok_or_else(|| format!("partial(): unknown function '{}'", fname))?;
                if sig.params.len() != 2 {
                    return Err(
                        "functools.partial() supports two-argument functions only".to_string(),
                    );
                }
                let a0 = arg(1)?;
                if a0 != sig.params[0] {
                    return Err(format!(
                        "partial() argument has type {:?}, expected {:?}",
                        a0, sig.params[0]
                    ));
                }
                Ok(Ty::Partial(fname, 1))
            }
            _ => Err(format!("functools.{} is not supported yet", symbol)),
        },
        "time" => {
            no_kwargs(&format!("time.{}", symbol), kwargs)?;
            match symbol {
                "sleep" => {
                    need_args("time.sleep", args, 1)?;
                    if !arg(0)?.numeric() {
                        return Err("time.sleep() needs a number of seconds".to_string());
                    }
                    Ok(Ty::Unit)
                }
                "time" | "monotonic" | "perf_counter" => {
                    need_args(symbol, args, 0)?;
                    Ok(Ty::Float)
                }
                _ => Err(format!("time.{}() is not supported yet", symbol)),
            }
        }
        "statistics" => {
            no_kwargs(&format!("statistics.{}", symbol), kwargs)?;
            match symbol {
                "mean" | "median" | "stdev" => {
                    need_args(symbol, args, 1)?;
                    let t = arg(0)?;
                    match t {
                        Ty::List(inner) | Ty::Set(inner) | Ty::Deque(inner) => {
                            if !inner.numeric() {
                                return Err(format!(
                                    "statistics.{}() needs a list of numbers",
                                    symbol
                                ));
                            }
                            Ok(Ty::Float)
                        }
                        _ => Err(format!("statistics.{}() needs a list of numbers", symbol)),
                    }
                }
                _ => Err(format!("statistics.{}() is not supported yet", symbol)),
            }
        }
        "argparse" => {
            no_kwargs(&format!("argparse.{}", symbol), kwargs)?;
            match symbol {
                "ArgumentParser" => {
                    need_args("ArgumentParser", args, 0)?;
                    Ok(Ty::ArgParser(ArgInfo::default()))
                }
                _ => Err(format!("argparse.{}() is not supported yet", symbol)),
            }
        }
        "hashlib" => {
            no_kwargs(&format!("hashlib.{}", symbol), kwargs)?;
            match symbol {
                "sha256" | "md5" => {
                    need_args(symbol, args, 1)?;
                    if arg(0)? != Ty::Str {
                        return Err(format!("hashlib.{}() needs a string", symbol));
                    }
                    Ok(Ty::Hash)
                }
                _ => Err(format!("hashlib.{}() is not supported yet", symbol)),
            }
        }
        "base64" => {
            no_kwargs(&format!("base64.{}", symbol), kwargs)?;
            match symbol {
                "b64encode" | "b64decode" => {
                    need_args(symbol, args, 1)?;
                    if arg(0)? != Ty::Str {
                        return Err(format!("base64.{}() needs a string", symbol));
                    }
                    Ok(Ty::Str)
                }
                _ => Err(format!("base64.{}() is not supported yet", symbol)),
            }
        }
        "os" => match symbol {
            "getcwd" => {
                need_args("os.getcwd", args, 0)?;
                Ok(Ty::Str)
            }
            "listdir" => {
                if args.len() > 1 {
                    return Err("os.listdir() takes at most one argument".to_string());
                }
                if args.len() == 1 {
                    let pt = arg(0)?;
                    if pt != Ty::Str && pt != Ty::Path {
                        return Err("os.listdir() needs a path string".to_string());
                    }
                }
                Ok(Ty::List(Box::new(Ty::Str)))
            }
            "makedirs" => {
                if args.len() != 1 {
                    return Err("os.makedirs() takes a path".to_string());
                }
                let pt = arg(0)?;
                if pt != Ty::Str && pt != Ty::Path {
                    return Err("os.makedirs() needs a path string".to_string());
                }
                for (k, v) in kwargs {
                    match k.as_str() {
                        "exist_ok" => {
                            if infer_ty(v, env, funcs, classes, modules)? != Ty::Bool {
                                return Err("makedirs(exist_ok=...) needs a bool".to_string());
                            }
                        }
                        other => {
                            return Err(format!(
                                "os.makedirs() keyword '{}' is not supported",
                                other
                            ))
                        }
                    }
                }
                Ok(Ty::Unit)
            }
            "remove" => {
                need_args("os.remove", args, 1)?;
                let pt = arg(0)?;
                if pt != Ty::Str && pt != Ty::Path {
                    return Err("os.remove() needs a path string".to_string());
                }
                Ok(Ty::Unit)
            }
            "environ.get" => {
                if args.is_empty() || args.len() > 2 {
                    return Err("os.environ.get() takes 1 or 2 arguments".to_string());
                }
                if arg(0)? != Ty::Str {
                    return Err("os.environ.get() needs a string key".to_string());
                }
                if args.len() == 2 && arg(1)? != Ty::Str {
                    return Err("os.environ.get() default must be a string".to_string());
                }
                Ok(Ty::Str)
            }
            _ => Err(format!("os.{}() is not supported yet", symbol)),
        },
        _ => Err(format!("unsupported module '{}'", module)),
    }
}

fn method_call_ty(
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
                if arg(0)? != **inner {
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
                if arg(0)? != **inner {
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
                if arg(0)? != Ty::Int || arg(1)? != **inner {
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
                            match v {
                                Expr::Lambda { params, body } => {
                                    let kt = infer_lambda_body(
                                        params,
                                        &**body,
                                        &[(**inner).clone()],
                                        env,
                                        funcs,
                                        classes,
                                        modules,
                                    )?;
                                    if !matches!(kt, Ty::Int | Ty::Float | Ty::Str) {
                                        return Err("sort key must return int, float or str".to_string());
                                    }
                                }
                                _ => return Err("sort(key=...) only supports a lambda".to_string()),
                            }
                        }
                        other => return Err(format!("sort() keyword '{}' is not supported", other)),
                    }
                }
                let _ = has_key;
                match &**inner {
                    Ty::Int | Ty::Float | Ty::Str | Ty::Tuple(_) => Ok(Ty::Unit),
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
                if args.len() != 2 {
                    return Err("get() needs a key and a default value in this subset".to_string());
                }
                if arg(0)? != **k {
                    return Err("get() key type mismatch".to_string());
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
            _ => Err(format!("method '{}' is not supported on date", name)),
        },
        Ty::Path => match name {
            "read_text" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Str)
            }
            "write_text" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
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
            "glob" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != Ty::Str {
                    return Err("glob() pattern must be a string".to_string());
                }
                Ok(Ty::List(Box::new(Ty::Path)))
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
        other => Err(format!("method '{}' is not supported on {:?}", name, other)),
    }
}

fn call_ty(
    name: &str,
    args: &[Expr],
    kwargs: &[(String, Expr)],
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> Result<Ty, String> {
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
                | Ty::Json => Ok(Ty::Int),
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
            need_args(name, args, 1)?;
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            match t {
                Ty::Int | Ty::Float | Ty::Bool | Ty::Str | Ty::Json => Ok(Ty::Int),
                _ => Err("int() supports int, float, bool, str or json values".to_string()),
            }
        }
        "float" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 1)?;
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            match t {
                Ty::Int | Ty::Float | Ty::Bool | Ty::Str | Ty::Json => Ok(Ty::Float),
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
            if !matches!(elem, Ty::Int | Ty::Float | Ty::Str) {
                return Err("sorted() is only supported for numbers and strings".to_string());
            }
            Ok(Ty::List(Box::new(elem)))
        }
        "enumerate" => {
            no_kwargs(name, kwargs)?;
            need_args(name, args, 1)?;
            let t = infer_ty(&args[0], env, funcs, classes, modules)?;
            let elem = elem_type_of_iter(&t)
                .ok_or_else(|| "enumerate() needs a list, set, tuple or string".to_string())?;
            Ok(Ty::List(Box::new(Ty::Tuple(vec![Ty::Int, elem]))))
        }
        "zip" => {
            no_kwargs(name, kwargs)?;
            if args.len() != 2 {
                return Err("zip() supports exactly two iterables".to_string());
            }
            let ta = infer_ty(&args[0], env, funcs, classes, modules)?;
            let tb = infer_ty(&args[1], env, funcs, classes, modules)?;
            let ea = elem_type_of_iter(&ta)
                .ok_or_else(|| "zip() needs iterables".to_string())?;
            let eb = elem_type_of_iter(&tb)
                .ok_or_else(|| "zip() needs iterables".to_string())?;
            Ok(Ty::List(Box::new(Ty::Tuple(vec![ea, eb]))))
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

// ---------------------------------------------------------------------------
// Program-wide collection: function signatures, class info, imports.
// ---------------------------------------------------------------------------

struct RawClass {
    name: String,
    base: Option<String>,
    init_params: Vec<String>,
    init_defaults: Vec<Option<DefVal>>,
    init_vararg: Option<usize>,
    init_varkw: Option<usize>,
    init_kwonly: Vec<bool>,
    init_inits: Vec<(String, Expr)>,
    super_call: Option<Vec<Expr>>,
    init_own: bool,
    methods: Vec<MethodDef>,
    static_methods: Vec<MethodDef>,
    consts: Vec<(String, Expr)>,
}

fn collect_pattern_captures(
    p: &Pattern,
    t: &Ty,
    classes: &HashMap<String, ClassInfo>,
    env: &mut HashMap<String, Ty>,
) {
    match p {
        Pattern::Capture(n) => {
            env.insert(n.clone(), t.clone());
        }
        Pattern::Seq(items) => match t {
            Ty::List(inner) => {
                for it in items {
                    collect_pattern_captures(it, inner, classes, env);
                }
            }
            Ty::Tuple(ts) => {
                for (i, it) in items.iter().enumerate() {
                    if let Some(et) = ts.get(i) {
                        collect_pattern_captures(it, et, classes, env);
                    }
                }
            }
            _ => {}
        },
        Pattern::Class { name, fields } => {
            if let Ty::Class(cname) = t {
                if let Some(info) = classes.get(cname).or_else(|| classes.get(name)) {
                    for (f, q) in fields {
                        if let Some((_, ft)) = info.fields.iter().find(|(n, _)| n == f) {
                            collect_pattern_captures(q, ft, classes, env);
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

struct Scan<'a> {
    funcs: &'a HashMap<String, FuncSig>,
    classes: &'a HashMap<String, ClassInfo>,
    modules: &'a ModuleEnv,
    func_calls: HashMap<String, Vec<Option<Ty>>>,
    ctor_calls: HashMap<String, Vec<Option<Ty>>>,
    method_calls: HashMap<(String, String), Vec<Option<Ty>>>,
    func_kws: HashMap<String, Vec<Option<Ty>>>,
    ctor_kws: HashMap<String, Vec<Option<Ty>>>,
    method_kws: HashMap<(String, String), Vec<Option<Ty>>>,
}

impl<'a> Scan<'a> {
    fn ty(&self, e: &Expr, env: &HashMap<String, Ty>) -> Option<Ty> {
        infer_ty(e, env, self.funcs, self.classes, self.modules).ok()
    }

    fn walk_expr(&mut self, e: &Expr, env: &HashMap<String, Ty>) {
        match e {
            Expr::Call { name, args, kwargs } => {
                let tys: Vec<Option<Ty>> = args.iter().map(|a| self.ty(a, env)).collect();
                let kwtys: Vec<Option<Ty>> = kwargs.iter().map(|(_, v)| self.ty(v, env)).collect();
                if self.classes.contains_key(name) {
                    if let Some(info) = self.classes.get(name).cloned() {
                        let n = info.init_args.len();
                        let mut slots: Vec<Option<Ty>> = vec![None; n];
                        let mut i_arg = 0usize;
                        for t in &tys {
                            while i_arg < n
                                && (Some(i_arg) == info.init_vararg
                                    || Some(i_arg) == info.init_varkw
                                    || info.init_kwonly.get(i_arg).copied().unwrap_or(false))
                            {
                                i_arg += 1;
                            }
                            if i_arg < n {
                                slots[i_arg] = t.clone();
                                i_arg += 1;
                            } else if let Some(vi) = info.init_vararg {
                                slots[vi] = t.clone();
                            }
                        }
                        let mut kw_left: Vec<Option<Ty>> = Vec::new();
                        for ((k, _), t) in kwargs.iter().zip(kwtys.iter()) {
                            let j = (0..n).find(|i| {
                                Some(*i) != info.init_vararg
                                    && Some(*i) != info.init_varkw
                                    && info.init_params.get(*i).map(|x| x == k).unwrap_or(false)
                            });
                            if let Some(j) = j {
                                slots[j] = t.clone();
                            } else if info.init_varkw.is_some() {
                                kw_left.push(t.clone());
                            }
                        }
                        let entry = self
                            .ctor_calls
                            .entry(name.clone())
                            .or_insert_with(|| vec![None; n]);
                        if entry.len() < n {
                            entry.resize(n, None);
                        }
                        for i in 0..n {
                            if entry[i].is_none() {
                                entry[i] = slots[i].clone();
                            }
                        }
                        if info.init_varkw.is_some() {
                            self.ctor_kws.entry(name.clone()).or_default().extend(kw_left);
                        }
                    }
                } else if let Some(sig) = self.funcs.get(name).cloned() {
                    let n = sig.params.len();
                    let mut slots: Vec<Option<Ty>> = vec![None; n];
                    let mut i_arg = 0usize;
                    for t in &tys {
                        while i_arg < n
                            && (Some(i_arg) == sig.vararg
                                || Some(i_arg) == sig.varkw
                                || sig.kwonly.get(i_arg).copied().unwrap_or(false))
                        {
                            i_arg += 1;
                        }
                        if i_arg < n {
                            slots[i_arg] = t.clone();
                            i_arg += 1;
                        } else if let Some(vi) = sig.vararg {
                            slots[vi] = t.clone();
                        }
                    }
                    let mut kw_left: Vec<Option<Ty>> = Vec::new();
                    for ((k, _), t) in kwargs.iter().zip(kwtys.iter()) {
                        let j = (0..n).find(|i| {
                            Some(*i) != sig.vararg
                                && Some(*i) != sig.varkw
                                && sig.param_names.get(*i).map(|x| x == k).unwrap_or(false)
                        });
                        if let Some(j) = j {
                            slots[j] = t.clone();
                        } else if sig.varkw.is_some() {
                            kw_left.push(t.clone());
                        }
                    }
                    if let Some(prev) = self.func_calls.get(name) {
                        for i in 0..slots.len().min(prev.len()) {
                            if slots[i].is_none() {
                                slots[i] = prev[i].clone();
                            }
                        }
                    }
                    self.func_calls.insert(name.clone(), slots);
                    if sig.varkw.is_some() {
                        self.func_kws.entry(name.clone()).or_default().extend(kw_left);
                    }
                }
                for a in args {
                    self.walk_expr(a, env);
                }
                for (_, v) in kwargs {
                    self.walk_expr(v, env);
                }
            }
            Expr::MethodCall { obj, name, args, kwargs } => {
                let recv_class: Option<String> = if let Some(Ty::Class(cname)) = self.ty(obj, env) {
                    Some(cname)
                } else if let Expr::Name(cn) = &**obj {
                    if !env.contains_key(cn) {
                        Some(cn.clone())
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(cname) = recv_class {
                    let mi = self
                        .classes
                        .get(&cname)
                        .and_then(|info| info.methods.get(name))
                        .cloned();
                    if let Some(mi) = mi {
                        let tys: Vec<Option<Ty>> = args.iter().map(|a| self.ty(a, env)).collect();
                        let kwtys: Vec<Option<Ty>> =
                            kwargs.iter().map(|(_, v)| self.ty(v, env)).collect();
                        let n = mi.params.len();
                        let mut slots: Vec<Option<Ty>> = vec![None; n];
                        let mut i_arg = 0usize;
                        for t in &tys {
                            while i_arg < n
                                && (Some(i_arg) == mi.def.vararg
                                    || Some(i_arg) == mi.def.varkw
                                    || mi.def.kwonly.get(i_arg).copied().unwrap_or(false))
                            {
                                i_arg += 1;
                            }
                            if i_arg < n {
                                slots[i_arg] = t.clone();
                                i_arg += 1;
                            } else if let Some(vi) = mi.def.vararg {
                                slots[vi] = t.clone();
                            }
                        }
                        let mut kw_left: Vec<Option<Ty>> = Vec::new();
                        for ((k, _), t) in kwargs.iter().zip(kwtys.iter()) {
                            let j = (0..n).find(|i| {
                                Some(*i) != mi.def.vararg
                                    && Some(*i) != mi.def.varkw
                                    && mi.def.params.get(*i).map(|x| x == k).unwrap_or(false)
                            });
                            if let Some(j) = j {
                                slots[j] = t.clone();
                            } else if mi.def.varkw.is_some() {
                                kw_left.push(t.clone());
                            }
                        }
                        let key = (cname.clone(), name.clone());
                        let entry = self
                            .method_calls
                            .entry(key.clone())
                            .or_insert_with(|| vec![None; n]);
                        if entry.len() < n {
                            entry.resize(n, None);
                        }
                        for i in 0..n {
                            if slots[i].is_some() {
                                entry[i] = slots[i].clone();
                            }
                        }
                        if mi.def.varkw.is_some() {
                            self.method_kws.entry(key).or_default().extend(kw_left);
                        }
                    }
                }
                self.walk_expr(obj, env);
                for a in args {
                    self.walk_expr(a, env);
                }
                for (_, v) in kwargs {
                    self.walk_expr(v, env);
                }
            }
            Expr::Bin { l, r, .. } | Expr::BoolOp { l, r, .. } | Expr::Compare { l, r, .. } => {
                self.walk_expr(l, env);
                self.walk_expr(r, env);
            }
            Expr::Unary { e, .. } => self.walk_expr(e, env),
            Expr::Attr { obj, .. } => self.walk_expr(obj, env),
            Expr::List(items) | Expr::Tuple(items) | Expr::Set(items) => {
                for it in items {
                    self.walk_expr(it, env);
                }
            }
            Expr::Dict(pairs) => {
                for (k, v) in pairs {
                    self.walk_expr(k, env);
                    self.walk_expr(v, env);
                }
            }
            Expr::Index { obj, idx } => {
                self.walk_expr(obj, env);
                self.walk_expr(idx, env);
            }
            Expr::Slice { obj, start, stop, step } => {
                self.walk_expr(obj, env);
                if let Some(x) = start {
                    self.walk_expr(x, env);
                }
                if let Some(x) = stop {
                    self.walk_expr(x, env);
                }
                if let Some(x) = step {
                    self.walk_expr(x, env);
                }
            }
            Expr::ListComp { elem, var, iter, cond } => {
                let is_range = matches!(&**iter, Expr::Call { name, kwargs, .. } if name == "range" && kwargs.is_empty());
                if is_range {
                    if let Expr::Call { args, .. } = &**iter {
                        for a in args { self.walk_expr(a, env); }
                    }
                } else {
                    self.walk_expr(iter, env);
                }
                let mut lenv = env.clone();
                if is_range {
                    lenv.insert(var.clone(), Ty::Int);
                } else if let Some(t) = self.ty(iter, env).and_then(|x| elem_type_of_iter(&x)) {
                    lenv.insert(var.clone(), t);
                }
                self.walk_expr(elem, &lenv);
                if let Some(c) = cond {
                    self.walk_expr(c, &lenv);
                }
            }
            Expr::FStr(parts) => {
                for p in parts {
                    if let FStrPart::Expr { expr, .. } = p {
                        self.walk_expr(expr, env);
                    }
                }
            }
            Expr::Lambda { .. } | Expr::Int(_) | Expr::Float(_) | Expr::Str(_)
            | Expr::Bool(_) | Expr::None | Expr::Name(_) => {}
        }
    }

    fn walk_stmts(
        &mut self,
        stmts: &[Stmt],
        env: &mut HashMap<String, Ty>,
        class: Option<&str>,
    ) {
        for s in stmts {
            match s {
                Stmt::Assign { name, value } => {
                    self.walk_expr(value, env);
                    if let Some(t) = self.ty(value, env) {
                        env.insert(name.clone(), t);
                    }
                }
                Stmt::TupleAssign { targets, value } => {
                    self.walk_expr(value, env);
                    if let Some(Ty::Tuple(ts)) = self.ty(value, env) {
                        if ts.len() == targets.len() {
                            for (n, t) in targets.iter().zip(ts.iter()) {
                                env.insert(n.clone(), t.clone());
                            }
                        }
                    }
                }
                Stmt::AttrAssign { obj, value, .. } => {
                    self.walk_expr(obj, env);
                    self.walk_expr(value, env);
                }
                Stmt::IndexAssign { obj, idx, value } => {
                    self.walk_expr(obj, env);
                    self.walk_expr(idx, env);
                    self.walk_expr(value, env);
                }
                Stmt::AugAssign { target, value, .. } => {
                    self.walk_expr(target, env);
                    self.walk_expr(value, env);
                    if let Expr::Name(n) = target {
                        if !env.contains_key(n) {
                            if let Some(t) = self.ty(value, env) {
                                env.insert(n.clone(), t);
                            }
                        }
                    }
                }
                Stmt::If { cond, body, orelse } => {
                    self.walk_expr(cond, env);
                    let mut e1 = env.clone();
                    self.walk_stmts(body, &mut e1, class);
                    let mut e2 = env.clone();
                    self.walk_stmts(orelse, &mut e2, class);
                }
                Stmt::While { cond, body } => {
                    self.walk_expr(cond, env);
                    let mut e1 = env.clone();
                    self.walk_stmts(body, &mut e1, class);
                }
                Stmt::ForRange { var, start, end, step, body } => {
                    self.walk_expr(start, env);
                    self.walk_expr(end, env);
                    if let Some(st) = step {
                        self.walk_expr(st, env);
                    }
                    let mut e1 = env.clone();
                    e1.insert(var.clone(), Ty::Int);
                    self.walk_stmts(body, &mut e1, class);
                }
                Stmt::ForIn { vars, iter, body } => {
                    self.walk_expr(iter, env);
                    let iter_ty = self.ty(iter, env);
                    let elem = iter_ty.as_ref().and_then(elem_type_of_iter);
                    let mut e1 = env.clone();
                    if vars.len() == 1 {
                        if let Some(t) = elem {
                            e1.insert(vars[0].clone(), t);
                        }
                    } else if let Some(Ty::Tuple(ts)) = elem {
                        if ts.len() == vars.len() {
                            for (n, t) in vars.iter().zip(ts.iter()) {
                                e1.insert(n.clone(), t.clone());
                            }
                        }
                    }
                    self.walk_stmts(body, &mut e1, class);
                }
                Stmt::FuncDef { name, params, body, .. } => {
                    let mut fenv: HashMap<String, Ty> = HashMap::new();
                    if let Some(sig) = self.funcs.get(name) {
                        for (p, t) in params.iter().zip(sig.params.iter()) {
                            let pt = if p.vararg {
                                Ty::List(Box::new(t.clone()))
                            } else if p.varkw {
                                Ty::Dict(Box::new(Ty::Str), Box::new(t.clone()))
                            } else {
                                t.clone()
                            };
                            fenv.insert(p.name.clone(), pt);
                        }
                    }
                    self.walk_stmts(body, &mut fenv, None);
                }
                Stmt::ClassDef { name, body, .. } => {
                    let mut cenv: HashMap<String, Ty> = HashMap::new();
                    cenv.insert("self".to_string(), Ty::Class(name.clone()));
                    let info_opt = self.classes.get(name).cloned();
                    if let Some(info) = info_opt {
                        for m in body {
                            if let Stmt::FuncDef { name: mname, params, body: mbody, .. } = m {
                                let mut menv = cenv.clone();
                                if mname == "__init__" {
                                    for (p, t) in params.iter().skip(1).zip(info.init_args.iter()) {
                                        let pt = if p.vararg {
                                            Ty::List(Box::new(t.clone()))
                                        } else {
                                            t.clone()
                                        };
                                        menv.insert(p.name.clone(), pt);
                                    }
                                } else if let Some(mi) = info.methods.get(mname) {
                                    let skip = if mi.is_static { 0 } else { 1 };
                                    for (p, t) in params.iter().skip(skip).zip(mi.params.iter()) {
                                        let pt = if p.vararg {
                                            Ty::List(Box::new(t.clone()))
                                        } else {
                                            t.clone()
                                        };
                                        menv.insert(p.name.clone(), pt);
                                    }
                                }
                                self.walk_stmts(mbody, &mut menv, Some(name.as_str()));
                            }
                        }
                    }
                }
                Stmt::Match { subject, cases } => {
                    self.walk_expr(subject, env);
                    let st = self.ty(subject, env);
                    for c in cases {
                        let mut e2 = env.clone();
                        if let Some(t) = &st {
                            for p in &c.patterns {
                                collect_pattern_captures(p, t, self.classes, &mut e2);
                            }
                        }
                        if let Some(g) = &c.guard {
                            self.walk_expr(g, &e2);
                        }
                        self.walk_stmts(&c.body, &mut e2, class);
                    }
                }
                Stmt::Return(Some(e)) => self.walk_expr(e, env),
                Stmt::Return(None) | Stmt::Break | Stmt::Continue | Stmt::Pass => {}
                Stmt::ExprStmt(e) => {
                    if let Expr::MethodCall { obj, name, args, kwargs } = e {
                        if name == "add_argument" {
                            if let Expr::Name(pvar) = &**obj {
                                if let Some(Ty::ArgParser(info)) = env.get(pvar).cloned() {
                                    if let Ok(sp) = parse_arg_spec(args, kwargs) {
                                        let mut ni = info.clone();
                                        ni.specs.push(sp);
                                        env.insert(pvar.clone(), Ty::ArgParser(ni));
                                    }
                                }
                            }
                        }
                    }
                    self.walk_expr(e, env);
                }
                Stmt::Import { .. } | Stmt::FromImport { .. } => {}
                Stmt::Try { body, handlers, orelse, finally } => {
                    let mut e1 = env.clone();
                    self.walk_stmts(body, &mut e1, class);
                    for h in handlers {
                        let mut e2 = env.clone();
                        if let Some(n) = &h.name {
                            e2.insert(n.clone(), Ty::Str);
                        }
                        self.walk_stmts(&h.body, &mut e2, class);
                    }
                    let mut e4 = env.clone();
                    self.walk_stmts(orelse, &mut e4, class);
                    let mut e3 = env.clone();
                    self.walk_stmts(finally, &mut e3, class);
                }
                Stmt::Raise { msg, .. } => {
                    if let Some(m) = msg {
                        self.walk_expr(m, env);
                    }
                }
                Stmt::Yield(e) => self.walk_expr(e, env),
                Stmt::AnnAssign { name, annot, default } => {
                    if let Some(d) = default {
                        self.walk_expr(d, env);
                    }
                    if let Ok(t) = annotation_ty(annot) {
                        env.insert(name.clone(), t);
                    }
                }
                Stmt::With { path, mode, as_name, body } => {
                    self.walk_expr(path, env);
                    if let Some(m) = mode {
                        self.walk_expr(m, env);
                    }
                    let mut e1 = env.clone();
                    e1.insert(as_name.clone(), Ty::File);
                    self.walk_stmts(body, &mut e1, class);
                }
                Stmt::Assert(e) => self.walk_expr(e, env),
            }
        }
    }
}

pub fn stmts_have_yield(stmts: &[Stmt]) -> bool {
    for s in stmts {
        match s {
            Stmt::Yield(_) => return true,
            Stmt::If { body, orelse, .. } => {
                if stmts_have_yield(body) || stmts_have_yield(orelse) {
                    return true;
                }
            }
            Stmt::While { body, .. } => {
                if stmts_have_yield(body) { return true; }
            }
            Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => {
                if stmts_have_yield(body) { return true; }
            }
            Stmt::Try { body, handlers, orelse, finally } => {
                if stmts_have_yield(body)
                    || stmts_have_yield(orelse)
                    || stmts_have_yield(finally)
                {
                    return true;
                }
                for h in handlers {
                    if stmts_have_yield(&h.body) { return true; }
                }
            }
            Stmt::Match { cases, .. } => {
                for c in cases {
                    if stmts_have_yield(&c.body) { return true; }
                }
            }
            Stmt::With { body, .. } => {
                if stmts_have_yield(body) { return true; }
            }
            _ => {}
        }
    }
    false
}

pub fn stmts_have_return(stmts: &[Stmt]) -> bool {
    for s in stmts {
        match s {
            Stmt::Return(_) => return true,
            Stmt::If { body, orelse, .. } => {
                if stmts_have_return(body) || stmts_have_return(orelse) {
                    return true;
                }
            }
            Stmt::While { body, .. } => {
                if stmts_have_return(body) { return true; }
            }
            Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => {
                if stmts_have_return(body) { return true; }
            }
            Stmt::Try { body, handlers, orelse, finally } => {
                if stmts_have_return(body)
                    || stmts_have_return(orelse)
                    || stmts_have_return(finally)
                {
                    return true;
                }
                for h in handlers {
                    if stmts_have_return(&h.body) { return true; }
                }
            }
            Stmt::Match { cases, .. } => {
                for c in cases {
                    if stmts_have_return(&c.body) { return true; }
                }
            }
            Stmt::With { body, .. } => {
                if stmts_have_return(body) { return true; }
            }
            _ => {}
        }
    }
    false
}

fn first_yield_ty(
    stmts: &[Stmt],
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> Option<Ty> {
    let mut e = env.clone();
    for s in stmts {
        match s {
            Stmt::Yield(x) => {
                if let Ok(t) = infer_ty(x, &e, funcs, classes, modules) {
                    return Some(t);
                }
            }
            Stmt::Assign { name, value } => {
                if let Ok(t) = infer_ty(value, &e, funcs, classes, modules) {
                    e.insert(name.clone(), t);
                }
            }
            Stmt::TupleAssign { targets, value } => {
                if let Ok(Ty::Tuple(ts)) = infer_ty(value, &e, funcs, classes, modules) {
                    if ts.len() == targets.len() {
                        for (n, t) in targets.iter().zip(ts.iter()) {
                            e.insert(n.clone(), t.clone());
                        }
                    }
                }
            }
            Stmt::AnnAssign { name, annot, .. } => {
                if let Ok(t) = annotation_ty(annot) {
                    e.insert(name.clone(), t);
                }
            }
            Stmt::If { body, orelse, .. } => {
                if let Some(t) = first_yield_ty(body, &e, funcs, classes, modules) {
                    return Some(t);
                }
                if let Some(t) = first_yield_ty(orelse, &e, funcs, classes, modules) {
                    return Some(t);
                }
            }
            Stmt::While { body, .. } => {
                if let Some(t) = first_yield_ty(body, &e, funcs, classes, modules) {
                    return Some(t);
                }
            }
            Stmt::ForRange { var, body, .. } => {
                let mut e1 = e.clone();
                e1.insert(var.clone(), Ty::Int);
                if let Some(t) = first_yield_ty(body, &e1, funcs, classes, modules) {
                    return Some(t);
                }
            }
            Stmt::ForIn { vars, iter, body } => {
                let mut e1 = e.clone();
                if let Ok(it) = infer_ty(iter, &e, funcs, classes, modules) {
                    if let Some(el) = elem_type_of_iter(&it) {
                        if vars.len() == 1 {
                            e1.insert(vars[0].clone(), el);
                        } else if let Ty::Tuple(ts) = el {
                            if ts.len() == vars.len() {
                                for (n, t) in vars.iter().zip(ts.iter()) {
                                    e1.insert(n.clone(), t.clone());
                                }
                            }
                        }
                    }
                }
                if let Some(t) = first_yield_ty(body, &e1, funcs, classes, modules) {
                    return Some(t);
                }
            }
            Stmt::Try { body, handlers, orelse, finally } => {
                if let Some(t) = first_yield_ty(body, &e, funcs, classes, modules) {
                    return Some(t);
                }
                for h in handlers {
                    let mut e2 = e.clone();
                    if let Some(n) = &h.name {
                        e2.insert(n.clone(), Ty::Str);
                    }
                    if let Some(t) = first_yield_ty(&h.body, &e2, funcs, classes, modules) {
                        return Some(t);
                    }
                }
                if let Some(t) = first_yield_ty(orelse, &e, funcs, classes, modules) {
                    return Some(t);
                }
                if let Some(t) = first_yield_ty(finally, &e, funcs, classes, modules) {
                    return Some(t);
                }
            }
            Stmt::Match { cases, .. } => {
                for c in cases {
                    if let Some(t) = first_yield_ty(&c.body, &e, funcs, classes, modules) {
                        return Some(t);
                    }
                }
            }
            Stmt::With { as_name, body, .. } => {
                let mut e1 = e.clone();
                e1.insert(as_name.clone(), Ty::File);
                if let Some(t) = first_yield_ty(body, &e1, funcs, classes, modules) {
                    return Some(t);
                }
            }
            _ => {}
        }
    }
    None
}

fn infer_return(
    body: &[Stmt],
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> Ty {
    if stmts_have_yield(body) {
        let yt = first_yield_ty(body, env, funcs, classes, modules).unwrap_or(Ty::Int);
        return Ty::List(Box::new(yt));
    }
    let mut env2 = env.clone();
    let mut found: Option<Ty> = None;
    scan_return_stmts(body, &mut env2, funcs, classes, modules, &mut found);
    found.unwrap_or(Ty::Unit)
}

fn scan_return_stmts(
    stmts: &[Stmt],
    env: &mut HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
    found: &mut Option<Ty>,
) {
    for s in stmts {
        match s {
            Stmt::Assign { name, value } => {
                if let Ok(t) = infer_ty(value, env, funcs, classes, modules) {
                    env.insert(name.clone(), t);
                }
            }
            Stmt::TupleAssign { targets, value } => {
                if let Ok(Ty::Tuple(ts)) = infer_ty(value, env, funcs, classes, modules) {
                    if ts.len() == targets.len() {
                        for (n, t) in targets.iter().zip(ts.iter()) {
                            env.insert(n.clone(), t.clone());
                        }
                    }
                }
            }
            Stmt::If { body, orelse, .. } => {
                let mut e1 = env.clone();
                scan_return_stmts(body, &mut e1, funcs, classes, modules, found);
                let mut e2 = env.clone();
                scan_return_stmts(orelse, &mut e2, funcs, classes, modules, found);
            }
            Stmt::While { body, .. } => {
                let mut e1 = env.clone();
                scan_return_stmts(body, &mut e1, funcs, classes, modules, found);
            }
            Stmt::ForRange { var, body, .. } => {
                let mut e1 = env.clone();
                e1.insert(var.clone(), Ty::Int);
                scan_return_stmts(body, &mut e1, funcs, classes, modules, found);
            }
            Stmt::ForIn { vars, iter, body } => {
                let iter_ty = infer_ty(iter, env, funcs, classes, modules).ok();
                let elem = iter_ty.as_ref().and_then(elem_type_of_iter);
                let mut e1 = env.clone();
                if vars.len() == 1 {
                    if let Some(t) = elem {
                        e1.insert(vars[0].clone(), t);
                    }
                } else if let Some(Ty::Tuple(ts)) = elem {
                    if ts.len() == vars.len() {
                        for (n, t) in vars.iter().zip(ts.iter()) {
                            e1.insert(n.clone(), t.clone());
                        }
                    }
                }
                scan_return_stmts(body, &mut e1, funcs, classes, modules, found);
            }
            Stmt::Return(Some(e)) => {
                if found.is_none() {
                    if let Ok(t) = infer_ty(e, env, funcs, classes, modules) {
                        *found = Some(t);
                    }
                }
            }
            Stmt::Try { body, handlers, orelse, finally } => {
                let mut e1 = env.clone();
                scan_return_stmts(body, &mut e1, funcs, classes, modules, found);
                for h in handlers {
                    let mut e2 = env.clone();
                    if let Some(n) = &h.name {
                        e2.insert(n.clone(), Ty::Str);
                    }
                    scan_return_stmts(&h.body, &mut e2, funcs, classes, modules, found);
                }
                let mut e4 = env.clone();
                scan_return_stmts(orelse, &mut e4, funcs, classes, modules, found);
                let mut e3 = env.clone();
                scan_return_stmts(finally, &mut e3, funcs, classes, modules, found);
            }
            Stmt::Match { subject, cases } => {
                let st = infer_ty(subject, env, funcs, classes, modules).ok();
                for c in cases {
                    let mut e2 = env.clone();
                    if let Some(t) = &st {
                        for p in &c.patterns {
                            if let Pattern::Capture(n) = p {
                                e2.insert(n.clone(), t.clone());
                            }
                        }
                    }
                    scan_return_stmts(&c.body, &mut e2, funcs, classes, modules, found);
                }
            }
            Stmt::AnnAssign { name, annot, default } => {
                if let Some(d) = default {
                    if let Ok(t) = infer_ty(d, env, funcs, classes, modules) {
                        env.insert(name.clone(), t);
                    }
                } else if let Ok(t) = annotation_ty(annot) {
                    env.insert(name.clone(), t);
                }
            }
            Stmt::Yield(_) => {}
            Stmt::With { as_name, body, .. } => {
                let mut e1 = env.clone();
                e1.insert(as_name.clone(), Ty::File);
                scan_return_stmts(body, &mut e1, funcs, classes, modules, found);
            }
            _ => {}
        }
    }
}

fn method_mutates(
    body: &[Stmt],
    self_class: &str,
    known: &HashMap<String, ClassInfo>,
) -> bool {
    fn expr_mutates(
        e: &Expr,
        self_class: &str,
        known: &HashMap<String, ClassInfo>,
    ) -> bool {
        match e {
            Expr::MethodCall { obj, name, args, kwargs } => {
                if let Expr::Name(n) = &**obj {
                    if n == "self" {
                        if let Some(info) = known.get(self_class) {
                            if let Some(m) = info.methods.get(name) {
                                if m.mutates {
                                    return true;
                                }
                            }
                        }
                    }
                }
                expr_mutates(obj, self_class, known)
                    || args.iter().any(|a| expr_mutates(a, self_class, known))
                    || kwargs.iter().any(|(_, v)| expr_mutates(v, self_class, known))
            }
            Expr::Bin { l, r, .. } | Expr::BoolOp { l, r, .. } | Expr::Compare { l, r, .. } => {
                expr_mutates(l, self_class, known) || expr_mutates(r, self_class, known)
            }
            Expr::Unary { e, .. } => expr_mutates(e, self_class, known),
            Expr::Call { args, kwargs, .. } => {
                args.iter().any(|a| expr_mutates(a, self_class, known))
                    || kwargs.iter().any(|(_, v)| expr_mutates(v, self_class, known))
            }
            Expr::Attr { obj, .. } => expr_mutates(obj, self_class, known),
            Expr::List(items) | Expr::Tuple(items) | Expr::Set(items) => {
                items.iter().any(|a| expr_mutates(a, self_class, known))
            }
            Expr::Dict(pairs) => pairs
                .iter()
                .any(|(k, v)| expr_mutates(k, self_class, known) || expr_mutates(v, self_class, known)),
            Expr::Index { obj, idx } => {
                expr_mutates(obj, self_class, known) || expr_mutates(idx, self_class, known)
            }
            Expr::Slice { obj, start, stop, step } => {
                expr_mutates(obj, self_class, known)
                    || start.as_ref().map(|x| expr_mutates(x, self_class, known)).unwrap_or(false)
                    || stop.as_ref().map(|x| expr_mutates(x, self_class, known)).unwrap_or(false)
                    || step.as_ref().map(|x| expr_mutates(x, self_class, known)).unwrap_or(false)
            }
            Expr::ListComp { elem, iter, cond, .. } => {
                expr_mutates(elem, self_class, known)
                    || expr_mutates(iter, self_class, known)
                    || cond
                        .as_ref()
                        .map(|x| expr_mutates(x, self_class, known))
                        .unwrap_or(false)
            }
            Expr::FStr(parts) => parts.iter().any(|p| match p {
                FStrPart::Lit(_) => false,
                FStrPart::Expr { expr, .. } => expr_mutates(expr, self_class, known),
            }),
            _ => false,
        }
    }
    fn stmt_mutates(
        s: &Stmt,
        self_class: &str,
        known: &HashMap<String, ClassInfo>,
    ) -> bool {
        match s {
            Stmt::AttrAssign { obj, .. } => matches!(obj, Expr::Name(n) if n == "self"),
            Stmt::AugAssign { target, .. } => matches!(target, Expr::Attr { obj, .. } if matches!(&**obj, Expr::Name(n) if n == "self")),
            Stmt::Assign { value, .. } => expr_mutates(value, self_class, known),
            Stmt::TupleAssign { value, .. } => expr_mutates(value, self_class, known),
            Stmt::IndexAssign { obj, idx, value } => {
                (matches!(obj, Expr::Name(n) if n == "self"))
                    || expr_mutates(obj, self_class, known)
                    || expr_mutates(idx, self_class, known)
                    || expr_mutates(value, self_class, known)
            }
            Stmt::If { cond, body, orelse } => {
                expr_mutates(cond, self_class, known)
                    || body.iter().any(|x| stmt_mutates(x, self_class, known))
                    || orelse.iter().any(|x| stmt_mutates(x, self_class, known))
            }
            Stmt::While { cond, body } => {
                expr_mutates(cond, self_class, known)
                    || body.iter().any(|x| stmt_mutates(x, self_class, known))
            }
            Stmt::ForRange { start, end, step, body, .. } => {
                expr_mutates(start, self_class, known)
                    || expr_mutates(end, self_class, known)
                    || step.as_ref().map(|x| expr_mutates(x, self_class, known)).unwrap_or(false)
                    || body.iter().any(|x| stmt_mutates(x, self_class, known))
            }
            Stmt::ForIn { iter, body, .. } => {
                expr_mutates(iter, self_class, known)
                    || body.iter().any(|x| stmt_mutates(x, self_class, known))
            }
            Stmt::Return(Some(e)) => expr_mutates(e, self_class, known),
            Stmt::ExprStmt(e) => expr_mutates(e, self_class, known),
            Stmt::Try { body, handlers, orelse, finally } => {
                body.iter().any(|x| stmt_mutates(x, self_class, known))
                    || handlers.iter().any(|h| {
                        h.body.iter().any(|x| stmt_mutates(x, self_class, known))
                    })
                    || orelse.iter().any(|x| stmt_mutates(x, self_class, known))
                    || finally.iter().any(|x| stmt_mutates(x, self_class, known))
            }
            Stmt::Match { cases, .. } => cases.iter().any(|c| {
                c.body.iter().any(|x| stmt_mutates(x, self_class, known))
            }),
            Stmt::AnnAssign { default: Some(e), .. } => expr_mutates(e, self_class, known),
            Stmt::Yield(e) => expr_mutates(e, self_class, known),
            Stmt::With { body, .. } => body.iter().any(|x| stmt_mutates(x, self_class, known)),
            Stmt::Assert(e) => expr_mutates(e, self_class, known),
            _ => false,
        }
    }
    body.iter().any(|s| stmt_mutates(s, self_class, known))
}

fn substitute_expr(e: &Expr, map: &HashMap<String, Expr>) -> Expr {
    match e {
        Expr::Name(n) => map.get(n).cloned().unwrap_or_else(|| e.clone()),
        Expr::Bin { op, l, r } => Expr::Bin {
            op: *op,
            l: Box::new(substitute_expr(l, map)),
            r: Box::new(substitute_expr(r, map)),
        },
        Expr::BoolOp { op, l, r } => Expr::BoolOp {
            op: *op,
            l: Box::new(substitute_expr(l, map)),
            r: Box::new(substitute_expr(r, map)),
        },
        Expr::Unary { op, e } => Expr::Unary {
            op: *op,
            e: Box::new(substitute_expr(e, map)),
        },
        Expr::Compare { op, l, r } => Expr::Compare {
            op: *op,
            l: Box::new(substitute_expr(l, map)),
            r: Box::new(substitute_expr(r, map)),
        },
        Expr::Call { name, args, kwargs } => Expr::Call {
            name: name.clone(),
            args: args.iter().map(|a| substitute_expr(a, map)).collect(),
            kwargs: kwargs
                .iter()
                .map(|(k, v)| (k.clone(), substitute_expr(v, map)))
                .collect(),
        },
        Expr::MethodCall { obj, name, args, kwargs } => Expr::MethodCall {
            obj: Box::new(substitute_expr(obj, map)),
            name: name.clone(),
            args: args.iter().map(|a| substitute_expr(a, map)).collect(),
            kwargs: kwargs
                .iter()
                .map(|(k, v)| (k.clone(), substitute_expr(v, map)))
                .collect(),
        },
        Expr::Attr { obj, name } => Expr::Attr {
            obj: Box::new(substitute_expr(obj, map)),
            name: name.clone(),
        },
        Expr::List(items) => Expr::List(items.iter().map(|a| substitute_expr(a, map)).collect()),
        Expr::Tuple(items) => Expr::Tuple(items.iter().map(|a| substitute_expr(a, map)).collect()),
        Expr::Set(items) => Expr::Set(items.iter().map(|a| substitute_expr(a, map)).collect()),
        Expr::Dict(pairs) => Expr::Dict(
            pairs
                .iter()
                .map(|(k, v)| (substitute_expr(k, map), substitute_expr(v, map)))
                .collect(),
        ),
        Expr::Index { obj, idx } => Expr::Index {
            obj: Box::new(substitute_expr(obj, map)),
            idx: Box::new(substitute_expr(idx, map)),
        },
        Expr::Slice { obj, start, stop, step } => Expr::Slice {
            obj: Box::new(substitute_expr(obj, map)),
            start: start.as_ref().map(|x| Box::new(substitute_expr(x, map))),
            stop: stop.as_ref().map(|x| Box::new(substitute_expr(x, map))),
            step: step.as_ref().map(|x| Box::new(substitute_expr(x, map))),
        },
        _ => e.clone(),
    }
}

fn method_param_spec(
    cname: &str,
    mname: &str,
    params: &[Param],
) -> Result<(Vec<String>, Vec<Option<DefVal>>, Option<usize>, Option<usize>, Vec<bool>), String> {
    let mut names: Vec<String> = Vec::new();
    let mut defaults: Vec<Option<DefVal>> = Vec::new();
    let mut vararg: Option<usize> = None;
    let mut varkw: Option<usize> = None;
    let mut kwonly: Vec<bool> = Vec::new();
    for (i, p) in params.iter().enumerate() {
        if p.vararg {
            if vararg.is_some() {
                return Err(format!(
                    "class '{}': method '{}': only one *args parameter is allowed",
                    cname, mname
                ));
            }
            if p.default.is_some() {
                return Err(format!(
                    "class '{}': method '{}': *args cannot have a default value",
                    cname, mname
                ));
            }
            vararg = Some(i);
        }
        if p.varkw {
            if varkw.is_some() {
                return Err(format!(
                    "class '{}': method '{}': only one **kwargs parameter is allowed",
                    cname, mname
                ));
            }
            varkw = Some(i);
        }
        if let Some(vi) = varkw {
            if i != vi {
                return Err(format!(
                    "class '{}': method '{}': **kwargs must be the last parameter",
                    cname, mname
                ));
            }
        }
        names.push(p.name.clone());
        if p.varkw {
            defaults.push(None);
        } else if let Some(e) = &p.default {
            defaults.push(Some(def_val_of(e)?));
        } else {
            defaults.push(None);
        }
        kwonly.push(p.kwonly);
    }
    Ok((names, defaults, vararg, varkw, kwonly))
}

pub fn collect_program(stmts: &[Stmt]) -> Result<ProgramInfo, String> {
    // 1. Imports
    let mut modules = ModuleEnv::default();
    for s in stmts {
        match s {
            Stmt::Import { module, alias } => {
                modules.add_import(module, alias.as_deref())?;
            }
            Stmt::FromImport { module, names } => {
                modules.add_from(module, names)?;
            }
            _ => {}
        }
    }

    // 2. Raw function defs and class defs
    let mut raw_funcs: Vec<(String, Vec<Param>, Vec<Stmt>)> = Vec::new();
    let mut raw_classes: Vec<(String, Option<String>, Vec<Stmt>, bool)> = Vec::new();
    for s in stmts {
        match s {
            Stmt::FuncDef { name, params, body, is_static, is_property } => {
                if *is_static {
                    return Err(format!(
                        "@staticmethod is only supported inside a class (found on '{}')",
                        name
                    ));
                }
                if *is_property {
                    return Err(format!(
                        "@property is only supported on class methods (found on '{}')",
                        name
                    ));
                }
                if stmts_have_yield(body) && stmts_have_return(body) {
                    return Err(format!(
                        "function '{}': return inside a generator is not supported",
                        name
                    ));
                }
                raw_funcs.push((name.clone(), params.clone(), body.clone()));
            }
            Stmt::ClassDef { name, base, body, is_dataclass } => {
                raw_classes.push((name.clone(), base.clone(), body.clone(), *is_dataclass));
            }
            _ => {}
        }
    }

    // 3. Parse raw classes
    let mut parsed: HashMap<String, RawClass> = HashMap::new();
    let mut class_names: Vec<String> = Vec::new();
    for (cname, base, body, is_dc) in &raw_classes {
        let mut rc = RawClass {
            name: cname.clone(),
            base: base.clone(),
            init_params: Vec::new(),
            init_defaults: Vec::new(),
            init_vararg: None,
            init_varkw: None,
            init_kwonly: Vec::new(),
            init_inits: Vec::new(),
            super_call: None,
            init_own: false,
            methods: Vec::new(),
            static_methods: Vec::new(),
            consts: Vec::new(),
        };
        for st in body {
            match st {
                Stmt::FuncDef { name, params, body, is_static, is_property } => {
                    if name == "__init__" && *is_property {
                        return Err(format!("class '{}': __init__ cannot be a property", cname));
                    }
                    if *is_property {
                        if params.len() != 1 || params[0].name != "self" {
                            return Err(format!(
                                "property '{}.{}' must take only self (no extra parameters)",
                                cname, name
                            ));
                        }
                        rc.methods.push(MethodDef {
                            name: name.clone(),
                            params: Vec::new(),
                            defaults: Vec::new(),
                            vararg: None,
                            varkw: None,
                            kwonly: Vec::new(),
                            body: body.clone(),
                            is_property: true,
                        });
                        continue;
                    }
                    if *is_static {
                        if stmts_have_yield(body) && stmts_have_return(body) {
                            return Err(format!(
                                "method '{}.{}': return inside a generator is not supported",
                                cname, name
                            ));
                        }
                        let (snames, sdefaults, svararg, svarkw, skwonly) =
                            method_param_spec(cname, name, params)?;
                        rc.static_methods.push(MethodDef {
                            name: name.clone(),
                            params: snames,
                            defaults: sdefaults,
                            vararg: svararg,
                            varkw: svarkw,
                            kwonly: skwonly,
                            body: body.clone(),
                            is_property: false,
                        });
                        continue;
                    }
                    if name != "__init__" {
                        if name.starts_with("__") && name.ends_with("__") {
                            let allowed = name == "__str__" || name == "__repr__" || name == "__eq__";
                            if !allowed {
                                return Err(format!(
                                    "class '{}': special method '{}' is not supported (supported: __init__, __str__, __repr__, __eq__)",
                                    cname, name
                                ));
                            }
                        }
                        if name == "__eq__" && params.len() != 2 {
                            return Err(format!(
                                "class '{}': __eq__ must take (self, other)",
                                cname
                            ));
                        }
                    }
                    if name == "__init__" {
                        if params.is_empty() || params[0].name != "self" {
                            return Err(format!(
                                "class '{}': __init__ must take self as its first parameter",
                                cname
                            ));
                        }
                        rc.init_own = true;
                        let (inames, idefaults, ivararg, ivarkw, ikwonly) =
                            method_param_spec(cname, name, &params[1..])?;
                        rc.init_params = inames;
                        rc.init_defaults = idefaults;
                        rc.init_vararg = ivararg;
                        rc.init_varkw = ivarkw;
                        rc.init_kwonly = ikwonly;
                        for st2 in body {
                            match st2 {
                                Stmt::AttrAssign { obj, attr, value } => {
                                    if matches!(obj, Expr::Name(n) if n == "self") {
                                        rc.init_inits.push((attr.clone(), value.clone()));
                                    } else {
                                        return Err(format!(
                                            "class '{}': __init__ only supports simple 'self.field = value' assignments",
                                            cname
                                        ));
                                    }
                                }
                                Stmt::ExprStmt(Expr::MethodCall { obj, name, args, kwargs }) => {
                                    let is_super = name == "__init__"
                                        && kwargs.is_empty()
                                        && matches!(&**obj, Expr::Call { name, args, kwargs } if name == "super" && args.is_empty() && kwargs.is_empty());
                                    if is_super {
                                        rc.super_call = Some(args.clone());
                                    } else {
                                        return Err(format!(
                                            "class '{}': __init__ only supports simple 'self.field = value' assignments and super().__init__(...)",
                                            cname
                                        ));
                                    }
                                }
                                Stmt::Pass => {}
                                _ => {
                                    return Err(format!(
                                        "class '{}': __init__ only supports simple 'self.field = value' assignments and super().__init__(...)",
                                        cname
                                    ))
                                }
                            }
                        }
                    } else {
                        if params.is_empty() || params[0].name != "self" {
                            return Err(format!(
                                "method '{}.{}' must take self as its first parameter",
                                cname, name
                            ));
                        }
                        if stmts_have_yield(body) && stmts_have_return(body) {
                            return Err(format!(
                                "method '{}.{}': return inside a generator is not supported",
                                cname, name
                            ));
                        }
                        let (mnames, mdefaults, mvararg, mvarkw, mkwonly) =
                            method_param_spec(cname, name, &params[1..])?;
                        rc.methods.push(MethodDef {
                            name: name.clone(),
                            params: mnames,
                            defaults: mdefaults,
                            vararg: mvararg,
                            varkw: mvarkw,
                            kwonly: mkwonly,
                            body: body.clone(),
                            is_property: false,
                        });
                    }
                }
                Stmt::Pass => {}
                Stmt::Assign { name: kname, value } => {
                    rc.consts.push((kname.clone(), value.clone()));
                }
                Stmt::AnnAssign { name: fname, annot, default } => {
                    if !*is_dc {
                        return Err(format!(
                            "class '{}': annotated field '{}: {}' is only supported in @dataclass classes",
                            cname, fname, annot
                        ));
                    }
                    if default.is_some() {
                        return Err(format!(
                            "class '{}': dataclass field '{}' defaults are not supported yet",
                            cname, fname
                        ));
                    }
                    annotation_ty(annot)?;
                    if rc.init_own {
                        return Err(format!(
                            "class '{}': @dataclass cannot combine automatic fields with a manual __init__",
                            cname
                        ));
                    }
                    rc.init_params.push(fname.clone());
                    rc.init_defaults.push(None);
                    rc.init_kwonly.push(false);
                    rc.init_inits.push((fname.clone(), Expr::Name(fname.clone())));
                }
                _ => {
                    return Err(format!(
                        "class '{}' body only supports methods, class constants (NAME = value) and pass",
                        cname
                    ))
                }
            }
        }
        if *is_dc {
            if rc.init_own {
                return Err(format!(
                    "class '{}': @dataclass cannot be combined with a manual __init__",
                    cname
                ));
            }
            rc.init_own = true;
        }
        parsed.insert(cname.clone(), rc);
        class_names.push(cname.clone());
    }

    // Validate bases and build flattened skeletons (fields names, init, methods placeholders)
    let mut classes: HashMap<String, ClassInfo> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut visiting: Vec<String> = Vec::new();

    fn build_class(
        name: &str,
        parsed: &HashMap<String, RawClass>,
        classes: &mut HashMap<String, ClassInfo>,
        order: &mut Vec<String>,
        visiting: &mut Vec<String>,
    ) -> Result<(), String> {
        if classes.contains_key(name) {
            return Ok(());
        }
        if visiting.iter().any(|x| x == name) {
            return Err(format!("cyclic class inheritance involving '{}'", name));
        }
        let raw = parsed
            .get(name)
            .ok_or_else(|| format!("unknown class '{}'", name))?;
        if let Some(b) = &raw.base {
            if !parsed.contains_key(b) {
                if !is_builtin_exception(b) {
                    return Err(format!("class '{}' inherits from unknown class '{}'", name, b));
                }
            } else {
                visiting.push(name.to_string());
                build_class(b, parsed, classes, order, visiting)?;
                visiting.pop();
            }
        }
        let base_info = raw.base.as_ref().and_then(|b| classes.get(b).cloned());
        // fields & inits
        let mut field_order: Vec<String> = Vec::new();
        let mut field_inits: Vec<(String, Expr)> = Vec::new();
        if let Some(bi) = &base_info {
            field_order.extend(bi.field_order.iter().cloned());
            field_inits.extend(bi.field_inits.iter().cloned());
        }
        if raw.init_own {
            if let Some(super_args) = &raw.super_call {
                let base_raw = raw
                    .base
                    .as_ref()
                    .and_then(|b| classes.get(b))
                    .ok_or_else(|| {
                        format!(
                            "class '{}' calls super().__init__() but has no base class",
                            name
                        )
                    })?;
                let base_fixed = base_raw
                    .init_params
                    .len()
                    .saturating_sub(if base_raw.init_vararg.is_some() { 1 } else { 0 })
                    .saturating_sub(if base_raw.init_varkw.is_some() { 1 } else { 0 });
                if super_args.len() > base_fixed {
                    return Err(format!(
                        "class '{}': super().__init__() takes at most {} argument(s), got {}",
                        name,
                        base_fixed,
                        super_args.len()
                    ));
                }
                let mut map: HashMap<String, Expr> = HashMap::new();
                for (i, pn) in base_raw.init_params.iter().enumerate() {
                    if Some(i) == base_raw.init_vararg || Some(i) == base_raw.init_varkw {
                        continue;
                    }
                    if let Some(a) = super_args.get(i) {
                        map.insert(pn.clone(), substitute_expr(a, &HashMap::new()));
                    } else if let Some(Some(d)) = base_raw.init_defaults.get(i) {
                        map.insert(pn.clone(), def_val_to_expr(d));
                    } else if base_raw.init_kwonly.get(i).copied().unwrap_or(false) {
                        break;
                    } else {
                        return Err(format!(
                            "class '{}': super().__init__() is missing required argument '{}'",
                            name, pn
                        ));
                    }
                }
                for (f, init_e) in &base_raw.field_inits {
                    let sub = substitute_expr(init_e, &map);
                    if let Some(pos) = field_inits.iter().position(|(n, _)| n == f) {
                        field_inits[pos].1 = sub;
                    } else {
                        field_inits.push((f.clone(), sub));
                    }
                }
            } else if let Some(bi) = &base_info {
                if !bi.field_order.is_empty()
                    && bi
                        .field_order
                        .iter()
                        .any(|f| !raw.init_inits.iter().any(|(n, _)| n == f))
                {
                    return Err(format!(
                        "class '{}': subclass __init__ must call super().__init__(...) to initialize base fields",
                        name
                    ));
                }
            }
            for (f, e) in &raw.init_inits {
                if let Some(pos) = field_inits.iter().position(|(n, _)| n == f) {
                    field_inits[pos].1 = e.clone();
                } else {
                    field_inits.push((f.clone(), e.clone()));
                }
                if !field_order.iter().any(|n| n == f) {
                    field_order.push(f.clone());
                }
            }
        }
        let mut consts: Vec<(String, Ty, Expr)> = base_info
            .as_ref()
            .map(|bi| bi.consts.clone())
            .unwrap_or_default();
        for (kname, kexpr) in &raw.consts {
            let empty_funcs: HashMap<String, FuncSig> = HashMap::new();
            let empty_mods = ModuleEnv::default();
            let kty = infer_ty(kexpr, &HashMap::new(), &empty_funcs, classes, &empty_mods)
                .map_err(|e| {
                    format!(
                        "class '{}': constant '{}' must be a literal or simple constant expression ({})",
                        name, kname, e
                    )
                })?;
            if kty == Ty::Unit {
                return Err(format!(
                    "class '{}': constant '{}' has no value",
                    name, kname
                ));
            }
            if let Some(pos) = consts.iter().position(|(cn, _, _)| cn == kname) {
                consts[pos] = (kname.clone(), kty, kexpr.clone());
            } else {
                consts.push((kname.clone(), kty, kexpr.clone()));
            }
        }
        let init_params = if raw.init_own {
            raw.init_params.clone()
        } else if let Some(bi) = &base_info {
            bi.init_params.clone()
        } else {
            Vec::new()
        };
        let init_defaults = if raw.init_own {
            raw.init_defaults.clone()
        } else if let Some(bi) = &base_info {
            bi.init_defaults.clone()
        } else {
            Vec::new()
        };
        let init_vararg = if raw.init_own {
            raw.init_vararg
        } else if let Some(bi) = &base_info {
            bi.init_vararg
        } else {
            None
        };
        let init_varkw = if raw.init_own {
            raw.init_varkw
        } else if let Some(bi) = &base_info {
            bi.init_varkw
        } else {
            None
        };
        let init_kwonly = if raw.init_own {
            raw.init_kwonly.clone()
        } else if let Some(bi) = &base_info {
            bi.init_kwonly.clone()
        } else {
            Vec::new()
        };
        // methods
        let mut methods: HashMap<String, MethodInfo> = HashMap::new();
        if let Some(bi) = &base_info {
            for (mname, mi) in &bi.methods {
                methods.insert(mname.clone(), mi.clone());
            }
        }
        let mut own_methods = Vec::new();
        for m in &raw.methods {
            let mut ptypes: Vec<Ty> = Vec::new();
            for i in 0..m.params.len() {
                if Some(i) == m.vararg {
                    ptypes.push(Ty::Int);
                } else if Some(i) == m.varkw {
                    ptypes.push(Ty::Str);
                } else if let Some(Some(d)) = m.defaults.get(i) {
                    ptypes.push(def_val_ty(d));
                } else {
                    ptypes.push(Ty::Int);
                }
            }
            methods.insert(
                m.name.clone(),
                MethodInfo {
                    params: ptypes,
                    ret: Ty::Unit,
                    mutates: false,
                    is_static: false,
                    is_property: m.is_property,
                    def: m.clone(),
                },
            );
            own_methods.push(m.name.clone());
        }
        for m in &raw.static_methods {
            let mut ptypes: Vec<Ty> = Vec::new();
            for i in 0..m.params.len() {
                if Some(i) == m.vararg {
                    ptypes.push(Ty::Int);
                } else if Some(i) == m.varkw {
                    ptypes.push(Ty::Str);
                } else if let Some(Some(d)) = m.defaults.get(i) {
                    ptypes.push(def_val_ty(d));
                } else {
                    ptypes.push(Ty::Int);
                }
            }
            methods.insert(
                m.name.clone(),
                MethodInfo {
                    params: ptypes,
                    ret: Ty::Unit,
                    mutates: false,
                    is_static: true,
                    is_property: false,
                    def: m.clone(),
                },
            );
            own_methods.push(m.name.clone());
        }
        let fields: Vec<(String, Ty)> = field_order
            .iter()
            .map(|f| (f.clone(), Ty::Int))
            .collect();
        let mut init_args: Vec<Ty> = Vec::new();
        for i in 0..init_params.len() {
            if Some(i) == init_vararg {
                init_args.push(Ty::Int);
            } else if Some(i) == init_varkw {
                init_args.push(Ty::Str);
            } else if let Some(Some(d)) = init_defaults.get(i) {
                init_args.push(def_val_ty(d));
            } else {
                init_args.push(Ty::Int);
            }
        }
        let info = ClassInfo {
            name: name.to_string(),
            base: raw.base.clone(),
            field_order,
            fields,
            methods,
            init_params,
            init_args,
            init_defaults,
            init_vararg,
            init_varkw,
            init_kwonly,
            field_inits,
            own_methods,
            consts,
        };
        classes.insert(name.to_string(), info);
        order.push(name.to_string());
        Ok(())
    }

    for n in &class_names {
        build_class(n, &parsed, &mut classes, &mut order, &mut visiting)?;
    }

    // 4. Initial function signatures
    let mut funcs: HashMap<String, FuncSig> = HashMap::new();
    for (name, params, body) in &raw_funcs {
        let mut vararg: Option<usize> = None;
        let mut varkw: Option<usize> = None;
        for (i, p) in params.iter().enumerate() {
            if p.vararg {
                if vararg.is_some() {
                    return Err(format!(
                        "function '{}': only one *args parameter is allowed",
                        name
                    ));
                }
                if params[i + 1..]
                    .iter()
                    .any(|q| !(q.kwonly || q.varkw || q.vararg))
                {
                    return Err(format!(
                        "function '{}': *args must come after positional parameters",
                        name
                    ));
                }
                vararg = Some(i);
            }
            if p.varkw {
                if varkw.is_some() {
                    return Err(format!(
                        "function '{}': only one **kwargs parameter is allowed",
                        name
                    ));
                }
                if i + 1 != params.len() {
                    return Err(format!(
                        "function '{}': **kwargs must be the last parameter",
                        name
                    ));
                }
                varkw = Some(i);
            }
        }
        let mut ptypes: Vec<Ty> = Vec::new();
        let mut defaults: Vec<Option<DefVal>> = Vec::new();
        let mut param_names: Vec<String> = Vec::new();
        let mut kwonly: Vec<bool> = Vec::new();
        for p in params.iter() {
            param_names.push(p.name.clone());
            kwonly.push(p.kwonly);
            if p.varkw {
                ptypes.push(Ty::Str);
                defaults.push(None);
            } else if p.vararg {
                ptypes.push(Ty::Int);
                defaults.push(None);
            } else if let Some(d) = &p.default {
                let dv = def_val_of(d)?;
                ptypes.push(def_val_ty(&dv));
                defaults.push(Some(dv));
            } else {
                ptypes.push(Ty::Int);
                defaults.push(None);
            }
        }
        funcs.insert(
            name.clone(),
            FuncSig {
                params: ptypes,
                ret: Ty::Unit,
                param_names,
                defaults,
                vararg,
                varkw,
                kwonly,
            },
        );
        let _ = body;
    }

    // 5. Iterative inference passes
    for _pass in 0..4 {
        let funcs_prev = funcs.clone();
        let classes_prev = classes.clone();
        let mut scan = Scan {
            funcs: &funcs_prev,
            classes: &classes_prev,
            modules: &modules,
            func_calls: HashMap::new(),
            ctor_calls: HashMap::new(),
            method_calls: HashMap::new(),
            func_kws: HashMap::new(),
            ctor_kws: HashMap::new(),
            method_kws: HashMap::new(),
        };
        let mut top_env: HashMap<String, Ty> = HashMap::new();
        scan.walk_stmts(stmts, &mut top_env, None);

        // update funcs
        for (name, params, body) in &raw_funcs {
            let mut sig = funcs.get(name).cloned().unwrap_or(FuncSig {
                params: vec![Ty::Int; params.len()],
                ret: Ty::Unit,
                param_names: params.iter().map(|p| p.name.clone()).collect(),
                defaults: vec![None; params.len()],
                vararg: params.iter().position(|p| p.vararg),
                varkw: params.iter().position(|p| p.varkw),
                kwonly: params.iter().map(|p| p.kwonly).collect(),
            });
            let mut ptypes = sig.params.clone();
            if let Some(tys) = scan.func_calls.get(name) {
                for (i, t) in tys.iter().enumerate() {
                    if i < ptypes.len() {
                        if let Some(tt) = t {
                            ptypes[i] = tt.clone();
                        }
                    }
                }
            }
            if let Some(vi) = sig.varkw {
                let mut unif: Option<Ty> = None;
                if let Some(ts) = scan.func_kws.get(name) {
                    for t in ts.iter().flatten() {
                        match &unif {
                            Some(prev) if prev != t => {
                                return Err(format!(
                                    "function '{}': **kwargs values must share one type, got {:?} and {:?}",
                                    name, prev, t
                                ));
                            }
                            _ => unif = Some(t.clone()),
                        }
                    }
                }
                if let Some(t) = unif {
                    if vi < ptypes.len() {
                        ptypes[vi] = t;
                    }
                }
            }
            sig.params = ptypes.clone();
            let mut env: HashMap<String, Ty> = HashMap::new();
            for (i, p) in params.iter().enumerate() {
                if i >= ptypes.len() {
                    break;
                }
                let pt = if p.vararg {
                    Ty::List(Box::new(ptypes[i].clone()))
                } else if p.varkw {
                    Ty::Dict(Box::new(Ty::Str), Box::new(ptypes[i].clone()))
                } else {
                    ptypes[i].clone()
                };
                env.insert(p.name.clone(), pt);
            }
            let ret = infer_return(body, &env, &funcs_prev, &classes_prev, &modules);
            sig.ret = ret;
            funcs.insert(name.clone(), sig);
        }

        // update classes
        let mut working = classes_prev.clone();
        for cname in &order {
            let mut info = working.get(cname).cloned().unwrap();
            // refresh inherited methods from the (possibly updated) base so methods in a
            // subclass that call inherited methods see their real return types
            if let Some(bname) = info.base.clone() {
                if let Some(bi) = working.get(&bname).cloned() {
                    for (mname, mi) in &bi.methods {
                        if !info.own_methods.iter().any(|x| x == mname) {
                            info.methods.insert(mname.clone(), mi.clone());
                        }
                    }
                }
            }
            // init args from constructor call sites
            if let Some(tys) = scan.ctor_calls.get(cname) {
                for (i, t) in tys.iter().enumerate() {
                    if i < info.init_args.len() {
                        if let Some(tt) = t {
                            info.init_args[i] = tt.clone();
                        }
                    }
                }
            }
            if let Some(vi) = info.init_varkw {
                let mut unif: Option<Ty> = None;
                if let Some(ts) = scan.ctor_kws.get(cname) {
                    for t in ts.iter().flatten() {
                        match &unif {
                            Some(prev) if prev != t => {
                                return Err(format!(
                                    "class '{}': **kwargs values must share one type, got {:?} and {:?}",
                                    cname, prev, t
                                ));
                            }
                            _ => unif = Some(t.clone()),
                        }
                    }
                }
                if let Some(t) = unif {
                    if vi < info.init_args.len() {
                        info.init_args[vi] = t;
                    }
                }
            }
            // fields from init expressions
            let mut env: HashMap<String, Ty> = HashMap::new();
            for (i, (n, t)) in info.init_params.iter().zip(info.init_args.iter()).enumerate() {
                let pt = if Some(i) == info.init_vararg {
                    Ty::List(Box::new(t.clone()))
                } else if Some(i) == info.init_varkw {
                    Ty::Dict(Box::new(Ty::Str), Box::new(t.clone()))
                } else {
                    t.clone()
                };
                env.insert(n.clone(), pt);
            }
            let init_inits = info.field_inits.clone();
            for (f, init_e) in &init_inits {
                let ft = infer_ty(init_e, &env, &funcs_prev, &working, &modules)
                    .unwrap_or(Ty::Int);
                if let Some(slot) = info.fields.iter_mut().find(|(n, _)| n == f) {
                    slot.1 = ft;
                }
            }
            // propagate inherited field types (and matching base init args) to the base class
            // so base methods are inferred even when only the subclass is constructed
            if let Some(bname) = info.base.clone() {
                if let Some(mut binfo) = working.get(&bname).cloned() {
                    for (f, t) in &info.fields {
                        if let Some(slot) = binfo.fields.iter_mut().find(|(n, _)| n == f) {
                            slot.1 = t.clone();
                        }
                    }
                    let base_inits = binfo.field_inits.clone();
                    for (f, init_e) in &base_inits {
                        if let Expr::Name(p) = init_e {
                            if let Some(pi) = binfo.init_params.iter().position(|x| x == p) {
                                if let Some((_, t)) = info.fields.iter().find(|(n, _)| n == f) {
                                    if pi < binfo.init_args.len() {
                                        binfo.init_args[pi] = t.clone();
                                    }
                                }
                            }
                        }
                    }
                    working.insert(bname, binfo);
                }
            }
            // put field types into working for self.field references in method bodies
            working.insert(cname.clone(), info.clone());
            // methods
            let own = info.own_methods.clone();
            for mname in &own {
                let def = info.methods.get(mname).unwrap().def.clone();
                let mut ptypes = info.methods.get(mname).unwrap().params.clone();
                if let Some(tys) = scan.method_calls.get(&(cname.clone(), mname.clone())) {
                    for (i, t) in tys.iter().enumerate() {
                        if i < ptypes.len() {
                            if let Some(tt) = t {
                                ptypes[i] = tt.clone();
                            }
                        }
                    }
                }
                let is_static = info
                    .methods
                    .get(mname)
                    .map(|m| m.is_static)
                    .unwrap_or(false);
                if mname == "__eq__" && ptypes.len() == 1 {
                    ptypes[0] = Ty::Class(cname.clone());
                }
                if let Some(vi) = def.varkw {
                    let mut unif: Option<Ty> = None;
                    if let Some(ts) = scan.method_kws.get(&(cname.clone(), mname.clone())) {
                        for t in ts.iter().flatten() {
                            match &unif {
                                Some(prev) if prev != t => {
                                    return Err(format!(
                                        "method '{}.{}': **kwargs values must share one type, got {:?} and {:?}",
                                        cname, mname, prev, t
                                    ));
                                }
                                _ => unif = Some(t.clone()),
                            }
                        }
                    }
                    if let Some(t) = unif {
                        if vi < ptypes.len() {
                            ptypes[vi] = t;
                        }
                    }
                }
                let mut menv: HashMap<String, Ty> = HashMap::new();
                if !is_static {
                    menv.insert("self".to_string(), Ty::Class(cname.clone()));
                }
                for (i, (n, t)) in def.params.iter().zip(ptypes.iter()).enumerate() {
                    let pt = if Some(i) == def.vararg {
                        Ty::List(Box::new(t.clone()))
                    } else if Some(i) == def.varkw {
                        Ty::Dict(Box::new(Ty::Str), Box::new(t.clone()))
                    } else {
                        t.clone()
                    };
                    menv.insert(n.clone(), pt);
                }
                let mut ret = infer_return(&def.body, &menv, &funcs_prev, &working, &modules);
                if mname == "__eq__" {
                    ret = Ty::Bool;
                }
                let mutates = method_mutates(&def.body, cname, &working);
                if let Some(mi) = info.methods.get_mut(mname) {
                    mi.params = ptypes;
                    mi.ret = ret;
                    mi.mutates = mutates;
                }
            }
            working.insert(cname.clone(), info);
        }
        classes = working;
    }

    // Final inherited method info refresh (base methods already updated in place by passes because
    // base entries were updated before/after copies; keep both in sync)
    for cname in &order {
        let info = classes.get(cname).cloned().unwrap();
        if let Some(b) = &info.base {
            if let Some(bi) = classes.get(b).cloned() {
                let mut updated = info.clone();
                for (mname, mi) in &bi.methods {
                    if !updated.own_methods.iter().any(|x| x == mname) {
                        updated.methods.insert(mname.clone(), mi.clone());
                    }
                }
                classes.insert(cname.clone(), updated);
            }
        }
    }

    Ok(ProgramInfo {
        funcs,
        classes,
        modules,
        class_order: order,
    })
}
