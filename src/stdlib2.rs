use std::collections::HashMap;

use crate::ast::{BinOp, Expr, Param, Stmt};
use crate::types::{
    elem_type_of_iter, infer_lambda_body, infer_ty, need_args, no_kwargs, ClassInfo, FuncSig,
    ModuleEnv, Ty,
};

const EXTRA_MODULES: &[&str] = &["heapq", "bisect", "textwrap", "operator", "io"];

pub fn is_extra_module(name: &str) -> bool {
    EXTRA_MODULES.contains(&name)
}

/// Extra stdlib modules are aliased onto a supported module slot here and
/// handled by `module_call_ty2` / `module_call_code2` before the regular
/// stdlib dispatch.
pub fn remap_imports(stmts: &[Stmt]) -> Vec<Stmt> {
    stmts
        .iter()
        .map(|s| match s {
            Stmt::Import { module, alias } if is_extra_module(module) => Stmt::Import {
                module: "argparse".to_string(),
                alias: Some(alias.clone().unwrap_or_else(|| module.clone())),
            },
            Stmt::FromImport { module, names } if is_extra_module(module) => Stmt::FromImport {
                module: "argparse".to_string(),
                names: names.clone(),
            },
            other => other.clone(),
        })
        .collect()
}

pub(crate) fn itemgetter_index(key: &Expr, modules: &ModuleEnv) -> Option<i64> {
    match key {
        Expr::MethodCall { obj, name, args, kwargs }
            if name == "itemgetter" && kwargs.is_empty() && args.len() == 1 =>
        {
            let path = crate::types::path_name(obj)?;
            let (m, s) = modules.resolve_call(&format!("{}.{}", path, name))?;
            if m == "argparse" && s == "itemgetter" {
                if let Expr::Int(n) = &args[0] {
                    return Some(*n);
                }
            }
            None
        }
        Expr::Call { name, args, kwargs }
            if name == "itemgetter" && kwargs.is_empty() && args.len() == 1 =>
        {
            let (m, s) = modules.resolve_call("itemgetter")?;
            if m == "argparse" && s == "itemgetter" {
                if let Expr::Int(n) = &args[0] {
                    return Some(*n);
                }
            }
            None
        }
        _ => None,
    }
}

fn pred_elem(
    symbol: &str,
    pred: &Expr,
    elem: &Ty,
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> Result<(), String> {
    match pred {
        Expr::Lambda { params, body } => {
            if params.len() != 1 {
                return Err(format!("itertools.{}() lambda needs one parameter", symbol));
            }
            let out = infer_lambda_body(params, body, &[elem.clone()], env, funcs, classes, modules)?;
            if out == Ty::Unit {
                return Err(format!("itertools.{}() predicate has no value", symbol));
            }
            Ok(())
        }
        Expr::Name(fname) => {
            let sig = funcs
                .get(fname)
                .ok_or_else(|| format!("itertools.{}(): unknown function '{}'", symbol, fname))?;
            if sig.params.len() != 1 || sig.params[0] != *elem {
                return Err(format!(
                    "itertools.{}() function '{}' must take one {:?}",
                    symbol, fname, elem
                ));
            }
            if sig.ret == Ty::Unit {
                return Err(format!("itertools.{}() function '{}' returns nothing", symbol, fname));
            }
            Ok(())
        }
        _ => Err(format!(
            "itertools.{}() needs a lambda or the name of a function",
            symbol
        )),
    }
}

pub(crate) fn module_call_ty2(
    module: &str,
    symbol: &str,
    args: &[Expr],
    kwargs: &[(String, Expr)],
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> Option<Result<Ty, String>> {
    let arg = |i: usize| -> Result<Ty, String> {
        let a = args
            .get(i)
            .ok_or_else(|| format!("{}() is missing argument {}", symbol, i + 1))?;
        infer_ty(a, env, funcs, classes, modules)
    };
    let r: Result<Ty, String> = match (module, symbol) {
        ("argparse", "StringIO") => (|| {
            no_kwargs("io.StringIO", kwargs)?;
            if args.len() > 1 {
                return Err("io.StringIO() takes at most one argument".to_string());
            }
            if args.len() == 1 && arg(0)? != Ty::Str {
                return Err("io.StringIO() needs a string".to_string());
            }
            Ok(Ty::StringIO)
        })(),
        ("argparse", "heappush") => (|| {
            no_kwargs("heapq.heappush", kwargs)?;
            need_args("heapq.heappush", args, 2)?;
            let heap = arg(0)?;
            let inner = match heap {
                Ty::List(i) => *i,
                _ => return Err("heapq.heappush() needs a list heap".to_string()),
            };
            if arg(1)? != inner {
                return Err("heapq.heappush() value type does not match the heap".to_string());
            }
            Ok(Ty::Unit)
        })(),
        ("argparse", "heappop") => (|| {
            no_kwargs("heapq.heappop", kwargs)?;
            need_args("heapq.heappop", args, 1)?;
            match arg(0)? {
                Ty::List(i) => Ok(*i),
                _ => Err("heapq.heappop() needs a list heap".to_string()),
            }
        })(),
        ("argparse", "heapify") => (|| {
            no_kwargs("heapq.heapify", kwargs)?;
            need_args("heapq.heapify", args, 1)?;
            match arg(0)? {
                Ty::List(_) => Ok(Ty::Unit),
                _ => Err("heapq.heapify() needs a list heap".to_string()),
            }
        })(),
        ("argparse", "nlargest") | ("argparse", "nsmallest") => (|| {
            no_kwargs(&format!("heapq.{}", symbol), kwargs)?;
            need_args(symbol, args, 2)?;
            if arg(0)? != Ty::Int {
                return Err(format!("heapq.{}() n must be an int", symbol));
            }
            let t = arg(1)?;
            let elem = elem_type_of_iter(&t)
                .ok_or_else(|| format!("heapq.{}() needs an iterable", symbol))?;
            Ok(Ty::List(Box::new(elem)))
        })(),
        ("argparse", "bisect_left") | ("argparse", "bisect_right") => (|| {
            no_kwargs(&format!("bisect.{}", symbol), kwargs)?;
            if args.len() < 2 || args.len() > 4 {
                return Err(format!("bisect.{}() takes 2 to 4 arguments", symbol));
            }
            let lt = arg(0)?;
            let inner = match lt {
                Ty::List(i) => *i,
                _ => return Err(format!("bisect.{}() needs a list", symbol)),
            };
            if arg(1)? != inner {
                return Err(format!("bisect.{}() value type does not match the list", symbol));
            }
            for i in 2..args.len() {
                if arg(i)? != Ty::Int {
                    return Err(format!("bisect.{}() bounds must be ints", symbol));
                }
            }
            Ok(Ty::Int)
        })(),
        ("argparse", "insort") => (|| {
            no_kwargs("bisect.insort", kwargs)?;
            if args.len() < 2 || args.len() > 4 {
                return Err("bisect.insort() takes 2 to 4 arguments".to_string());
            }
            let lt = arg(0)?;
            let inner = match lt {
                Ty::List(i) => *i,
                _ => return Err("bisect.insort() needs a list".to_string()),
            };
            if arg(1)? != inner {
                return Err("bisect.insort() value type does not match the list".to_string());
            }
            for i in 2..args.len() {
                if arg(i)? != Ty::Int {
                    return Err("bisect.insort() bounds must be ints".to_string());
                }
            }
            Ok(Ty::Unit)
        })(),
        ("argparse", "dedent") => (|| {
            no_kwargs("textwrap.dedent", kwargs)?;
            need_args("textwrap.dedent", args, 1)?;
            if arg(0)? != Ty::Str {
                return Err("textwrap.dedent() needs a string".to_string());
            }
            Ok(Ty::Str)
        })(),
        ("argparse", "wrap") | ("argparse", "fill") => (|| {
            no_kwargs(&format!("textwrap.{}", symbol), kwargs)?;
            need_args(symbol, args, 2)?;
            if arg(0)? != Ty::Str || arg(1)? != Ty::Int {
                return Err(format!("textwrap.{}() needs (text, width)", symbol));
            }
            if symbol == "wrap" {
                Ok(Ty::List(Box::new(Ty::Str)))
            } else {
                Ok(Ty::Str)
            }
        })(),
        ("argparse", "add") | ("argparse", "sub") | ("argparse", "mul")
        | ("argparse", "truediv") => (|| {
            no_kwargs(&format!("operator.{}", symbol), kwargs)?;
            need_args(symbol, args, 2)?;
            let op = match symbol {
                "add" => BinOp::Add,
                "sub" => BinOp::Sub,
                "mul" => BinOp::Mul,
                _ => BinOp::Div,
            };
            let bin = Expr::Bin {
                op,
                l: Box::new(args[0].clone()),
                r: Box::new(args[1].clone()),
            };
            infer_ty(&bin, env, funcs, classes, modules)
        })(),
        ("argparse", "itemgetter") => Err(
            "operator.itemgetter is only supported directly as key= for sorted()/list.sort()/min()/max()"
                .to_string(),
        ),
        ("itertools", "count") => (|| {
            no_kwargs("itertools.count", kwargs)?;
            if args.len() > 2 {
                return Err("itertools.count() takes at most two arguments".to_string());
            }
            for i in 0..args.len() {
                if arg(i)? != Ty::Int {
                    return Err("itertools.count() arguments must be ints".to_string());
                }
            }
            Ok(Ty::List(Box::new(Ty::Int)))
        })(),
        ("itertools", "cycle") => (|| {
            no_kwargs("itertools.cycle", kwargs)?;
            need_args("itertools.cycle", args, 1)?;
            let t = arg(0)?;
            let elem = elem_type_of_iter(&t)
                .ok_or_else(|| "itertools.cycle() needs an iterable".to_string())?;
            Ok(Ty::List(Box::new(elem)))
        })(),
        ("itertools", "zip_longest") => (|| {
            if args.len() != 2 {
                return Err("itertools.zip_longest() needs two iterables".to_string());
            }
            let mut fill_ty: Option<Ty> = None;
            for (k, v) in kwargs {
                if k == "fillvalue" {
                    fill_ty = Some(infer_ty(v, env, funcs, classes, modules)?);
                } else {
                    return Err(format!("zip_longest() keyword '{}' is not supported", k));
                }
            }
            let ta = arg(0)?;
            let tb = arg(1)?;
            let ea = elem_type_of_iter(&ta)
                .ok_or_else(|| "zip_longest() needs iterables".to_string())?;
            let eb = elem_type_of_iter(&tb)
                .ok_or_else(|| "zip_longest() needs iterables".to_string())?;
            if ea != eb {
                return Err("zip_longest() iterables must share an element type".to_string());
            }
            match fill_ty {
                Some(ft) if ft != ea => {
                    return Err("zip_longest() fillvalue type must match the elements".to_string())
                }
                None => {
                    return Err(
                        "zip_longest() needs fillvalue= in this subset (None is not supported)"
                            .to_string(),
                    )
                }
                _ => {}
            }
            Ok(Ty::List(Box::new(Ty::Tuple(vec![ea, eb]))))
        })(),
        ("itertools", "takewhile") | ("itertools", "dropwhile")
        | ("itertools", "filterfalse") => (|| {
            no_kwargs(&format!("itertools.{}", symbol), kwargs)?;
            need_args(symbol, args, 2)?;
            let t = arg(1)?;
            let elem = elem_type_of_iter(&t)
                .ok_or_else(|| format!("itertools.{}() needs an iterable", symbol))?;
            pred_elem(symbol, &args[0], &elem, env, funcs, classes, modules)?;
            Ok(Ty::List(Box::new(elem)))
        })(),
        ("itertools", "starmap") => (|| {
            no_kwargs("itertools.starmap", kwargs)?;
            need_args("itertools.starmap", args, 2)?;
            let t = arg(1)?;
            let elem = elem_type_of_iter(&t)
                .ok_or_else(|| "itertools.starmap() needs a list of pairs".to_string())?;
            let (ta, tb) = match &elem {
                Ty::Tuple(ts) if ts.len() == 2 => (ts[0].clone(), ts[1].clone()),
                _ => return Err("itertools.starmap() needs an iterable of 2-tuples".to_string()),
            };
            match &args[0] {
                Expr::Lambda { params, body } => {
                    if params.len() != 2 {
                        return Err("starmap() lambda needs two parameters".to_string());
                    }
                    let out = infer_lambda_body(
                        params,
                        body,
                        &[ta, tb],
                        env,
                        funcs,
                        classes,
                        modules,
                    )?;
                    if out == Ty::Unit {
                        return Err("starmap() lambda has no value".to_string());
                    }
                    Ok(Ty::List(Box::new(out)))
                }
                Expr::Name(fname) => {
                    let sig = funcs
                        .get(fname)
                        .ok_or_else(|| format!("starmap(): unknown function '{}'", fname))?;
                    if sig.params.len() != 2 || sig.params[0] != ta || sig.params[1] != tb {
                        return Err(format!(
                            "starmap() function '{}' must take ({:?}, {:?})",
                            fname, ta, tb
                        ));
                    }
                    if sig.ret == Ty::Unit {
                        return Err(format!("starmap() function '{}' returns nothing", fname));
                    }
                    Ok(Ty::List(Box::new(sig.ret.clone())))
                }
                _ => Err("starmap() needs a lambda or the name of a function".to_string()),
            }
        })(),
        ("itertools", "permutations") | ("itertools", "combinations_with_replacement") => (|| {
            no_kwargs(&format!("itertools.{}", symbol), kwargs)?;
            need_args(symbol, args, 2)?;
            let t = arg(0)?;
            let elem = elem_type_of_iter(&t)
                .ok_or_else(|| format!("itertools.{}() needs an iterable", symbol))?;
            let r = match &args[1] {
                Expr::Int(n) => *n,
                _ => return Err(format!("itertools.{}() needs a literal int r", symbol)),
            };
            if r < 1 || r > 3 {
                return Err(format!("itertools.{}() supports r = 1..3 in this subset", symbol));
            }
            Ok(Ty::List(Box::new(Ty::Tuple(vec![elem; r as usize]))))
        })(),
        ("collections", "OrderedDict") => (|| {
            no_kwargs("collections.OrderedDict", kwargs)?;
            need_args("collections.OrderedDict", args, 1)?;
            let t = arg(0)?;
            match &t {
                Ty::List(inner) => match &**inner {
                    Ty::Tuple(ts) if ts.len() == 2 => {
                        if ts[0] != Ty::Str && ts[0] != Ty::Int {
                            return Err("OrderedDict() keys must be strings or ints".to_string());
                        }
                        Ok(Ty::Dict(Box::new(ts[0].clone()), Box::new(ts[1].clone())))
                    }
                    _ => Err("OrderedDict() needs a list of (key, value) pairs".to_string()),
                },
                _ => Err("OrderedDict() needs a list of (key, value) pairs".to_string()),
            }
        })(),
        ("statistics", "mode") => (|| {
            no_kwargs("statistics.mode", kwargs)?;
            need_args("statistics.mode", args, 1)?;
            let t = arg(0)?;
            let elem = match t {
                Ty::List(i) | Ty::Set(i) | Ty::Deque(i) => *i,
                _ => return Err("statistics.mode() needs a list of values".to_string()),
            };
            if !matches!(elem, Ty::Int | Ty::Str | Ty::Bool) {
                return Err("statistics.mode() supports int, str or bool values".to_string());
            }
            Ok(elem)
        })(),
        ("statistics", "variance") => (|| {
            no_kwargs("statistics.variance", kwargs)?;
            need_args("statistics.variance", args, 1)?;
            match arg(0)? {
                Ty::List(inner) if inner.numeric() => Ok(Ty::Float),
                Ty::Set(inner) if inner.numeric() => Ok(Ty::Float),
                Ty::Deque(inner) if inner.numeric() => Ok(Ty::Float),
                _ => Err("statistics.variance() needs a list of numbers".to_string()),
            }
        })(),
        ("csv", "reader") | ("csv", "DictReader") | ("csv", "writer")
        | ("csv", "DictWriter") => (|| {
            let mut has_delim = false;
            for (k, v) in kwargs {
                if k == "delimiter" {
                    has_delim = true;
                    if infer_ty(v, env, funcs, classes, modules)? != Ty::Str {
                        return Err("csv delimiter must be a string".to_string());
                    }
                } else if k == "fieldnames" && symbol == "DictWriter" {
                    // handled below
                } else {
                    return Err(format!("csv.{}() keyword '{}' is not supported", symbol, k));
                }
            }
            if !has_delim {
                return Err("\u{0}fallthrough".to_string());
            }
            match symbol {
                "reader" | "DictReader" => {
                    need_args(symbol, args, 1)?;
                    if arg(0)? != Ty::File {
                        return Err(format!("csv.{}() needs a file opened for reading", symbol));
                    }
                    if symbol == "DictReader" {
                        Ok(Ty::List(Box::new(Ty::Dict(
                            Box::new(Ty::Str),
                            Box::new(Ty::Str),
                        ))))
                    } else {
                        Ok(Ty::List(Box::new(Ty::List(Box::new(Ty::Str)))))
                    }
                }
                "writer" => {
                    need_args("csv.writer", args, 1)?;
                    if arg(0)? != Ty::File {
                        return Err("csv.writer() needs a file opened for writing".to_string());
                    }
                    Ok(Ty::CsvWriterDelim)
                }
                _ => {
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
                    let fa = fields_arg
                        .ok_or_else(|| "csv.DictWriter() needs fieldnames".to_string())?;
                    match infer_ty(fa, env, funcs, classes, modules)? {
                        Ty::List(inner) if *inner == Ty::Str => {}
                        _ => {
                            return Err(
                                "csv.DictWriter() fieldnames must be a list of strings".to_string()
                            )
                        }
                    }
                    Ok(Ty::CsvDictWriterDelim)
                }
            }
        })(),
        _ => return None,
    };
    if let Err(e) = &r {
        if e == "\u{0}fallthrough" {
            return None;
        }
    }
    Some(r)
}


/// Expand `Name = collections.namedtuple("Name", "a b")` (and the from-import
/// form) into a plain class definition with `__init__` and a `_fields` marker.
pub fn expand_namedtuples(stmts: &[Stmt]) -> Result<Vec<Stmt>, String> {
    let mut coll_aliases: Vec<String> = Vec::new();
    let mut nt_names: Vec<String> = Vec::new();
    for s in stmts {
        match s {
            Stmt::Import { module, alias } if module == "collections" => {
                coll_aliases.push(alias.clone().unwrap_or_else(|| "collections".to_string()));
            }
            Stmt::FromImport { module, names } if module == "collections" => {
                for (n, a) in names {
                    if n == "namedtuple" {
                        nt_names.push(a.clone().unwrap_or_else(|| n.clone()));
                    }
                }
            }
            _ => {}
        }
    }
    let is_nt_call = |call: &str| -> bool {
        if nt_names.iter().any(|n| n == call) {
            return true;
        }
        for al in &coll_aliases {
            if call == format!("{}.namedtuple", al) {
                return true;
            }
        }
        false
    };
    let mut out: Vec<Stmt> = Vec::new();
    for s in stmts {
        let mut replaced = false;
        if let Stmt::Assign { name, value } = s {
            let norm: Option<(String, &Vec<Expr>, &Vec<(String, Expr)>)> = match value {
                Expr::Call { name: cname, args, kwargs } => Some((cname.clone(), args, kwargs)),
                Expr::MethodCall { obj, name: mname, args, kwargs } if mname == "namedtuple" => {
                    match &**obj {
                        Expr::Name(m) if coll_aliases.iter().any(|a| a == m) => {
                            Some(("collections.namedtuple".to_string(), args, kwargs))
                        }
                        _ => None,
                    }
                }
                _ => None,
            };
            if let Some((cname, args, kwargs)) = norm {
                if is_nt_call(&cname) && kwargs.is_empty() && args.len() == 2 {
                    let fields: Vec<String> = match &args[1] {
                        Expr::List(items) => {
                            let mut fs = Vec::new();
                            for it in items {
                                match it {
                                    Expr::Str(x) => fs.push(x.clone()),
                                    _ => {
                                        return Err(
                                            "namedtuple() field list must contain string literals"
                                                .to_string(),
                                        )
                                    }
                                }
                            }
                            fs
                        }
                        Expr::Str(x) => x
                            .split(|c: char| c == ' ' || c == ',' || c == '\t')
                            .filter(|p| !p.is_empty())
                            .map(|p| p.to_string())
                            .collect(),
                        _ => {
                            return Err(
                                "namedtuple() field names must be a list of strings or a string"
                                    .to_string(),
                            )
                        }
                    };
                    if fields.is_empty() {
                        return Err("namedtuple() needs at least one field".to_string());
                    }
                    for f in &fields {
                        if !f
                            .chars()
                            .next()
                            .map(|c| c.is_ascii_alphabetic() || c == '_')
                            .unwrap_or(false)
                            || !f.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                        {
                            return Err(format!(
                                "namedtuple() field '{}' is not a valid identifier",
                                f
                            ));
                        }
                    }
                    let mut params: Vec<Param> = vec![Param {
                        name: "self".to_string(),
                        default: None,
                        vararg: false,
                        varkw: false,
                        kwonly: false,
                        annot: None,
                    }];
                    let mut init_body: Vec<Stmt> = Vec::new();
                    for f in &fields {
                        params.push(Param {
                            name: f.clone(),
                            default: None,
                            vararg: false,
                            varkw: false,
                            kwonly: false,
                            annot: None,
                        });
                        init_body.push(Stmt::AttrAssign {
                            obj: Expr::Name("self".to_string()),
                            attr: f.clone(),
                            value: Expr::Name(f.clone()),
                        });
                    }
                    let init_def = Stmt::FuncDef {
                        name: "__init__".to_string(),
                        params,
                        body: init_body,
                        is_static: false,
                        is_property: false,
                        is_lru_cache: false,
                    };
                    let fields_const = Stmt::Assign {
                        name: "_fields".to_string(),
                        value: Expr::Tuple(
                            fields.iter().map(|f| Expr::Str(f.clone())).collect(),
                        ),
                    };
                    out.push(Stmt::ClassDef {
                        name: name.clone(),
                        base: None,
                        body: vec![fields_const, init_def],
                        is_dataclass: false,
                    });
                    replaced = true;
                }
            }
        }
        if !replaced {
            out.push(s.clone());
        }
    }
    Ok(out)
}
