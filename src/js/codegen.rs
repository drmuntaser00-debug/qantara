//! JavaScript (subset) → standalone Rust codegen.
//!
//! Every JavaScript value is represented by the generated `JsVal` runtime
//! enum (numbers as f64, strings, booleans, null/undefined, arrays and
//! plain objects), so the generated program follows JavaScript semantics:
//! `+` concatenates when either side is a string, `console.log` prints
//! `true`/`false`, numbers print like `String(n)`, and objects/arrays print
//! like Node's `console.log` (util.inspect).
//!
//! Functions (declarations and arrow functions assigned to const/let) become
//! top-level Rust functions taking `&[JsVal]`; top-level code becomes `main`.

use std::collections::HashSet;

use super::ast::*;

const RUNTIME: &str = include_str!("runtime.txt");

#[derive(Clone)]
struct FnDef {
    name: String,
    params: Vec<String>,
    body: Vec<JsStmt>,
}

#[derive(Clone)]
enum LoopKind {
    Plain,
    Labeled { brk: String, cont: String },
}

struct Gen {
    out: String,
    indent: usize,
    tmp: usize,
    fn_names: HashSet<String>,
    errors: Vec<String>,
    loop_stack: Vec<LoopKind>,
}

fn rname(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        let ok = if i == 0 {
            c.is_alphabetic() || c == '_'
        } else {
            c.is_alphanumeric() || c == '_'
        };
        if ok {
            out.push(c);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        out.push('_');
    }
    out
}

fn rust_string(s: &str) -> String {
    let mut out = String::new();
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn collect_functions(stmts: &[JsStmt], out: &mut Vec<FnDef>, seen: &mut HashSet<String>) {
    for s in stmts {
        collect_stmt(s, out, seen);
    }
}

fn collect_stmt(s: &JsStmt, out: &mut Vec<FnDef>, seen: &mut HashSet<String>) {
    match s {
        JsStmt::FuncDecl {
            name, params, body, ..
        } => {
            if !seen.contains(name) {
                seen.insert(name.clone());
                out.push(FnDef {
                    name: name.clone(),
                    params: params.clone(),
                    body: body.clone(),
                });
            }
            collect_functions(body, out, seen);
        }
        JsStmt::VarDecl {
            name,
            init: Some(JsExpr::Arrow { params, body }),
            ..
        } => {
            if !seen.contains(name) {
                seen.insert(name.clone());
                let body_stmts = match body {
                    ArrowBody::Expr(e) => vec![JsStmt::Return(Some((**e).clone()))],
                    ArrowBody::Block(b) => b.clone(),
                };
                let def = FnDef {
                    name: name.clone(),
                    params: params.clone(),
                    body: body_stmts.clone(),
                };
                out.push(def);
                collect_functions(&body_stmts, out, seen);
            }
        }
        JsStmt::VarDecl { init: Some(e), .. } => collect_expr(e, out, seen),
        JsStmt::VarDecl { init: None, .. } => {}
        JsStmt::ExprStmt(e) => collect_expr(e, out, seen),
        JsStmt::If {
            cond,
            then_body,
            else_body,
        } => {
            collect_expr(cond, out, seen);
            collect_functions(then_body, out, seen);
            collect_functions(else_body, out, seen);
        }
        JsStmt::While { cond, body } => {
            collect_expr(cond, out, seen);
            collect_functions(body, out, seen);
        }
        JsStmt::For {
            init,
            cond,
            step,
            body,
        } => {
            if let Some(i) = init {
                collect_stmt(i, out, seen);
            }
            if let Some(c) = cond {
                collect_expr(c, out, seen);
            }
            if let Some(st) = step {
                collect_expr(st, out, seen);
            }
            collect_functions(body, out, seen);
        }
        JsStmt::ForOf { iter, body, .. } => {
            collect_expr(iter, out, seen);
            collect_functions(body, out, seen);
        }
        JsStmt::Return(Some(e)) => collect_expr(e, out, seen),
        JsStmt::Block(b) => collect_functions(b, out, seen),
        _ => {}
    }
}

fn collect_expr(e: &JsExpr, out: &mut Vec<FnDef>, seen: &mut HashSet<String>) {
    match e {
        JsExpr::Array(items) => {
            for x in items {
                collect_expr(x, out, seen);
            }
        }
        JsExpr::Object(entries) => {
            for (_, x) in entries {
                collect_expr(x, out, seen);
            }
        }
        JsExpr::Unary { expr, .. } => collect_expr(expr, out, seen),
        JsExpr::Update { target, .. } => collect_expr(target, out, seen),
        JsExpr::Binary { left, right, .. } => {
            collect_expr(left, out, seen);
            collect_expr(right, out, seen);
        }
        JsExpr::Logical { left, right, .. } => {
            collect_expr(left, out, seen);
            collect_expr(right, out, seen);
        }
        JsExpr::Assign { target, value, .. } => {
            collect_expr(target, out, seen);
            collect_expr(value, out, seen);
        }
        JsExpr::Call { callee, args, .. } => {
            collect_expr(callee, out, seen);
            for a in args {
                collect_expr(a, out, seen);
            }
        }
        JsExpr::Member { obj, .. } => collect_expr(obj, out, seen),
        JsExpr::Index { obj, index } => {
            collect_expr(obj, out, seen);
            collect_expr(index, out, seen);
        }
        JsExpr::Template(parts) => {
            for p in parts {
                if let TplPart::Expr(x) = p {
                    collect_expr(x, out, seen);
                }
            }
        }
        _ => {}
    }
}

pub fn generate(stmts: &[JsStmt], label: &str) -> Result<String, Vec<String>> {
    let mut defs: Vec<FnDef> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    collect_functions(stmts, &mut defs, &mut seen);
    let mut g = Gen {
        out: String::new(),
        indent: 0,
        tmp: 0,
        fn_names: seen,
        errors: Vec::new(),
        loop_stack: Vec::new(),
    };
    g.emit_header(label);
    for d in &defs {
        g.emit_function(d);
    }
    g.indent = 0;
    g.line("fn main() {");
    g.indent += 1;
    g.emit_stmts(stmts);
    g.indent -= 1;
    g.line("}");
    if !g.errors.is_empty() {
        return Err(g.errors);
    }
    Ok(g.out)
}

impl Gen {
    fn line(&mut self, s: &str) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
        self.out.push_str(s);
        self.out.push('\n');
    }

    fn new_tmp(&mut self) -> usize {
        self.tmp += 1;
        self.tmp
    }

    fn err(&mut self, line: usize, col: usize, msg: &str) {
        self.errors.push(format!("line {}:{}: {}", line, col, msg));
    }

    fn emit_header(&mut self, label: &str) {
        self.out.push_str("#![allow(dead_code, unused_variables, unused_mut, unused_assignments, non_snake_case, unused_parens, unreachable_code, unreachable_patterns)]\n");
        self.out.push_str("// Generated by Qantara (JavaScript frontend) from ");
        let clean: String = label.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
        self.out.push_str(&clean);
        self.out.push_str("\n\n");
        self.out.push_str(RUNTIME);
        if !self.out.ends_with('\n') {
            self.out.push('\n');
        }
        self.out.push('\n');
    }

    fn emit_function(&mut self, def: &FnDef) {
        self.indent = 0;
        self.line(&format!(
            "fn __f_{}(__args: &[JsVal]) -> JsVal {{",
            rname(&def.name)
        ));
        self.indent += 1;
        for (i, p) in def.params.iter().enumerate() {
            self.line(&format!(
                "let mut __v_{} = __args.get({}).cloned().unwrap_or(JsVal::Undef);",
                rname(p),
                i
            ));
        }
        self.emit_stmts(&def.body);
        self.line("JsVal::Undef");
        self.indent -= 1;
        self.line("}");
        self.out.push('\n');
    }

    fn emit_stmts(&mut self, stmts: &[JsStmt]) {
        for s in stmts {
            self.emit_stmt(s);
        }
    }

    fn emit_stmt(&mut self, s: &JsStmt) {
        match s {
            JsStmt::Empty => {}
            JsStmt::FuncDecl { .. } => {}
            JsStmt::VarDecl { name, init, .. } => {
                if let Some(JsExpr::Arrow { .. }) = init {
                    return;
                }
                let val = match init {
                    Some(e) => self.emit_expr(e),
                    None => "JsVal::Undef".to_string(),
                };
                self.line(&format!("let mut __v_{}: JsVal = {};", rname(name), val));
            }
            JsStmt::ExprStmt(e) => {
                let v = self.emit_expr(e);
                self.line(&format!("let _ = {};", v));
            }
            JsStmt::Block(body) => {
                self.line("{");
                self.indent += 1;
                self.emit_stmts(body);
                self.indent -= 1;
                self.line("}");
            }
            JsStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                let c = self.emit_expr(cond);
                self.line(&format!("if js_truthy(&{}) {{", c));
                self.indent += 1;
                self.emit_stmts(then_body);
                self.indent -= 1;
                if else_body.is_empty() {
                    self.line("}");
                } else {
                    self.line("} else {");
                    self.indent += 1;
                    self.emit_stmts(else_body);
                    self.indent -= 1;
                    self.line("}");
                }
            }
            JsStmt::While { cond, body } => {
                let c = self.emit_expr(cond);
                self.line(&format!("while js_truthy(&{}) {{", c));
                self.indent += 1;
                self.loop_stack.push(LoopKind::Plain);
                self.emit_stmts(body);
                self.loop_stack.pop();
                self.indent -= 1;
                self.line("}");
            }
            JsStmt::For {
                init,
                cond,
                step,
                body,
            } => {
                let id = self.new_tmp();
                let brk = format!("'o{}", id);
                let cont = format!("'i{}", id);
                self.line("{");
                self.indent += 1;
                if let Some(i) = init {
                    self.emit_stmt(i);
                }
                self.line(&format!("{}: loop {{", brk));
                self.indent += 1;
                let c = match cond {
                    Some(e) => self.emit_expr(e),
                    None => "JsVal::Bool(true)".to_string(),
                };
                self.line(&format!("if !js_truthy(&{}) {{ break {}; }}", c, brk));
                self.line(&format!("{}: loop {{", cont));
                self.indent += 1;
                self.loop_stack.push(LoopKind::Labeled {
                    brk: brk.clone(),
                    cont: cont.clone(),
                });
                self.emit_stmts(body);
                self.loop_stack.pop();
                self.indent -= 1;
                self.line(&format!("break {};", cont));
                self.line("}");
                if let Some(st) = step {
                    let sv = self.emit_expr(st);
                    self.line(&format!("let _ = {};", sv));
                }
                self.indent -= 1;
                self.line("}");
                self.indent -= 1;
                self.line("}");
            }
            JsStmt::ForOf { name, iter, body } => {
                let id = self.new_tmp();
                let iv = format!("__it{}", id);
                let it = self.emit_expr(iter);
                self.line(&format!("for {} in js_iter(&{}) {{", iv, it));
                self.indent += 1;
                self.line(&format!(
                    "let mut __v_{} = {}.clone();",
                    rname(name),
                    iv
                ));
                self.loop_stack.push(LoopKind::Plain);
                self.emit_stmts(body);
                self.loop_stack.pop();
                self.indent -= 1;
                self.line("}");
            }
            JsStmt::Return(v) => {
                let val = match v {
                    Some(e) => self.emit_expr(e),
                    None => "JsVal::Undef".to_string(),
                };
                self.line(&format!("return {};", val));
            }
            JsStmt::Break => {
                let code = match self.loop_stack.last() {
                    Some(LoopKind::Labeled { brk, .. }) => format!("break {};", brk),
                    _ => "break;".to_string(),
                };
                self.line(&code);
            }
            JsStmt::Continue => {
                let code = match self.loop_stack.last() {
                    Some(LoopKind::Labeled { cont, .. }) => format!("break {};", cont),
                    _ => "continue;".to_string(),
                };
                self.line(&code);
            }
        }
    }

    fn emit_args(&mut self, args: &[JsExpr]) -> String {
        let mut parts: Vec<String> = Vec::new();
        for a in args {
            parts.push(self.emit_expr(a));
        }
        format!("&[{}]", parts.join(", "))
    }

    fn emit_expr(&mut self, e: &JsExpr) -> String {
        match e {
            JsExpr::Num(n) => {
                if n.is_nan() {
                    "JsVal::Num(f64::NAN)".to_string()
                } else if n.is_infinite() {
                    if *n > 0.0 {
                        "JsVal::Num(f64::INFINITY)".to_string()
                    } else {
                        "JsVal::Num(f64::NEG_INFINITY)".to_string()
                    }
                } else {
                    format!("JsVal::Num({:?})", n)
                }
            }
            JsExpr::Str(s) => format!("JsVal::Str({}.to_string())", rust_string(s)),
            JsExpr::Bool(b) => {
                if *b {
                    "JsVal::Bool(true)".to_string()
                } else {
                    "JsVal::Bool(false)".to_string()
                }
            }
            JsExpr::Null => "JsVal::Null".to_string(),
            JsExpr::Undef => "JsVal::Undef".to_string(),
            JsExpr::Ident(name) => {
                if self.fn_names.contains(name) {
                    "JsVal::Undef".to_string()
                } else {
                    format!("__v_{}.clone()", rname(name))
                }
            }
            JsExpr::Template(parts) => {
                let id = self.new_tmp();
                let var = format!("__s{}", id);
                let mut code = format!("{{ let mut {} = String::new(); ", var);
                for p in parts {
                    match p {
                        TplPart::Text(t) => {
                            code.push_str(&format!("{}.push_str({}); ", var, rust_string(t)));
                        }
                        TplPart::Expr(x) => {
                            let v = self.emit_expr(x);
                            code.push_str(&format!("{}.push_str(&js_str(&{})); ", var, v));
                        }
                    }
                }
                code.push_str(&format!("JsVal::Str({}) }}", var));
                code
            }
            JsExpr::Array(items) => {
                let mut parts: Vec<String> = Vec::new();
                for it in items {
                    parts.push(self.emit_expr(it));
                }
                format!("JsVal::Arr(vec![{}])", parts.join(", "))
            }
            JsExpr::Object(entries) => {
                let mut parts: Vec<String> = Vec::new();
                for (k, v) in entries {
                    let ev = self.emit_expr(v);
                    parts.push(format!("({}.to_string(), {})", rust_string(k), ev));
                }
                format!("JsVal::Obj(vec![{}])", parts.join(", "))
            }
            JsExpr::Unary { op, expr } => {
                let v = self.emit_expr(expr);
                match op {
                    UnOp::Neg => format!("JsVal::Num(-js_num(&{}))", v),
                    UnOp::Plus => format!("JsVal::Num(js_num(&{}))", v),
                    UnOp::Not => format!("JsVal::Bool(!js_truthy(&{}))", v),
                }
            }
            JsExpr::Binary { op, left, right } => {
                let l = self.emit_expr(left);
                let r = self.emit_expr(right);
                match op {
                    BinOp::Add => format!("js_add(&{}, &{})", l, r),
                    BinOp::Sub => format!("JsVal::Num(js_num(&{}) - js_num(&{}))", l, r),
                    BinOp::Mul => format!("JsVal::Num(js_num(&{}) * js_num(&{}))", l, r),
                    BinOp::Div => format!("JsVal::Num(js_num(&{}) / js_num(&{}))", l, r),
                    BinOp::Rem => format!("JsVal::Num(js_num(&{}) % js_num(&{}))", l, r),
                    BinOp::Pow => format!("JsVal::Num(js_num(&{}).powf(js_num(&{})))", l, r),
                    BinOp::Eq => format!("JsVal::Bool(js_loose_eq(&{}, &{}))", l, r),
                    BinOp::Ne => format!("JsVal::Bool(!js_loose_eq(&{}, &{}))", l, r),
                    BinOp::StrictEq => format!("JsVal::Bool(js_strict_eq(&{}, &{}))", l, r),
                    BinOp::StrictNe => format!("JsVal::Bool(!js_strict_eq(&{}, &{}))", l, r),
                    BinOp::Lt => format!("JsVal::Bool(js_lt(&{}, &{}))", l, r),
                    BinOp::Le => format!("JsVal::Bool(js_le(&{}, &{}))", l, r),
                    BinOp::Gt => format!("JsVal::Bool(js_gt(&{}, &{}))", l, r),
                    BinOp::Ge => format!("JsVal::Bool(js_ge(&{}, &{}))", l, r),
                }
            }
            JsExpr::Logical { op, left, right } => {
                let id = self.new_tmp();
                let t = format!("__t{}", id);
                let l = self.emit_expr(left);
                let r = self.emit_expr(right);
                match op {
                    LogOp::And => format!(
                        "{{ let {t} = {l}; if js_truthy(&{t}) {{ {r} }} else {{ {t} }} }}",
                        t = t,
                        l = l,
                        r = r
                    ),
                    LogOp::Or => format!(
                        "{{ let {t} = {l}; if js_truthy(&{t}) {{ {t} }} else {{ {r} }} }}",
                        t = t,
                        l = l,
                        r = r
                    ),
                }
            }
            JsExpr::Update {
                inc,
                prefix,
                target,
            } => {
                let delta = if *inc { "+" } else { "-" };
                match &**target {
                    JsExpr::Ident(name) => {
                        let n = rname(name);
                        if *prefix {
                            format!(
                                "{{ __v_{n} = JsVal::Num(js_num(&__v_{n}) {d} 1.0); __v_{n}.clone() }}",
                                n = n,
                                d = delta
                            )
                        } else {
                            let id = self.new_tmp();
                            let old = format!("__u{}", id);
                            format!(
                                "{{ let {old} = __v_{n}.clone(); __v_{n} = JsVal::Num(js_num(&__v_{n}) {d} 1.0); {old} }}",
                                old = old,
                                n = n,
                                d = delta
                            )
                        }
                    }
                    _ => {
                        let read = self.emit_expr(target);
                        if *prefix {
                            let val =
                                format!("JsVal::Num(js_num(&{}) {} 1.0)", read, delta);
                            self.assign_block(target, &val)
                        } else {
                            let id = self.new_tmp();
                            let old = format!("__u{}", id);
                            let val = format!("JsVal::Num(js_num(&{}) {} 1.0)", old, delta);
                            let assign = self.assign_block(target, &val);
                            format!(
                                "{{ let {old} = {read}; let _ = {assign}; {old} }}",
                                old = old,
                                read = read,
                                assign = assign
                            )
                        }
                    }
                }
            }
            JsExpr::Assign { op, target, value } => {
                let rhs = self.emit_expr(value);
                match op {
                    AssignOp::Assign => self.assign_block(target, &rhs),
                    _ => {
                        let cur = self.emit_expr(target);
                        let combined = match op {
                            AssignOp::Add => format!("js_add(&{}, &{})", cur, rhs),
                            AssignOp::Sub => format!("JsVal::Num(js_num(&{}) - js_num(&{}))", cur, rhs),
                            AssignOp::Mul => format!("JsVal::Num(js_num(&{}) * js_num(&{}))", cur, rhs),
                            AssignOp::Div => format!("JsVal::Num(js_num(&{}) / js_num(&{}))", cur, rhs),
                            AssignOp::Rem => format!("JsVal::Num(js_num(&{}) % js_num(&{}))", cur, rhs),
                            AssignOp::Assign => rhs.clone(),
                        };
                        self.assign_block(target, &combined)
                    }
                }
            }
            JsExpr::Call {
                callee,
                args,
                line,
                col,
            } => self.emit_call(callee, args, *line, *col),
            JsExpr::Member { obj, prop } => {
                if let JsExpr::Ident(oname) = &**obj {
                    if oname == "Math" {
                        match prop.as_str() {
                            "PI" => return "JsVal::Num(std::f64::consts::PI)".to_string(),
                            "E" => return "JsVal::Num(std::f64::consts::E)".to_string(),
                            "LN2" => return "JsVal::Num(std::f64::consts::LN_2)".to_string(),
                            "LN10" => return "JsVal::Num(std::f64::consts::LN_10)".to_string(),
                            "SQRT2" => return "JsVal::Num(std::f64::consts::SQRT_2)".to_string(),
                            _ => {}
                        }
                    }
                }
                let o = self.emit_expr(obj);
                format!(
                    "js_get(&{}, &JsVal::Str({}.to_string()))",
                    o,
                    rust_string(prop)
                )
            }
            JsExpr::Index { obj, index } => {
                let o = self.emit_expr(obj);
                let i = self.emit_expr(index);
                format!("js_get(&{}, &{})", o, i)
            }
            JsExpr::Arrow { .. } => {
                self.errors.push(
                    "arrow functions are only supported when assigned to const/let at statement level"
                        .to_string(),
                );
                "JsVal::Undef".to_string()
            }
        }
    }

    fn emit_call(
        &mut self,
        callee: &JsExpr,
        args: &[JsExpr],
        line: usize,
        col: usize,
    ) -> String {
        match callee {
            JsExpr::Ident(name) => {
                let arr = self.emit_args(args);
                if self.fn_names.contains(name) {
                    return format!("__f_{}({})", rname(name), arr);
                }
                match name.as_str() {
                    "parseInt" => format!("js_parse_int({})", arr),
                    "parseFloat" => format!("js_parse_float({})", arr),
                    "Number" => format!("JsVal::Num(js_num(&js_arg({}, 0)))", arr),
                    "String" => format!("JsVal::Str(js_str(&js_arg({}, 0)))", arr),
                    "Boolean" => format!("JsVal::Bool(js_truthy(&js_arg({}, 0)))", arr),
                    "isNaN" => format!("JsVal::Bool(js_num(&js_arg({}, 0)).is_nan())", arr),
                    "isFinite" => format!("JsVal::Bool(js_num(&js_arg({}, 0)).is_finite())", arr),
                    _ => {
                        self.err(line, col, &format!("unknown function '{}'", name));
                        "JsVal::Undef".to_string()
                    }
                }
            }
            JsExpr::Member { obj, prop } => {
                if let JsExpr::Ident(oname) = &**obj {
                    if oname == "console"
                        && (prop == "log" || prop == "error" || prop == "warn")
                    {
                        let arr = self.emit_args(args);
                        return format!("js_log({})", arr);
                    }
                    if oname == "Math" {
                        let arr = self.emit_args(args);
                        return format!("js_math({}, {})", rust_string(prop), arr);
                    }
                    if oname == "Array" && prop == "isArray" {
                        let arr = self.emit_args(args);
                        return format!(
                            "JsVal::Bool(matches!(js_arg({}, 0), JsVal::Arr(_)))",
                            arr
                        );
                    }
                }
                let mut arg_codes: Vec<String> = Vec::new();
                for a in args {
                    arg_codes.push(self.emit_expr(a));
                }
                let id = self.new_tmp();
                let mut pre = String::new();
                let mut arg_names: Vec<String> = Vec::new();
                for (i, ac) in arg_codes.iter().enumerate() {
                    let v = format!("__ma{}_{}", id, i);
                    pre.push_str(&format!("let {} = {}; ", v, ac));
                    arg_names.push(v);
                }
                let arr = format!("&[{}]", arg_names.join(", "));
                match &**obj {
                    JsExpr::Ident(name) => {
                        format!(
                            "{{ {}js_method(&mut __v_{}, {}, {}) }}",
                            pre,
                            rname(name),
                            rust_string(prop),
                            arr
                        )
                    }
                    other => {
                        let recv_code = self.emit_expr(other);
                        let rn = format!("__rn{}", id);
                        let rt = format!("__rt{}", id);
                        let wb = self.write_back(other, &rn);
                        format!(
                            "{{ let mut {rn} = {rc}; {pre}let {rt} = js_method(&mut {rn}, {prop}, {arr}); {wb} {rt} }}",
                            rn = rn,
                            rc = recv_code,
                            pre = pre,
                            rt = rt,
                            prop = rust_string(prop),
                            arr = arr,
                            wb = wb
                        )
                    }
                }
            }
            _ => {
                self.err(line, col, "unsupported call expression");
                "JsVal::Undef".to_string()
            }
        }
    }

    fn assign_block(&mut self, target: &JsExpr, value: &str) -> String {
        match target {
            JsExpr::Ident(name) => {
                let n = rname(name);
                format!(
                    "{{ __v_{n} = {v}; __v_{n}.clone() }}",
                    n = n,
                    v = value
                )
            }
            JsExpr::Member { obj, prop } => {
                let obj_code = self.emit_expr(obj);
                let id = self.new_tmp();
                let setv = format!("__sv{}", id);
                let tmpv = format!("__so{}", id);
                let wb = self.write_back(obj, &setv);
                format!(
                    "{{ let {setv} = {{ let mut {tmpv} = {oc}; js_set_member(&mut {tmpv}, &JsVal::Str({key}.to_string()), {val}); {tmpv} }}; {wb} {setv}.clone() }}",
                    setv = setv,
                    tmpv = tmpv,
                    oc = obj_code,
                    key = rust_string(prop),
                    val = value,
                    wb = wb
                )
            }
            JsExpr::Index { obj, index } => {
                let obj_code = self.emit_expr(obj);
                let idx_code = self.emit_expr(index);
                let id = self.new_tmp();
                let setv = format!("__sv{}", id);
                let tmpv = format!("__so{}", id);
                let wb = self.write_back(obj, &setv);
                format!(
                    "{{ let {setv} = {{ let mut {tmpv} = {oc}; js_set_member(&mut {tmpv}, &{ic}, {val}); {tmpv} }}; {wb} {setv}.clone() }}",
                    setv = setv,
                    tmpv = tmpv,
                    oc = obj_code,
                    ic = idx_code,
                    val = value,
                    wb = wb
                )
            }
            _ => {
                self.errors.push("invalid assignment target".to_string());
                "JsVal::Undef".to_string()
            }
        }
    }

    fn write_back(&mut self, target: &JsExpr, val: &str) -> String {
        match target {
            JsExpr::Ident(name) => format!("__v_{} = {}.clone();", rname(name), val),
            JsExpr::Member { obj, prop } => {
                let obj_code = self.emit_expr(obj);
                let id = self.new_tmp();
                let w = format!("__wb{}", id);
                let inner = self.write_back(obj, &w);
                format!(
                    "{{ let mut {w} = {oc}; js_set_member(&mut {w}, &JsVal::Str({key}.to_string()), {val}.clone()); {inner} }}",
                    w = w,
                    oc = obj_code,
                    key = rust_string(prop),
                    val = val,
                    inner = inner
                )
            }
            JsExpr::Index { obj, index } => {
                let obj_code = self.emit_expr(obj);
                let idx_code = self.emit_expr(index);
                let id = self.new_tmp();
                let w = format!("__wb{}", id);
                let inner = self.write_back(obj, &w);
                format!(
                    "{{ let mut {w} = {oc}; js_set_member(&mut {w}, &{ic}, {val}.clone()); {inner} }}",
                    w = w,
                    oc = obj_code,
                    ic = idx_code,
                    val = val,
                    inner = inner
                )
            }
            _ => String::new(),
        }
    }
}
