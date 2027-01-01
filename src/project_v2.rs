use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::ast::*;
use crate::cache::Cache;
use crate::symtab::SymTab;
use crate::types::SUPPORTED_MODULES;
use crate::Options;

fn canon_module(name: &str) -> String { name.replace('.', "__") }

fn is_stdlib(module: &str) -> bool {
    SUPPORTED_MODULES.contains(&module)
}

#[derive(Clone)]
struct Xform {
    names: HashMap<String, String>,
    mod_aliases: HashMap<String, String>,
    local_modules: HashSet<String>,
    is_main: bool,
    shadow: Vec<String>,
}

fn collect_locals(body: &[Stmt], params: &[Param]) -> Vec<String> {
    let mut out: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
    fn walk(ss: &[Stmt], out: &mut Vec<String>) {
        for s in ss {
            match s {
                Stmt::Assign { name, .. } => out.push(name.clone()),
                Stmt::TupleAssign { targets, .. } => out.extend(targets.clone()),
                Stmt::AugAssign { target: Expr::Name(n), .. } => out.push(n.clone()),
                Stmt::ForRange { var, body, .. } => {
                    out.push(var.clone());
                    walk(body, out);
                }
                Stmt::ForIn { vars, body, .. } => {
                    out.extend(vars.clone());
                    walk(body, out);
                }
                Stmt::If { body, orelse, .. } => {
                    walk(body, out);
                    walk(orelse, out);
                }
                Stmt::While { body, .. } => walk(body, out),
                Stmt::With { as_name, body, .. } => {
                    out.push(as_name.clone());
                    walk(body, out);
                }
                Stmt::Try { body, handlers, orelse, finally } => {
                    walk(body, out);
                    for h in handlers {
                        if let Some(n) = &h.name {
                            out.push(n.clone());
                        }
                        walk(&h.body, out);
                    }
                    walk(orelse, out);
                    walk(finally, out);
                }
                Stmt::Match { cases, .. } => {
                    for c in cases {
                        for p in &c.patterns {
                            if let Pattern::Capture(n) = p {
                                out.push(n.clone());
                            }
                        }
                        walk(&c.body, out);
                    }
                }
                Stmt::AnnAssign { name, .. } => out.push(name.clone()),
                Stmt::FuncDef { name, .. } => out.push(name.clone()),
                _ => {}
            }
        }
    }
    walk(body, &mut out);
    out
}

fn is_main_guard(cond: &Expr) -> bool {
    match cond {
        Expr::Compare { op: CmpOp::Eq, l, r } => {
            (matches!(&**l, Expr::Name(n) if n == "__name__")
                && matches!(&**r, Expr::Str(s) if s == "__main__"))
                || (matches!(&**r, Expr::Name(n) if n == "__name__")
                    && matches!(&**l, Expr::Str(s) if s == "__main__"))
        }
        _ => false,
    }
}

impl Xform {
    fn name_map(&self, n: &str) -> Option<String> {
        if self.shadow.iter().any(|s| s == n) {
            return None;
        }
        self.names.get(n).cloned()
    }

    fn mod_attr(&self, e: &Expr) -> Option<(String, String)> {
        fn pname(e: &Expr) -> Option<String> {
            match e {
                Expr::Name(n) => Some(n.clone()),
                Expr::Attr { obj, name } => {
                    let mut p = pname(obj)?;
                    p.push('.');
                    p.push_str(name);
                    Some(p)
                }
                _ => None,
            }
        }
        let path = pname(e)?;
        let mut best: Option<(&String, &String)> = None;
        for (k, v) in &self.mod_aliases {
            let matches = path == *k
                || (path.starts_with(k.as_str())
                    && path.as_bytes().get(k.len()).map(|b| *b == b'.').unwrap_or(false));
            if matches {
                if best.map(|(bk, _)| bk.len() < k.len()).unwrap_or(true) {
                    best = Some((k, v));
                }
            }
        }
        let (k, v) = best?;
        let rest = if path == *k { "" } else { &path[k.len() + 1..] };
        Some((v.clone(), rest.to_string()))
    }

    fn expr(&self, e: &Expr) -> Expr {
        match e {
            Expr::Name(n) => {
                if let Some(r) = self.name_map(n) {
                    Expr::Name(r)
                } else {
                    Expr::Name(n.clone())
                }
            }
            Expr::Compare { op, l, r } => {
                if is_main_guard(e) {
                    return Expr::Bool(self.is_main);
                }
                Expr::Compare {
                    op: *op,
                    l: Box::new(self.expr(l)),
                    r: Box::new(self.expr(r)),
                }
            }
            Expr::Bin { op, l, r } => Expr::Bin {
                op: *op,
                l: Box::new(self.expr(l)),
                r: Box::new(self.expr(r)),
            },
            Expr::BoolOp { op, l, r } => Expr::BoolOp {
                op: *op,
                l: Box::new(self.expr(l)),
                r: Box::new(self.expr(r)),
            },
            Expr::Unary { op, e } => Expr::Unary {
                op: *op,
                e: Box::new(self.expr(e)),
            },
            Expr::Call { name, args, kwargs } => Expr::Call {
                name: self.name_map(name).unwrap_or_else(|| name.clone()),
                args: args.iter().map(|a| self.expr(a)).collect(),
                kwargs: kwargs
                    .iter()
                    .map(|(k, v)| (k.clone(), self.expr(v)))
                    .collect(),
            },
            Expr::MethodCall {
                obj,
                name,
                args,
                kwargs,
            } => {
                if let Some((m, p)) = self.mod_attr(obj) {
                    let full = if p.is_empty() {
                        format!("{}__{}", m, name)
                    } else {
                        format!("{}__{}__{}", m, p, name)
                    };
                    return Expr::Call {
                        name: full,
                        args: args.iter().map(|a| self.expr(a)).collect(),
                        kwargs: kwargs
                            .iter()
                            .map(|(k, v)| (k.clone(), self.expr(v)))
                            .collect(),
                    };
                }
                Expr::MethodCall {
                    obj: Box::new(self.expr(obj)),
                    name: name.clone(),
                    args: args.iter().map(|a| self.expr(a)).collect(),
                    kwargs: kwargs
                        .iter()
                        .map(|(k, v)| (k.clone(), self.expr(v)))
                        .collect(),
                }
            }
            Expr::Attr { obj, name } => {
                if let Some((m, p)) = self.mod_attr(obj) {
                    let full = if p.is_empty() {
                        format!("{}__{}", m, name)
                    } else {
                        format!("{}__{}__{}", m, p, name)
                    };
                    return Expr::Name(full);
                }
                Expr::Attr {
                    obj: Box::new(self.expr(obj)),
                    name: name.clone(),
                }
            }
            Expr::List(items) => Expr::List(items.iter().map(|a| self.expr(a)).collect()),
            Expr::Tuple(items) => Expr::Tuple(items.iter().map(|a| self.expr(a)).collect()),
            Expr::Set(items) => Expr::Set(items.iter().map(|a| self.expr(a)).collect()),
            Expr::Dict(pairs) => Expr::Dict(
                pairs
                    .iter()
                    .map(|(k, v)| (self.expr(k), self.expr(v)))
                    .collect(),
            ),
            Expr::ListComp {
                elem,
                var,
                iter,
                cond,
            } => Expr::ListComp {
                elem: Box::new(self.expr(elem)),
                var: var.clone(),
                iter: Box::new(self.expr(iter)),
                cond: cond.as_ref().map(|c| Box::new(self.expr(c))),
            },
            Expr::Lambda { params, body } => Expr::Lambda {
                params: params.clone(),
                body: Box::new(self.expr(body)),
            },
            Expr::FStr(parts) => Expr::FStr(
                parts
                    .iter()
                    .map(|p| match p {
                        FStrPart::Lit(s) => FStrPart::Lit(s.clone()),
                        FStrPart::Expr { expr, spec } => FStrPart::Expr {
                            expr: self.expr(expr),
                            spec: spec.clone(),
                        },
                    })
                    .collect(),
            ),
            Expr::Index { obj, idx } => Expr::Index {
                obj: Box::new(self.expr(obj)),
                idx: Box::new(self.expr(idx)),
            },
            Expr::Slice {
                obj,
                start,
                stop,
                step,
            } => Expr::Slice {
                obj: Box::new(self.expr(obj)),
                start: start.as_ref().map(|x| Box::new(self.expr(x))),
                stop: stop.as_ref().map(|x| Box::new(self.expr(x))),
                step: step.as_ref().map(|x| Box::new(self.expr(x))),
            },
            Expr::Int(_) | Expr::Float(_) | Expr::Str(_) | Expr::Bool(_) | Expr::None => e.clone(),
        }
    }

    fn stmts(&self, ss: &[Stmt]) -> Vec<Stmt> {
        let mut out = Vec::new();
        for s in ss {
            match s {
                Stmt::Import { module, .. } => {
                    if self.local_modules.contains(module) {
                        continue;
                    }
                    out.push(s.clone());
                }
                Stmt::FromImport { module, .. } => {
                    if self.local_modules.contains(module) {
                        continue;
                    }
                    out.push(s.clone());
                }
                Stmt::Assign { name, value } => out.push(Stmt::Assign {
                    name: self.name_map(name).unwrap_or_else(|| name.clone()),
                    value: self.expr(value),
                }),
                Stmt::TupleAssign { targets, value } => out.push(Stmt::TupleAssign {
                    targets: targets
                        .iter()
                        .map(|t| self.name_map(t).unwrap_or_else(|| t.clone()))
                        .collect(),
                    value: self.expr(value),
                }),
                Stmt::AttrAssign { obj, attr, value } => out.push(Stmt::AttrAssign {
                    obj: self.expr(obj),
                    attr: attr.clone(),
                    value: self.expr(value),
                }),
                Stmt::IndexAssign { obj, idx, value } => out.push(Stmt::IndexAssign {
                    obj: self.expr(obj),
                    idx: self.expr(idx),
                    value: self.expr(value),
                }),
                Stmt::AugAssign { target, op, value } => out.push(Stmt::AugAssign {
                    target: self.expr(target),
                    op: *op,
                    value: self.expr(value),
                }),
                Stmt::If { cond, body, orelse } => {
                    if is_main_guard(cond) {
                        if self.is_main {
                            out.extend(self.stmts(body));
                        } else if !orelse.is_empty() {
                            out.extend(self.stmts(orelse));
                        }
                        continue;
                    }
                    out.push(Stmt::If {
                        cond: self.expr(cond),
                        body: self.stmts(body),
                        orelse: self.stmts(orelse),
                    });
                }
                Stmt::While { cond, body } => out.push(Stmt::While {
                    cond: self.expr(cond),
                    body: self.stmts(body),
                }),
                Stmt::ForRange {
                    var,
                    start,
                    end,
                    step,
                    body,
                } => {
                    let mut child = self.clone();
                    child.shadow.push(var.clone());
                    out.push(Stmt::ForRange {
                        var: var.clone(),
                        start: self.expr(start),
                        end: self.expr(end),
                        step: step.as_ref().map(|x| self.expr(x)),
                        body: child.stmts(body),
                    });
                }
                Stmt::ForIn { vars, iter, body } => {
                    let mut child = self.clone();
                    for v in vars {
                        child.shadow.push(v.clone());
                    }
                    out.push(Stmt::ForIn {
                        vars: vars.clone(),
                        iter: self.expr(iter),
                        body: child.stmts(body),
                    });
                }
                Stmt::FuncDef {
                    name,
                    params,
                    body,
                    is_static,
                    is_property,
                    is_lru_cache,
                } => {
                    let mut child = self.clone();
                    for l in collect_locals(body, params) {
                        child.shadow.push(l);
                    }
                    out.push(Stmt::FuncDef {
                        name: self.name_map(name).unwrap_or_else(|| name.clone()),
                        params: params.clone(),
                        body: child.stmts(body),
                        is_static: *is_static,
                        is_property: *is_property,
                        is_lru_cache: *is_lru_cache,
                    });
                }
                Stmt::ClassDef { name, base, body, is_dataclass } => {
                    let mut child = self.clone();
                    child.shadow.push("self".to_string());
                    let mut nb = Vec::new();
                    for item in body {
                        match item {
                            Stmt::FuncDef {
                                name: mname,
                                params,
                                body: mbody,
                                is_static,
                                is_property,
                                is_lru_cache,
                            } => {
                                let mut mc = child.clone();
                                for l in collect_locals(mbody, params) {
                                    mc.shadow.push(l);
                                }
                                nb.push(Stmt::FuncDef {
                                    name: mname.clone(),
                                    params: params.clone(),
                                    body: mc.stmts(mbody),
                                    is_static: *is_static,
                                    is_property: *is_property,
                                    is_lru_cache: *is_lru_cache,
                                });
                            }
                            Stmt::Assign { name: cn, value } => {
                                nb.push(Stmt::Assign {
                                    name: cn.clone(),
                                    value: child.expr(value),
                                });
                            }
                            Stmt::AnnAssign { name: an, annot, default } => {
                                nb.push(Stmt::AnnAssign {
                                    name: an.clone(),
                                    annot: annot.clone(),
                                    default: default.as_ref().map(|d| child.expr(d)),
                                });
                            }
                            other => nb.push(other.clone()),
                        }
                    }
                    out.push(Stmt::ClassDef {
                        name: self.name_map(name).unwrap_or_else(|| name.clone()),
                        base: base
                            .as_ref()
                            .map(|b| self.name_map(b).unwrap_or_else(|| b.clone())),
                        body: nb,
                        is_dataclass: *is_dataclass,
                    });
                }
                Stmt::Return(e) => out.push(Stmt::Return(e.as_ref().map(|x| self.expr(x)))),
                Stmt::ExprStmt(e) => out.push(Stmt::ExprStmt(self.expr(e))),
                Stmt::Try { body, handlers, orelse, finally } => out.push(Stmt::Try {
                    body: self.stmts(body),
                    handlers: handlers
                        .iter()
                        .map(|h| {
                            let mut child = self.clone();
                            if let Some(n) = &h.name {
                                child.shadow.push(n.clone());
                            }
                            ExceptHandler {
                                kinds: h.kinds.clone(),
                                name: h.name.clone(),
                                body: child.stmts(&h.body),
                            }
                        })
                        .collect(),
                    orelse: self.stmts(orelse),
                    finally: self.stmts(finally),
                }),
                Stmt::Match { subject, cases } => {
                    let mut out_cases = Vec::new();
                    for c in cases {
                        let mut child = self.clone();
                        for p in &c.patterns {
                            if let Pattern::Capture(n) = p {
                                child.shadow.push(n.clone());
                            }
                        }
                        out_cases.push(MatchCase {
                            patterns: c.patterns.clone(),
                            guard: c.guard.as_ref().map(|g| child.expr(g)),
                            body: child.stmts(&c.body),
                        });
                    }
                    out.push(Stmt::Match {
                        subject: self.expr(subject),
                        cases: out_cases,
                    });
                }
                Stmt::With {
                    path,
                    mode,
                    as_name,
                    body,
                } => {
                    let mut child = self.clone();
                    child.shadow.push(as_name.clone());
                    out.push(Stmt::With {
                        path: self.expr(path),
                        mode: mode.as_ref().map(|m| self.expr(m)),
                        as_name: as_name.clone(),
                        body: child.stmts(body),
                    });
                }
                Stmt::Raise { kind, msg } => out.push(Stmt::Raise {
                    kind: kind.clone(),
                    msg: msg.as_ref().map(|m| self.expr(m)),
                }),
                Stmt::Yield(e) => out.push(Stmt::Yield(self.expr(e))),
                Stmt::AnnAssign { name, annot, default } => out.push(Stmt::AnnAssign {
                    name: name.clone(),
                    annot: annot.clone(),
                    default: default.as_ref().map(|d| self.expr(d)),
                }),
                Stmt::Break | Stmt::Continue | Stmt::Pass | Stmt::Assert(_) => match s {
                    Stmt::Assert(e) => out.push(Stmt::Assert(self.expr(e))),
                    _ => out.push(s.clone()),
                },
            }
        }
        out
    }
}


struct Unit {
    path: String,
    canonical: String,
    file: PathBuf,
    src: String,
    stmts: Vec<Stmt>,
}

fn package_base_dir(file: &Path) -> PathBuf {
    let mut dir = file
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    if dir.as_os_str().is_empty() {
        dir = PathBuf::from(".");
    }
    let start = dir.clone();
    let mut top = start.clone();
    loop {
        if dir.join("__init__.py").is_file() {
            top = dir
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| PathBuf::from("."));
            if top.as_os_str().is_empty() {
                top = PathBuf::from(".");
            }
            dir = top.clone();
        } else {
            break;
        }
    }
    if top == start {
        start
    } else {
        top
    }
}

fn resolve_relative_module(module: &str, file: &Path, base_dir: &Path) -> Result<String, String> {
    let dots = module.chars().take_while(|c| *c == '.').count();
    if dots == 0 {
        return Ok(module.to_string());
    }
    let rest = &module[dots..];
    let parent = file.parent().unwrap_or_else(|| Path::new("."));
    let rel = parent.strip_prefix(base_dir).unwrap_or(Path::new(""));
    let parts: Vec<String> = rel
        .components()
        .filter_map(|c| c.as_os_str().to_str().map(|s| s.to_string()))
        .filter(|s| s != ".")
        .collect();
    let up = dots - 1;
    if up > parts.len() {
        return Err(format!(
            "relative import '{}' goes beyond the top-level package",
            module
        ));
    }
    let kept = &parts[..parts.len() - up];
    let mut out = kept.join(".");
    if !rest.is_empty() {
        if !out.is_empty() {
            out.push('.');
        }
        out.push_str(rest);
    }
    if out.is_empty() {
        return Ok(module.to_string());
    }
    Ok(out)
}

fn normalize_relative_stmts(stmts: &mut Vec<Stmt>, file: &Path, base_dir: &Path) {
    for s in stmts.iter_mut() {
        match s {
            Stmt::FromImport { module, .. } if module.starts_with('.') => {
                if let Ok(m) = resolve_relative_module(module, file, base_dir) {
                    *module = m;
                }
            }
            Stmt::If { body, orelse, .. } => {
                normalize_relative_stmts(body, file, base_dir);
                normalize_relative_stmts(orelse, file, base_dir);
            }
            Stmt::While { body, .. }
            | Stmt::ForRange { body, .. }
            | Stmt::ForIn { body, .. }
            | Stmt::With { body, .. } => normalize_relative_stmts(body, file, base_dir),
            Stmt::FuncDef { body, .. } => normalize_relative_stmts(body, file, base_dir),
            Stmt::ClassDef { body, .. } => normalize_relative_stmts(body, file, base_dir),
            Stmt::Try { body, handlers, orelse, finally } => {
                normalize_relative_stmts(body, file, base_dir);
                for h in handlers {
                    normalize_relative_stmts(&mut h.body, file, base_dir);
                }
                normalize_relative_stmts(orelse, file, base_dir);
                normalize_relative_stmts(finally, file, base_dir);
            }
            Stmt::Match { cases, .. } => {
                for c in cases {
                    normalize_relative_stmts(&mut c.body, file, base_dir);
                }
            }
            _ => {}
        }
    }
}

fn strip_local_imports(stmts: &mut Vec<Stmt>, base_dir: &Path) {
    stmts.retain(|s| match s {
        Stmt::Import { module, .. } => {
            !(module.starts_with('.') || local_file(base_dir, module).is_some())
        }
        Stmt::FromImport { module, .. } => {
            !(module.starts_with('.') || local_file(base_dir, module).is_some())
        }
        _ => true,
    });
}

fn local_file(base_dir: &Path, module: &str) -> Option<PathBuf> {
    if is_stdlib(module) {
        return None;
    }
    let parts: Vec<&str> = module.split('.').collect();
    if parts.iter().any(|p| p.is_empty()) {
        return None;
    }
    let mut p = base_dir.to_path_buf();
    for part in &parts {
        p.push(part);
    }
    let py = p.with_extension("py");
    if py.is_file() {
        return Some(py);
    }
    let init = p.join("__init__.py");
    if init.is_file() {
        return Some(init);
    }
    None
}

fn parse_source_multi(
    src: &str,
    path: &Path,
    max_errors: usize,
    lenient: bool,
) -> Result<Vec<Stmt>, Vec<String>> {
    let rewritten = match crate::click_support::rewrite_source(src, lenient) {
        Ok(s) => s,
        Err(e) => return Err(vec![format!("{}: {}", path.display(), e)]),
    };
    let rewritten = match crate::flask_support::rewrite_source(&rewritten, lenient) {
        Ok(s) => s,
        Err(e) => return Err(vec![format!("{}: {}", path.display(), e)]),
    };
    match crate::multierror::parse_module_multi_opts_lenient(&rewritten, max_errors, lenient) {
        Ok(mut stmts) => {
            crate::parser::flatten_import_ifs(&mut stmts);
            Ok(stmts)
        }
        Err(errs) => Err(errs
            .into_iter()
            .map(|e| format!("{}: {}", path.display(), e))
            .collect()),
    }
}

fn local_import_edges(stmts: &[Stmt], has_module: &mut dyn FnMut(&str) -> bool) -> Vec<String> {
    let mut out = Vec::new();
    for s in stmts {
        match s {
            Stmt::Import { module, .. } => {
                if has_module(module) {
                    out.push(module.clone());
                }
            }
            Stmt::FromImport { module, names } => {
                let is_pkg_dir = has_module(module);
                let mut submodule_handled = false;
                for (n, _) in names {
                    let child = format!("{}.{}", module, n);
                    if has_module(&child) {
                        submodule_handled = true;
                        out.push(child);
                    }
                }
                if submodule_handled {
                    continue;
                }
                if is_pkg_dir {
                    out.push(module.clone());
                }
            }
            _ => {}
        }
    }
    out
}

fn parallel_map<T, R, F>(items: &[T], jobs: usize, f: F) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(usize, &T) -> R + Sync,
{
    if jobs <= 1 || items.len() <= 1 {
        return items.iter().enumerate().map(|(i, x)| f(i, x)).collect();
    }
    let n_threads = jobs.min(items.len());
    let chunk = (items.len() + n_threads - 1) / n_threads;
    let results: Vec<Vec<R>> = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        let mut t = 0usize;
        while t < n_threads {
            let start = t * chunk;
            if start >= items.len() {
                break;
            }
            let end = (start + chunk).min(items.len());
            let f_ref = &f;
            handles.push(scope.spawn(move || {
                let mut out = Vec::with_capacity(end - start);
                let mut i = start;
                while i < end {
                    out.push(f_ref(i, &items[i]));
                    i += 1;
                }
                out
            }));
            t += 1;
        }
        let mut collected: Vec<Vec<R>> = Vec::new();
        for h in handles {
            collected.push(h.join().expect("qantara worker thread panicked"));
        }
        collected
    });
    let mut out = Vec::with_capacity(items.len());
    for part in results {
        out.extend(part);
    }
    out
}

fn transform_unit(unit: &Unit, is_main: bool, symtab: &SymTab) -> Result<Vec<Stmt>, String> {
    let mod_name = &unit.canonical;
    let stmts = &unit.stmts;
    let mut names: HashMap<String, String> = HashMap::new();
    let mut mod_aliases: HashMap<String, String> = HashMap::new();
    let mut local_modules: HashSet<String> = HashSet::new();
    for s in stmts {
        match s {
            Stmt::Import { module, alias } => {
                if symtab.has_module(module) {
                    local_modules.insert(module.clone());
                    let canon = canon_module(module);
                    let key = alias.clone().unwrap_or_else(|| module.clone());
                    mod_aliases.insert(key, canon);
                }
            }
            Stmt::FromImport { module, names: imported } => {
                let is_pkg_dir = symtab.has_module(module);
                let mut submodule_handled = false;
                for (n, al) in imported {
                    let child = format!("{}.{}", module, n);
                    if symtab.has_module(&child) {
                        submodule_handled = true;
                        local_modules.insert(child.clone());
                        let local = al.clone().unwrap_or_else(|| n.clone());
                        mod_aliases.insert(local, canon_module(&child));
                    }
                }
                if submodule_handled {
                    local_modules.insert(module.clone());
                    for (n, al) in imported {
                        let child = format!("{}.{}", module, n);
                        if !symtab.has_module(&child) && is_pkg_dir {
                            let local = al.clone().unwrap_or_else(|| n.clone());
                            names.insert(local, format!("{}__{}", canon_module(module), n));
                        }
                    }
                    continue;
                }
                if is_pkg_dir {
                    local_modules.insert(module.clone());
                    for (n, al) in imported {
                        let local = al.clone().unwrap_or_else(|| n.clone());
                        names.insert(local, format!("{}__{}", canon_module(module), n));
                    }
                }
            }
            _ => {}
        }
    }
    if is_main {
        for s in stmts {
            if let Stmt::FuncDef { name, .. } = s {
                if name == "main" {
                    names.insert("main".to_string(), "main__py".to_string());
                }
            }
        }
    }
    if !is_main {
        for s in stmts {
            match s {
                Stmt::FuncDef { name, .. } => {
                    names.insert(name.clone(), format!("{}__{}", mod_name, name));
                }
                Stmt::ClassDef { name, .. } => {
                    names.insert(name.clone(), format!("{}__{}", mod_name, name));
                }
                Stmt::Assign { name, .. } => {
                    names.insert(name.clone(), format!("{}__{}", mod_name, name));
                }
                _ => {}
            }
        }
    }
    let xf = Xform {
        names,
        mod_aliases,
        local_modules,
        is_main,
        shadow: Vec::new(),
    };
    Ok(xf.stmts(stmts))
}

fn visit_order(
    name: &str,
    edges: &HashMap<String, Vec<String>>,
    visited: &mut HashSet<String>,
    order: &mut Vec<String>,
) {
    if !visited.insert(name.to_string()) {
        return;
    }
    if let Some(deps) = edges.get(name) {
        for d in deps {
            visit_order(d, edges, visited, order);
        }
    }
    order.push(name.to_string());
}

/// Parse a main file together with local modules it imports, resolve them
/// through a project-wide symbol table, transform modules (optionally in
/// parallel and with an opt-in cache), and merge them in deterministic order.
pub fn convert_project_opts(
    source: &str,
    path: &Path,
    opts: &Options,
) -> Result<Vec<Stmt>, Vec<String>> {
    let mut main_stmts = parse_source_multi(source, path, opts.max_errors, opts.lenient)?;
    let base_dir_buf = package_base_dir(path);
    let base_dir = base_dir_buf.as_path();
    normalize_relative_stmts(&mut main_stmts, path, base_dir);
    if opts.standalone {
        strip_local_imports(&mut main_stmts, base_dir);
        let unit = Unit {
            path: "__main__".to_string(),
            canonical: "__main__".to_string(),
            file: path.to_path_buf(),
            src: source.to_string(),
            stmts: main_stmts,
        };
        let empty = SymTab::new();
        return transform_unit(&unit, true, &empty).map_err(|e| vec![e]);
    }
    let jobs = opts.jobs.max(1);
    let mut symtab = SymTab::new();
    let mut units: Vec<Unit> = vec![Unit {
        path: "__main__".to_string(),
        canonical: "__main__".to_string(),
        file: path.to_path_buf(),
        src: source.to_string(),
        stmts: main_stmts,
    }];
    let mut queued: HashSet<String> = HashSet::new();
    queued.insert("__main__".to_string());
    let mut to_scan: Vec<usize> = vec![0];

    while !to_scan.is_empty() {
        let mut needed: Vec<String> = Vec::new();
        let mut needed_seen: HashSet<String> = HashSet::new();
        for &ui in &to_scan {
            let stmts = units[ui].stmts.clone();
            let mut has = |m: &str| -> bool {
                if local_file(base_dir, m).is_some() {
                    symtab.mark_local(m);
                    true
                } else {
                    false
                }
            };
            for dep in local_import_edges(&stmts, &mut has) {
                if !queued.contains(&dep) && needed_seen.insert(dep.clone()) {
                    needed.push(dep);
                }
            }
        }
        needed.sort();
        if needed.is_empty() {
            break;
        }
        for m in &needed {
            queued.insert(m.clone());
        }
        let mut files: Vec<(String, PathBuf, String)> = Vec::new();
        for m in &needed {
            let file = match local_file(base_dir, m) {
                Some(f) => f,
                None => continue,
            };
            let src = match fs::read_to_string(&file) {
                Ok(s) => s,
                Err(e) => {
                    return Err(vec![format!("cannot read local module '{}': {}", m, e)]);
                }
            };
            symtab.mark_local(m);
            files.push((m.clone(), file, src));
        }
        let max_errors = opts.max_errors;
        let parsed = parallel_map(&files, jobs, |_i, f| {
            parse_source_multi(&f.2, &f.1, max_errors, opts.lenient)
        });
        let mut errs: Vec<String> = Vec::new();
        for r in &parsed {
            if let Err(es) = r {
                errs.extend(es.iter().cloned());
            }
        }
        if !errs.is_empty() {
            return Err(errs);
        }
        to_scan = Vec::new();
        for ((name, file, src), r) in files.into_iter().zip(parsed.into_iter()) {
            let stmts = match r {
                Ok(s) => s,
                Err(_) => Vec::new(),
            };
            let idx = units.len();
            let mut stmts = stmts;
            normalize_relative_stmts(&mut stmts, &file, base_dir);
            units.push(Unit {
                path: name.clone(),
                canonical: canon_module(&name),
                file,
                src,
                stmts,
            });
            to_scan.push(idx);
        }
    }

    // Resolve Flask `config.from_object("mod.Class")`. The target module is not
    // a Python import, so discover it from the call itself and rewrite the call
    // to `config.update({...})` using the class attributes as written.
    {
        loop {
            let mut wanted: Vec<(String, PathBuf)> = Vec::new();
            for u in &units {
                if !u.src.contains(".config.from_object(") {
                    continue;
                }
                let mut rest = u.src.as_str();
                while let Some(pos) = rest.find(".config.from_object(") {
                    let after = &rest[pos + ".config.from_object(".len()..];
                    if let Some(end) = after.find(')') {
                        let arg = after[..end].trim();
                        let lit = arg.trim_matches(|c| c == '"' || c == '\'');
                        if let Some((m, _)) = lit.rsplit_once('.') {
                            if !queued.contains(m) && !wanted.iter().any(|(x, _)| x == m) {
                                if let Some(f) = local_file(base_dir, m) {
                                    wanted.push((m.to_string(), f));
                                }
                            }
                        }
                        rest = &after[end..];
                    } else {
                        break;
                    }
                }
            }
            if wanted.is_empty() {
                break;
            }
            for (m, file) in wanted {
                queued.insert(m.clone());
                let src = match fs::read_to_string(&file) {
                    Ok(s) => s,
                    Err(_) => continue,
                };
                symtab.mark_local(&m);
                let stmts = parse_source_multi(&src, &file, opts.max_errors, opts.lenient)?;
                let mut stmts = stmts;
                normalize_relative_stmts(&mut stmts, &file, base_dir);
                units.push(Unit {
                    path: m.clone(),
                    canonical: canon_module(&m),
                    file,
                    src,
                    stmts,
                });
            }
        }
        let mut mods: HashMap<String, String> = HashMap::new();
        for u in &units {
            if u.path != "__main__" {
                mods.insert(u.path.clone(), u.src.clone());
            }
            if let Some(stem) = u.file.file_stem().and_then(|s| s.to_str()) {
                mods.entry(stem.to_string()).or_insert_with(|| u.src.clone());
            }
        }
        for u in units.iter_mut() {
            if !u.src.contains(".config.from_object(") {
                continue;
            }
            let cur = if u.path == "__main__" { String::new() } else { u.path.clone() };
            let new_src = crate::flask_support::rewrite_from_object(&u.src, &mods, &cur);
            if new_src != u.src {
                u.src = new_src;
                let mut stmts = parse_source_multi(&u.src, &u.file, opts.max_errors, opts.lenient)?;
                normalize_relative_stmts(&mut stmts, &u.file, base_dir);
                u.stmts = stmts;
            }
        }
    }

    for u in &units {
        symtab.add_module(&u.path, u.file.clone(), &u.src, &u.stmts);
    }
    symtab.resolve_imports();
    if let Err(e) = symtab.check_cycles() {
        return Err(vec![e]);
    }
    if !symtab.diagnostics.is_empty() {
        return Err(symtab.diagnostics.clone());
    }

    let cache = match &opts.cache_dir {
        Some(dir) => Some(Cache::open(dir).map_err(|e| vec![e])?),
        None => None,
    };

    let results: Vec<(Result<Vec<Stmt>, String>, bool)> = parallel_map(&units, jobs, |_i, u| {
        let is_main = u.path == "__main__";
        let key = cache
            .as_ref()
            .map(|c| Cache::key(&u.canonical, is_main, &u.src));
        if let (Some(c), Some(k)) = (cache.as_ref(), key.as_ref()) {
            if let Some(stmts) = c.load(k) {
                return (Ok(stmts), true);
            }
        }
        let res = transform_unit(u, is_main, &symtab);
        if let Some(c) = cache.as_ref() {
            if let Some(k) = key.as_ref() {
                if let Ok(stmts) = &res {
                    c.store(k, stmts);
                }
            }
        }
        (res, false)
    });

    let mut hits = 0usize;
    let mut misses = 0usize;
    let mut transformed: HashMap<String, Vec<Stmt>> = HashMap::new();
    for (i, (res, hit)) in results.into_iter().enumerate() {
        if hit {
            hits += 1;
        } else {
            misses += 1;
        }
        match res {
            Ok(stmts) => {
                transformed.insert(units[i].path.clone(), stmts);
            }
            Err(e) => return Err(vec![e]),
        }
    }
    if opts.cache_stats && cache.is_some() {
        eprintln!("qantara: cache hits={} misses={}", hits, misses);
    }

    let mut edges: HashMap<String, Vec<String>> = HashMap::new();
    for (name, m) in &symtab.modules {
        edges.insert(name.clone(), m.edges.clone());
    }
    let mut visited: HashSet<String> = HashSet::new();
    visited.insert("__main__".to_string());
    let mut order: Vec<String> = Vec::new();
    if let Some(main_deps) = edges.get("__main__") {
        for d in main_deps {
            visit_order(d, &edges, &mut visited, &mut order);
        }
    }
    order.push("__main__".to_string());

    let mut out: Vec<Stmt> = Vec::new();
    for name in &order {
        if let Some(stmts) = transformed.remove(name) {
            out.extend(stmts);
        }
    }
    Ok(out)
}

/// Parse a main file and merge any local modules it imports into one statement list.
pub fn convert_project(source: &str, path: &Path) -> Result<Vec<Stmt>, String> {
    let opts = Options::default();
    convert_project_opts(source, path, &opts).map_err(|es| es.join("\n"))
}
