//! Pre-pass that lifts nested `def` statements inside functions and methods to
//! top-level definitions before type collection. Local functions in this
//! subset are plain functions without closures: their names must be unique and
//! they cannot read outer locals. Lifting keeps the existing top-level function
//! codegen unchanged and puts local functions on the typed IR path.

use crate::ast::Stmt;

fn reserved(name: &str) -> bool {
    matches!(
        name,
        "print" | "len" | "str" | "int" | "float" | "bool" | "abs" | "sum" | "min" | "max"
            | "sorted" | "map" | "filter" | "enumerate" | "zip" | "any" | "all" | "round"
            | "isinstance" | "chr" | "ord" | "repr" | "range" | "list" | "set" | "dict"
            | "open" | "input" | "type" | "pow" | "divmod" | "reversed" | "slice" | "bin"
            | "oct" | "hex"
    )
}

fn reject_any_def(body: &[Stmt], owner: &str) -> Result<(), String> {
    for s in body {
        match s {
            Stmt::FuncDef { name, .. } => {
                return Err(format!(
                    "local function '{}' inside control flow in '{}' is not supported (define it directly in the function body)",
                    name, owner
                ));
            }
            Stmt::If { body, orelse, .. } => {
                reject_any_def(body, owner)?;
                reject_any_def(orelse, owner)?;
            }
            Stmt::While { body, .. } => reject_any_def(body, owner)?,
            Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => reject_any_def(body, owner)?,
            Stmt::Try { body, handlers, orelse, finally } => {
                reject_any_def(body, owner)?;
                for h in handlers {
                    reject_any_def(&h.body, owner)?;
                }
                reject_any_def(orelse, owner)?;
                reject_any_def(finally, owner)?;
            }
            Stmt::Match { cases, .. } => {
                for c in cases {
                    reject_any_def(&c.body, owner)?;
                }
            }
            Stmt::With { body, .. } => reject_any_def(body, owner)?,
            _ => {}
        }
    }
    Ok(())
}

fn check_no_def_in_control(body: &[Stmt], fname: &str) -> Result<(), String> {
    for s in body {
        match s {
            Stmt::If { body: b, orelse, .. } => {
                reject_any_def(b, fname)?;
                reject_any_def(orelse, fname)?;
            }
            Stmt::While { body: b, .. } => reject_any_def(b, fname)?,
            Stmt::ForRange { body: b, .. } | Stmt::ForIn { body: b, .. } => {
                reject_any_def(b, fname)?
            }
            Stmt::Try { body: b, handlers, orelse, finally } => {
                reject_any_def(b, fname)?;
                for h in handlers {
                    reject_any_def(&h.body, fname)?;
                }
                reject_any_def(orelse, fname)?;
                reject_any_def(finally, fname)?;
            }
            Stmt::Match { cases, .. } => {
                for c in cases {
                    reject_any_def(&c.body, fname)?;
                }
            }
            Stmt::With { body: b, .. } => reject_any_def(b, fname)?,
            _ => {}
        }
    }
    Ok(())
}

fn strip_nested_defs(stmts: &mut Vec<Stmt>) {
    stmts.retain(|s| {
        if let Stmt::FuncDef { name, .. } = s {
            eprintln!(
                "warning[E010]: local function '{}' inside control flow skipped in lenient mode",
                name
            );
            false
        } else {
            true
        }
    });
    for s in stmts.iter_mut() {
        match s {
            Stmt::If { body, orelse, .. } => {
                strip_nested_defs(body);
                strip_nested_defs(orelse);
            }
            Stmt::While { body, .. } => strip_nested_defs(body),
            Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => strip_nested_defs(body),
            Stmt::Try {
                body,
                handlers,
                orelse,
                finally,
            } => {
                strip_nested_defs(body);
                for h in handlers.iter_mut() {
                    strip_nested_defs(&mut h.body);
                }
                strip_nested_defs(orelse);
                strip_nested_defs(finally);
            }
            Stmt::Match { cases, .. } => {
                for c in cases.iter_mut() {
                    strip_nested_defs(&mut c.body);
                }
            }
            Stmt::With { body, .. } => strip_nested_defs(body),
            _ => {}
        }
    }
}

fn strip_defs_inside_control(stmts: &mut Vec<Stmt>) {
    for s in stmts.iter_mut() {
        match s {
            Stmt::If { body, orelse, .. } => {
                strip_nested_defs(body);
                strip_nested_defs(orelse);
            }
            Stmt::While { body, .. } => strip_nested_defs(body),
            Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => strip_nested_defs(body),
            Stmt::Try {
                body,
                handlers,
                orelse,
                finally,
            } => {
                strip_nested_defs(body);
                for h in handlers.iter_mut() {
                    strip_nested_defs(&mut h.body);
                }
                strip_nested_defs(orelse);
                strip_nested_defs(finally);
            }
            Stmt::Match { cases, .. } => {
                for c in cases.iter_mut() {
                    strip_nested_defs(&mut c.body);
                }
            }
            Stmt::With { body, .. } => strip_nested_defs(body),
            _ => {}
        }
    }
}

fn lift_body(body_in: &[Stmt], owner: &str, names: &mut Vec<String>, lenient: bool) -> Result<(Vec<Stmt>, Vec<Stmt>), String> {
    let stripped: Vec<Stmt>;
    let body: &[Stmt] = if lenient {
        let mut v = body_in.to_vec();
        strip_defs_inside_control(&mut v);
        stripped = v;
        &stripped
    } else {
        body_in
    };
    check_no_def_in_control(body, owner)?;
    let mut kept: Vec<Stmt> = Vec::new();
    let mut lifted: Vec<Stmt> = Vec::new();
    for s in body {
        if let Stmt::FuncDef { name, params, body: fbody, is_static, is_property, is_lru_cache } = s {
            if *is_static || *is_property {
                if lenient { continue; }
                return Err(format!("local function '{}' cannot use @staticmethod or @property", name));
            }
            if reserved(name) {
                if lenient { continue; }
                return Err(format!("local function '{}' uses a builtin name; choose another name", name));
            }
            if names.iter().any(|n| n == name) {
                if lenient { continue; }
                return Err(format!("function '{}' is defined more than once; local and top-level function names must be unique", name));
            }
            names.push(name.clone());
            let (inner, mut deeper) = lift_body(fbody, name, names, lenient)?;
            lifted.append(&mut deeper);
            lifted.push(Stmt::FuncDef { name: name.clone(), params: params.clone(), body: inner, is_static: false, is_property: false, is_lru_cache: *is_lru_cache });
        } else {
            kept.push(s.clone());
        }
    }
    Ok((kept, lifted))
}

pub fn hoist_local_functions(stmts: &[Stmt]) -> Result<Vec<Stmt>, String> {
    hoist_local_functions_opt(stmts, false)
}

pub fn hoist_local_functions_opt(stmts: &[Stmt], lenient: bool) -> Result<Vec<Stmt>, String> {
    let mut names: Vec<String> = Vec::new();
    for s in stmts {
        match s {
            Stmt::FuncDef { name, .. } | Stmt::ClassDef { name, .. } => names.push(name.clone()),
            _ => {}
        }
    }
    let mut out: Vec<Stmt> = Vec::new();
    let mut lifted: Vec<Stmt> = Vec::new();
    for s in stmts {
        match s {
            Stmt::FuncDef { name, params, body, is_static, is_property, is_lru_cache } => {
                let (b2, mut l2) = lift_body(body, name, &mut names, lenient)?;
                lifted.append(&mut l2);
                out.push(Stmt::FuncDef { name: name.clone(), params: params.clone(), body: b2, is_static: *is_static, is_property: *is_property, is_lru_cache: *is_lru_cache });
            }
            Stmt::ClassDef { name, base, body, is_dataclass } => {
                let mut nb: Vec<Stmt> = Vec::new();
                for st in body {
                    match st {
                        Stmt::FuncDef { name: mname, params, body: mbody, is_static, is_lru_cache, is_property } => {
                            let (b2, mut l2) = lift_body(mbody, &format!("{}.{}", name, mname), &mut names, lenient)?;
                            lifted.append(&mut l2);
                            nb.push(Stmt::FuncDef { name: mname.clone(), params: params.clone(), body: b2, is_static: *is_static, is_property: *is_property, is_lru_cache: *is_lru_cache });
                        }
                        other => nb.push(other.clone()),
                    }
                }
                out.push(Stmt::ClassDef { name: name.clone(), base: base.clone(), body: nb, is_dataclass: *is_dataclass });
            }
            other => out.push(other.clone()),
        }
    }
    out.extend(lifted);
    Ok(out)
}
