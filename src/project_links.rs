//! Cross-file linking for project mode (v0.36.0).
//!
//! Project mode converts every source file into its own Rust module. This
//! module builds a project-level symbol table for Python files so that a file
//! importing a sibling module calls the real Rust function in that module
//! (`crate::py::b::add(...)`) instead of failing with `unknown function`.
//!
//! How the Python linking works:
//! 1. Each converted Python module is scanned for its top-level functions
//!    (source AST: names, parameters, whether the signature is simple) and
//!    their generated Rust signatures (return type, whether the body is a
//!    lenient panic stub).
//! 2. For every file, `from .a import f` / `import a` imports that resolve to a
//!    sibling module in the project are planned. Linkable functions get a
//!    synthetic Python stub appended to the file's source so the existing
//!    single-file type checker and code generator accept the calls; the
//!    stub's Rust `fn` block is then deleted and every call site is rewritten
//!    to the fully qualified `crate::py::<module>::<fn>` path.
//! 3. Imports that are not linkable (constants, classes, functions with
//!    defaults/*args or complex return types, missing modules, shadowed names)
//!    are recorded as `stub` links with a clear reason and a warning on stderr,
//!    and keep the previous standalone behaviour.

use std::collections::{HashMap, HashSet};

use crate::ast::Stmt;

#[derive(Clone, Debug)]
pub struct LinkEntry {
    pub from_file: String,
    pub to_file: String,
    pub symbol: String,
    /// `linked` or `stub`.
    pub status: String,
    pub reason: Option<String>,
    pub from_lang: String,
    pub to_lang: String,
}

#[derive(Clone, Debug)]
pub struct PyFileInput {
    pub rel: String,
    pub abs: std::path::PathBuf,
    pub full: String,
    pub source: String,
    pub rust: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct PyFilePlan {
    pub rel: String,
    pub new_source: Option<String>,
    /// Top-level generated Rust `fn` names to delete (synthetic stubs).
    pub delete_fns: Vec<String>,
    pub delete_classes: Vec<String>,
    pub class_imports: Vec<(String, String)>,
    /// (call token, replacement path) pairs, e.g. ("add", "crate::py::a::add").
    pub call_rewrites: Vec<(String, String)>,
    pub links: Vec<LinkEntry>,
    pub warnings: Vec<String>,
    /// Rust module paths ("py::a") this file imports from.
    pub deps: Vec<String>,
}

fn is_rust_keyword(s: &str) -> bool {
    matches!(
        s,
        "as" | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
            | "async"
            | "await"
            | "try"
            | "abstract"
            | "become"
            | "box"
            | "do"
            | "final"
            | "macro"
            | "override"
            | "priv"
            | "typeof"
            | "unsized"
            | "virtual"
            | "yield"
            | "gen"
    ) || s == "Self"
}

fn rust_ident_for(n: &str) -> String {
    if n == "HashMap" {
        return "HashMap__q".to_string();
    }
    if is_rust_keyword(n) && !matches!(n, "self" | "Self" | "super" | "crate" | "true" | "false")
    {
        format!("r#{}", n)
    } else {
        n.to_string()
    }
}

fn is_std_module(module: &str) -> bool {
    crate::types::SUPPORTED_MODULES.contains(&module)
}

fn parse_py_ast(src: &str) -> Option<Vec<Stmt>> {
    let clean = match crate::raw::extract(src) {
        Ok(r) => r.source,
        Err(_) => src.to_string(),
    };
    let (toks, lines) = crate::lexer::tokenize_with_lines(&clean).ok()?;
    let mut p = crate::parser::Parser::with_lines(toks, lines);
    p.lenient = true;
    p.quiet = true;
    p.parse_module().ok()
}

/// Python module name from a project-relative path: `pkg/mod.py` -> `pkg.mod`,
/// `pkg/__init__.py` -> `pkg`, `a.py` -> `a`.
fn py_module_name(rel: &str) -> String {
    let mut parts: Vec<String> = rel.split('/').map(|s| s.to_string()).collect();
    if let Some(last) = parts.last_mut() {
        if let Some(stripped) = last.strip_suffix(".py") {
            *last = stripped.to_string();
        }
    }
    if parts.last().map(|s| s == "__init__").unwrap_or(false) {
        parts.pop();
    }
    parts.join(".")
}

fn py_file_dir(rel: &str) -> Vec<String> {
    let mut parts: Vec<&str> = rel.split('/').collect();
    parts.pop();
    parts.into_iter().map(|s| s.to_string()).collect()
}

fn py_stem_map(inputs: &[PyFileInput]) -> HashMap<String, Vec<String>> {
    let mut m: HashMap<String, Vec<String>> = HashMap::new();
    for inp in inputs {
        let mname = py_module_name(&inp.rel);
        if mname.is_empty() {
            continue;
        }
        let base = inp.rel.rsplit('/').next().unwrap_or(&inp.rel);
        let stem = if base == "__init__.py" {
            mname.rsplit('.').next().unwrap_or(&mname).to_string()
        } else {
            base.strip_suffix(".py").unwrap_or(base).to_string()
        };
        if stem.is_empty() {
            continue;
        }
        let e = m.entry(stem).or_default();
        if !e.contains(&mname) {
            e.push(mname);
        }
    }
    m
}

/// Directory prefixes of every Python file (namespace packages without
/// `__init__.py` still work as importable packages).
fn py_pkg_dirs(inputs: &[PyFileInput]) -> HashSet<String> {
    let mut s = HashSet::new();
    for inp in inputs {
        let parts: Vec<&str> = inp.rel.split('/').collect();
        if parts.len() < 2 {
            continue;
        }
        let mut acc = String::new();
        for p in &parts[..parts.len() - 1] {
            if !acc.is_empty() {
                acc.push('.');
            }
            acc.push_str(p);
            s.insert(acc.clone());
        }
    }
    s
}

fn resolve_py_module(
    rel: &str,
    module: &str,
    mods: &HashMap<String, PyModule>,
    stems: &HashMap<String, Vec<String>>,
    pkg_dirs: &HashSet<String>,
) -> Option<String> {
    let module = module.trim();
    if module.is_empty() {
        return None;
    }
    let known = |n: &str| mods.contains_key(n) || pkg_dirs.contains(n);
    if module.starts_with('.') {
        let dots = module.chars().take_while(|c| *c == '.').count();
        let rest = &module[dots..];
        let mut base = py_file_dir(rel);
        let up = dots - 1;
        if up > base.len() {
            return None;
        }
        let keep = base.len() - up;
        base.truncate(keep);
        if !rest.is_empty() {
            for p in rest.split('.') {
                base.push(p.to_string());
            }
        }
        let name = base.join(".");
        if !name.is_empty() && known(&name) {
            return Some(name);
        }
        None
    } else {
        if known(module) {
            return Some(module.to_string());
        }
        let mut base = py_file_dir(rel);
        if !base.is_empty() {
            for p in module.split('.') {
                base.push(p.to_string());
            }
            let name = base.join(".");
            if known(&name) {
                return Some(name);
            }
        }
        // Fallback: a bare module name whose file stem is unique in the project.
        if !module.contains('.') {
            if let Some(v) = stems.get(module) {
                if v.len() == 1 {
                    return Some(v[0].clone());
                }
            }
        }
        None
    }
}

fn find_matching_paren(s: &str, open: usize) -> Option<usize> {
    let b = s.as_bytes();
    let mut depth = 0i32;
    let mut i = open;
    while i < b.len() {
        match b[i] {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Parse a top-level generated Rust function header line: returns
/// `(rust_name, return_type)`.
fn parse_rust_top_fn_line(line: &str) -> Option<(String, String)> {
    let owned = line.strip_prefix("pub fn ").map(|r| format!("fn {}", r));
    let line: &str = match &owned {
        Some(s) => s.as_str(),
        None => line,
    };
    if !line.starts_with("fn ") {
        return None;
    }
    let rest = &line[3..];
    let open = rest.find('(')?;
    let name = rest[..open].trim().to_string();
    if name.is_empty() {
        return None;
    }
    let close = find_matching_paren(rest, open)?;
    let after = rest[close + 1..].trim();
    let ret = if let Some(r) = after.strip_prefix("->") {
        let r = r.trim();
        let r = r.split('{').next().unwrap_or("()").trim().to_string();
        if r.is_empty() {
            "()".to_string()
        } else {
            r
        }
    } else {
        "()".to_string()
    };
    Some((name, ret))
}

fn parse_rust_top_fn_param_tys(line: &str) -> Vec<String> {
    let rest = if let Some(r) = line.trim_start().strip_prefix("pub fn ") {
        r
    } else if let Some(r) = line.trim_start().strip_prefix("fn ") {
        r
    } else {
        return Vec::new();
    };
    let open = match rest.find('(') {
        Some(x) => x,
        None => return Vec::new(),
    };
    let close = match find_matching_paren(rest, open) {
        Some(c) => c,
        None => return Vec::new(),
    };
    let inside = &rest[open + 1..close];
    let mut depth = 0i32;
    let mut cur = String::new();
    let mut parts: Vec<String> = Vec::new();
    for ch in inside.chars() {
        match ch {
            '<' | '(' | '[' => { depth += 1; cur.push(ch); }
            '>' | ')' | ']' => { depth -= 1; cur.push(ch); }
            ',' if depth == 0 => { parts.push(cur.clone()); cur.clear(); }
            _ => cur.push(ch),
        }
    }
    if !cur.trim().is_empty() { parts.push(cur); }
    let mut out = Vec::new();
    for part in parts {
        let p = part.trim();
        if p.is_empty() || p == "self" || p == "&self" || p == "&mut self" {
            continue;
        }
        let p = p.strip_prefix("mut ").unwrap_or(p).trim();
        if let Some(idx) = p.find(':') {
            out.push(p[idx + 1..].trim().to_string());
        }
    }
    out
}

fn rust_ty_to_py_annot(ty: &str) -> Option<&'static str> {
    match ty.trim() {
        "i64" => Some("int"),
        "f64" => Some("float"),
        "bool" => Some("bool"),
        "String" | "&str" | "&'static str" => Some("str"),
        "Vec<i64>" => Some("list[int]"),
        "Vec<f64>" => Some("list[float]"),
        "Vec<String>" => Some("list[str]"),
        "Vec<bool>" => Some("list[bool]"),
        "Vec<QVal>" => Some("list[Any]"),
        "QVal" => Some("Any"),
        "QFlask" => Some("QFlask"),
        "QFlaskConfig" => Some("QFlaskConfig"),
        "Rc<RefCell<QSqlConn>>" => Some("QSqlConn"),
        "Rc<RefCell<QSqlCursor>>" => Some("QSqlCursor"),
        "QSqlCursor" => Some("QSqlCursor"),
        "QPath" => Some("Path"),
        "QFile" => Some("QFile"),
        "QJson" => Some("QJson"),
        "QDate" => Some("QDate"),
        "QDateTime" => Some("QDateTime"),
        "QTimeDelta" => Some("QTimeDelta"),
        "QMatch" => Some("QMatch"),
        "QUrlResp" => Some("QUrlResp"),
        "QUrlParse" => Some("QUrlParse"),
        _ => None,
    }
}

/// Map every top-level generated `fn` in a Python module to (return type,
/// is_lenient_stub).
fn rust_fn_table(rust: &str) -> HashMap<String, (String, bool)> {
    let lines: Vec<&str> = rust.split_inclusive('\n').collect();
    let mut out = HashMap::new();
    let mut i = 0usize;
    while i < lines.len() {
        if let Some((name, ret)) = parse_rust_top_fn_line(lines[i]) {
            let mut depth = 0i32;
            let mut started = false;
            let mut j = i;
            let mut body = String::new();
            while j < lines.len() {
                body.push_str(lines[j]);
                for ch in lines[j].chars() {
                    if ch == '{' {
                        depth += 1;
                        started = true;
                    } else if ch == '}' {
                        depth -= 1;
                    }
                }
                j += 1;
                if started && depth <= 0 {
                    break;
                }
            }
            let is_stub =
                body.contains("NotImplementedError: qantara could not translate function");
            out.insert(name, (ret, is_stub));
            i = j;
            continue;
        }
        i += 1;
    }
    out
}

#[allow(dead_code)]
fn is_module_local_runtime_type(t: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "QVal", "QFlask", "QSql", "QPath", "QFile", "QJson", "QRich", "QMatch", "QTime",
        "QDate", "QEvent", "QLock", "QThread", "QCur", "QStderr", "QReq", "QSession",
        "QUrl", "QResp", "QStat", "QCsv", "QStringIO",
    ];
    let t = t.trim();
    PREFIXES.iter().any(|p| t.contains(p))
}

#[allow(dead_code)]
fn uses_module_local_runtime_type(ret: &str, params: &[String]) -> bool {
    is_module_local_runtime_type(ret) || params.iter().any(|t| is_module_local_runtime_type(t))
}

fn stub_body_for_ret(ret: &str) -> Option<&'static str> {
    match ret {
        "i64" => Some("return 0"),
        "f64" => Some("return 0.0"),
        "bool" => Some("return False"),
        "String" | "&str" | "&'static str" => Some("return \"\""),
        "()" => Some("pass"),
        "Vec<i64>" | "Vec<f64>" | "Vec<String>" | "Vec<bool>" | "Vec<QVal>" => Some("return []"),
        "QVal" | "Any" => Some("return __qantara_shim(\"QVal\")"),
        "QFlask" => Some("return __qantara_shim(\"QFlask\")"),
        "QFlaskConfig" => Some("return __qantara_shim(\"QFlaskConfig\")"),
        "Rc<RefCell<QSqlConn>>" => Some("return __qantara_shim(\"QSqlConn\")"),
        "Rc<RefCell<QSqlCursor>>" | "QSqlCursor" => Some("return __qantara_shim(\"QSqlCursor\")"),
        "QFile" => Some("return __qantara_shim(\"QFile\")"),
        "QJson" => Some("return __qantara_shim(\"QJson\")"),
        "QPath" => Some("return __qantara_shim(\"Path\")"),
        "QUrlResp" => Some("return __qantara_shim(\"QUrlResp\")"),
        "QUrlParse" => Some("return __qantara_shim(\"QUrlParse\")"),
        _ => Some("pass"),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Prim {
    Int,
    Float,
    Str,
    Bool,
}

impl Prim {
    pub fn rust(self) -> &'static str {
        match self {
            Prim::Int => "i64",
            Prim::Float => "f64",
            Prim::Str => "String",
            Prim::Bool => "bool",
        }
    }
    pub fn py_annot(self) -> &'static str {
        match self {
            Prim::Int => "int",
            Prim::Float => "float",
            Prim::Str => "str",
            Prim::Bool => "bool",
        }
    }
    pub fn go_type(self) -> &'static str {
        match self {
            Prim::Int => "int",
            Prim::Float => "float64",
            Prim::Str => "string",
            Prim::Bool => "bool",
        }
    }
    pub fn py_zero(self) -> &'static str {
        match self {
            Prim::Int => "0",
            Prim::Float => "0.0",
            Prim::Str => "\"\"",
            Prim::Bool => "False",
        }
    }
    pub fn from_rust(s: &str) -> Option<Prim> {
        match s.trim() {
            "i64" => Some(Prim::Int),
            "f64" => Some(Prim::Float),
            "String" | "&str" | "&'static str" => Some(Prim::Str),
            "bool" => Some(Prim::Bool),
            _ => None,
        }
    }
}

fn go_zero_for_prim(p: Prim) -> &'static str {
    match p {
        Prim::Int => "0",
        Prim::Float => "0.0",
        Prim::Str => "\"\"",
        Prim::Bool => "false",
    }
}

#[derive(Clone, Debug)]
pub struct CrossFn {
    pub rust_name: String,
    pub params: Vec<Prim>,
    pub ret: Prim,
    pub linkable: bool,
    pub why: Option<String>,
}

#[derive(Clone, Debug)]
pub struct PyCrossTarget {
    pub rel: String,
    pub full: String,
    pub funcs: HashMap<String, CrossFn>,
    pub classes: HashSet<String>,
    pub consts: HashSet<String>,
}

#[derive(Clone, Debug)]
pub struct JsCrossFn {
    pub fn_id: usize,
    pub params: Vec<Prim>,
    pub ret: Prim,
    pub linkable: bool,
    pub why: Option<String>,
}

#[derive(Clone, Debug)]
pub struct JsCrossTarget {
    pub rel: String,
    pub full: String,
    pub lang: String,
    pub funcs: HashMap<String, JsCrossFn>,
}

#[derive(Clone, Debug)]
struct RustSig {
    params: Vec<Option<Prim>>,
    ret: Option<Prim>,
    is_stub: bool,
}

fn parse_rust_fn_sigs(rust: &str) -> HashMap<String, RustSig> {
    let lines: Vec<&str> = rust.split_inclusive('\n').collect();
    let mut out = HashMap::new();
    let mut i = 0usize;
    while i < lines.len() {
        let tt = lines[i].trim_start();
        let rest = if let Some(r) = tt.strip_prefix("pub fn ") {
            r
        } else if let Some(r) = tt.strip_prefix("fn ") {
            r
        } else {
            i += 1;
            continue;
        };
        let open = match rest.find('(') {
            Some(x) => x,
            None => {
                i += 1;
                continue;
            }
        };
        let name = rest[..open].trim().to_string();
        if name.starts_with("__q") || name.starts_with("__f_") {
            i += 1;
            continue;
        }
        let close = match find_matching_paren(rest, open) {
            Some(c) => c,
            None => {
                i += 1;
                continue;
            }
        };
        let inside = &rest[open + 1..close];
        let mut depth = 0i32;
        let mut cur = String::new();
        let mut parts: Vec<String> = Vec::new();
        for ch in inside.chars() {
            match ch {
                '<' | '(' | '[' => {
                    depth += 1;
                    cur.push(ch);
                }
                '>' | ')' | ']' => {
                    depth -= 1;
                    cur.push(ch);
                }
                ',' if depth == 0 => {
                    parts.push(cur.clone());
                    cur.clear();
                }
                _ => cur.push(ch),
            }
        }
        if !cur.trim().is_empty() {
            parts.push(cur);
        }
        let mut params = Vec::new();
        for part in parts {
            let p = part.trim();
            if p.is_empty() {
                continue;
            }
            let p = p.strip_prefix("mut ").unwrap_or(p).trim();
            if p == "self" || p == "&self" || p == "&mut self" {
                continue;
            }
            let ty = match p.find(':') {
                Some(idx) => p[idx + 1..].trim(),
                None => p,
            };
            params.push(Prim::from_rust(ty));
        }
        let after = rest[close + 1..].trim();
        let ret = if let Some(r) = after.strip_prefix("->") {
            let r = r.trim();
            let r = r.split('{').next().unwrap_or("").trim();
            Prim::from_rust(r)
        } else {
            None
        };
        let mut depth_b = 0i32;
        let mut started = false;
        let mut body = String::new();
        let mut j = i;
        while j < lines.len() {
            body.push_str(lines[j]);
            for ch in lines[j].chars() {
                if ch == '{' {
                    depth_b += 1;
                    started = true;
                } else if ch == '}' {
                    depth_b -= 1;
                }
            }
            j += 1;
            if started && depth_b <= 0 {
                break;
            }
        }
        let is_stub = body.contains("NotImplementedError: qantara could not translate function");
        out.insert(
            name,
            RustSig {
                params,
                ret,
                is_stub,
            },
        );
        i = j.max(i + 1);
    }
    out
}

pub fn build_py_targets(inputs: &[PyFileInput]) -> Vec<PyCrossTarget> {
    let mut out = Vec::new();
    for inp in inputs {
        let rust = match &inp.rust {
            Some(r) => r,
            None => continue,
        };
        let sigs = parse_rust_fn_sigs(rust);
        let mut t = PyCrossTarget {
            rel: inp.rel.clone(),
            full: inp.full.clone(),
            funcs: HashMap::new(),
            classes: HashSet::new(),
            consts: HashSet::new(),
        };
        if let Some(ast) = parse_py_ast(&inp.source) {
            for s in &ast {
                match s {
                    Stmt::FuncDef { name, params, .. } => {
                        let rust_name = rust_ident_for(name);
                        let simple = params
                            .iter()
                            .all(|p| p.default.is_none() && !p.vararg && !p.varkw && !p.kwonly);
                        let mut linkable = false;
                        let mut why: Option<String> = None;
                        let mut cparams: Vec<Prim> = Vec::new();
                        let mut cret = Prim::Int;
                        match sigs.get(&rust_name) {
                            Some(sig) => {
                                if sig.is_stub {
                                    why = Some("target function is a translator stub".to_string());
                                } else if !simple {
                                    why = Some(
                                        "function has defaults or *args/**kwargs".to_string(),
                                    );
                                } else {
                                    let mut ok = sig.ret.is_some();
                                    let mut ps = Vec::new();
                                    for p in &sig.params {
                                        match p {
                                            Some(pt) => ps.push(*pt),
                                            None => {
                                                ok = false;
                                                break;
                                            }
                                        }
                                    }
                                    if ok {
                                        if let Some(rt) = sig.ret {
                                            cparams = ps;
                                            cret = rt;
                                            linkable = true;
                                        }
                                    }
                                }
                                if !linkable && why.is_none() {
                                    why = Some(
                                        "cross-language non-primitive signature".to_string(),
                                    );
                                }
                            }
                            None => {
                                why = Some("target function did not convert".to_string());
                            }
                        }
                        t.funcs.insert(
                            name.clone(),
                            CrossFn {
                                rust_name,
                                params: cparams,
                                ret: cret,
                                linkable,
                                why,
                            },
                        );
                    }
                    Stmt::ClassDef { name, .. } => {
                        t.classes.insert(name.clone());
                    }
                    Stmt::Assign { name, .. } | Stmt::AnnAssign { name, .. } => {
                        t.consts.insert(name.clone());
                    }
                    _ => {}
                }
            }
        }
        out.push(t);
    }
    out
}

fn normalize_rel_path(from_rel: &str, spec: &str) -> String {
    let mut base: Vec<String> = from_rel.split('/').map(|s| s.to_string()).collect();
    base.pop();
    for part in spec.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                base.pop();
            }
            p => base.push(p.to_string()),
        }
    }
    base.join("/")
}

fn py_cross_rel_candidates(from_rel: &str, module: &str) -> Vec<String> {
    let mut bases: Vec<Vec<String>> = Vec::new();
    if module.starts_with('.') {
        let dots = module.chars().take_while(|c| *c == '.').count();
        let rest = &module[dots..];
        let mut base = py_file_dir(from_rel);
        let up = dots - 1;
        if up <= base.len() {
            base.truncate(base.len() - up);
            if !rest.is_empty() {
                for p in rest.split('.') {
                    base.push(p.to_string());
                }
            }
            bases.push(base);
        }
    } else {
        bases.push(module.split('.').map(|s| s.to_string()).collect());
        let mut b = py_file_dir(from_rel);
        for p in module.split('.') {
            b.push(p.to_string());
        }
        if !b.is_empty() {
            bases.push(b);
        }
    }
    let mut out = Vec::new();
    for b in bases {
        let joined = b.join("/");
        for ext in [".js", ".mjs", ".ts", ".mts"] {
            out.push(format!("{}{}", joined, ext));
        }
    }
    out
}

fn find_js_target_for_py_import<'a>(
    js_targets: &'a [JsCrossTarget],
    from_rel: &str,
    module: &str,
) -> Option<&'a JsCrossTarget> {
    let cands = py_cross_rel_candidates(from_rel, module);
    for c in cands {
        if let Some(t) = js_targets.iter().find(|t| t.rel == c) {
            return Some(t);
        }
    }
    None
}

fn find_py_target_for_js_import<'a>(
    py_targets: &'a [PyCrossTarget],
    from_rel: &str,
    spec: &str,
) -> Option<&'a PyCrossTarget> {
    if !(spec.starts_with("./") || spec.starts_with("../")) {
        return None;
    }
    let base = normalize_rel_path(from_rel, spec);
    if let Some(t) = py_targets.iter().find(|t| t.rel == base) {
        return Some(t);
    }
    if !base.ends_with(".py") {
        let mut c = base.clone();
        c.push_str(".py");
        if let Some(t) = py_targets.iter().find(|t| t.rel == c) {
            return Some(t);
        }
    }
    None
}

fn strip_python_import_lines(src: &str, modules: &HashSet<String>) -> String {
    let mut out = String::new();
    let mut skipping = false;
    let mut depth = 0i32;
    for line in src.split_inclusive('\n') {
        if skipping {
            for ch in line.chars() {
                if ch == '(' {
                    depth += 1;
                } else if ch == ')' {
                    depth -= 1;
                }
            }
            if depth <= 0 && !line.trim_end().ends_with('\\') {
                skipping = false;
            }
            continue;
        }
        let t = line.trim_start();
        let mut matched = false;
        if t.starts_with("from ") {
            let rest = &t[5..];
            let modtok = rest.split_whitespace().next().unwrap_or("");
            if modules.contains(modtok) {
                matched = true;
            }
        } else if t.starts_with("import ") {
            let rest = &t[7..];
            let modtok = rest
                .split(|c: char| c == ',' || c.is_whitespace())
                .next()
                .unwrap_or("");
            if modules.contains(modtok) {
                matched = true;
            }
        }
        if matched {
            let mut opened = 0i32;
            for ch in line.chars() {
                if ch == '(' {
                    opened += 1;
                } else if ch == ')' {
                    opened -= 1;
                }
            }
            if opened > 0 || line.trim_end().ends_with('\\') {
                depth = opened;
                skipping = true;
            }
            continue;
        }
        out.push_str(line);
    }
    out
}

fn parse_go_python_annotations(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in src.lines() {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix("// qantara:python") {
            let r = rest.trim();
            if let Some(q1) = r.find(|c| c == '"' || c == '\'') {
                let q = r.as_bytes()[q1] as char;
                let after = &r[q1 + 1..];
                if let Some(q2) = after.find(q) {
                    let p = after[..q2].trim();
                    if !p.is_empty() {
                        out.push(p.to_string());
                    }
                }
            }
        }
    }
    out
}

fn js_find_fn_body(src: &str, name: &str) -> Option<(Vec<String>, String)> {
    let needle = format!("function {}", name);
    let mut from = 0usize;
    while let Some(pos) = src[from..].find(&needle) {
        let at = from + pos;
        let after = &src[at + needle.len()..];
        let next_ok = after
            .chars()
            .next()
            .map(|c| c == '(' || c.is_whitespace())
            .unwrap_or(false);
        let prev_ok = at == 0 || {
            let ch = src[..at].chars().last().unwrap();
            !(ch.is_alphanumeric() || ch == '_')
        };
        if next_ok && prev_ok {
            let rest = after.trim_start();
            if !rest.starts_with('(') {
                from = at + needle.len();
                continue;
            }
            let open = at + needle.len() + (after.len() - rest.len());
            let bytes = src.as_bytes();
            let mut depth = 0i32;
            let mut close = None;
            for k in open..bytes.len() {
                match bytes[k] {
                    b'(' => depth += 1,
                    b')' => {
                        depth -= 1;
                        if depth == 0 {
                            close = Some(k);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let close = close?;
            let params_s = &src[open + 1..close];
            let mut params = Vec::new();
            let mut bad = false;
            for part in params_s.split(',') {
                let p = part.trim();
                if p.is_empty() {
                    continue;
                }
                let pname = p.split(':').next().unwrap_or(p).trim();
                if p.contains('=')
                    || p.starts_with('.')
                    || pname.is_empty()
                    || !pname
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    bad = true;
                    break;
                }
                params.push(pname.to_string());
            }
            if bad {
                return None;
            }
            let mut k = close + 1;
            while k < bytes.len() && bytes[k] != b'{' {
                k += 1;
            }
            if k >= bytes.len() {
                return None;
            }
            let bopen = k;
            let mut d = 0i32;
            let mut bend = None;
            for kk in bopen..bytes.len() {
                match bytes[kk] {
                    b'{' => d += 1,
                    b'}' => {
                        d -= 1;
                        if d == 0 {
                            bend = Some(kk);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let bend = bend?;
            return Some((params, src[bopen + 1..bend].to_string()));
        }
        from = at + needle.len();
    }
    None
}

fn js_infer_prim_expr(expr: &str, params: &[(String, Prim)]) -> Option<Prim> {
    let e = expr.trim().trim_end_matches(';').trim();
    if e.is_empty() {
        return None;
    }
    if e == "true" || e == "false" {
        return Some(Prim::Bool);
    }
    if e.starts_with('\'') || e.starts_with('"') || e.starts_with('`') {
        return Some(Prim::Str);
    }
    let clean: String = e.chars().filter(|c| *c != '_').collect();
    if clean.parse::<i64>().is_ok() {
        return Some(Prim::Int);
    }
    if clean.parse::<f64>().is_ok()
        && (clean.contains('.') || clean.contains('e') || clean.contains('E'))
    {
        return Some(Prim::Float);
    }
    if e.contains("==")
        || e.contains("!=")
        || e.contains("<=")
        || e.contains(">=")
        || e.contains(" < ")
        || e.contains(" > ")
        || e.starts_with('!')
    {
        return Some(Prim::Bool);
    }
    if e.contains(".toUpperCase(")
        || e.contains(".toLowerCase(")
        || e.contains(".trim(")
        || e.contains(".trimStart(")
        || e.contains(".trimEnd(")
        || e.contains(".slice(")
        || e.contains(".substring(")
        || e.contains(".replace(")
        || e.contains(".split(")
        || e.contains(".join(")
        || e.contains(".charAt(")
        || e.contains(".repeat(")
        || e.contains(".padStart(")
        || e.contains(".padEnd(")
        || e.contains(".toString(")
    {
        return Some(Prim::Str);
    }
    if e.contains(".length") {
        return Some(Prim::Int);
    }
    if e.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        if let Some((_, t)) = params.iter().find(|(n, _)| n.as_str() == e) {
            return Some(*t);
        }
        return None;
    }
    let ops = ['+', '-', '*', '/', '%'];
    let mut depth = 0i32;
    let mut chosen: Option<char> = None;
    for (idx, ch) in e.chars().enumerate() {
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            c if depth == 0 && ops.contains(&c) => {
                if idx == 0 {
                    continue;
                }
                if chosen.is_none() {
                    chosen = Some(c);
                }
            }
            _ => {}
        }
    }
    if let Some(op) = chosen {
        if op == '/' {
            return Some(Prim::Float);
        }
        if e.contains('.') || e.contains("Math.random") {
            return Some(Prim::Float);
        }
        if op == '+' {
            if e.contains('"')
                || e.contains('\'')
                || e.contains(".toUpperCase(")
                || e.contains(".toLowerCase(")
                || e.contains(".trim(")
            {
                return Some(Prim::Str);
            }
            for (n, t) in params {
                if *t == Prim::Str && e.contains(n.as_str()) {
                    return Some(Prim::Str);
                }
            }
        }
        return Some(Prim::Int);
    }
    if e.starts_with("Math.floor(")
        || e.starts_with("Math.ceil(")
        || e.starts_with("Math.round(")
        || e.starts_with("Math.trunc(")
        || e.starts_with("Math.abs(")
        || e.starts_with("parseInt(")
    {
        return Some(Prim::Int);
    }
    if e.starts_with("Math.") || e.starts_with("parseFloat(") || e.starts_with("Number(") {
        return Some(Prim::Float);
    }
    if e.starts_with("String(") {
        return Some(Prim::Str);
    }
    if e.starts_with("Boolean(") {
        return Some(Prim::Bool);
    }
    None
}

fn infer_js_fn_sig(src: &str, name: &str) -> Option<(Vec<Prim>, Prim)> {
    let (param_names, body) = js_find_fn_body(src, name)?;
    let mut ptypes: Vec<Prim> = Vec::new();
    for p in &param_names {
        let pt = if body.contains(&format!("{}.toUpperCase(", p))
            || body.contains(&format!("{}.toLowerCase(", p))
            || body.contains(&format!("{}.trim(", p))
            || body.contains(&format!("{}.length", p))
            || body.contains(&format!("{}.split(", p))
            || body.contains(&format!("{}.replace(", p))
            || body.contains(&format!("\" + {}", p))
            || body.contains(&format!("{} + \"", p))
            || body.contains(&format!("' + {}", p))
            || body.contains(&format!("{} + '", p))
            || body.contains(&format!("{}.toString(", p))
        {
            Prim::Str
        } else if body.contains(&format!("{} /", p)) || body.contains(&format!("{} * 0.", p)) {
            Prim::Float
        } else {
            Prim::Int
        };
        ptypes.push(pt);
    }
    let pairs: Vec<(String, Prim)> = param_names
        .iter()
        .cloned()
        .zip(ptypes.iter().cloned())
        .collect();
    let bytes = body.as_bytes();
    let mut i = 0usize;
    let mut ret: Option<Prim> = None;
    while i + 6 <= bytes.len() {
        if &bytes[i..i + 6] == b"return" {
            let prev_ok = i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            if prev_ok {
                let mut j = i + 6;
                while j < bytes.len() && (bytes[j] as char).is_whitespace() {
                    j += 1;
                }
                let start = j;
                let mut depth = 0i32;
                let mut in_str: Option<u8> = None;
                while j < bytes.len() {
                    let c = bytes[j];
                    if let Some(q) = in_str {
                        if c == q && (j == 0 || bytes[j - 1] != b'\\') {
                            in_str = None;
                        }
                    } else if c == b'\'' || c == b'"' || c == b'`' {
                        in_str = Some(c);
                    } else if c == b'(' || c == b'[' || c == b'{' {
                        depth += 1;
                    } else if c == b')' || c == b']' || c == b'}' {
                        depth -= 1;
                    } else if (c == b';' || c == b'\n') && depth == 0 {
                        break;
                    }
                    j += 1;
                }
                if body.is_char_boundary(start) && body.is_char_boundary(j) {
                    let expr = &body[start..j];
                    ret = js_infer_prim_expr(expr, &pairs);
                }
                if ret.is_some() {
                    break;
                }
            }
        }
        i += 1;
    }
    match ret {
        Some(rt) => Some((ptypes, rt)),
        None => None,
    }
}

pub fn build_js_targets(inputs: &[JsFileInput]) -> Vec<JsCrossTarget> {
    let mut out = Vec::new();
    for inp in inputs {
        let rust = match &inp.rust {
            Some(r) => r,
            None => continue,
        };
        let ids = parse_js_fn_ids(rust);
        let mut funcs = HashMap::new();
        for (name, id) in ids {
            match infer_js_fn_sig(&inp.source, &name) {
                Some((params, ret)) => {
                    funcs.insert(
                        name,
                        JsCrossFn {
                            fn_id: id,
                            params,
                            ret,
                            linkable: true,
                            why: None,
                        },
                    );
                }
                None => {
                    funcs.insert(
                        name,
                        JsCrossFn {
                            fn_id: id,
                            params: Vec::new(),
                            ret: Prim::Int,
                            linkable: false,
                            why: Some("cross-language non-primitive signature".to_string()),
                        },
                    );
                }
            }
        }
        out.push(JsCrossTarget {
            rel: inp.rel.clone(),
            full: inp.full.clone(),
            lang: inp.lang.clone(),
            funcs,
        });
    }
    out
}

#[derive(Clone, Debug)]
struct PyFn {
    py_name: String,
    rust_name: String,
    params: Vec<String>,
    param_tys: Vec<String>,
    defaults: Vec<Option<String>>,
    ret: String,
    linkable: bool,
    why: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct PyModule {
    rel: String,
    full: String,
    funcs: HashMap<String, PyFn>,
    fn_order: Vec<String>,
    classes: HashSet<String>,
    consts: HashSet<String>,
    class_src: HashMap<String, String>,
    const_vals: HashMap<String, String>,
    rust_classes: HashSet<String>,
    qval_classes: HashSet<String>,
}


fn extract_class_source(source: &str, cname: &str) -> Option<String> {
    let lines: Vec<&str> = source.lines().collect();
    let mut idx = None;
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim_start();
        if line.len() - t.len() == 0 {
            if t.starts_with(&format!("class {}(", cname))
                || t.starts_with(&format!("class {}:", cname))
                || t.starts_with(&format!("class {}[", cname))
            {
                idx = Some(i);
                break;
            }
        }
    }
    let start = idx?;
    let mut i = start;
    let mut out: Vec<String> = Vec::new();
    let mut dec = i;
    while dec > 0 {
        let prev = lines[dec - 1].trim();
        if prev.is_empty() {
            break;
        }
        if prev.starts_with('@') {
            dec -= 1;
        } else {
            break;
        }
    }
    for k in dec..i {
        out.push(lines[k].to_string());
    }
    let mut had_body = false;
    while i < lines.len() {
        let line = lines[i];
        if i != start {
            let t = line.trim_start();
            if !line.is_empty() && line.len() - t.len() == 0 {
                break;
            }
            if !t.is_empty() {
                had_body = true;
            }
        }
        out.push(line.to_string());
        i += 1;
    }
    if !had_body {
        return None;
    }
    Some(out.join("\n"))
}

fn py_lit_source(e: &crate::ast::Expr) -> Option<String> {
    use crate::ast::Expr;
    Some(match e {
        Expr::Int(v) => v.to_string(),
        Expr::Float(v) => format!("{:?}", v),
        Expr::Str(s) => format!("{:?}", s),
        Expr::Bool(b) => if *b { "True".to_string() } else { "False".to_string() },
        Expr::None => "None".to_string(),
        Expr::Unary { op: crate::ast::UnOp::Neg, e } => format!("-{}", py_lit_source(e)?),
        Expr::List(items) => {
            let mut ps = Vec::new();
            for it in items { ps.push(py_lit_source(it)?); }
            format!("[{}]", ps.join(", "))
        }
        Expr::Tuple(items) => {
            let mut ps = Vec::new();
            for it in items { ps.push(py_lit_source(it)?); }
            format!("({})", ps.join(", "))
        }
        _ => return None,
    })
}

fn build_modules(inputs: &[PyFileInput]) -> HashMap<String, PyModule> {
    let mut mods: HashMap<String, PyModule> = HashMap::new();
    for inp in inputs {
        let rust = match &inp.rust {
            Some(r) => r,
            None => continue,
        };
        let mname = py_module_name(&inp.rel);
        if mname.is_empty() {
            continue;
        }
        let mut m = PyModule {
            rel: inp.rel.clone(),
            full: inp.full.clone(),
            ..Default::default()
        };
        let sigs = rust_fn_table(rust);
        if let Some(ast) = parse_py_ast(&inp.source) {
            for s in &ast {
                match s {
                    Stmt::FuncDef { name, params, .. } => {
                        let rust_name = rust_ident_for(name);
                        let has_varargs = params.iter().any(|p| p.vararg || p.varkw || p.kwonly);
                        let defaults_ok = params.iter().all(|p| {
                            p.default.is_none()
                                || py_lit_source(p.default.as_ref().unwrap()).is_some()
                        });
                        let simple = !has_varargs && defaults_ok;
                        let defaults: Vec<Option<String>> = params
                            .iter()
                            .map(|p| p.default.as_ref().and_then(py_lit_source))
                            .collect();
                        let pnames: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
                        let mut linkable = false;
                        let mut why: Option<String> = None;
                        let mut ret = "()".to_string();
                        let mut param_tys: Vec<String> = Vec::new();
                        match sigs.get(&rust_name) {
                            Some((r, is_stub)) => {
                                ret = r.clone();
                                if let Some(line) = rust.lines().find(|l| {
                                    let t = l.trim_start();
                                    t.starts_with(&format!("fn {}(", rust_name))
                                        || t.starts_with(&format!("pub fn {}(", rust_name))
                                }) {
                                    param_tys = parse_rust_top_fn_param_tys(line);
                                }
                                if *is_stub {
                                    why = Some("target function is a translator stub".to_string());
                                } else if !simple {
                                    why = Some(
                                        "function has defaults or *args/**kwargs".to_string(),
                                    );
                                } else if stub_body_for_ret(r).is_none() {
                                    why = Some(format!(
                                        "return type '{}' is not linkable yet",
                                        r
                                    ));
                                } else if pnames.iter().any(|n| n == "self") {
                                    why = Some("method-style parameter".to_string());
                                } else {
                                    linkable = true;
                                }
                            }
                            None => {
                                why = Some("no Rust signature found".to_string());
                            }
                        }
                        m.funcs.insert(
                            name.clone(),
                            PyFn {
                                py_name: name.clone(),
                                rust_name: rust_name.clone(),
                                params: pnames,
                                param_tys,
                                defaults,
                                ret,
                                linkable,
                                why,
                            },
                        );
                        m.fn_order.push(name.clone());
                    }
                    Stmt::ClassDef { name, .. } => {
                        m.classes.insert(name.clone());
                        if let Some(src) = extract_class_source(&inp.source, name) {
                            m.class_src.insert(name.clone(), src);
                        }
                        let rn = rust_ident_for(name);
                        if rust.contains(&format!("struct {} {{", rn))
                            || rust.contains(&format!("struct {} {{}}", rn))
                            || rust.contains(&format!("struct {} {{ ", rn))
                        {
                            m.rust_classes.insert(name.clone());
                        }
                        let marker = format!("impl {} {{", rn);
                        if let Some(pos) = rust.find(&marker) {
                            let end = rust[pos..].find("\n}").map(|e| pos + e).unwrap_or(rust.len());
                            if rust[pos..end].contains("QVal") {
                                m.qval_classes.insert(name.clone());
                            }
                        }
                    }
                    Stmt::Assign { name, value } => {
                        m.consts.insert(name.clone());
                        if let Some(v) = py_lit_source(value) {
                            m.const_vals.insert(name.clone(), v);
                        }
                    }
                    Stmt::AnnAssign { name, default: Some(value), .. } => {
                        m.consts.insert(name.clone());
                        if let Some(v) = py_lit_source(value) {
                            m.const_vals.insert(name.clone(), v);
                        }
                    }
                    Stmt::AnnAssign { name, .. } => {
                        m.consts.insert(name.clone());
                    }
                    _ => {}
                }
            }
        }
        mods.entry(mname).or_insert(m);
    }
    mods
}

fn py_stub_params(f: &PyFn) -> String {
    let mut out: Vec<String> = Vec::new();
    for (i, n) in f.params.iter().enumerate() {
        let annot = f.param_tys.get(i).and_then(|t| rust_ty_to_py_annot(t));
        let mut part = match annot {
            Some(t) => format!("{}: {}", n, t),
            None => n.clone(),
        };
        if let Some(d) = f.defaults.get(i).and_then(|x| x.as_ref()) {
            part.push_str(" = ");
            part.push_str(d);
        }
        out.push(part);
    }
    out.join(", ")
}

fn push_direct_stub(buf: &mut String, local: &str, f: &PyFn, body: &str) {
    buf.push_str("\n\ndef ");
    buf.push_str(local);
    buf.push('(');
    buf.push_str(&py_stub_params(f));
    buf.push(')');
    if let Some(ra) = rust_ty_to_py_annot(&f.ret) {
        buf.push_str(" -> ");
        buf.push_str(ra);
    }
    buf.push_str(":\n    ");
    buf.push_str(body);
    buf.push('\n');
}

fn push_class_start(buf: &mut String, class_name: &str) {
    buf.push_str("\n\nclass ");
    buf.push_str(class_name);
    buf.push_str(":\n");
}

fn push_static_method(buf: &mut String, name: &str, f: &PyFn, body: &str) {
    buf.push_str("    @staticmethod\n    def ");
    buf.push_str(name);
    buf.push('(');
    buf.push_str(&py_stub_params(f));
    buf.push_str("):\n        ");
    buf.push_str(body);
    buf.push('\n');
}

fn stub_link(plan: &mut PyFilePlan, from: &str, to: &str, symbol: &str, why: &str) {
    plan.warnings.push(format!(
        "{}: link {} -> {}: {} not linked ({})",
        from, from, to, symbol, why
    ));
    plan.links.push(LinkEntry {
        from_file: from.to_string(),
        to_file: to.to_string(),
        symbol: symbol.to_string(),
        status: "stub".to_string(),
        reason: Some(why.to_string()),
        from_lang: "py".to_string(),
        to_lang: "py".to_string(),
    });
}

fn emit_module_binding(
    plan: &mut PyFilePlan,
    stubs_src: &mut String,
    from_rel: &str,
    target: &PyModule,
    binding: &str,
    emit_links: bool,
) -> bool {
    let mut any = false;
    for fname in &target.fn_order {
        let f = match target.funcs.get(fname) {
            Some(x) => x,
            None => continue,
        };
        if f.linkable {
            let body = match stub_body_for_ret(&f.ret) {
                Some(b) => b,
                None => continue,
            };
            if !any {
                push_class_start(stubs_src, binding);
                any = true;
            }
            push_static_method(stubs_src, &f.py_name, f, body);
            let token = format!("{}::{}", rust_ident_for(binding), f.rust_name);
            plan.call_rewrites.push((
                token,
                format!("crate::{}::{}", target.full, f.rust_name),
            ));
            if emit_links {
                plan.links.push(LinkEntry {
                    from_file: from_rel.to_string(),
                    to_file: target.rel.clone(),
                    symbol: format!("{}.{}", binding, f.py_name),
                    status: "linked".to_string(),
                    reason: None,
                    from_lang: "py".to_string(),
                    to_lang: "py".to_string(),
                });
            }
        }
    }
    any
}

pub fn plan_python(inputs: &[PyFileInput], js_targets: &[JsCrossTarget]) -> Vec<PyFilePlan> {
    let mods = build_modules(inputs);
    let stems = py_stem_map(inputs);
    let pkg_dirs = py_pkg_dirs(inputs);
    let mut plans: Vec<PyFilePlan> = Vec::new();
    for inp in inputs {
        let mut plan = PyFilePlan {
            rel: inp.rel.clone(),
            ..Default::default()
        };
        let ast = match parse_py_ast(&inp.source) {
            Some(a) => a,
            None => {
                plans.push(plan);
                continue;
            }
        };
        let mut own: HashSet<String> = HashSet::new();
        for s in &ast {
            match s {
                Stmt::FuncDef { name, .. } => {
                    own.insert(name.clone());
                }
                Stmt::ClassDef { name, .. } => {
                    own.insert(name.clone());
                }
                Stmt::Assign { name, .. } | Stmt::AnnAssign { name, .. } => {
                    own.insert(name.clone());
                }
                _ => {}
            }
        }
        let mut stubs_src = String::new();
        let mut pre_stubs = String::new();
        let mut direct_done: HashSet<String> = HashSet::new();
        let mut attr_done: HashSet<String> = HashSet::new();
        let mut cross_strip: HashSet<String> = HashSet::new();
        for s in &ast {
            match s {
                Stmt::FromImport { module, names } => {
                    if !module.starts_with('.') && is_std_module(module) {
                        continue;
                    }
                    let py_resolution =
                        resolve_py_module(&inp.rel, module, &mods, &stems, &pkg_dirs);
                    let js_target = find_js_target_for_py_import(js_targets, &inp.rel, module);
                    if py_resolution.is_some() && js_target.is_some() {
                        let jt = js_target.unwrap();
                        for (n, _al) in names {
                            let why = "ambiguous cross-language import";
                            plan.warnings.push(format!(
                                "{}: link {} -> {}: {} not linked ({})",
                                inp.rel, inp.rel, jt.rel, n, why
                            ));
                            plan.links.push(LinkEntry {
                                from_file: inp.rel.clone(),
                                to_file: jt.rel.clone(),
                                symbol: n.clone(),
                                status: "stub".to_string(),
                                reason: Some(why.to_string()),
                                from_lang: "py".to_string(),
                                to_lang: jt.lang.clone(),
                            });
                        }
                        continue;
                    }
                    if py_resolution.is_none() {
                        if let Some(jt) = js_target {
                            for (n, al) in names {
                                let local = al.clone().unwrap_or_else(|| n.clone());
                                if own.contains(&local) {
                                    let why = "shadowed by a local definition";
                                    plan.warnings.push(format!(
                                        "{}: link {} -> {}: {} not linked ({})",
                                        inp.rel, inp.rel, jt.rel, n, why
                                    ));
                                    plan.links.push(LinkEntry {
                                        from_file: inp.rel.clone(),
                                        to_file: jt.rel.clone(),
                                        symbol: n.clone(),
                                        status: "stub".to_string(),
                                        reason: Some(why.to_string()),
                                        from_lang: "py".to_string(),
                                        to_lang: jt.lang.clone(),
                                    });
                                    continue;
                                }
                                if direct_done.contains(&local) {
                                    continue;
                                }
                                if let Some(f) = jt.funcs.get(n) {
                                    if f.linkable {
                                        let mut ps = String::new();
                                        for (i, pt) in f.params.iter().enumerate() {
                                            if i > 0 {
                                                ps.push_str(", ");
                                            }
                                            ps.push_str(&format!("__a{}: {}", i, pt.py_annot()));
                                        }
                                        stubs_src.push_str(&format!(
                                            "\n\ndef {}({}) -> {}:\n    return {}\n",
                                            local,
                                            ps,
                                            f.ret.py_annot(),
                                            f.ret.py_zero()
                                        ));
                                        let local_rust = rust_ident_for(&local);
                                        plan.delete_fns.push(local_rust.clone());
                                        plan.call_rewrites.push((
                                            local_rust.clone(),
                                            format!(
                                                "crate::{}::{}",
                                                jt.full,
                                                js_adapter_name(n)
                                            ),
                                        ));
                                        direct_done.insert(local.clone());
                                        plan.links.push(LinkEntry {
                                            from_file: inp.rel.clone(),
                                            to_file: jt.rel.clone(),
                                            symbol: n.clone(),
                                            status: "linked".to_string(),
                                            reason: None,
                                            from_lang: "py".to_string(),
                                            to_lang: jt.lang.clone(),
                                        });
                                    } else {
                                        let why = f.why.clone().unwrap_or_else(|| {
                                            "cross-language non-primitive signature".to_string()
                                        });
                                        plan.warnings.push(format!(
                                            "{}: link {} -> {}: {} not linked ({})",
                                            inp.rel, inp.rel, jt.rel, n, why
                                        ));
                                        plan.links.push(LinkEntry {
                                            from_file: inp.rel.clone(),
                                            to_file: jt.rel.clone(),
                                            symbol: n.clone(),
                                            status: "stub".to_string(),
                                            reason: Some(why),
                                            from_lang: "py".to_string(),
                                            to_lang: jt.lang.clone(),
                                        });
                                        stubs_src.push_str(&format!(
                                            "\n\ndef {}(*__args):\n    return 0\n",
                                            local
                                        ));
                                        let local_rust = rust_ident_for(&local);
                                        plan.delete_fns.push(local_rust);
                                        direct_done.insert(local.clone());
                                    }
                                } else {
                                    let why = format!("symbol '{}' not found in module", n);
                                    plan.warnings.push(format!(
                                        "{}: link {} -> {}: {} not linked ({})",
                                        inp.rel, inp.rel, jt.rel, n, why
                                    ));
                                    plan.links.push(LinkEntry {
                                        from_file: inp.rel.clone(),
                                        to_file: jt.rel.clone(),
                                        symbol: n.clone(),
                                        status: "stub".to_string(),
                                        reason: Some(why),
                                        from_lang: "py".to_string(),
                                        to_lang: jt.lang.clone(),
                                    });
                                    stubs_src.push_str(&format!(
                                        "\n\ndef {}(*__args):\n    return 0\n",
                                        local
                                    ));
                                    let local_rust = rust_ident_for(&local);
                                    plan.delete_fns.push(local_rust);
                                    direct_done.insert(local.clone());
                                }
                            }
                            cross_strip.insert(module.clone());
                            continue;
                        }
                    }
                    match py_resolution {
                        None => {
                            if module.starts_with('.') {
                                for (n, al) in names {
                                    let local = al.clone().unwrap_or_else(|| n.clone());
                                    let why = format!("module '{}' not found in project", module);
                                    stub_link(
                                        &mut plan,
                                        &inp.rel,
                                        module.trim_start_matches('.').to_string().as_str(),
                                        &local,
                                        &why,
                                    );
                                }
                            }
                        }
                        Some(tname) => {
                            let target = match mods.get(&tname) {
                                Some(t) => t,
                                None => {
                                    // Namespace package directory (no __init__.py): imported
                                    // names that are submodules bind to those modules.
                                    let mut handled_any = false;
                                    for (n, al) in names {
                                        let local = al.clone().unwrap_or_else(|| n.clone());
                                        let sub_name = format!("{}.{}", tname, n);
                                        if let Some(sub) = mods.get(&sub_name) {
                                            handled_any = true;
                                            if !plan.deps.contains(&sub.full) {
                                                plan.deps.push(sub.full.clone());
                                            }
                                            if own.contains(&local)
                                                || direct_done.contains(&local)
                                            {
                                                stub_link(
                                                    &mut plan,
                                                    &inp.rel,
                                                    &sub.rel,
                                                    n,
                                                    "shadowed by a local definition",
                                                );
                                                continue;
                                            }
                                            if attr_done.contains(&local) {
                                                continue;
                                            }
                                            let any = emit_module_binding(
                                                &mut plan,
                                                &mut stubs_src,
                                                &inp.rel,
                                                sub,
                                                &local,
                                                true,
                                            );
                                            if !any {
                                                stub_link(
                                                    &mut plan,
                                                    &inp.rel,
                                                    &sub.rel,
                                                    &local,
                                                    "no linkable functions in module",
                                                );
                                            }
                                            attr_done.insert(local.clone());
                                            direct_done.insert(local);
                                        }
                                    }
                                    if !handled_any && module.starts_with('.') {
                                        for (n, al) in names {
                                            let local = al.clone().unwrap_or_else(|| n.clone());
                                            let why = format!(
                                                "module '{}' not found in project",
                                                module
                                            );
                                            stub_link(
                                                &mut plan,
                                                &inp.rel,
                                                module.trim_start_matches('.').to_string().as_str(),
                                                &local,
                                                &why,
                                            );
                                        }
                                    }
                                    continue;
                                }
                            };
                            if !plan.deps.contains(&target.full) {
                                plan.deps.push(target.full.clone());
                            }
                            let is_pkg = target.rel.ends_with("__init__.py");
                            for (n, al) in names {
                                let local = al.clone().unwrap_or_else(|| n.clone());
                                if is_pkg {
                                    let sub_name = format!("{}.{}", tname, n);
                                    if let Some(sub) = mods.get(&sub_name) {
                                        if !plan.deps.contains(&sub.full) {
                                            plan.deps.push(sub.full.clone());
                                        }
                                        if own.contains(&local)
                                            || direct_done.contains(&local)
                                        {
                                            stub_link(
                                                &mut plan,
                                                &inp.rel,
                                                &sub.rel,
                                                n,
                                                "shadowed by a local definition",
                                            );
                                            continue;
                                        }
                                        if attr_done.contains(&local) {
                                            continue;
                                        }
                                        let any = emit_module_binding(
                                            &mut plan,
                                            &mut stubs_src,
                                            &inp.rel,
                                            sub,
                                            &local,
                                            true,
                                        );
                                        if !any {
                                            stub_link(
                                                &mut plan,
                                                &inp.rel,
                                                &sub.rel,
                                                &local,
                                                "no linkable functions in module",
                                            );
                                        }
                                        attr_done.insert(local.clone());
                                        direct_done.insert(local);
                                        continue;
                                    }
                                }
                                if own.contains(&local) {
                                    stub_link(
                                        &mut plan,
                                        &inp.rel,
                                        &target.rel,
                                        n,
                                        "shadowed by a local definition",
                                    );
                                    continue;
                                }
                                if direct_done.contains(&local) {
                                    continue;
                                }
                                if let Some(f) = target.funcs.get(n) {
                                    if f.linkable {
                                        let body = match stub_body_for_ret(&f.ret) {
                                            Some(b) => b,
                                            None => continue,
                                        };
                                        push_direct_stub(&mut stubs_src, &local, f, body);
                                        let local_rust = rust_ident_for(&local);
                                        plan.delete_fns.push(local_rust.clone());
                                        plan.call_rewrites.push((
                                            local_rust.clone(),
                                            format!(
                                                "crate::{}::{}",
                                                target.full, f.rust_name
                                            ),
                                        ));
                                        direct_done.insert(local.clone());
                                        plan.links.push(LinkEntry {
                                            from_file: inp.rel.clone(),
                                            to_file: target.rel.clone(),
                                            symbol: n.clone(),
                                            status: "linked".to_string(),
                                            reason: None,
                                            from_lang: "py".to_string(),
                                            to_lang: "py".to_string(),
                                        });
                                    } else {
                                        let why = f
                                            .why
                                            .clone()
                                            .unwrap_or_else(|| "not linkable".to_string());
                                        stub_link(
                                            &mut plan,
                                            &inp.rel,
                                            &target.rel,
                                            n,
                                            &why,
                                        );
                                    }
                                } else if target.classes.contains(n) {
                                    let mut linked = false;
                                    if local == *n && target.rust_classes.contains(n) && !target.qval_classes.contains(n) {
                                        if let Some(csrc) = target.class_src.get(n) {
                                            stubs_src.push_str("\n\n");
                                            stubs_src.push_str(csrc);
                                            stubs_src.push_str("\n");
                                            let rust_cls = rust_ident_for(n);
                                            plan.delete_classes.push(rust_cls.clone());
                                            plan.class_imports.push((
                                                rust_cls.clone(),
                                                format!("crate::{}::{}", target.full, rust_cls),
                                            ));
                                            direct_done.insert(local.clone());
                                            plan.links.push(LinkEntry {
                                                from_file: inp.rel.clone(),
                                                to_file: target.rel.clone(),
                                                symbol: n.clone(),
                                                status: "linked".to_string(),
                                                reason: None,
                                                from_lang: "py".to_string(),
                                                to_lang: "py".to_string(),
                                            });
                                            linked = true;
                                        }
                                    }
                                    if !linked {
                                        stub_link(
                                            &mut plan,
                                            &inp.rel,
                                            &target.rel,
                                            n,
                                            "class linking is not supported yet",
                                        );
                                    }
                                } else if target.consts.contains(n) {
                                    let mut linked = false;
                                    if let Some(v) = target.const_vals.get(n) {
                                        pre_stubs.push_str(&format!("{} = {}\n", local, v));
                                        direct_done.insert(local.clone());
                                        plan.links.push(LinkEntry {
                                            from_file: inp.rel.clone(),
                                            to_file: target.rel.clone(),
                                            symbol: n.clone(),
                                            status: "linked".to_string(),
                                            reason: None,
                                            from_lang: "py".to_string(),
                                            to_lang: "py".to_string(),
                                        });
                                        linked = true;
                                    }
                                    if !linked {
                                        stub_link(
                                            &mut plan,
                                            &inp.rel,
                                            &target.rel,
                                            n,
                                            "constant linking is not supported yet",
                                        );
                                    }
                                } else {
                                    let why = format!("symbol '{}' not found in module", n);
                                    stub_link(
                                        &mut plan,
                                        &inp.rel,
                                        &target.rel,
                                        n,
                                        &why,
                                    );
                                }
                            }
                        }
                    }
                }
                Stmt::Import { module, alias } => {
                    if is_std_module(module) {
                        continue;
                    }
                    match resolve_py_module(&inp.rel, module, &mods, &stems, &pkg_dirs) {
                        None => {
                            if module.starts_with('.') {
                                stub_link(
                                    &mut plan,
                                    &inp.rel,
                                    module,
                                    module,
                                    "module not found in project",
                                );
                            }
                        }
                        Some(tname) => {
                            let target = match mods.get(&tname) {
                                Some(t) => t,
                                None => continue,
                            };
                            if !plan.deps.contains(&target.full) {
                                plan.deps.push(target.full.clone());
                            }
                            let binding = match alias {
                                Some(a) => a.clone(),
                                None => {
                                    if module.contains('.') {
                                        let b0 = module
                                            .split('.')
                                            .next()
                                            .unwrap_or(module)
                                            .to_string();
                                        stub_link(
                                            &mut plan,
                                            &inp.rel,
                                            &target.rel,
                                            &b0,
                                            "dotted import without alias is not linked yet",
                                        );
                                        continue;
                                    }
                                    module.clone()
                                }
                            };
                            if own.contains(&binding) || direct_done.contains(&binding) {
                                stub_link(
                                    &mut plan,
                                    &inp.rel,
                                    &target.rel,
                                    &binding,
                                    "shadowed by a local definition",
                                );
                                continue;
                            }
                            if attr_done.contains(&binding) {
                                continue;
                            }
                            let any = emit_module_binding(
                                &mut plan,
                                &mut stubs_src,
                                &inp.rel,
                                target,
                                &binding,
                                true,
                            );
                            if !any {
                                stub_link(
                                    &mut plan,
                                    &inp.rel,
                                    &target.rel,
                                    &binding,
                                    "no linkable functions in module",
                                );
                            }
                            attr_done.insert(binding);
                        }
                    }
                }
                _ => {}
            }
        }
        if !stubs_src.is_empty() || !cross_strip.is_empty() || !pre_stubs.is_empty() {
            let mut src = if cross_strip.is_empty() {
                inp.source.clone()
            } else {
                strip_python_import_lines(&inp.source, &cross_strip)
            };
            if !pre_stubs.is_empty() {
                src = format!("{}{}", pre_stubs, src);
            }
            if !src.ends_with('\n') {
                src.push('\n');
            }
            src.push_str(&stubs_src);
            plan.new_source = Some(src);
        }
        plans.push(plan);
    }
    plans
}

fn delete_top_fn(s: &str, name: &str) -> String {
    let lines: Vec<&str> = s.split_inclusive('\n').collect();
    let needle = format!("fn {}(", name);
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    while i < lines.len() {
        if lines[i].starts_with(&needle) {
            let mut depth = 0i32;
            let mut started = false;
            let mut j = i;
            while j < lines.len() {
                for ch in lines[j].chars() {
                    if ch == '{' {
                        depth += 1;
                        started = true;
                    } else if ch == '}' {
                        depth -= 1;
                    }
                }
                j += 1;
                if started && depth <= 0 {
                    break;
                }
            }
            i = j;
            continue;
        }
        out.push_str(lines[i]);
        i += 1;
    }
    out
}

fn is_ident_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'#'
}

fn replace_call_token(s: &str, token: &str, repl: &str) -> String {
    if token.is_empty() {
        return s.to_string();
    }
    let bytes = s.as_bytes();
    let tlen = token.len();
    let mut out = String::with_capacity(s.len() + 32);
    let mut i = 0usize;
    while i < bytes.len() {
        if s[i..].starts_with(token) {
            let prev_ok = i == 0 || {
                let p = bytes[i - 1];
                !(is_ident_byte(p) || p == b'.' || p == b':')
            };
            let after = i + tlen;
            let next_ok = after < bytes.len() && bytes[after] == b'(';
            let prev_is_fn = {
                let before = &bytes[..i];
                let mut k = before.len();
                while k > 0 && (before[k - 1] == b' ' || before[k - 1] == b'\t') {
                    k -= 1;
                }
                let end = k;
                while k > 0 && is_ident_byte(before[k - 1]) {
                    k -= 1;
                }
                &before[k..end] == b"fn"
            };
            if prev_ok && next_ok && !prev_is_fn {
                out.push_str(repl);
                i = after;
                continue;
            }
        }
        let ch = match s[i..].chars().next() {
            Some(c) => c,
            None => break,
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn make_top_fns_pub(rust: &str) -> String {
    let mut out = String::with_capacity(rust.len() + 64);
    for line in rust.split_inclusive('\n') {
        if line.starts_with("fn ") {
            out.push_str("pub ");
        }
        out.push_str(line);
    }
    out
}

/// Post-process a converted Python module according to its link plan: delete
/// synthetic stub functions, rewrite linked calls to fully qualified paths,
/// and make top-level functions public so other modules can call them.
fn delete_top_class(s: &str, name: &str) -> String {
    let mut cur = s.to_string();
    for _ in 0..4 {
        let lines: Vec<&str> = cur.split_inclusive('\n').collect();
        let n1 = format!("struct {} {{", name);
        let n2 = format!("struct {} {{}}", name);
        let n3 = format!("impl {} {{", name);
        let mut out = String::with_capacity(cur.len());
        let mut i = 0usize;
        let mut changed = false;
        while i < lines.len() {
            let t = lines[i].trim_start();
            if t.starts_with(&n1) || t.starts_with(&n2) || t.starts_with(&n3) || t.starts_with(&format!("impl {} {{}}", name)) {
                changed = true;
                let mut depth = 0i32;
                let mut started = false;
                let mut j = i;
                while j < lines.len() {
                    for ch in lines[j].chars() {
                        if ch == '{' { depth += 1; started = true; }
                        else if ch == '}' { depth -= 1; }
                    }
                    j += 1;
                    if started && depth <= 0 { break; }
                }
                i = j;
                continue;
            }
            out.push_str(lines[i]);
            i += 1;
        }
        if !changed {
            return out;
        }
        cur = out;
    }
    cur
}

fn make_classes_pub(rust: &str) -> String {
    let mut out = String::with_capacity(rust.len() + 128);
    let mut in_inherent = false;
    let mut impl_depth = 0i32;
    for line in rust.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let indent_len = line.len() - trimmed.len();
        let starts_impl = trimmed.starts_with("impl ") || trimmed.starts_with("impl<");
        if starts_impl && !trimmed.contains(" for ") {
            in_inherent = true;
            impl_depth = 0;
        } else if starts_impl {
            in_inherent = false;
            impl_depth = 0;
        } else if trimmed.starts_with("trait ") {
            in_inherent = false;
            impl_depth = 0;
        }
        if in_inherent {
            for ch in trimmed.chars() {
                if ch == '{' { impl_depth += 1; }
                else if ch == '}' { impl_depth -= 1; }
            }
        }
        if trimmed.starts_with("struct ") {
            if let Some(brace) = trimmed.find('{') {
                let after = &trimmed[brace + 1..];
                if let Some(close) = after.rfind('}') {
                    let fields = &after[..close];
                    let mut new_fields = String::new();
                    if !fields.trim().is_empty() {
                        let mut depth = 0i32;
                        let mut part_start = 0usize;
                        let mut parts: Vec<&str> = Vec::new();
                        for (i, ch) in fields.char_indices() {
                            match ch {
                                '(' | '[' | '<' => depth += 1,
                                ')' | ']' | '>' => depth -= 1,
                                ',' if depth == 0 => {
                                    parts.push(&fields[part_start..i]);
                                    part_start = i + 1;
                                }
                                _ => {}
                            }
                        }
                        parts.push(&fields[part_start..]);
                        let mut fp: Vec<String> = Vec::new();
                        for p in parts {
                            let t = p.trim();
                            if t.is_empty() { continue; }
                            if t.starts_with("pub ") { fp.push(t.to_string()); }
                            else { fp.push(format!("pub {}", t)); }
                        }
                        new_fields = fp.join(", ");
                    }
                    for _ in 0..indent_len { out.push(' '); }
                    out.push_str("pub ");
                    out.push_str(&trimmed[..brace + 1]);
                    out.push(' ');
                    out.push_str(&new_fields);
                    out.push_str(" }");
                    if line.ends_with('\n') { out.push('\n'); }
                    continue;
                }
            }
            for _ in 0..indent_len { out.push(' '); }
            out.push_str("pub ");
            out.push_str(trimmed);
            continue;
        }
        if in_inherent && indent_len > 0 && trimmed.starts_with("fn ") {
            for _ in 0..indent_len { out.push(' '); }
            out.push_str("pub ");
            out.push_str(trimmed);
        } else {
            out.push_str(line);
        }
        if in_inherent && impl_depth <= 0 && trimmed.contains('}') {
            in_inherent = false;
        }
    }
    out
}

fn inject_use(rust: &str, uses: &[String]) -> String {
    if uses.is_empty() {
        return rust.to_string();
    }
    let mut prefix = String::new();
    for u in uses {
        prefix.push_str("use ");
        prefix.push_str(u);
        prefix.push_str(";\n");
    }
    if rust.starts_with("#![") {
        if let Some(nl) = rust.find('\n') {
            let mut out = String::new();
            out.push_str(&rust[..=nl]);
            out.push_str(&prefix);
            out.push_str(&rust[nl + 1..]);
            return out;
        }
    }
    format!("{}{}", prefix, rust)
}

pub fn apply_python_plan(rust: &str, plan: &PyFilePlan) -> String {
    let mut s = rust.to_string();
    for f in &plan.delete_fns {
        s = delete_top_fn(&s, f);
    }
    for c in &plan.delete_classes {
        s = delete_top_class(&s, c);
    }
    for (tok, repl) in &plan.call_rewrites {
        s = replace_call_token(&s, tok, repl);
    }
    let s = make_top_fns_pub(&s);
    let s = make_classes_pub(&s);
    let uses: Vec<String> = plan.class_imports.iter().map(|(_, path)| path.clone()).collect();
    inject_use(&s, &uses)
}

/// Topological order of module paths: dependencies before dependents.
/// Cycles fall back to the input order for the remaining nodes.
pub fn topo_order(nodes: &[String], deps: &HashMap<String, Vec<String>>) -> Vec<String> {
    fn visit(
        n: &str,
        set: &HashSet<String>,
        deps: &HashMap<String, Vec<String>>,
        state: &mut HashMap<String, u8>,
        out: &mut Vec<String>,
    ) {
        match state.get(n).copied() {
            Some(2) => return,
            Some(1) => return,
            _ => {}
        }
        state.insert(n.to_string(), 1);
        if let Some(ds) = deps.get(n) {
            let mut sorted: Vec<&String> = ds.iter().collect();
            sorted.sort();
            for d in sorted {
                if set.contains(d) {
                    visit(d, set, deps, state, out);
                }
            }
        }
        state.insert(n.to_string(), 2);
        out.push(n.to_string());
    }
    let set: HashSet<String> = nodes.iter().cloned().collect();
    let mut state: HashMap<String, u8> = HashMap::new();
    let mut out: Vec<String> = Vec::new();
    for n in nodes {
        visit(n, &set, deps, &mut state, &mut out);
    }
    out
}

// ---------------------------------------------------------------------------
// Go linking (files of the same package in one directory)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct GoFileInput {
    pub rel: String,
    pub full: String,
    pub source: String,
    pub rust: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct GoFilePlan {
    pub rel: String,
    pub new_source: Option<String>,
    pub delete_fns: Vec<String>,
    pub call_rewrites: Vec<(String, String)>,
    pub links: Vec<LinkEntry>,
    pub warnings: Vec<String>,
}

fn go_stub_link(plan: &mut GoFilePlan, from: &str, to: &str, symbol: &str, why: &str) {
    plan.warnings.push(format!(
        "{}: link {} -> {}: {} not linked ({})",
        from, from, to, symbol, why
    ));
    plan.links.push(LinkEntry {
        from_file: from.to_string(),
        to_file: to.to_string(),
        symbol: symbol.to_string(),
        status: "stub".to_string(),
        reason: Some(why.to_string()),
        from_lang: "go".to_string(),
        to_lang: "go".to_string(),
    });
}

fn go_stub_link_cross(plan: &mut GoFilePlan, from: &str, to: &str, symbol: &str, why: &str) {
    plan.warnings.push(format!(
        "{}: link {} -> {}: {} not linked ({})",
        from, from, to, symbol, why
    ));
    plan.links.push(LinkEntry {
        from_file: from.to_string(),
        to_file: to.to_string(),
        symbol: symbol.to_string(),
        status: "stub".to_string(),
        reason: Some(why.to_string()),
        from_lang: "go".to_string(),
        to_lang: "py".to_string(),
    });
}

#[derive(Clone, Debug)]
struct GoFunc {
    name: String,
    params: String,
    ret: String,
}

fn parse_go_pkg(src: &str) -> (String, Vec<GoFunc>) {
    let mut pkg = String::new();
    let mut funcs: Vec<GoFunc> = Vec::new();
    for line in src.lines() {
        let t = line.trim_start();
        if pkg.is_empty() && t.starts_with("package ") {
            pkg = t["package ".len()..].trim().to_string();
            continue;
        }
        if line.starts_with("func ") {
            let rest = &line[5..];
            if rest.starts_with('(') {
                continue;
            }
            let open = match rest.find('(') {
                Some(o) => o,
                None => continue,
            };
            let name = rest[..open].trim().to_string();
            if name.is_empty() {
                continue;
            }
            let close = match find_matching_paren(rest, open) {
                Some(c) => c,
                None => continue,
            };
            let params = rest[open + 1..close].trim().to_string();
            let after = rest[close + 1..].trim();
            if !after.ends_with('{') {
                continue;
            }
            let ret = after[..after.len() - 1].trim().to_string();
            funcs.push(GoFunc { name, params, ret });
        }
    }
    (pkg, funcs)
}

fn go_zero_lit(ret: &str) -> Option<&'static str> {
    match ret {
        "int" | "int8" | "int16" | "int32" | "int64" | "uint" | "uint64" => Some("0"),
        "float64" | "float32" => Some("0.0"),
        "string" => Some("\"\""),
        "bool" => Some("false"),
        _ => None,
    }
}

fn go_dir(rel: &str) -> String {
    match rel.rfind('/') {
        Some(i) => rel[..i].to_string(),
        None => String::new(),
    }
}

fn go_uses_name(src: &str, name: &str) -> bool {
    let needle = format!("{}(", name);
    let bytes = src.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() || bytes.len() < nb.len() {
        return false;
    }
    let mut i = 0usize;
    while i + nb.len() <= bytes.len() {
        if &bytes[i..i + nb.len()] == nb {
            let prev_ok = i == 0 || !(is_ident_byte(bytes[i - 1]) || bytes[i - 1] == b'.');
            if prev_ok {
                let before = &bytes[..i];
                let mut k = before.len();
                while k > 0 && (before[k - 1] == b' ' || before[k - 1] == b'\t') {
                    k -= 1;
                }
                let end = k;
                while k > 0 && is_ident_byte(before[k - 1]) {
                    k -= 1;
                }
                if &before[k..end] != b"func" {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

pub fn plan_go(inputs: &[GoFileInput], py_targets: &[PyCrossTarget]) -> Vec<GoFilePlan> {
    struct GInfo {
        rel: String,
        full: String,
        dir: String,
        pkg: String,
        funcs: Vec<GoFunc>,
    }
    let mut infos: Vec<GInfo> = Vec::new();
    for inp in inputs {
        let (pkg, funcs) = parse_go_pkg(&inp.source);
        infos.push(GInfo {
            rel: inp.rel.clone(),
            full: inp.full.clone(),
            dir: go_dir(&inp.rel),
            pkg,
            funcs,
        });
    }
    let mut plans: Vec<GoFilePlan> = Vec::new();
    for (idx, inp) in inputs.iter().enumerate() {
        let mut plan = GoFilePlan {
            rel: inp.rel.clone(),
            ..Default::default()
        };
        if infos[idx].pkg.is_empty() {
            plans.push(plan);
            continue;
        }
        let own: HashSet<String> = infos[idx].funcs.iter().map(|f| f.name.clone()).collect();
        let mut sibling: Vec<(usize, GoFunc)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for (j, inf) in infos.iter().enumerate() {
            if j == idx {
                continue;
            }
            if inf.dir != infos[idx].dir || inf.pkg != infos[idx].pkg {
                continue;
            }
            if inputs[j].rust.is_none() {
                continue;
            }
            for f in &inf.funcs {
                if f.name == "main" || f.name == "init" {
                    continue;
                }
                if own.contains(&f.name) {
                    continue;
                }
                if seen.insert(f.name.clone()) {
                    sibling.push((j, f.clone()));
                }
            }
        }
        sibling.sort_by(|a, b| a.1.name.cmp(&b.1.name));
        let mut stubs = String::new();
        let mut count = 0usize;
        for (j, f) in sibling {
            let zero = match go_zero_lit(&f.ret) {
                Some(z) => z,
                None => {
                    let why = format!("Go return type '{}' is not linkable yet", f.ret);
                    go_stub_link(&mut plan, &inp.rel, &infos[j].rel, &f.name, &why);
                    continue;
                }
            };
            let stub_name = f.name.clone();
            stubs.push_str("\nfunc ");
            stubs.push_str(&stub_name);
            stubs.push('(');
            stubs.push_str(&f.params);
            stubs.push_str(") ");
            stubs.push_str(&f.ret);
            stubs.push_str(" {\n    return ");
            stubs.push_str(zero);
            stubs.push_str("\n}\n");
            plan.delete_fns.push(stub_name.clone());
            plan.call_rewrites.push((
                stub_name.clone(),
                format!("crate::{}::{}", infos[j].full, f.name),
            ));
            plan.links.push(LinkEntry {
                from_file: inp.rel.clone(),
                to_file: infos[j].rel.clone(),
                symbol: f.name.clone(),
                status: "linked".to_string(),
                reason: None,
                from_lang: "go".to_string(),
                to_lang: "go".to_string(),
            });
        }
        let mut added: HashSet<String> = seen.clone();
        for f in own.iter() {
            added.insert(f.clone());
        }
        for ann in parse_go_python_annotations(&inp.source) {
            let rel = normalize_rel_path(&inp.rel, &ann);
            let target = match py_targets.iter().find(|t| t.rel == rel) {
                Some(t) => t,
                None => {
                    go_stub_link_cross(
                        &mut plan,
                        &inp.rel,
                        &rel,
                        &ann,
                        "python module not found in project",
                    );
                    continue;
                }
            };
            let mut fnames: Vec<&String> = target.funcs.keys().collect();
            fnames.sort();
            for fname in fnames {
                let cf = match target.funcs.get(fname) {
                    Some(x) => x,
                    None => continue,
                };
                if added.contains(fname) {
                    continue;
                }
                added.insert(fname.clone());
                if cf.linkable {
                    let mut params = String::new();
                    for (i, pt) in cf.params.iter().enumerate() {
                        if i > 0 {
                            params.push_str(", ");
                        }
                        params.push_str(&format!("p{} {}", i, pt.go_type()));
                    }
                    stubs.push_str("\nfunc ");
                    stubs.push_str(fname);
                    stubs.push('(');
                    stubs.push_str(&params);
                    stubs.push_str(") ");
                    stubs.push_str(cf.ret.go_type());
                    stubs.push_str(" {\n    return ");
                    stubs.push_str(go_zero_for_prim(cf.ret));
                    stubs.push_str("\n}\n");
                    plan.delete_fns.push(fname.clone());
                    plan.call_rewrites.push((
                        fname.clone(),
                        format!("crate::{}::{}", target.full, cf.rust_name),
                    ));
                    plan.links.push(LinkEntry {
                        from_file: inp.rel.clone(),
                        to_file: target.rel.clone(),
                        symbol: fname.clone(),
                        status: "linked".to_string(),
                        reason: None,
                        from_lang: "go".to_string(),
                        to_lang: "py".to_string(),
                    });
                } else {
                    let why = cf
                        .why
                        .clone()
                        .unwrap_or_else(|| "cross-language non-primitive signature".to_string());
                    go_stub_link_cross(&mut plan, &inp.rel, &target.rel, fname, &why);
                }
            }
        }
        if !stubs.is_empty() {
            let mut src = inp.source.clone();
            if !src.ends_with('\n') {
                src.push('\n');
            }
            src.push_str(&stubs);
            plan.new_source = Some(src);
        }
        plans.push(plan);
    }
    plans
}

pub fn apply_go_plan(rust: &str, plan: &GoFilePlan) -> String {
    let mut s = rust.to_string();
    for f in &plan.delete_fns {
        s = delete_top_fn(&s, f);
    }
    for (tok, repl) in &plan.call_rewrites {
        s = replace_call_token(&s, tok, repl);
    }
    make_top_fns_pub(&s)
}

// ---------------------------------------------------------------------------
// JavaScript / TypeScript linking (shared runtime + imported functions)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct JsFileInput {
    pub rel: String,
    pub full: String,
    pub lang: String,
    pub source: String,
    pub rust: Option<String>,
}

#[derive(Clone, Debug)]
pub struct JsPyCrossCall {
    pub py_full: String,
    pub py_rust_name: String,
    pub symbol: String,
    pub params: Vec<Prim>,
    pub ret: Prim,
}

#[derive(Clone, Debug)]
pub struct JsRewrite {
    pub marker: String,
    pub target_full: String,
    pub target_id: usize,
    pub cross_py: Option<JsPyCrossCall>,
}

pub fn js_adapter_name(name: &str) -> String {
    let mut s = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            s.push(ch);
        } else {
            s.push('_');
        }
    }
    if s.is_empty() || s.as_bytes()[0].is_ascii_digit() {
        s.insert_str(0, "f_");
    }
    format!("__qantara_from_py_{}", s)
}

pub fn js_adapter_code(fn_name: &str, fn_id: usize, params: &[Prim], ret: Prim) -> String {
    let mut out = String::new();
    out.push_str("\npub fn ");
    out.push_str(&js_adapter_name(fn_name));
    out.push('(');
    for (i, pt) in params.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&format!("__a{}: {}", i, pt.rust()));
    }
    out.push_str(") -> ");
    out.push_str(ret.rust());
    out.push_str(" {\n    let __r = __f_");
    out.push_str(&fn_id.to_string());
    out.push_str("(&[], &[");
    for (i, pt) in params.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        match pt {
            Prim::Int => out.push_str(&format!("JsVal::Num(__a{} as f64)", i)),
            Prim::Float => out.push_str(&format!("JsVal::Num(__a{})", i)),
            Prim::Str => out.push_str(&format!("JsVal::Str(__a{})", i)),
            Prim::Bool => out.push_str(&format!("JsVal::Bool(__a{})", i)),
        }
    }
    out.push_str("]);\n    match __r {\n");
    match ret {
        Prim::Int => out.push_str(
            "        JsVal::Num(__n) if __n.is_finite() && __n.fract() == 0.0 => __n as i64,\n",
        ),
        Prim::Float => out.push_str("        JsVal::Num(__n) => __n,\n"),
        Prim::Str => out.push_str("        JsVal::Str(__s) => __s,\n"),
        Prim::Bool => out.push_str("        JsVal::Bool(__b) => __b,\n"),
    }
    out.push_str(&format!(
        "        __v => {{ eprintln!(\"qantara cross-language call: {}: expected {} result, got {{}}\", js_typeof(&__v)); panic!(\"qantara cross-language call: {}: wrong return type\"); }}\n",
        fn_name,
        ret.rust(),
        fn_name
    ));
    out.push_str("    }\n}\n");
    out
}

fn js_cross_py_forwarder(sid: usize, call: &JsPyCrossCall) -> String {
    let mut f = String::new();
    f.push_str(&format!(
        "pub fn __f_{}(__env: &[(String, EnvEntry)], __args: &[JsVal]) -> JsVal {{\n",
        sid
    ));
    for (i, pt) in call.params.iter().enumerate() {
        f.push_str(&format!("    let __q_a{}: {} = match __args.get({}) {{\n", i, pt.rust(), i));
        match pt {
            Prim::Int => {
                f.push_str("        Some(JsVal::Num(__n)) if __n.is_finite() && __n.fract() == 0.0 && *__n >= -9223372036854775808.0 && *__n < 9223372036854775808.0 => *__n as i64,\n");
            }
            Prim::Float => {
                f.push_str("        Some(JsVal::Num(__n)) => *__n,\n");
            }
            Prim::Str => {
                f.push_str("        Some(JsVal::Str(__s)) => __s.clone(),\n");
            }
            Prim::Bool => {
                f.push_str("        Some(JsVal::Bool(__b)) => *__b,\n");
            }
        }
        f.push_str(&format!(
            "        Some(__v) => {{ eprintln!(\"qantara cross-language call: {}: expected {} argument {}, got {{}}\", js_typeof(__v)); panic!(\"qantara cross-language call: {}: wrong argument type\"); }}\n",
            call.symbol,
            pt.rust(),
            i,
            call.symbol
        ));
        f.push_str(&format!(
            "        None => {{ eprintln!(\"qantara cross-language call: {}: missing argument {}\"); panic!(\"qantara cross-language call: {}: missing argument\"); }}\n",
            call.symbol,
            i,
            call.symbol
        ));
        f.push_str("    };\n");
    }
    let mut arglist = Vec::new();
    for i in 0..call.params.len() {
        arglist.push(format!("__q_a{}", i));
    }
    f.push_str(&format!(
        "    let __q_r = crate::{}::{}({});\n",
        call.py_full,
        call.py_rust_name,
        arglist.join(", ")
    ));
    match call.ret {
        Prim::Int => f.push_str("    JsVal::Num(__q_r as f64)\n"),
        Prim::Float => f.push_str("    JsVal::Num(__q_r)\n"),
        Prim::Str => f.push_str("    JsVal::Str(__q_r)\n"),
        Prim::Bool => f.push_str("    JsVal::Bool(__q_r)\n"),
    }
    f.push_str("}\n");
    f
}

#[derive(Clone, Debug, Default)]
pub struct JsFilePlan {
    pub rel: String,
    pub lang: String,
    pub new_source: Option<String>,
    pub rewrites: Vec<JsRewrite>,
    pub links: Vec<LinkEntry>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
struct JsImport {
    spec: String,
    names: Vec<(String, String)>,
    ns_local: Option<String>,
    default_local: Option<String>,
}

fn strip_quote(s: &str) -> String {
    let t = s.trim().trim_end_matches(';').trim();
    let t = t.trim_matches('\'').trim_matches('"');
    t.to_string()
}

fn strip_export_js_line(line: &str) -> String {
    let t = line.trim_start();
    if !t.starts_with("export ") {
        return line.to_string();
    }
    let rest = t["export ".len()..].trim_start();
    if rest.starts_with('{') || rest.starts_with('*') {
        return String::new();
    }
    if let Some(r) = rest.strip_prefix("default function") {
        let lead: String = line.chars().take_while(|c| c.is_whitespace()).collect();
        return format!("{}function{}", lead, r);
    }
    if rest.starts_with("default ") {
        return String::new();
    }
    let lead: String = line.chars().take_while(|c| c.is_whitespace()).collect();
    format!("{}{}", lead, rest)
}

/// Project mode pre-pass for JS/TS: drop `export` markers so the frontend
/// accepts module files.
pub fn js_clean_source(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        let cleaned = strip_export_js_line(line.trim_end_matches('\n'));
        if cleaned.is_empty() && line.trim_start().starts_with("export ") {
            continue;
        }
        out.push_str(&cleaned);
        if line.ends_with('\n') {
            out.push('\n');
        }
    }
    out
}

fn parse_names_list(inner: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for part in inner.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let mut it = p.split(" as ");
        let imported = it.next().unwrap_or("").trim().to_string();
        let local = it.next().unwrap_or(&imported).trim().to_string();
        if !imported.is_empty() {
            out.push((imported, local));
        }
    }
    out
}

fn parse_js_import_stmt(stmt: &str) -> Option<JsImport> {
    let body = stmt.trim();
    let body = body.strip_prefix("import")?.trim();
    if body.is_empty() {
        return None;
    }
    if !body.contains("from") {
        let spec = strip_quote(body);
        if spec.is_empty() {
            return None;
        }
        return Some(JsImport {
            spec,
            names: Vec::new(),
            ns_local: None,
            default_local: None,
        });
    }
    let pos = body.rfind("from")?;
    let left = body[..pos].trim();
    let spec = strip_quote(&body[pos + 4..]);
    let mut imp = JsImport {
        spec,
        names: Vec::new(),
        ns_local: None,
        default_local: None,
    };
    if left.is_empty() {
        return Some(imp);
    }
    let mut left = left;
    if let Some(inner) = left.strip_prefix('{') {
        let inner = inner.trim_end().trim_end_matches('}');
        imp.names = parse_names_list(inner);
        return Some(imp);
    }
    if let Some(rest) = left.strip_prefix("* as ") {
        imp.ns_local = Some(rest.trim().to_string());
        return Some(imp);
    }
    if let Some(comma) = left.find(',') {
        imp.default_local = Some(left[..comma].trim().to_string());
        left = left[comma + 1..].trim();
        if let Some(inner) = left.strip_prefix('{') {
            let inner = inner.trim_end().trim_end_matches('}');
            imp.names = parse_names_list(inner);
        } else if let Some(rest) = left.strip_prefix("* as ") {
            imp.ns_local = Some(rest.trim().to_string());
        }
    } else {
        imp.default_local = Some(left.trim().to_string());
    }
    Some(imp)
}

fn parse_js_require_line(t: &str) -> Option<JsImport> {
    let rpos = t.find("require(")?;
    let before = t[..rpos].trim();
    let eq = before.find('=')?;
    let lhs = before[..eq].trim();
    let after = &t[rpos + "require(".len()..];
    let q1 = after.find(|c| c == '\'' || c == '"')?;
    let quote = after.as_bytes()[q1] as char;
    let rest = &after[q1 + 1..];
    let q2 = rest.find(quote)?;
    let spec = rest[..q2].to_string();
    let mut imp = JsImport {
        spec,
        names: Vec::new(),
        ns_local: None,
        default_local: None,
    };
    let name_part = lhs
        .split_whitespace()
        .skip(1)
        .collect::<Vec<_>>()
        .join(" ");
    let name_part = name_part.trim();
    if let Some(rest) = name_part.strip_prefix('{') {
        let inner = rest.trim_end().trim_end_matches('}');
        for part in inner.split(',') {
            let p = part.trim();
            if p.is_empty() {
                continue;
            }
            let mut it = p.split(':');
            let imported = it.next().unwrap_or("").trim().to_string();
            let local = it.next().unwrap_or(&imported).trim().to_string();
            if !imported.is_empty() {
                imp.names.push((imported, local));
            }
        }
    } else if !name_part.is_empty() {
        imp.ns_local = Some(name_part.to_string());
    }
    Some(imp)
}

fn js_scan_source(src: &str) -> (String, Vec<JsImport>) {
    let lines: Vec<&str> = src.split_inclusive('\n').collect();
    let mut out = String::with_capacity(src.len());
    let mut imports: Vec<JsImport> = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i];
        let t = line.trim_start();
        if t.starts_with("import ") || t == "import\n" || t == "import" {
            let mut stmt = line.to_string();
            let mut j = i;
            while !stmt.contains(" from ") && !stmt.contains("\tfrom ") {
                let trimmed = stmt.trim_end();
                if trimmed.ends_with(';') || trimmed.ends_with('\'') || trimmed.ends_with('"') {
                    break;
                }
                j += 1;
                if j >= lines.len() || j > i + 30 {
                    break;
                }
                stmt.push_str(lines[j]);
            }
            if let Some(imp) = parse_js_import_stmt(&stmt) {
                imports.push(imp);
            }
            i = j + 1;
            continue;
        }
        if (t.starts_with("const ") || t.starts_with("let ") || t.starts_with("var "))
            && t.contains("require(")
        {
            if let Some(imp) = parse_js_require_line(t) {
                imports.push(imp);
                i += 1;
                continue;
            }
        }
        let cleaned = strip_export_js_line(line.trim_end_matches('\n'));
        if cleaned.is_empty() && t.starts_with("export ") {
            i += 1;
            continue;
        }
        out.push_str(&cleaned);
        if line.ends_with('\n') {
            out.push('\n');
        }
        i += 1;
    }
    (out, imports)
}

fn resolve_js_spec(from_rel: &str, spec: &str) -> Option<String> {
    if !(spec.starts_with("./") || spec.starts_with("../")) {
        return None;
    }
    let mut base: Vec<String> = from_rel.split('/').map(|s| s.to_string()).collect();
    base.pop();
    for part in spec.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                base.pop();
            }
            p => base.push(p.to_string()),
        }
    }
    Some(base.join("/"))
}

fn parse_js_fn_ids(rust: &str) -> HashMap<String, usize> {
    let mut map = HashMap::new();
    let line = match rust
        .lines()
        .find(|l| l.starts_with("pub fn __qantara_fn_ids()"))
    {
        Some(l) => l,
        None => return map,
    };
    let mut rest = line;
    while let Some(p) = rest.find("(\"") {
        let after = &rest[p + 2..];
        let endq = match after.find('"') {
            Some(e) => e,
            None => break,
        };
        let name = after[..endq].to_string();
        let tail = &after[endq + 1..];
        let cpos = match tail.find(',') {
            Some(c) => c,
            None => break,
        };
        let numpart = tail[cpos + 1..].trim_start();
        let digits: String = numpart.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(id) = digits.parse::<usize>() {
            map.insert(name, id);
        }
        rest = &tail[cpos + 1..];
    }
    map
}

fn parse_js_fn_table(rust: &str) -> HashMap<String, (usize, bool)> {
    let ids = parse_js_fn_ids(rust);
    let mut out = HashMap::new();
    if ids.is_empty() {
        return out;
    }
    for (name, id) in ids {
        let mut uses_env = false;
        let needle = format!("fn __f_{}(", id);
        let mut in_fn = false;
        let mut depth = 0i32;
        for line in rust.lines() {
            if !in_fn {
                if line.starts_with(&needle) {
                    in_fn = true;
                    depth = 0;
                } else {
                    continue;
                }
            }
            if line.contains("js_env_get(__env,") || line.contains("js_env_cell(__env,") {
                let mut ii = 0usize;
                while ii < line.len() {
                    let seg = &line[ii..];
                    let p = match seg.find("js_env_") {
                        Some(p) => p,
                        None => break,
                    };
                    let seg2 = &seg[p..];
                    if let Some(q) = seg2.find('"') {
                        let after = &seg2[q + 1..];
                        if let Some(e) = after.find('"') {
                            let n = &after[..e];
                            if n != "this" {
                                uses_env = true;
                            }
                        }
                    }
                    ii += p + 8;
                }
            }
            for ch in line.chars() {
                if ch == '{' {
                    depth += 1;
                } else if ch == '}' {
                    depth -= 1;
                }
            }
            if depth <= 0 && line == "}" {
                break;
            }
        }
        out.insert(name, (id, uses_env));
    }
    out
}

/// Normalized runtime prefix (everything before `fn __js_dispatch(`).
pub fn js_runtime_prefix(rust: &str) -> Option<String> {
    let marker = "\nfn __js_dispatch(";
    let idx = rust.find(marker)?;
    let prefix = &rust[..idx + 1];
    let mut out = String::with_capacity(prefix.len());
    for line in prefix.split_inclusive('\n') {
        if line.starts_with("// Generated by Qantara (JavaScript frontend) from ") {
            out.push_str("// Generated by Qantara (JavaScript frontend).\n");
        } else {
            out.push_str(line);
        }
    }
    Some(out)
}

/// Build the shared `rt.rs` module from a normalized runtime prefix.
pub fn js_make_runtime(prefix: &str) -> String {
    let mut base = prefix.replace("__js_dispatch(", "js_dispatch_call(");
    base.push_str("\nthread_local! {\n    static JS_DISPATCH: std::cell::Cell<Option<fn(usize, &[(String, EnvEntry)], &[JsVal]) -> JsVal>> = std::cell::Cell::new(None);\n}\n\npub fn js_set_dispatch(f: fn(usize, &[(String, EnvEntry)], &[JsVal]) -> JsVal) {\n    JS_DISPATCH.with(|c| c.set(Some(f)));\n}\n\nfn js_dispatch_call(id: usize, env: &[(String, EnvEntry)], args: &[JsVal]) -> JsVal {\n    JS_DISPATCH.with(|c| match c.get() {\n        Some(f) => f(id, env, args),\n        None => JsVal::Undef,\n    })\n}\n");
    let mut out = String::with_capacity(base.len() + 64);
    for line in base.split_inclusive('\n') {
        if line.starts_with("// Generated by Qantara (JavaScript frontend).") {
            out.push_str("// Shared JavaScript runtime (generated by Qantara project mode).\n");
            continue;
        }
        if line.starts_with("fn ")
            || line.starts_with("enum ")
            || line.starts_with("struct ")
            || line.starts_with("type ")
            || line.starts_with("trait ")
            || line.starts_with("const ")
            || line.starts_with("static ")
            || line.starts_with("use ")
        {
            out.push_str("pub ");
            out.push_str(line);
        } else {
            out.push_str(line);
        }
    }
    out
}

fn js_split_module(rust: &str) -> Option<(String, String)> {
    let marker = "\nfn __js_dispatch(";
    let idx = rust.find(marker)?;
    let header = match rust.lines().next() {
        Some(h) => h.to_string(),
        None => return None,
    };
    let suffix = rust[idx + 1..].to_string();
    Some((header, suffix))
}

fn js_replace_stub_block(code: &str, marker: &str, forwarder: &str) -> Option<String> {
    let lines: Vec<&str> = code.split_inclusive('\n').collect();
    let mut i = 0usize;
    while i < lines.len() {
        if lines[i].starts_with("fn __f_") || lines[i].starts_with("pub fn __f_") {
            let mut j = i;
            let mut found = false;
            while j < lines.len() {
                if lines[i..=j].join("").contains(marker) {
                    found = true;
                }
                let t = lines[j].trim_end_matches(|c| c == '\n' || c == '\r');
                if t == "}" {
                    break;
                }
                j += 1;
            }
            if found && j < lines.len() {
                let mut out = String::with_capacity(code.len());
                for l in &lines[..i] {
                    out.push_str(l);
                }
                out.push_str(forwarder);
                if !forwarder.ends_with('\n') {
                    out.push('\n');
                }
                for l in &lines[j + 1..] {
                    out.push_str(l);
                }
                return Some(out);
            }
        }
        i += 1;
    }
    None
}

/// Rewrite a converted JS/TS module to use the shared runtime and forward
/// imported stub functions to their real targets.
fn js_rewrite_one(cur: &str, rw: &JsRewrite) -> Option<String> {
    let quoted = format!("\"{}\"", rw.marker);
    let mut stub_id: Option<usize> = None;
    {
        let lines: Vec<&str> = cur.split_inclusive('\n').collect();
        let mut i = 0usize;
        while i < lines.len() {
            if lines[i].starts_with("fn __f_") || lines[i].starts_with("pub fn __f_") {
                let open = match lines[i].find("__f_") {
                    Some(p) => p + 4,
                    None => break,
                };
                let digits: String = lines[i][open..]
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                let mut j = i;
                let mut has = false;
                while j < lines.len() {
                    if lines[j].contains(&quoted) {
                        has = true;
                    }
                    let t = lines[j].trim_end_matches(|c| c == '\n' || c == '\r');
                    if t == "}" {
                        break;
                    }
                    j += 1;
                }
                if has {
                    if let Ok(id) = digits.parse::<usize>() {
                        stub_id = Some(id);
                    }
                    break;
                }
            }
            i += 1;
        }
    }
    let sid = stub_id?;
    let forwarder = match &rw.cross_py {
        Some(call) => js_cross_py_forwarder(sid, call),
        None => format!(
            "pub fn __f_{}(__env: &[(String, EnvEntry)], __args: &[JsVal]) -> JsVal {{\n    {}::__f_{}(__env, __args)\n}}\n",
            sid, rw.target_full, rw.target_id
        ),
    };
    js_replace_stub_block(cur, &quoted, &forwarder)
}

pub fn js_apply_rewrites_single(rust: &str, rewrites: &[JsRewrite]) -> Option<String> {
    let mut cur = rust.to_string();
    for rw in rewrites {
        cur = js_rewrite_one(&cur, rw)?;
    }
    Some(cur)
}

pub fn js_rewrite_module(rust: &str, rewrites: &[JsRewrite]) -> Option<String> {
    let (header, suffix) = js_split_module(rust)?;
    let mut out = String::with_capacity(rust.len() + 128);
    out.push_str(&header);
    out.push('\n');
    out.push_str("use super::rt::*;\n\n");
    for line in suffix.split_inclusive('\n') {
        if line.starts_with("fn __f_") {
            out.push_str("pub ");
        }
        out.push_str(line);
    }
    let mut cur = out.replace(
        "pub fn __qantara_entry() {\n",
        "pub fn __qantara_entry() {\n    js_set_dispatch(__js_dispatch);\n",
    );
    for rw in rewrites {
        cur = js_rewrite_one(&cur, rw)?;
    }
    Some(cur)
}

fn js_local_defined(src: &str, name: &str) -> bool {
    for pat in [
        format!("function {}(", name),
        format!("function {} (", name),
        format!("const {} ", name),
        format!("let {} ", name),
        format!("var {} ", name),
    ] {
        if src.contains(&pat) {
            return true;
        }
    }
    false
}

fn js_find_target(inputs: &[JsFileInput], from_rel: &str, spec: &str, lang: &str) -> Option<usize> {
    let base = resolve_js_spec(from_rel, spec)?;
    let candidates = [
        base.clone(),
        format!("{}.js", base),
        format!("{}.mjs", base),
        format!("{}.ts", base),
        format!("{}.mts", base),
        format!("{}/index.js", base),
        format!("{}/index.ts", base),
    ];
    for c in candidates.iter() {
        if let Some(j) = inputs.iter().position(|x| x.rel == *c && x.lang == lang) {
            return Some(j);
        }
    }
    None
}

pub fn plan_js(inputs: &[JsFileInput], py_targets: &[PyCrossTarget]) -> Vec<JsFilePlan> {
    let mut tables: HashMap<usize, HashMap<String, (usize, bool)>> = HashMap::new();
    let mut prefixes: HashMap<String, Option<String>> = HashMap::new();
    let mut lang_ok: HashMap<String, bool> = HashMap::new();
    for (i, inp) in inputs.iter().enumerate() {
        let rust = match &inp.rust {
            Some(r) => r,
            None => continue,
        };
        let tbl = parse_js_fn_table(rust);
        tables.insert(i, tbl);
        let p = js_runtime_prefix(rust);
        match prefixes.get_mut(&inp.lang) {
            None => {
                prefixes.insert(inp.lang.clone(), p);
            }
            Some(existing) => match (existing.clone(), p) {
                (Some(a), Some(b)) => {
                    if a != b {
                        lang_ok.insert(inp.lang.clone(), false);
                    }
                }
                _ => {
                    lang_ok.insert(inp.lang.clone(), false);
                }
            },
        }
    }
    let keys: Vec<String> = prefixes.keys().cloned().collect();
    for l in keys {
        let ok = *lang_ok.get(&l).unwrap_or(&true)
            && prefixes.get(&l).map(|p| p.is_some()).unwrap_or(false);
        lang_ok.insert(l.clone(), ok);
    }

    let mut plans: Vec<JsFilePlan> = Vec::new();
    for (i, inp) in inputs.iter().enumerate() {
        let mut plan = JsFilePlan {
            rel: inp.rel.clone(),
            lang: inp.lang.clone(),
            ..Default::default()
        };
        let (stripped, imports) = js_scan_source(&inp.source);
        if imports.is_empty() {
            plans.push(plan);
            continue;
        }
        let share = *lang_ok.get(&inp.lang).unwrap_or(&true);
        let mut stubs = String::new();
        let mut rewrites: Vec<JsRewrite> = Vec::new();
        let mut marker_n = 0usize;
        for imp in &imports {
            let py_target = find_py_target_for_js_import(py_targets, &inp.rel, &imp.spec);
            if py_target.is_some() || imp.spec.ends_with(".py") {
                match py_target {
                    None => {
                        js_stub_link(
                            &mut plan,
                            &inp.rel,
                            &imp.spec,
                            &imp.spec,
                            "module not found in project",
                            &inp.lang,
                            "py",
                        );
                        continue;
                    }
                    Some(target) => {
                        if let Some(ns) = &imp.ns_local {
                            js_stub_link(
                                &mut plan,
                                &inp.rel,
                                &target.rel,
                                ns,
                                "namespace import (require/import *) is not linked yet",
                                &inp.lang,
                                "py",
                            );
                        }
                        if let Some(def) = &imp.default_local {
                            js_stub_link(
                                &mut plan,
                                &inp.rel,
                                &target.rel,
                                def,
                                "default export is not linked yet",
                                &inp.lang,
                                "py",
                            );
                        }
                        for (imported, local) in &imp.names {
                            if js_local_defined(&stripped, local) {
                                js_stub_link(
                                    &mut plan,
                                    &inp.rel,
                                    &target.rel,
                                    local,
                                    "shadowed by a local definition",
                                    &inp.lang,
                                    "py",
                                );
                                continue;
                            }
                            match target.funcs.get(imported) {
                                Some(f) => {
                                    if f.linkable {
                                        let marker = format!("__QANTARA_LINK_{}__", marker_n);
                                        marker_n += 1;
                                        let mut ps = String::new();
                                        for ai in 0..f.params.len() {
                                            if ai > 0 {
                                                ps.push_str(", ");
                                            }
                                            ps.push_str(&format!("__a{}", ai));
                                        }
                                        stubs.push_str("\nfunction ");
                                        stubs.push_str(local);
                                        stubs.push('(');
                                        stubs.push_str(&ps);
                                        stubs.push_str(") {\n  return \"");
                                        stubs.push_str(&marker);
                                        stubs.push_str("\";\n}\n");
                                        rewrites.push(JsRewrite {
                                            marker,
                                            target_full: String::new(),
                                            target_id: 0,
                                            cross_py: Some(JsPyCrossCall {
                                                py_full: target.full.clone(),
                                                py_rust_name: f.rust_name.clone(),
                                                symbol: imported.clone(),
                                                params: f.params.clone(),
                                                ret: f.ret,
                                            }),
                                        });
                                        plan.links.push(LinkEntry {
                                            from_file: inp.rel.clone(),
                                            to_file: target.rel.clone(),
                                            symbol: imported.clone(),
                                            status: "linked".to_string(),
                                            reason: None,
                                            from_lang: inp.lang.clone(),
                                            to_lang: "py".to_string(),
                                        });
                                    } else {
                                        let why = f.why.clone().unwrap_or_else(|| {
                                            "cross-language non-primitive signature".to_string()
                                        });
                                        js_stub_link(
                                            &mut plan,
                                            &inp.rel,
                                            &target.rel,
                                            imported,
                                            &why,
                                            &inp.lang,
                                            "py",
                                        );
                                    }
                                }
                                None => {
                                    let why =
                                        format!("symbol '{}' not found in python module", imported);
                                    js_stub_link(
                                        &mut plan,
                                        &inp.rel,
                                        &target.rel,
                                        imported,
                                        &why,
                                        &inp.lang,
                                        "py",
                                    );
                                }
                            }
                        }
                        continue;
                    }
                }
            }
            if !share {
                js_stub_link(
                    &mut plan,
                    &inp.rel,
                    &imp.spec,
                    &imp.spec,
                    "shared JS runtime is not available for this project",
                    &inp.lang,
                    &inp.lang,
                );
                continue;
            }
            let target_idx = js_find_target(inputs, &inp.rel, &imp.spec, &inp.lang);
            let target = match target_idx {
                Some(t) => t,
                None => {
                    js_stub_link(
                        &mut plan,
                        &inp.rel,
                        &imp.spec,
                        &imp.spec,
                        "module not found in project",
                        &inp.lang,
                        &inp.lang,
                    );
                    continue;
                }
            };
            if let Some(ns) = &imp.ns_local {
                js_stub_link(
                    &mut plan,
                    &inp.rel,
                    &inputs[target].rel,
                    ns,
                    "namespace import (require/import *) is not linked yet",
                    &inp.lang,
                    &inp.lang,
                );
            }
            if let Some(def) = &imp.default_local {
                js_stub_link(
                    &mut plan,
                    &inp.rel,
                    &inputs[target].rel,
                    def,
                    "default export is not linked yet",
                    &inp.lang,
                    &inp.lang,
                );
            }
            let table = match tables.get(&target) {
                Some(t) => t.clone(),
                None => {
                    js_stub_link(
                        &mut plan,
                        &inp.rel,
                        &inputs[target].rel,
                        &imp.spec,
                        "target module did not convert",
                        &inp.lang,
                        &inp.lang,
                    );
                    continue;
                }
            };
            for (imported, local) in &imp.names {
                if js_local_defined(&stripped, local) {
                    js_stub_link(
                        &mut plan,
                        &inp.rel,
                        &inputs[target].rel,
                        local,
                        "shadowed by a local definition",
                        &inp.lang,
                        &inp.lang,
                    );
                    continue;
                }
                match table.get(imported) {
                    Some((id, uses_env)) => {
                        if *uses_env {
                            js_stub_link(
                                &mut plan,
                                &inp.rel,
                                &inputs[target].rel,
                                imported,
                                "function captures top-level variables",
                                &inp.lang,
                                &inp.lang,
                            );
                            continue;
                        }
                        let marker = format!("__QANTARA_LINK_{}__", marker_n);
                        marker_n += 1;
                        stubs.push_str("\nfunction ");
                        stubs.push_str(local);
                        stubs.push_str("(__a0, __a1, __a2, __a3) {\n  return \"");
                        stubs.push_str(&marker);
                        stubs.push_str("\";\n}\n");
                        rewrites.push(JsRewrite {
                            marker,
                            target_full: format!("crate::{}", inputs[target].full),
                            target_id: *id,
                            cross_py: None,
                        });
                        plan.links.push(LinkEntry {
                            from_file: inp.rel.clone(),
                            to_file: inputs[target].rel.clone(),
                            symbol: imported.clone(),
                            status: "linked".to_string(),
                            reason: None,
                            from_lang: inp.lang.clone(),
                            to_lang: inp.lang.clone(),
                        });
                    }
                    None => {
                        let why = format!(
                            "function '{}' is not exported by a top-level declaration",
                            imported
                        );
                        js_stub_link(
                            &mut plan,
                            &inp.rel,
                            &inputs[target].rel,
                            imported,
                            &why,
                            &inp.lang,
                            &inp.lang,
                        );
                    }
                }
            }
        }
        let mut new_src = stripped;
        if !new_src.ends_with('\n') {
            new_src.push('\n');
        }
        new_src.push_str(&stubs);
        plan.new_source = Some(new_src);
        plan.rewrites = rewrites;
        plans.push(plan);
        let _ = i;
    }
    plans
}

fn js_stub_link(
    plan: &mut JsFilePlan,
    from: &str,
    to: &str,
    symbol: &str,
    why: &str,
    from_lang: &str,
    to_lang: &str,
) {
    plan.warnings.push(format!(
        "{}: link {} -> {}: {} not linked ({})",
        from, from, to, symbol, why
    ));
    plan.links.push(LinkEntry {
        from_file: from.to_string(),
        to_file: to.to_string(),
        symbol: symbol.to_string(),
        status: "stub".to_string(),
        reason: Some(why.to_string()),
        from_lang: from_lang.to_string(),
        to_lang: to_lang.to_string(),
    });
}
