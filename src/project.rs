use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use crate::ast::*;
use crate::lexer;
use crate::parser;
use crate::types::SUPPORTED_MODULES;

fn canon_module(name: &str) -> String { name.replace('.', "__") }

fn parse_source(src: &str, path: &Path) -> Result<Vec<Stmt>, String> {
    let (toks, lines) = lexer::tokenize_with_lines(src)
        .map_err(|e| format!("{}: {}", path.display(), e))?;
    let mut p = parser::Parser::with_lines(toks, lines);
    p.parse_module()
        .map_err(|e| format!("{}: {}", path.display(), e))
}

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

struct Loader<'a> {
    base_dir: &'a Path,
    cache: HashMap<String, Vec<Stmt>>,
    loading: Vec<String>,
}

impl<'a> Loader<'a> {
    fn local_file(&self, module: &str) -> Option<std::path::PathBuf> {
        if is_stdlib(module) {
            return None;
        }
        let parts: Vec<&str> = module.split('.').collect();
        if parts.iter().any(|p| p.is_empty()) {
            return None;
        }
        let mut p = self.base_dir.to_path_buf();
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

    fn load_module(&mut self, name: &str) -> Result<Vec<Stmt>, String> {
        let key = canon_module(name);
        if self.cache.contains_key(&key) {
            return Ok(Vec::new());
        }
        if self.loading.iter().any(|x| x == &key) {
            return Err(format!("circular local import involving '{}'", name));
        }
        let file = self
            .local_file(name)
            .ok_or_else(|| format!("cannot find local module '{}'", name))?;
        let src = fs::read_to_string(&file)
            .map_err(|e| format!("cannot read local module '{}': {}", name, e))?;
        let stmts = parse_source(&src, &file)?;
        self.loading.push(key.clone());
        let out = self.transform_module(&key, &stmts, false)?;
        self.loading.pop();
        self.cache.insert(key, out.clone());
        Ok(out)
    }

    fn transform_module(
        &mut self,
        mod_name: &str,
        stmts: &[Stmt],
        is_main: bool,
    ) -> Result<Vec<Stmt>, String> {
        let mut names: HashMap<String, String> = HashMap::new();
        let mut mod_aliases: HashMap<String, String> = HashMap::new();
        let mut local_modules: HashSet<String> = HashSet::new();
        let mut deps: Vec<Stmt> = Vec::new();
        for s in stmts {
            match s {
                Stmt::Import { module, alias } => {
                    if self.local_file(module).is_some() {
                        local_modules.insert(module.clone());
                        let canon = canon_module(module);
                        let key = alias.clone().unwrap_or_else(|| module.clone());
                        mod_aliases.insert(key, canon);
                        let dep = self.load_module(module)?;
                        deps.extend(dep);
                    }
                }
                Stmt::FromImport { module, names: imported } => {
                    let is_pkg_dir = self.local_file(module).is_some();
                    let mut submodule_handled = false;
                    for (n, al) in imported {
                        let child = format!("{}.{}", module, n);
                        if self.local_file(&child).is_some() {
                            submodule_handled = true;
                            local_modules.insert(child.clone());
                            let dep = self.load_module(&child)?;
                            deps.extend(dep);
                            let local = al.clone().unwrap_or_else(|| n.clone());
                            mod_aliases.insert(local, canon_module(&child));
                        }
                    }
                    if submodule_handled {
                        local_modules.insert(module.clone());
                        for (n, al) in imported {
                            let child = format!("{}.{}", module, n);
                            if self.local_file(&child).is_none() && is_pkg_dir {
                                let local = al.clone().unwrap_or_else(|| n.clone());
                                names.insert(local, format!("{}__{}", canon_module(module), n));
                            }
                        }
                        continue;
                    }
                    if is_pkg_dir {
                        local_modules.insert(module.clone());
                        let dep = self.load_module(module)?;
                        deps.extend(dep);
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
        let own = xf.stmts(stmts);
        let mut out = deps;
        out.extend(own);
        Ok(out)
    }
}

/// Parse a main file and merge any local modules it imports into one statement list.
pub fn convert_project(source: &str, path: &Path) -> Result<Vec<Stmt>, String> {
    let stmts = parse_source(source, path)?;
    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let base_dir = if base_dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        base_dir
    };
    let mut loader = Loader {
        base_dir,
        cache: HashMap::new(),
        loading: Vec::new(),
    };
    loader.transform_module("__main__", &stmts, true)
}
