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
