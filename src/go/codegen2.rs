//! Code generator, part 2: statement emission for the Go subset (v0.29.0).

use crate::go::ast::*;
use crate::go::codegen::Codegen;

impl Codegen {
    pub(crate) fn gen_stmt(&mut self, st: &Stmt) -> Result<(), String> {
        if self.gen_stmt_v29(st)? {
            return Ok(());
        }
        match &st.kind {
            StmtKind::VarDecl {
                names,
                ty,
                values,
                is_const,
            } => {
                if values.is_empty() {
                    let t = match ty {
                        Some(t) => t.clone(),
                        None => {
                            return Err(self.err_at(
                                st.line,
                                st.col,
                                "var declaration needs a type or a value",
                            ))
                        }
                    };
                    for n in names {
                        let z = self.zero(&t, st.line, st.col)?;
                        self.emit_binding(n, &t, &z, *is_const)?;
                    }
                } else if values.len() == names.len() {
                    for (n, v) in names.iter().zip(values.iter()) {
                        let (vc, vt) = self.gen_expr(v)?;
                        let (vc2, t) = match ty {
                            Some(tt) => {
                                let c = self.coerce(vc, &vt, tt, v.line, v.col)?;
                                (c, tt.clone())
                            }
                            None => (vc, vt),
                        };
                        self.emit_binding(n, &t, &vc2, *is_const)?;
                    }
                } else {
                    return Err(self.err_at(
                        st.line,
                        st.col,
                        "wrong number of values in var declaration",
                    ));
                }
            }
            StmtKind::ShortDecl { names, values } => {
                if names.len() == values.len() && names.len() == 1 {
                    let (c, t) = self.gen_expr(&values[0])?;
                    self.emit_binding(&names[0], &t, &c, false)?;
                } else if names.len() == values.len() {
                    let mut vcs: Vec<(String, Type)> = Vec::new();
                    for v in values {
                        let (c, t) = self.gen_expr(v)?;
                        vcs.push((c, t));
                    }
                    for (i, n) in names.iter().enumerate() {
                        let (c, t) = vcs[i].clone();
                        self.emit_binding(n, &t, &c, false)?;
                    }
                } else if names.len() == 2 && values.len() == 1 {
                    self.gen_two_value(st, names, &values[0], true)?;
                } else {
                    return Err(self.err_at(
                        st.line,
                        st.col,
                        "wrong number of values in ':=' declaration",
                    ));
                }
            }
            StmtKind::Assign {
                targets,
                values,
                op,
            } => {
                if targets.len() == 1 && values.len() == 1 {
                    let target = &targets[0];
                    let value = &values[0];
                    if let ExprKind::Ident(tn) = &target.kind {
                        if tn == "_" {
                            let (vcode, _vt) = self.gen_expr(value)?;
                            self.line(&format!("let _ = {};", vcode));
                            return Ok(());
                        }
                    }
                    if let ExprKind::Index(base, key) = &target.kind {
                        let (bcode, bty) = self.lvalue(base)?;
                        if let Type::Map(kty, vty) = bty {
                            let (kcode, kt) = self.gen_expr(key)?;
                            let kcode = self.coerce(kcode, &kt, &kty, key.line, key.col)?;
                            let (vcode, vt) = self.gen_expr(value)?;
                            let vcode = self.coerce(vcode, &vt, &vty, value.line, value.col)?;
                            if op == "=" {
                                self.line(&format!("{}.insert({}, {});", bcode, kcode, vcode));
                            } else {
                                let z = self.zero(&vty, st.line, st.col)?;
                                let n = self.next_tmp();
                                let mut code = String::new();
                                code.push_str("{ let __e");
                                code.push_str(&n.to_string());
                                code.push_str(" = ");
                                code.push_str(&bcode);
                                code.push_str(".entry(");
                                code.push_str(&kcode);
                                code.push_str(").or_insert(");
                                code.push_str(&z);
                                code.push_str("); *__e");
                                code.push_str(&n.to_string());
                                code.push(' ');
                                code.push_str(op);
                                code.push(' ');
                                code.push_str(&vcode);
                                code.push_str("; }");
                                self.line(&code);
                            }
                            return Ok(());
                        }
                    }
                    let (lcode, lty) = self.lvalue(target)?;
                    let (vcode, vty) = self.gen_expr(value)?;
                    if op == "=" {
                        let c = self.coerce(vcode, &vty, &lty, value.line, value.col)?;
                        self.line(&format!("{} = {};", lcode, c));
                        return Ok(());
                    }
                    if lty == Type::Str {
                        if op != "+=" {
                            return Err(self.err_at(
                                st.line,
                                st.col,
                                "only += is supported on strings",
                            ));
                        }
                        self.line(&format!("{}.push_str(&({}));", lcode, vcode));
                        return Ok(());
                    }
                    let c = self.coerce(vcode, &vty, &lty, value.line, value.col)?;
                    self.line(&format!("{} {} {};", lcode, op, c));
                    return Ok(());
                }
                if targets.len() == 2 && values.len() == 1 && op == "=" {
                    let mut names: Vec<String> = Vec::new();
                    for t in targets {
                        match &t.kind {
                            ExprKind::Ident(n) => names.push(n.clone()),
                            _ => {
                                return Err(self.err_at(
                                    st.line,
                                    st.col,
                                    "comma-ok assignment needs variable names",
                                ))
                            }
                        }
                    }
                    return self.gen_two_value(st, &names, &values[0], false);
                }
                if targets.len() == values.len() && op == "=" {
                    let mut vcs: Vec<(String, Type)> = Vec::new();
                    for v in values {
                        let (c, t) = self.gen_expr(v)?;
                        vcs.push((c, t));
                    }
                    let mut tmps: Vec<(String, Type)> = Vec::new();
                    for (c, t) in vcs {
                        let n = self.next_tmp();
                        let name = format!("__t{}", n);
                        self.line(&format!("let {}: {} = {};", name, t.rust(), c));
                        tmps.push((name, t));
                    }
                    for (i, tgt) in targets.iter().enumerate() {
                        let (lcode, lty) = self.lvalue(tgt)?;
                        let (tname, tty) = tmps[i].clone();
                        let c = self.coerce(tname, &tty, &lty, tgt.line, tgt.col)?;
                        self.line(&format!("{} = {};", lcode, c));
                    }
                    return Ok(());
                }
                return Err(self.err_at(st.line, st.col, "unsupported assignment form"));
            }
            StmtKind::IncDec { target, inc } => {
                let (lcode, lty) = self.lvalue(target)?;
                if lty != Type::Int && lty != Type::Float {
                    return Err(self.err_at(
                        st.line,
                        st.col,
                        "++/-- only work on numbers",
                    ));
                }
                if *inc {
                    self.line(&format!("{} += 1;", lcode));
                } else {
                    self.line(&format!("{} -= 1;", lcode));
                }
            }
            StmtKind::If {
                init,
                cond,
                then_body,
                else_branch,
            } => {
                self.push_scope();
                if let Some(i) = init {
                    self.gen_stmt(i)?;
                }
                self.gen_if_tail(cond, then_body, else_branch)?;
                self.pop_scope();
            }
            StmtKind::For { spec, body } => {
                self.gen_for(st, spec, body)?;
            }
            StmtKind::Switch {
                init,
                tag,
                cases,
                default,
            } => {
                self.gen_switch(st, init, tag, cases, default)?;
            }
            StmtKind::Return(vals) => self.gen_return_stmt(st, vals)?,
            StmtKind::Defer(e) => self.gen_defer_stmt(st, e)?,
            StmtKind::Break => {
                if self.in_loop {
                    self.line("break;");
                } else if !self.in_switch {
                    return Err(self.err_at(st.line, st.col, "break outside of a loop"));
                }
            }
            StmtKind::Continue => {
                if !self.in_loop {
                    return Err(self.err_at(st.line, st.col, "continue outside of a loop"));
                }
                if let Some(pc) = self.loop_post.clone() {
                    self.line(&pc);
                }
                self.line("continue;");
            }
            StmtKind::ExprStmt(e) => {
                if let ExprKind::Call(name, args) = &e.kind {
                    if name == "delete" {
                        if args.len() != 2 {
                            return Err(self.err_at(e.line, e.col, "delete needs a map and a key"));
                        }
                        let (bc, bt) = self.lvalue(&args[0])?;
                        let kty = match &bt {
                            Type::Map(k, _) => (**k).clone(),
                            _ => return Err(self.err_at(e.line, e.col, "delete needs a map")),
                        };
                        let (kc, kt) = self.gen_expr(&args[1])?;
                        let kc = self.coerce(kc, &kt, &kty, args[1].line, args[1].col)?;
                        self.line(&format!("{}.remove(&({}));", bc, kc));
                        return Ok(());
                    }
                    if name == "fmt.Println" || name == "fmt.Print" || name == "fmt.Printf" {
                        let (c, _) = self.gen_expr(e)?;
                        self.line(&format!("{};", c));
                        return Ok(());
                    }
                }
                let (c, t) = self.gen_expr(e)?;
                if t == Type::Void {
                    self.line(&format!("{};", c));
                } else {
                    self.line(&format!("let _ = {};", c));
                }
            }
            StmtKind::Block(body) => {
                self.push_scope();
                self.line("{");
                self.indent += 1;
                for s in body {
                    self.gen_stmt(s)?;
                }
                self.indent -= 1;
                self.line("}");
                self.pop_scope();
            }
        }
        Ok(())
    }

    pub(crate) fn gen_if_tail(
        &mut self,
        cond: &Expr,
        then_body: &[Stmt],
        else_branch: &Option<Box<Stmt>>,
    ) -> Result<(), String> {
        let (c, t) = self.gen_expr(cond)?;
        let c = self.coerce(c, &t, &Type::Bool, cond.line, cond.col)?;
        self.line(&format!("if {} {{", c));
        self.indent += 1;
        self.push_scope();
        for s in then_body {
            self.gen_stmt(s)?;
        }
        self.pop_scope();
        self.indent -= 1;
        match else_branch {
            None => {
                self.line("}");
            }
            Some(eb) => {
                self.line("} else {");
                self.indent += 1;
                self.push_scope();
                match &eb.kind {
                    StmtKind::Block(body) => {
                        for s in body {
                            self.gen_stmt(s)?;
                        }
                    }
                    _ => {
                        self.gen_stmt(eb)?;
                    }
                }
                self.pop_scope();
                self.indent -= 1;
                self.line("}");
            }
        }
        Ok(())
    }

    pub(crate) fn gen_for(&mut self, st: &Stmt, spec: &ForSpec, body: &[Stmt]) -> Result<(), String> {
        self.push_scope();
        match spec {
            ForSpec::Three(init, cond, post) => {
                if let Some(i) = init {
                    self.gen_stmt(i)?;
                }
                let post_code: Option<String> = match post {
                    Some(p) => {
                        let saved_out = std::mem::take(&mut self.out);
                        let saved_indent = self.indent;
                        self.indent = 0;
                        let r = self.gen_stmt(p);
                        let captured = std::mem::take(&mut self.out);
                        self.out = saved_out;
                        self.indent = saved_indent;
                        r?;
                        Some(captured.trim().to_string())
                    }
                    None => None,
                };
                match cond {
                    Some(c) => {
                        let (cc, ct) = self.gen_expr(c)?;
                        let cc = self.coerce(cc, &ct, &Type::Bool, c.line, c.col)?;
                        self.line(&format!("while {} {{", cc));
                    }
                    None => {
                        self.line("loop {");
                    }
                }
                self.indent += 1;
                let old_loop = self.in_loop;
                let old_post = self.loop_post.clone();
                self.loop_post = post_code;
                self.in_loop = true;
                self.push_scope();
                for s in body {
                    self.gen_stmt(s)?;
                }
                self.pop_scope();
                self.loop_post = old_post;
                if let Some(p) = post {
                    self.gen_stmt(p)?;
                }
                self.in_loop = old_loop;
                self.indent -= 1;
                self.line("}");
            }
            ForSpec::Cond(c) => {
                match c {
                    Some(cond) => {
                        let (cc, ct) = self.gen_expr(cond)?;
                        let cc = self.coerce(cc, &ct, &Type::Bool, cond.line, cond.col)?;
                        self.line(&format!("while {} {{", cc));
                    }
                    None => {
                        self.line("loop {");
                    }
                }
                self.indent += 1;
                let old_loop = self.in_loop;
                self.in_loop = true;
                self.push_scope();
                for s in body {
                    self.gen_stmt(s)?;
                }
                self.pop_scope();
                self.in_loop = old_loop;
                self.indent -= 1;
                self.line("}");
            }
            ForSpec::Range { key, value, expr } => {
                let (ec, et) = self.gen_expr(expr)?;
                let n = self.next_tmp();
                let rname = format!("__r{}", n);
                let iname = format!("__i{}", n);
                let vname = format!("__v{}", n);
                let kname = format!("__k{}", n);
                self.line(&format!("let {} = {};", rname, ec));
                self.push_scope();
                match et {
                    Type::Slice(elem) | Type::Array(elem, _) => {
                        let elem_ty = *elem;
                        match (key, value) {
                            (None, None) => {
                                self.line(&format!("for _ in {}.iter() {{", rname));
                            }
                            (Some(k), None) => {
                                self.line(&format!("for {} in 0..{}.len() {{", iname, rname));
                                if k != "_" {
                                    self.line(&format!("let mut {}: i64 = {} as i64;", k, iname));
                                    self.define(k, Type::Int);
                                }
                            }
                            (Some(k), Some(v)) => {
                                self.line(&format!(
                                    "for ({}, {}) in {}.iter().enumerate() {{",
                                    iname, vname, rname
                                ));
                                if k != "_" {
                                    self.line(&format!("let mut {}: i64 = {} as i64;", k, iname));
                                    self.define(k, Type::Int);
                                }
                                if v != "_" {
                                    self.line(&format!(
                                        "let mut {}: {} = (*{}).clone();",
                                        v,
                                        elem_ty.rust(),
                                        vname
                                    ));
                                    self.define(v, elem_ty.clone());
                                }
                            }
                            (None, Some(v)) => {
                                self.line(&format!("for {} in {}.iter() {{", vname, rname));
                                if v != "_" {
                                    self.line(&format!(
                                        "let mut {}: {} = (*{}).clone();",
                                        v,
                                        elem_ty.rust(),
                                        vname
                                    ));
                                    self.define(v, elem_ty.clone());
                                }
                            }
                        }
                    }
                    Type::Map(kty, vty) => {
                        let kt = *kty;
                        let vt = *vty;
                        // Deterministic map range: visit keys in sorted order.
                        self.line(&format!(
                            "let mut __sk{}: Vec<{}> = {}.keys().cloned().collect();",
                            n,
                            kt.rust(),
                            rname
                        ));
                        self.line(&format!("__sk{}.sort();", n));
                        match (key, value) {
                            (None, None) => {
                                self.line(&format!("for _ in __sk{}.iter() {{", n));
                            }
                            (Some(k), None) => {
                                self.line(&format!("for {} in __sk{}.iter() {{", kname, n));
                                if k != "_" {
                                    self.line(&format!(
                                        "let mut {}: {} = ({}).clone();",
                                        k,
                                        kt.rust(),
                                        kname
                                    ));
                                    self.define(k, kt.clone());
                                }
                            }
                            (Some(k), Some(v)) => {
                                self.line(&format!("for {} in __sk{}.iter() {{", kname, n));
                                if k != "_" {
                                    self.line(&format!(
                                        "let mut {}: {} = ({}).clone();",
                                        k,
                                        kt.rust(),
                                        kname
                                    ));
                                    self.define(k, kt.clone());
                                }
                                if v != "_" {
                                    let z = self.zero(&vt, st.line, st.col)?;
                                    self.line(&format!(
                                        "let mut {}: {} = {}.get({}).cloned().unwrap_or({});",
                                        v,
                                        vt.rust(),
                                        rname,
                                        kname,
                                        z
                                    ));
                                    self.define(v, vt.clone());
                                }
                            }
                            (None, Some(v)) => {
                                self.line(&format!("for {} in __sk{}.iter() {{", kname, n));
                                if v != "_" {
                                    let z = self.zero(&vt, st.line, st.col)?;
                                    self.line(&format!(
                                        "let mut {}: {} = {}.get({}).cloned().unwrap_or({});",
                                        v,
                                        vt.rust(),
                                        rname,
                                        kname,
                                        z
                                    ));
                                    self.define(v, vt.clone());
                                }
                            }
                        }
                    }
                    other => {
                        self.pop_scope();
                        self.pop_scope();
                        return Err(self.err_at(
                            st.line,
                            st.col,
                            &format!(
                                "for range is only supported over slices, arrays and maps (got {})",
                                other.display()
                            ),
                        ));
                    }
                }
                self.indent += 1;
                let old_loop = self.in_loop;
                self.in_loop = true;
                for s in body {
                    self.gen_stmt(s)?;
                }
                self.in_loop = old_loop;
                self.indent -= 1;
                self.line("}");
                self.pop_scope();
            }
        }
        self.pop_scope();
        Ok(())
    }

    pub(crate) fn gen_pattern(&self, e: &Expr, ty: &Type) -> Result<String, String> {
        if *ty == Type::Str {
            match &e.kind {
                ExprKind::Str(s) => return Ok(format!("{:?}", s)),
                ExprKind::Ident(n) => {
                    if let Some((ct, is_str)) = self.consts.get(n) {
                        if *is_str && *ct == Type::Str {
                            return Ok(n.clone());
                        }
                    }
                    return Err(self.err_at(
                        e.line,
                        e.col,
                        "string switch cases must be string literals or string consts",
                    ));
                }
                _ => {
                    return Err(self.err_at(
                        e.line,
                        e.col,
                        "string switch cases must be string literals or string consts",
                    ))
                }
            }
        }
        match &e.kind {
            ExprKind::Int(n) => Ok(n.to_string()),
            ExprKind::Float(f) => Ok(format!("{:?}", f)),
            ExprKind::Rune(c) => Ok(format!("{:?}", c)),
            ExprKind::Bool(b) => Ok(if *b { "true".to_string() } else { "false".to_string() }),
            ExprKind::Ident(n) => {
                if self.consts.contains_key(n) {
                    Ok(n.clone())
                } else {
                    Err(self.err_at(e.line, e.col, "switch case must be a constant value"))
                }
            }
            ExprKind::Unary(op, inner) if op == "-" => {
                let inner_p = self.gen_pattern(inner, ty)?;
                if inner_p.starts_with('-') {
                    Ok(format!("({})", inner_p))
                } else {
                    Ok(format!("-{}", inner_p))
                }
            }
            _ => Err(self.err_at(e.line, e.col, "switch case must be a constant value")),
        }
    }
}
