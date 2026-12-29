import os, sys

def patch(path, old, new):
    s = open(path, encoding="utf-8").read()
    if new in s:
        return
    if old not in s:
        raise SystemExit(f"NOT FOUND in {path}: {old[:100]!r}")
    if s.count(old) != 1:
        raise SystemExit(f"AMBIGUOUS ({s.count(old)}) in {path}: {old[:100]!r}")
    open(path, "w", encoding="utf-8").write(s.replace(old, new, 1))

def put(path, text):
    if os.path.exists(path) and open(path, encoding="utf-8").read() == text:
        return
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w", encoding="utf-8").write(text)

HOIST = r'''//! Pre-pass that lifts nested `def` statements inside functions and methods to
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

fn check_no_def_in_control(body: &[Stmt], fname: &str) -> Result<(), String> {
    for s in body {
        match s {
            Stmt::FuncDef { name, .. } => {
                return Err(format!(
                    "local function '{}' inside control flow in '{}' is not supported (define it directly in the function body)",
                    name, fname
                ));
            }
            Stmt::If { body, orelse, .. } => {
                check_no_def_in_control(body, fname)?;
                check_no_def_in_control(orelse, fname)?;
            }
            Stmt::While { body, .. } => check_no_def_in_control(body, fname)?,
            Stmt::ForRange { body, .. } | Stmt::ForIn { body, .. } => {
                check_no_def_in_control(body, fname)?
            }
            Stmt::Try { body, handlers, orelse, finally } => {
                check_no_def_in_control(body, fname)?;
                for h in handlers {
                    check_no_def_in_control(&h.body, fname)?;
                }
                check_no_def_in_control(orelse, fname)?;
                check_no_def_in_control(finally, fname)?;
            }
            Stmt::Match { cases, .. } => {
                for c in cases {
                    check_no_def_in_control(&c.body, fname)?;
                }
            }
            Stmt::With { body, .. } => check_no_def_in_control(body, fname)?,
            _ => {}
        }
    }
    Ok(())
}

fn lift_body(body: &[Stmt], owner: &str, names: &mut Vec<String>) -> Result<(Vec<Stmt>, Vec<Stmt>), String> {
    check_no_def_in_control(body, owner)?;
    let mut kept: Vec<Stmt> = Vec::new();
    let mut lifted: Vec<Stmt> = Vec::new();
    for s in body {
        if let Stmt::FuncDef { name, params, body: fbody, is_static, is_property } = s {
            if *is_static || *is_property {
                return Err(format!("local function '{}' cannot use @staticmethod or @property", name));
            }
            if reserved(name) {
                return Err(format!("local function '{}' uses a builtin name; choose another name", name));
            }
            if names.iter().any(|n| n == name) {
                return Err(format!("function '{}' is defined more than once; local and top-level function names must be unique", name));
            }
            names.push(name.clone());
            let (inner, mut deeper) = lift_body(fbody, name, names)?;
            lifted.append(&mut deeper);
            lifted.push(Stmt::FuncDef { name: name.clone(), params: params.clone(), body: inner, is_static: false, is_property: false });
        } else {
            kept.push(s.clone());
        }
    }
    Ok((kept, lifted))
}

pub fn hoist_local_functions(stmts: &[Stmt]) -> Result<Vec<Stmt>, String> {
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
            Stmt::FuncDef { name, params, body, is_static, is_property } => {
                let (b2, mut l2) = lift_body(body, name, &mut names)?;
                lifted.append(&mut l2);
                out.push(Stmt::FuncDef { name: name.clone(), params: params.clone(), body: b2, is_static: *is_static, is_property: *is_property });
            }
            Stmt::ClassDef { name, base, body, is_dataclass } => {
                let mut nb: Vec<Stmt> = Vec::new();
                for st in body {
                    match st {
                        Stmt::FuncDef { name: mname, params, body: mbody, is_static, is_property } => {
                            let (b2, mut l2) = lift_body(mbody, &format!("{}.{}", name, mname), &mut names)?;
                            lifted.append(&mut l2);
                            nb.push(Stmt::FuncDef { name: mname.clone(), params: params.clone(), body: b2, is_static: *is_static, is_property: *is_property });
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
'''
put("src/hoist.rs", HOIST)

patch("src/lib.rs", "pub mod diag;\npub mod http;", "pub mod diag;\npub mod hoist;\npub mod http;")

patch("src/codegen/mod.rs",
"""    let max_errors = max_errors.max(1);
    let info = match collect_program(stmts) {
        Ok(i) => i,
        Err(e) => return Err(vec![e]),
    };""",
"""    let max_errors = max_errors.max(1);
    let hoisted = match crate::hoist::hoist_local_functions(stmts) {
        Ok(v) => v,
        Err(e) => return Err(vec![e]),
    };
    let stmts: &[Stmt] = &hoisted;
    let info = match collect_program(stmts) {
        Ok(i) => i,
        Err(e) => return Err(vec![e]),
    };""")

patch("src/parser.rs",
"""            Token::At => {
                self.next();
                let dec = self.expect_name()?;
                if dec == "lru_cache" || dec == "functools.lru_cache" {""",
"""            Token::At => {
                self.next();
                let mut dec = self.expect_name()?;
                while self.at(&Token::Dot) {
                    self.next();
                    let part = self.expect_name()?;
                    dec.push('.');
                    dec.push_str(&part);
                }
                if dec == "wraps" || dec == "functools.wraps" {
                    if self.at(&Token::LParen) {
                        self.next();
                        let mut depth = 1usize;
                        while depth > 0 {
                            match self.peek() {
                                Token::LParen => depth += 1,
                                Token::RParen => depth -= 1,
                                Token::Eof => break,
                                _ => {}
                            }
                            self.next();
                        }
                    }
                    if self.at(&Token::Newline) {
                        self.next();
                    }
                    let inner = self.parse_stmt_inner()?;
                    return match inner {
                        Stmt::FuncDef { .. } => Ok(inner),
                        _ => Err("@wraps must be followed by a def".to_string()),
                    };
                }
                if dec == "lru_cache" || dec == "functools.lru_cache" {""")

F82 = open("tmp/q21fix/82_local_functions.py", encoding="utf-8").read()
put("fixtures/82_local_functions.py", F82)

gp = "tests/golden/INDEX.md"
gs = open(gp, encoding="utf-8").read()
if "82_local_functions" not in gs:
    if not gs.endswith("\n"):
        gs += "\n"
    gs += "82_local_functions 910b0a3a8346cacb 13\n"
    open(gp, "w", encoding="utf-8").write(gs)

open("/tmp/q21_msg.txt", "w", encoding="utf-8").write("v0.21.0 wip: local functions on the typed IR path + @wraps passthrough\n")
print("batch1 applied")
