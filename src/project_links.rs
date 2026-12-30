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

fn resolve_py_module(rel: &str, module: &str, mods: &HashMap<String, PyModule>) -> Option<String> {
    let module = module.trim();
    if module.is_empty() {
        return None;
    }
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
        if mods.contains_key(&name) {
            return Some(name);
        }
        None
    } else {
        if mods.contains_key(module) {
            return Some(module.to_string());
        }
        let mut base = py_file_dir(rel);
        if !base.is_empty() {
            for p in module.split('.') {
                base.push(p.to_string());
            }
            let name = base.join(".");
            if mods.contains_key(&name) {
                return Some(name);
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

fn stub_body_for_ret(ret: &str) -> Option<&'static str> {
    match ret {
        "i64" => Some("return 0"),
        "f64" => Some("return 0.0"),
        "bool" => Some("return False"),
        "String" | "&str" | "&'static str" => Some("return \"\""),
        "()" => Some("pass"),
        _ => None,
    }
}

#[derive(Clone, Debug)]
struct PyFn {
    py_name: String,
    rust_name: String,
    params: Vec<String>,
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
                        let simple = params.iter().all(|p| {
                            p.default.is_none() && !p.vararg && !p.varkw && !p.kwonly
                        });
                        let pnames: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
                        let mut linkable = false;
                        let mut why: Option<String> = None;
                        let mut ret = "()".to_string();
                        match sigs.get(&rust_name) {
                            Some((r, is_stub)) => {
                                ret = r.clone();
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
                                ret,
                                linkable,
                                why,
                            },
                        );
                        m.fn_order.push(name.clone());
                    }
                    Stmt::ClassDef { name, .. } => {
                        m.classes.insert(name.clone());
                    }
                    Stmt::Assign { name, .. } | Stmt::AnnAssign { name, .. } => {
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

fn push_direct_stub(buf: &mut String, local: &str, f: &PyFn, body: &str) {
    buf.push_str("\n\ndef ");
    buf.push_str(local);
    buf.push('(');
    buf.push_str(&f.params.join(", "));
    buf.push_str("):\n    ");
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
    buf.push_str(&f.params.join(", "));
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
    });
}

pub fn plan_python(inputs: &[PyFileInput]) -> Vec<PyFilePlan> {
    let mods = build_modules(inputs);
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
        let mut direct_done: HashSet<String> = HashSet::new();
        let mut attr_done: HashSet<String> = HashSet::new();
        for s in &ast {
            match s {
                Stmt::FromImport { module, names } => {
                    if !module.starts_with('.') && is_std_module(module) {
                        continue;
                    }
                    match resolve_py_module(&inp.rel, module, &mods) {
                        None => {
                            if module.starts_with('.') {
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
                        }
                        Some(tname) => {
                            let target = match mods.get(&tname) {
                                Some(t) => t,
                                None => continue,
                            };
                            if !plan.deps.contains(&target.full) {
                                plan.deps.push(target.full.clone());
                            }
                            for (n, al) in names {
                                let local = al.clone().unwrap_or_else(|| n.clone());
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
                                    stub_link(
                                        &mut plan,
                                        &inp.rel,
                                        &target.rel,
                                        n,
                                        "class linking is not supported yet",
                                    );
                                } else if target.consts.contains(n) {
                                    stub_link(
                                        &mut plan,
                                        &inp.rel,
                                        &target.rel,
                                        n,
                                        "constant linking is not supported yet",
                                    );
                                } else {
                                    let why =
                                        format!("symbol '{}' not found in module", n);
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
                    match resolve_py_module(&inp.rel, module, &mods) {
                        None => {
                            if module.starts_with('.') || !module.contains('.') {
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
                                        push_class_start(&mut stubs_src, &binding);
                                        any = true;
                                    }
                                    push_static_method(&mut stubs_src, &f.py_name, f, body);
                                    let token = format!(
                                        "{}::{}",
                                        rust_ident_for(&binding),
                                        f.rust_name
                                    );
                                    plan.call_rewrites.push((
                                        token,
                                        format!(
                                            "crate::{}::{}",
                                            target.full, f.rust_name
                                        ),
                                    ));
                                    plan.links.push(LinkEntry {
                                        from_file: inp.rel.clone(),
                                        to_file: target.rel.clone(),
                                        symbol: format!("{}.{}", binding, f.py_name),
                                        status: "linked".to_string(),
                                        reason: None,
                                    });
                                }
                            }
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
        if !stubs_src.is_empty() {
            let mut src = inp.source.clone();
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
pub fn apply_python_plan(rust: &str, plan: &PyFilePlan) -> String {
    let mut s = rust.to_string();
    for f in &plan.delete_fns {
        s = delete_top_fn(&s, f);
    }
    for (tok, repl) in &plan.call_rewrites {
        s = replace_call_token(&s, tok, repl);
    }
    make_top_fns_pub(&s)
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

pub fn plan_go(inputs: &[GoFileInput]) -> Vec<GoFilePlan> {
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
            });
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
pub struct JsRewrite {
    pub marker: String,
    pub target_full: String,
    pub target_id: usize,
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
        let forwarder = format!(
            "pub fn __f_{}(__env: &[(String, EnvEntry)], __args: &[JsVal]) -> JsVal {{\n    {}::__f_{}(__env, __args)\n}}\n",
            sid, rw.target_full, rw.target_id
        );
        cur = js_replace_stub_block(&cur, &quoted, &forwarder)?;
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

pub fn plan_js(inputs: &[JsFileInput]) -> Vec<JsFilePlan> {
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
        let share = *lang_ok.get(&inp.lang).unwrap_or(&false);
        if !share {
            let why = "shared JS runtime is not available for this project".to_string();
            let _ = i;
            js_stub_link(&mut plan, &inp.rel, &inp.rel, "*", &why);
            plans.push(plan);
            continue;
        }
        let mut stubs = String::new();
        let mut rewrites: Vec<JsRewrite> = Vec::new();
        let mut marker_n = 0usize;
        for imp in &imports {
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
                );
            }
            if let Some(def) = &imp.default_local {
                js_stub_link(
                    &mut plan,
                    &inp.rel,
                    &inputs[target].rel,
                    def,
                    "default export is not linked yet",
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
                        });
                        plan.links.push(LinkEntry {
                            from_file: inp.rel.clone(),
                            to_file: inputs[target].rel.clone(),
                            symbol: imported.clone(),
                            status: "linked".to_string(),
                            reason: None,
                        });
                    }
                    None => {
                        let why = format!(
                            "function '{}' is not exported by a top-level declaration",
                            imported
                        );
                        js_stub_link(&mut plan, &inp.rel, &inputs[target].rel, imported, &why);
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
    }
    plans
}

fn plan0(p: &mut JsFilePlan) -> JsFilePlan {
    let mut x = JsFilePlan::default();
    x.rel = p.rel.clone();
    x
}

fn js_stub_link(plan: &mut JsFilePlan, from: &str, to: &str, symbol: &str, why: &str) {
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
    });
}
