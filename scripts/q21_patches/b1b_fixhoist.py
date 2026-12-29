patch("src/hoist.rs",
"""fn check_no_def_in_control(body: &[Stmt], fname: &str) -> Result<(), String> {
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
}""",
"""fn reject_any_def(body: &[Stmt], owner: &str) -> Result<(), String> {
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
}""")
