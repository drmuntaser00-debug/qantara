use std::collections::HashMap;

use crate::ast::{BinOp, CmpOp, Expr, FStrPart, Param, Pattern, Stmt, UnOp};

use super::*;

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
    "requests",
    "rich",
    "rich.console",
    "rich.table",
    "rich.progress",
    "rich.panel",
    "pygments",
    "pygments.lexers",
    "pygments.formatters",
    "click",
    "typing",
    "typing_extensions",
    "sqlite3",
    "urllib.parse",
    "urllib.request",
    "threading",
    "flask",
    "dotenv",
    "bs4",
];

pub const SUPPORTED_MODULES_TEXT: &str = "math, random, datetime, collections, json, re, sys, os, os.path, itertools, pathlib, csv, functools, time, statistics, string, hashlib, base64, dataclasses, argparse, requests, rich, pygments, click, typing, sqlite3, urllib.parse, urllib.request, threading, flask, dotenv, bs4";

pub fn module_refusal(module: &str) -> Option<String> {
    if module == "http.server" || module.starts_with("http.server.") || module == "socketserver" {
        Some(format!("'{}' is not supported: qantara has no HTTP server runtime (build the server in Rust; qantara translates non-server scripts).", module))
    } else {
        None
    }
}

impl ModuleEnv {
    pub fn add_import(&mut self, module: &str, alias: Option<&str>) -> Result<(), String> {
        if let Some(msg) = module_refusal(module) { return Err(msg); }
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
        if let Some(msg) = module_refusal(module) { return Err(msg); }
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
            | "SystemExit"
            | "KeyboardInterrupt"
    )
}

pub fn module_attr_ty(module: &str, symbol: &str) -> Result<Ty, String> {
    match (module, symbol) {
        ("math", "pi") | ("math", "e") | ("math", "tau") | ("math", "inf") | ("math", "nan") => Ok(Ty::Float),
        ("sys", "argv") => Ok(Ty::List(Box::new(Ty::Str))),
        ("sys", "version") => Ok(Ty::Str),
        ("sys", "maxsize") => Ok(Ty::Int),
        ("sys", "stderr") => Ok(Ty::Stderr),
        ("os", "environ") => Ok(Ty::Environ),
        ("os", "sep") | ("os", "pathsep") => Ok(Ty::Str),
        ("os.path", "sep") | ("os.path", "pathsep") => Ok(Ty::Str),
        ("re", "IGNORECASE") | ("re", "I") => Ok(Ty::Int),
        ("typing", "TYPE_CHECKING") => Ok(Ty::Bool),
        ("flask", "request") => Ok(Ty::Shim("QFlaskRequest".to_string())),
        ("flask", "current_app") => Ok(Ty::Shim("QFlask".to_string())),
        ("flask", "request.method") => Ok(Ty::Str),
        ("flask", "request.path") => Ok(Ty::Str),
        ("flask", "request.args") | ("flask", "request.form") => Ok(Ty::Dict(Box::new(Ty::Str), Box::new(Ty::Str))),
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
                "sqrt" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "sinh" | "cosh" | "tanh" | "exp" | "fabs" => {
                    need_args(symbol, args, 1)?;
                    let t = arg(0)?;
                    if !t.numeric() {
                        return Err(format!("math.{}() needs a number", symbol));
                    }
                    Ok(Ty::Float)
                }
                "log2" | "log10" => {
                    need_args(symbol, args, 1)?;
                    if !arg(0)?.numeric() {
                        return Err(format!("math.{}() needs a number", symbol));
                    }
                    Ok(Ty::Float)
                }
                "atan2" => {
                    need_args("math.atan2", args, 2)?;
                    if !arg(0)?.numeric() || !arg(1)?.numeric() {
                        return Err("math.atan2() needs numbers".to_string());
                    }
                    Ok(Ty::Float)
                }
                "radians" | "degrees" => {
                    need_args(symbol, args, 1)?;
                    if !arg(0)?.numeric() {
                        return Err(format!("math.{}() needs a number", symbol));
                    }
                    Ok(Ty::Float)
                }
                "dist" => {
                    need_args("math.dist", args, 2)?;
                    let t0 = arg(0)?;
                    let t1 = arg(1)?;
                    let elem_ok = |t: &Ty| -> Result<usize, String> {
                        match t {
                            Ty::List(i) | Ty::Deque(i) | Ty::Set(i) => {
                                if i.numeric() { Ok(0) } else { Err("math.dist() needs sequences of numbers".to_string()) }
                            }
                            Ty::Tuple(ts) => {
                                if ts.iter().all(|x| x.numeric()) {
                                    Ok(ts.len())
                                } else {
                                    Err("math.dist() needs sequences of numbers".to_string())
                                }
                            }
                            _ => Err("math.dist() needs sequences of numbers".to_string()),
                        }
                    };
                    let n0 = elem_ok(&t0)?;
                    let n1 = elem_ok(&t1)?;
                    if n0 != 0 && n1 != 0 && n0 != n1 {
                        return Err("math.dist() arguments must have the same length".to_string());
                    }
                    Ok(Ty::Float)
                }
                "trunc" => {
                    need_args(symbol, args, 1)?;
                    if !arg(0)?.numeric() {
                        return Err("math.trunc() needs a number".to_string());
                    }
                    Ok(Ty::Int)
                }
                "isinf" | "isfinite" => {
                    need_args(symbol, args, 1)?;
                    if !arg(0)?.numeric() {
                        return Err(format!("math.{}() needs a number", symbol));
                    }
                    Ok(Ty::Bool)
                }
                "hypot" | "copysign" => {
                    need_args(symbol, args, 2)?;
                    if !arg(0)?.numeric() || !arg(1)?.numeric() {
                        return Err(format!("math.{}() needs two numbers", symbol));
                    }
                    Ok(Ty::Float)
                }
                "comb" | "perm" => {
                    need_args(symbol, args, 2)?;
                    if arg(0)? != Ty::Int || arg(1)? != Ty::Int {
                        return Err(format!("math.{}() needs two integers", symbol));
                    }
                    Ok(Ty::Int)
                }
                "prod" => {
                    need_args(symbol, args, 1)?;
                    let t = arg(0)?;
                    let elem = match &t {
                        Ty::List(inner) | Ty::Set(inner) | Ty::Deque(inner) => (**inner).clone(),
                        Ty::Tuple(ts) if !ts.is_empty() => ts[0].clone(),
                        _ => return Err("math.prod() needs a list of numbers".to_string()),
                    };
                    if !elem.numeric() {
                        return Err("math.prod() needs a list of numbers".to_string());
                    }
                    Ok(elem)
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
                "randrange" => {
                    if args.is_empty() || args.len() > 3 {
                        return Err("random.randrange() takes 1 to 3 arguments".to_string());
                    }
                    for a in args {
                        if infer_ty(a, env, funcs, classes, modules)? != Ty::Int {
                            return Err("random.randrange() needs integer bounds".to_string());
                        }
                    }
                    Ok(Ty::Int)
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
            "date.today" => {
                need_args("date.today", args, 0)?;
                Ok(Ty::Date)
            }
            "date.fromisoformat" => {
                need_args("date.fromisoformat", args, 1)?;
                if arg(0)? != Ty::Str {
                    return Err("date.fromisoformat() needs a string".to_string());
                }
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
                        } else if k == "sort_keys" {
                            if infer_ty(v, env, funcs, classes, modules)? != Ty::Bool {
                                return Err("json.dumps(sort_keys=...) needs a bool".to_string());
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
                    for (k, v) in kwargs {
                        if k == "sort_keys" {
                            if infer_ty(v, env, funcs, classes, modules)? != Ty::Bool {
                                return Err("json.dump(sort_keys=...) needs a bool".to_string());
                            }
                        } else {
                            return Err(format!("json.dump() keyword '{}' is not supported", k));
                        }
                    }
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
                "search" | "match" | "fullmatch" => {
                    if args.len() < 2 || args.len() > 3 {
                        return Err(format!("re.{}() takes 2 or 3 arguments", symbol));
                    }
                    if arg(0)? != Ty::Str || arg(1)? != Ty::Str {
                        return Err(format!("re.{}() needs two strings", symbol));
                    }
                    if args.len() == 3 && arg(2)? != Ty::Int {
                        return Err(format!("re.{}() flags must be an integer", symbol));
                    }
                    Ok(Ty::Match)
                }
                "escape" => {
                    need_args("re.escape", args, 1)?;
                    if arg(0)? != Ty::Str {
                        return Err("re.escape() needs a string".to_string());
                    }
                    Ok(Ty::Str)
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
                    if !args.is_empty() {
                        let _ = arg(0)?;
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
                "basename" | "dirname" | "abspath" | "realpath" => {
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
                "split" => {
                    need_args(symbol, args, 1)?;
                    if arg(0)? != Ty::Str {
                        return Err("os.path.split() needs a string path".to_string());
                    }
                    Ok(Ty::Tuple(vec![Ty::Str, Ty::Str]))
                }
                "getsize" => {
                    need_args(symbol, args, 1)?;
                    if arg(0)? != Ty::Str {
                        return Err("os.path.getsize() needs a string path".to_string());
                    }
                    Ok(Ty::Int)
                }
                "getmtime" => {
                    need_args(symbol, args, 1)?;
                    if arg(0)? != Ty::Str {
                        return Err("os.path.getmtime() needs a string path".to_string());
                    }
                    Ok(Ty::Int)
                }
                "isabs" => {
                    need_args(symbol, args, 1)?;
                    if arg(0)? != Ty::Str {
                        return Err("os.path.isabs() needs a string path".to_string());
                    }
                    Ok(Ty::Bool)
                }
                "normpath" => {
                    need_args(symbol, args, 1)?;
                    if arg(0)? != Ty::Str {
                        return Err("os.path.normpath() needs a string path".to_string());
                    }
                    Ok(Ty::Str)
                }
                _ => Err(format!("os.path.{}() is not supported yet", symbol)),
            }
        }
        "itertools" => {
            if symbol != "product" {
                no_kwargs(&format!("itertools.{}", symbol), kwargs)?;
            }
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
                    let mut repeat: i64 = 1;
                    for (k, v) in kwargs {
                        if k == "repeat" {
                            match v {
                                Expr::Int(n) => repeat = *n,
                                _ => {
                                    return Err(
                                        "itertools.product() repeat must be a literal int"
                                            .to_string(),
                                    )
                                }
                            }
                        } else {
                            return Err(format!(
                                "itertools.product() keyword '{}' is not supported",
                                k
                            ));
                        }
                    }
                    if args.len() == 1 {
                        let a = arg(0)?;
                        let ea = elem_type_of_iter(&a)
                            .ok_or_else(|| "itertools.product() needs iterables".to_string())?;
                        if repeat < 1 || repeat > 4 {
                            return Err(
                                "itertools.product() repeat must be between 1 and 4".to_string()
                            );
                        }
                        Ok(Ty::List(Box::new(Ty::Tuple(vec![ea; repeat as usize]))))
                    } else if args.len() == 2 {
                        if repeat != 1 {
                            return Err(
                                "itertools.product() repeat= is only supported with one iterable"
                                    .to_string(),
                            );
                        }
                        let a = arg(0)?;
                        let b = arg(1)?;
                        let ea = elem_type_of_iter(&a)
                            .ok_or_else(|| "itertools.product() needs iterables".to_string())?;
                        let eb = elem_type_of_iter(&b)
                            .ok_or_else(|| "itertools.product() needs iterables".to_string())?;
                        Ok(Ty::List(Box::new(Ty::Tuple(vec![ea, eb]))))
                    } else {
                        Err("itertools.product() takes 1 or 2 iterables".to_string())
                    }
                }
                "pairwise" => {
                    need_args("itertools.pairwise", args, 1)?;
                    let a = arg(0)?;
                    let ea = elem_type_of_iter(&a)
                        .ok_or_else(|| "itertools.pairwise() needs an iterable".to_string())?;
                    Ok(Ty::List(Box::new(Ty::Tuple(vec![ea.clone(), ea]))))
                }
                "combinations" => {
                    need_args("itertools.combinations", args, 2)?;
                    let it = arg(0)?;
                    let elem = elem_type_of_iter(&it)
                        .ok_or_else(|| "itertools.combinations() needs an iterable".to_string())?;
                    match &args[1] {
                        Expr::Int(n) => {
                            let r = *n;
                            if r == 0 {
                                return Ok(Ty::List(Box::new(Ty::Tuple(vec![]))));
                            }
                            if r < 2 || r > 3 {
                                return Err(
                                    "itertools.combinations() supports r = 0, 2 or 3 for a literal r (use a variable r for any size)".to_string(),
                                );
                            }
                            Ok(Ty::List(Box::new(Ty::Tuple(vec![elem; r as usize]))))
                        }
                        _ => {
                            let rt = arg(1)?;
                            if rt != Ty::Int && rt != Ty::QVal {
                                return Err("itertools.combinations() r must be an int".to_string());
                            }
                            Ok(Ty::List(Box::new(Ty::List(Box::new(elem)))))
                        }
                    }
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
                        Ty::Str | Ty::Path | Ty::QVal => Ok(Ty::Path),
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
        "string" => {
            for (k, _) in kwargs {
                return Err(format!("string.{}() keyword '{}' is not supported", symbol, k));
            }
            match symbol {
                "capwords" => {
                    if args.is_empty() || args.len() > 2 {
                        return Err("string.capwords() takes 1 or 2 arguments".to_string());
                    }
                    if arg(0)? != Ty::Str {
                        return Err("string.capwords() needs a string".to_string());
                    }
                    if args.len() == 2 && arg(1)? != Ty::Str {
                        return Err("string.capwords() separator must be a string".to_string());
                    }
                    Ok(Ty::Str)
                }
                _ => Err(format!("string.{}() is not supported yet", symbol)),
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
            "mkdir" => {
                need_args("os.mkdir", args, 1)?;
                let pt = arg(0)?;
                if pt != Ty::Str && pt != Ty::Path {
                    return Err("os.mkdir() needs a path string".to_string());
                }
                Ok(Ty::Unit)
            }
            "rmdir" => {
                need_args("os.rmdir", args, 1)?;
                let pt = arg(0)?;
                if pt != Ty::Str && pt != Ty::Path {
                    return Err("os.rmdir() needs a path string".to_string());
                }
                Ok(Ty::Unit)
            }
            "rename" => {
                need_args("os.rename", args, 2)?;
                for i in 0..2 {
                    let pt = arg(i)?;
                    if pt != Ty::Str && pt != Ty::Path {
                        return Err("os.rename() needs path strings".to_string());
                    }
                }
                Ok(Ty::Unit)
            }
            "getenv" => {
                if args.is_empty() || args.len() > 2 {
                    return Err("os.getenv() takes 1 or 2 arguments".to_string());
                }
                if arg(0)? != Ty::Str {
                    return Err("os.getenv() needs a string key".to_string());
                }
                if args.len() == 2 && arg(1)? != Ty::Str {
                    return Err("os.getenv() default must be a string".to_string());
                }
                Ok(Ty::Str)
            }
            "cpu_count" => {
                need_args("os.cpu_count", args, 0)?;
                Ok(Ty::Int)
            }
            _ => Err(format!("os.{}() is not supported yet", symbol)),
        },
        "urllib.parse" => {
            let sym = symbol.strip_prefix("parse.").unwrap_or(symbol);
            match sym {
                "quote" | "quote_plus" | "unquote" | "unquote_plus" => {
                    need_args(sym, args, 1)?;
                    if arg(0)? != Ty::Str { return Err(format!("urllib.parse.{}() needs a string", sym)); }
                    for (k, v) in kwargs {
                        if sym == "quote" && k == "safe" {
                            if infer_ty(v, env, funcs, classes, modules)? != Ty::Str { return Err("quote(safe=...) needs a string".to_string()); }
                        } else { return Err(format!("urllib.parse.{}() keyword '{}' is not supported", sym, k)); }
                    }
                    Ok(Ty::Str)
                }
                "urlencode" => {
                    no_kwargs("urlencode", kwargs)?;
                    need_args("urlencode", args, 1)?;
                    match arg(0)? {
                        Ty::Dict(k, v) if *k == Ty::Str && *v == Ty::Str => Ok(Ty::Str),
                        _ => Err("urlencode() needs a dict of str -> str".to_string()),
                    }
                }
                "urlparse" | "urlsplit" => {
                    no_kwargs(sym, kwargs)?;
                    need_args(sym, args, 1)?;
                    if arg(0)? != Ty::Str { return Err(format!("{}( ) needs a string", sym)); }
                    Ok(Ty::Shim("QUrlParse".to_string()))
                }
                "parse_qs" => {
                    no_kwargs("parse_qs", kwargs)?;
                    need_args("parse_qs", args, 1)?;
                    if arg(0)? != Ty::Str { return Err("parse_qs() needs a string".to_string()); }
                    Ok(Ty::Dict(Box::new(Ty::Str), Box::new(Ty::List(Box::new(Ty::Str)))))
                }
                _ => Err(format!("urllib.parse.{} is not supported yet", sym)),
            }
        }
        "urllib.request" => {
            let sym = symbol.strip_prefix("request.").unwrap_or(symbol);
            match sym {
                "urlopen" => {
                    need_args("urlopen", args, 1)?;
                    if arg(0)? != Ty::Str { return Err("urllib.request.urlopen() needs a URL string".to_string()); }
                    for (k, v) in kwargs {
                        if k == "timeout" {
                            if !infer_ty(v, env, funcs, classes, modules)?.numeric() { return Err("urlopen(timeout=...) needs a number".to_string()); }
                        } else { return Err(format!("urlopen() keyword '{}' is not supported", k)); }
                    }
                    Ok(Ty::Shim("QUrlResp".to_string()))
                }
                _ => Err(format!("urllib.request.{} is not supported yet", sym)),
            }
        }
        "sqlite3" => match symbol {
            "connect" => {
                need_args("connect", args, 1)?;
                no_kwargs("connect", kwargs)?;
                if !matches!(arg(0)?, Ty::Str | Ty::Path | Ty::QVal) { return Err("sqlite3.connect() needs a path string".to_string()); }
                Ok(Ty::Shim("QSqlConn".to_string()))
            }
            _ => Err(format!("sqlite3.{} is not supported yet", symbol)),
        },
        "threading" => match symbol {
            "Thread" => {
                need_args("Thread", args, 0)?;
                for (k, v) in kwargs {
                    match k.as_str() {
                        "target" => { let _ = infer_ty(v, env, funcs, classes, modules)?; }
                        "args" => { match infer_ty(v, env, funcs, classes, modules)? { Ty::Tuple(_) | Ty::List(_) => {}, _ => return Err("Thread(args=...) needs a tuple or list".to_string()) } }
                        "name" => { if infer_ty(v, env, funcs, classes, modules)? != Ty::Str { return Err("Thread(name=...) needs a string".to_string()); } }
                        other => return Err(format!("Thread() keyword '{}' is not supported", other)),
                    }
                }
                Ok(Ty::Shim("QThread".to_string()))
            }
            "Lock" | "RLock" => { no_kwargs("Lock", kwargs)?; need_args("Lock", args, 0)?; Ok(Ty::Shim("QLock".to_string())) }
            "Event" => { no_kwargs("Event", kwargs)?; need_args("Event", args, 0)?; Ok(Ty::Shim("QEvent".to_string())) }
            "current_thread" => { no_kwargs("current_thread", kwargs)?; need_args("current_thread", args, 0)?; Ok(Ty::Shim("QCurThread".to_string())) }
            _ => Err(format!("threading.{} is not supported yet", symbol)),
        },
        "flask" => match symbol {
            "Flask" => {
                if args.len() > 1 { return Err("Flask() takes at most one argument (the import name)".to_string()); }
                no_kwargs("Flask", kwargs)?;
                if args.len() == 1 && arg(0)? != Ty::Str { return Err("Flask() needs a string name".to_string()); }
                Ok(Ty::Shim("QFlask".to_string()))
            }
            "render_template_string" | "render_template" => {
                need_args(symbol, args, 1)?;
                if arg(0)? != Ty::Str { return Err(format!("flask.{}() needs a template string/path", symbol)); }
                for (_, v) in kwargs {
                    let t = infer_ty(v, env, funcs, classes, modules)?;
                    if !matches!(t, Ty::Str | Ty::Int | Ty::Float | Ty::Bool | Ty::QVal | Ty::List(_) | Ty::Tuple(_) | Ty::Dict(_, _)) {
                        return Err(format!("flask.{}() needs template variables that can be passed as template values (scalars, lists, tuples, dicts)", symbol));
                    }
                }
                Ok(Ty::Str)
            }
            "get_flashed_messages" => {
                no_kwargs("get_flashed_messages", kwargs)?;
                if !args.is_empty() { return Err("get_flashed_messages() takes no arguments in this subset".to_string()); }
                Ok(Ty::List(Box::new(Ty::Str)))
            }
            "redirect" => {
                need_args("redirect", args, 1)?;
                if arg(0)? != Ty::Str { return Err("redirect() needs a URL string".to_string()); }
                for (k, v) in kwargs {
                    if k == "code" { if infer_ty(v, env, funcs, classes, modules)? != Ty::Int { return Err("redirect(code=...) needs an int".to_string()); } }
                    else { return Err(format!("redirect() keyword '{}' is not supported", k)); }
                }
                Ok(Ty::Str)
            }
            "url_for" => {
                need_args("url_for", args, 1)?;
                if arg(0)? != Ty::Str { return Err("url_for() needs an endpoint name".to_string()); }
                for (_, v) in kwargs {
                    let t = infer_ty(v, env, funcs, classes, modules)?;
                    if !matches!(t, Ty::Str | Ty::Int | Ty::Float | Ty::Bool) {
                        return Err("url_for() only supports scalar keyword values".to_string());
                    }
                }
                Ok(Ty::Str)
            }
            "flash" => {
                if args.is_empty() || args.len() > 2 { return Err("flash() takes 1 or 2 arguments".to_string()); }
                no_kwargs("flash", kwargs)?;
                for i in 0..args.len() { if arg(i)? != Ty::Str { return Err("flash() needs string arguments".to_string()); } }
                Ok(Ty::Unit)
            }
            "request.args.get" | "request.form.get" => {
                if args.is_empty() || args.len() > 2 { return Err(format!("flask.{}() takes 1 or 2 arguments", symbol)); }
                no_kwargs(&symbol, kwargs)?;
                if arg(0)? != Ty::Str { return Err(format!("flask.{}() needs a string key", symbol)); }
                if args.len() == 2 {
                    let t = arg(1)?;
                    if !matches!(t, Ty::Str | Ty::Int | Ty::Float | Ty::Bool) { return Err("the default value must be a scalar".to_string()); }
                }
                Ok(Ty::Str)
            }
            _ => Err(format!("flask.{} is not supported in this subset (supported: Flask, route, run, render_template, render_template_string, request.args/form/method, redirect, url_for, flash)", symbol)),
        },
        "requests" => req_call_ty(symbol, args, kwargs, env, funcs, classes, modules),
        "bs4" => match symbol {
            "BeautifulSoup" => {
                if args.is_empty() || args.len() > 2 {
                    return Err("BeautifulSoup() takes an HTML string and an optional parser name".to_string());
                }
                if !kwargs.is_empty() {
                    return Err("BeautifulSoup() does not support keyword arguments in this subset".to_string());
                }
                let ht = arg(0)?;
                if !matches!(ht, Ty::Str | Ty::QVal) {
                    return Err("BeautifulSoup() needs an HTML string".to_string());
                }
                if args.len() == 2 && arg(1)? != Ty::Str {
                    return Err("BeautifulSoup() parser name must be a string".to_string());
                }
                Ok(Ty::Shim("QBsTag".to_string()))
            }
            _ => Err(format!("bs4.{} is not supported in this subset (supported: BeautifulSoup)", symbol)),
        },
        "typing" | "typing_extensions" => match symbol {
            "cast" => { need_args("cast", args, 2)?; arg(1) }
            "TYPE_CHECKING" => Ok(Ty::Bool),
            _ => Err(format!("{}.{} is not supported at runtime (typing is only for annotations)", module, symbol)),
        },
        "rich" => match symbol {
            "print" => {
                for a in args {
                    let t = infer_ty(a, env, funcs, classes, modules)?;
                    if t == Ty::Unit { return Err("rich.print() argument has no value".to_string()); }
                }
                Ok(Ty::Unit)
            }
            _ => Err(format!("rich.{}() is not supported in this subset", symbol)),
        },
        "rich.console" => match symbol {
            "Console" => Ok(Ty::RichConsole),
            _ => Err(format!("rich.console.{} is not supported in this subset", symbol)),
        },
        "rich.table" => match symbol {
            "Table" => Ok(Ty::RichTable),
            _ => Err(format!("rich.table.{} is not supported in this subset", symbol)),
        },
        "rich.progress" => match symbol {
            "track" => { need_args("track", args, 1)?; arg(0) }
            _ => Err(format!("rich.progress.{} is not supported in this subset", symbol)),
        },
        "rich.panel" => match symbol {
            "Panel" => {
                need_args("Panel", args, 1)?;
                if arg(0)? != Ty::Str { return Err("Panel() needs a string body".to_string()); }
                Ok(Ty::Str)
            }
            _ => Err(format!("rich.panel.{} is not supported in this subset", symbol)),
        },
        "pygments" => match symbol {
            "highlight" => {
                if args.is_empty() || args.len() > 3 { return Err("highlight() takes 1 to 3 arguments".to_string()); }
                if arg(0)? != Ty::Str { return Err("highlight() needs a string".to_string()); }
                Ok(Ty::Str)
            }
            _ => Err(format!("pygments.{}() is not supported in this subset", symbol)),
        },
        "pygments.lexers" | "pygments.formatters" => Ok(Ty::Str),
        "dotenv" => match symbol {
            "load_dotenv" => {
                if args.len() > 1 { return Err("dotenv.load_dotenv() takes at most one argument (a path)".to_string()); }
                if !args.is_empty() && arg(0)? != Ty::Str { return Err("dotenv.load_dotenv() needs a path string".to_string()); }
                for (k, v) in kwargs {
                    match k.as_str() {
                        "dotenv_path" => { if infer_ty(v, env, funcs, classes, modules)? != Ty::Str { return Err("load_dotenv(dotenv_path=...) needs a string".to_string()); } }
                        "override" | "verbose" => { if infer_ty(v, env, funcs, classes, modules)? != Ty::Bool { return Err(format!("load_dotenv({}=...) needs a bool", k)); } }
                        other => return Err(format!("load_dotenv() keyword '{}' is not supported", other)),
                    }
                }
                Ok(Ty::Bool)
            }
            "dotenv_values" => {
                if args.len() > 1 { return Err("dotenv.dotenv_values() takes at most one argument (a path)".to_string()); }
                if !args.is_empty() && arg(0)? != Ty::Str { return Err("dotenv.dotenv_values() needs a path string".to_string()); }
                no_kwargs("dotenv_values", kwargs)?;
                Ok(Ty::Dict(Box::new(Ty::Str), Box::new(Ty::Str)))
            }
            _ => Err(format!("dotenv.{} is not supported", symbol)),
        },
        "click" => match symbol {
            "echo" => Ok(Ty::Unit),
            "Choice" => Ok(Ty::Str),
            _ => Err(format!("click.{}() is not supported in this subset (use @click.command/@click.option/@click.argument or click.echo)", symbol)),
        },
        _ => Err(format!("unsupported module '{}'", module)),
    }
}

pub(crate) fn req_call_ty(
    method: &str,
    args: &[Expr],
    kwargs: &[(String, Expr)],
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> Result<Ty, String> {
    if method == "Session" {
        no_kwargs("Session", kwargs)?;
        need_args("Session", args, 0)?;
        return Ok(Ty::ReqSession);
    }
    let valid = ["get", "post", "put", "delete", "request"];
    if !valid.contains(&method) {
        return Err(format!("requests.{} is not supported in this subset (supported: get, post, put, delete, request, Session)", method));
    }
    let mut idx = 0usize;
    if method == "request" {
        if args.is_empty() { return Err("request() is missing the HTTP method".to_string()); }
        let mt = infer_ty(&args[0], env, funcs, classes, modules)?;
        if mt != Ty::Str { return Err("request() method must be a string".to_string()); }
        idx = 1;
    }
    if args.len() <= idx { return Err(format!("requests.{}() needs a URL", method)); }
    let url_t = infer_ty(&args[idx], env, funcs, classes, modules)?;
    if url_t != Ty::Str { return Err("request URL must be a string".to_string()); }
    if args.len() > idx + 1 {
        return Err(format!("requests.{}() accepts only the URL positionally; use headers=, params=, json=, data=, timeout=", method));
    }
    let allowed = ["headers", "params", "json", "data", "timeout"];
    for (k, v) in kwargs {
        if !allowed.contains(&k.as_str()) {
            return Err(format!("requests keyword '{}' is not supported (supported: headers, params, json, data, timeout)", k));
        }
        let t = infer_ty(v, env, funcs, classes, modules)?;
        match k.as_str() {
            "headers" | "params" => match &t {
                Ty::Dict(key, _) => { if **key != Ty::Str { return Err(format!("{} must be a dict with string keys", k)); } }
                _ => return Err(format!("{} must be a dict", k)),
            },
            "json" => {
                let ok = matches!(t, Ty::Dict(_, _) | Ty::List(_) | Ty::Json | Ty::Str | Ty::Int | Ty::Float | Ty::Bool | Ty::Tuple(_));
                if !ok { return Err("json= needs a dict, list or primitive value".to_string()); }
            }
            "data" => {
                let ok = matches!(t, Ty::Str | Ty::Dict(_, _) | Ty::Json);
                if !ok { return Err("data= needs a string or dict".to_string()); }
            }
            "timeout" => { if !matches!(t, Ty::Int | Ty::Float) { return Err("timeout= needs a number".to_string()); } }
            _ => {}
        }
    }
    Ok(Ty::ReqResponse)
}

pub fn shim_attr_ty(shim: &str, name: &str) -> Result<Ty, String> {
    match (shim, name) {
        ("QUrlParse", "scheme" | "netloc" | "path" | "params" | "query" | "fragment" | "hostname") => Ok(Ty::Str),
        ("QUrlParse", "port") => Ok(Ty::Int),
        ("QUrlResp", "status" | "status_code") => Ok(Ty::Int),
        ("QUrlResp", "text") => Ok(Ty::Str),
        ("QCurThread", "name") => Ok(Ty::Str),
        ("QFlaskRequest", "method") | ("QFlaskRequest", "path") => Ok(Ty::Str),
        ("QFlaskRequest", "args") | ("QFlaskRequest", "form") => Ok(Ty::Dict(Box::new(Ty::Str), Box::new(Ty::Str))),
        ("QFlask", "config") => Ok(Ty::Shim("QFlaskConfig".to_string())),
        ("QFlask", "cli") => Ok(Ty::Shim("QFlaskCli".to_string())),
        ("QBsTag", "name") | ("QBsTag", "text") | ("QBsTag", "string") => Ok(Ty::Str),
        ("QBsTag", "attrs") => Ok(Ty::Dict(Box::new(Ty::Str), Box::new(Ty::Str))),
        ("QBsTag", _) => Ok(Ty::Shim("QBsTag".to_string())),
        _ => Err(format!("attribute '{}' is not supported on {}", name, shim)),
    }
}

pub fn shim_method_ty(
    shim: &str,
    method: &str,
    args: &[Expr],
    kwargs: &[(String, Expr)],
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> Result<Ty, String> {
    let arg = |i: usize| -> Result<Ty, String> {
        let a = args.get(i).ok_or_else(|| format!("{}() is missing argument {}", method, i + 1))?;
        infer_ty(a, env, funcs, classes, modules)
    };
    match shim {
        "QUrlParse" => match method {
            "geturl" => { no_kwargs(method, kwargs)?; need_args(method, args, 0)?; Ok(Ty::Str) }
            _ => Err(format!("method '{}' is not supported on urlparse result", method)),
        },
        "QUrlResp" => match method {
            "read" => { no_kwargs(method, kwargs)?; need_args(method, args, 0)?; Ok(Ty::Str) }
            "getcode" => { no_kwargs(method, kwargs)?; need_args(method, args, 0)?; Ok(Ty::Int) }
            _ => Err(format!("method '{}' is not supported on urlopen response", method)),
        },
        "QSqlConn" => match method {
            "execute" => {
                if args.is_empty() || args.len() > 2 { return Err("execute() takes 1 or 2 arguments (sql, params)".to_string()); }
                no_kwargs(method, kwargs)?;
                if arg(0)? != Ty::Str { return Err("execute() needs a SQL string".to_string()); }
                if args.len() == 2 {
                    match arg(1)? { Ty::List(_) | Ty::Tuple(_) => {}, _ => return Err("execute() params must be a list or tuple".to_string()) }
                }
                Ok(Ty::Shim("QSqlCursor".to_string()))
            }
            "cursor" => { no_kwargs(method, kwargs)?; need_args(method, args, 0)?; Ok(Ty::Shim("QSqlCursor".to_string())) }
            "commit" | "rollback" | "close" => { no_kwargs(method, kwargs)?; need_args(method, args, 0)?; Ok(Ty::Unit) }
            _ => Err(format!("method '{}' is not supported on sqlite3 connection", method)),
        },
        "QSqlCursor" => match method {
            "fetchall" => { no_kwargs(method, kwargs)?; need_args(method, args, 0)?; Ok(Ty::List(Box::new(Ty::List(Box::new(Ty::QVal))))) }
            "fetchone" => { no_kwargs(method, kwargs)?; need_args(method, args, 0)?; Ok(Ty::List(Box::new(Ty::QVal))) }
            "execute" => {
                if args.is_empty() || args.len() > 2 { return Err("execute() takes 1 or 2 arguments".to_string()); }
                no_kwargs(method, kwargs)?;
                Ok(Ty::Shim("QSqlCursor".to_string()))
            }
            _ => Err(format!("method '{}' is not supported on sqlite3 cursor", method)),
        },
        "QFlask" => match method {
            "route" => {
                if args.len() != 4 { return Err("app.route() expects (rule, methods, endpoint, handler)".to_string()); }
                no_kwargs(method, kwargs)?;
                for i in 0..3 { if arg(i)? != Ty::Str { return Err("app.route() rule, methods and endpoint must be strings".to_string()); } }
                match &args[3] {
                    Expr::Name(n) => {
                        let sig = funcs.get(n).ok_or_else(|| format!("app.route() handler '{}' must be a function defined in this file", n))?;
                        if !sig.params.is_empty() { return Err("app.route() handler must take no arguments (path parameters are not supported yet)".to_string()); }
                        if sig.ret == Ty::Unit { return Err("app.route() handler must return a string (or redirect())".to_string()); }
                    }
                    _ => return Err("app.route() handler must be a function name".to_string()),
                }
                Ok(Ty::Unit)
            }
            "run" => {
                if !args.is_empty() { return Err("app.run() takes keyword arguments only (host=, port=)".to_string()); }
                for (k, v) in kwargs {
                    match k.as_str() {
                        "host" => { if infer_ty(v, env, funcs, classes, modules)? != Ty::Str { return Err("run(host=...) needs a string".to_string()); } }
                        "port" => { if infer_ty(v, env, funcs, classes, modules)? != Ty::Int { return Err("run(port=...) needs an int".to_string()); } }
                        "debug" => { if infer_ty(v, env, funcs, classes, modules)? != Ty::Bool { return Err("run(debug=...) needs a bool".to_string()); } }
                        other => return Err(format!("app.run() keyword '{}' is not supported", other)),
                    }
                }
                Ok(Ty::Unit)
            }
            "app_context" => {
                no_kwargs(method, kwargs)?;
                need_args(method, args, 0)?;
                Ok(Ty::Unit)
            }
            _ => Err(format!("method '{}' is not supported on Flask app (supported: route, run, app_context)", method)),
        },
        "QFlaskConfig" => match method {
            "get" => {
                no_kwargs(method, kwargs)?;
                if args.is_empty() || args.len() > 2 { return Err("config.get() takes a key and an optional default".to_string()); }
                if arg(0)? != Ty::Str { return Err("config.get() needs a string key".to_string()); }
                if args.len() == 1 { return Ok(Ty::QVal); }
                let dt = arg(1)?;
                if !matches!(dt, Ty::Str | Ty::Int | Ty::Float | Ty::Bool | Ty::QVal) {
                    return Err("config.get() default must be a scalar".to_string());
                }
                Ok(dt)
            }
            "update" => {
                no_kwargs(method, kwargs)?;
                need_args(method, args, 1)?;
                match arg(0)? {
                    Ty::Dict(k, _) if *k == Ty::Str => {}
                    Ty::QVal => {}
                    _ => return Err("config.update() needs a dict".to_string()),
                }
                Ok(Ty::Unit)
            }
            "from_object" => {
                no_kwargs(method, kwargs)?;
                need_args(method, args, 1)?;
                if arg(0)? != Ty::Str { return Err("config.from_object() needs a dotted class name string".to_string()); }
                Ok(Ty::Unit)
            }
            _ => Err(format!("method '{}' is not supported on app.config", method)),
        },
        "QFlaskCli" => match method {
            "add_command" => {
                no_kwargs(method, kwargs)?;
                need_args(method, args, 1)?;
                if !matches!(&args[0], Expr::Name(_)) { return Err("app.cli.add_command() needs a function name".to_string()); }
                Ok(Ty::Unit)
            }
            _ => Err(format!("method '{}' is not supported on app.cli", method)),
        },
        "QThread" => match method {
            "start" | "join" => { no_kwargs(method, kwargs)?; need_args(method, args, 0)?; Ok(Ty::Unit) }
            "is_alive" => { no_kwargs(method, kwargs)?; need_args(method, args, 0)?; Ok(Ty::Bool) }
            _ => Err(format!("method '{}' is not supported on Thread", method)),
        },
        "QLock" => match method {
            "acquire" => {
                if args.len() > 1 { return Err("acquire() takes at most one argument".to_string()); }
                for (k, v) in kwargs {
                    if k != "blocking" { return Err(format!("acquire() keyword '{}' is not supported", k)); }
                    let _ = infer_ty(v, env, funcs, classes, modules)?;
                }
                Ok(Ty::Bool)
            }
            "release" => { no_kwargs(method, kwargs)?; need_args(method, args, 0)?; Ok(Ty::Unit) }
            _ => Err(format!("method '{}' is not supported on Lock", method)),
        },
        "QEvent" => match method {
            "set" | "clear" => { no_kwargs(method, kwargs)?; need_args(method, args, 0)?; Ok(Ty::Unit) }
            "is_set" => { no_kwargs(method, kwargs)?; need_args(method, args, 0)?; Ok(Ty::Bool) }
            "wait" => {
                if args.len() > 1 { return Err("wait() takes at most one argument".to_string()); }
                for (k, v) in kwargs {
                    if k != "timeout" { return Err(format!("wait() keyword '{}' is not supported", k)); }
                    let _ = infer_ty(v, env, funcs, classes, modules)?;
                }
                Ok(Ty::Bool)
            }
            _ => Err(format!("method '{}' is not supported on Event", method)),
        },
        "QBsTag" => match method {
            "find" | "find_all" => {
                if args.is_empty() || args.len() > 2 {
                    return Err(format!("{}() takes a tag name and optional attribute filters", method));
                }
                let nt = arg(0)?;
                if nt != Ty::Str && nt != Ty::QVal {
                    return Err(format!("{}() tag name must be a string", method));
                }
                if args.len() == 2 {
                    let at = arg(1)?;
                    if !matches!(at, Ty::Dict(_, _) | Ty::QVal) {
                        return Err(format!("{}() positional filters must be a dict", method));
                    }
                }
                for (k, v) in kwargs {
                    if matches!(k.as_str(), "limit" | "recursive" | "string") {
                        return Err(format!("{}() keyword '{}' is not supported in this subset", method, k));
                    }
                    let vt = infer_ty(v, env, funcs, classes, modules)?;
                    if !matches!(vt, Ty::Str | Ty::Int | Ty::Float | Ty::Bool | Ty::QVal | Ty::Dict(_, _)) {
                        return Err(format!("{}() attribute filter '{}' needs a string or True", method, k));
                    }
                }
                if method == "find" {
                    Ok(Ty::Shim("QBsTag".to_string()))
                } else {
                    Ok(Ty::List(Box::new(Ty::Shim("QBsTag".to_string()))))
                }
            }
            "select" | "select_one" => {
                if args.len() != 1 {
                    return Err(format!("{}() takes one CSS selector", method));
                }
                let ct = arg(0)?;
                if ct != Ty::Str && ct != Ty::QVal {
                    return Err(format!("{}() selector must be a string", method));
                }
                if method == "select" {
                    Ok(Ty::List(Box::new(Ty::Shim("QBsTag".to_string()))))
                } else {
                    Ok(Ty::Shim("QBsTag".to_string()))
                }
            }
            "get_text" => {
                if args.len() > 1 {
                    return Err("get_text() takes at most one positional argument".to_string());
                }
                if !args.is_empty() {
                    let st = arg(0)?;
                    if st != Ty::Str && st != Ty::QVal {
                        return Err("get_text() separator must be a string".to_string());
                    }
                }
                for (k, v) in kwargs {
                    let vt = infer_ty(v, env, funcs, classes, modules)?;
                    match k.as_str() {
                        "separator" => { if vt != Ty::Str && vt != Ty::QVal { return Err("get_text(separator=...) needs a string".to_string()); } }
                        "strip" => { if vt != Ty::Bool && vt != Ty::QVal { return Err("get_text(strip=...) needs a bool".to_string()); } }
                        other => return Err(format!("get_text() keyword '{}' is not supported", other)),
                    }
                }
                Ok(Ty::Str)
            }
            "get" => {
                if args.len() != 1 {
                    return Err("get() takes one attribute name".to_string());
                }
                let at = arg(0)?;
                if at != Ty::Str && at != Ty::QVal {
                    return Err("get() attribute name must be a string".to_string());
                }
                Ok(Ty::Str)
            }
            "has_attr" => {
                if args.len() != 1 {
                    return Err("has_attr() takes one attribute name".to_string());
                }
                let at = arg(0)?;
                if at != Ty::Str && at != Ty::QVal {
                    return Err("has_attr() attribute name must be a string".to_string());
                }
                Ok(Ty::Bool)
            }
            _ => Err(format!("method '{}' is not supported on bs4 tag", method)),
        },
        _ => Err(format!("method '{}' is not supported on {}", method, shim)),
    }
}
