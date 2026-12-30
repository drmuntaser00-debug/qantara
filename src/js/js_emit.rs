//! Emit plain JavaScript from the parsed AST (v0.26.0).
//!
//! Used by `strip_types` (TypeScript -> JavaScript) so `verify` and the TS
//! fixture tests can run the program with Node.js. Type-only constructs are
//! already gone from the AST (interfaces/types ignored, enums lowered to
//! const objects), so the output is valid plain JavaScript.

use super::ast::*;

pub fn emit(stmts: &[JsStmt]) -> String {
    let mut g = Gen {
        out: String::new(),
        indent: 0,
    };
    g.stmts(stmts);
    g.out
}

struct Gen {
    out: String,
    indent: usize,
}

fn is_ident_name(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_alphabetic() || c == '_' || c == '$' => {}
        _ => return false,
    }
    chars.all(|c| c.is_alphanumeric() || c == '_' || c == '$')
}

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn template_text(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '`' => out.push_str("\\`"),
            '$' => out.push_str("\\$"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

fn prop_name(k: &str) -> String {
    if is_ident_name(k) || (!k.is_empty() && k.chars().all(|c| c.is_ascii_digit())) {
        k.to_string()
    } else {
        quote(k)
    }
}

fn property_key_text(k: &str) -> String {
    if is_ident_name(k) {
        k.to_string()
    } else {
        quote(k)
    }
}

impl Gen {
    fn line(&mut self, s: &str) {
        for _ in 0..self.indent {
            self.out.push_str("  ");
        }
        self.out.push_str(s);
        self.out.push('\n');
    }

    fn stmts(&mut self, stmts: &[JsStmt]) {
        for s in stmts {
            self.stmt(s);
        }
    }

    fn stmt(&mut self, s: &JsStmt) {
        match s {
            JsStmt::VarDecl { name, init, .. } => match init {
                Some(e) => self.line(&format!("let {} = {};", name, self.expr(e))),
                None => self.line(&format!("let {};", name)),
            },
            JsStmt::FuncDecl {
                name,
                params,
                rest,
                body,
                ..
            } => {
                let mut ps = params.clone();
                if let Some(r) = rest {
                    ps.push(format!("...{}", r));
                }
                self.line(&format!("function {}({}) {{", name, ps.join(", ")));
                self.indent += 1;
                self.stmts(body);
                self.indent -= 1;
                self.line("}");
            }
            JsStmt::ClassDecl {
                name,
                parent,
                fields,
                methods,
                ..
            } => {
                let head = match parent {
                    Some(p) => format!("class {} extends {} {{", name, p),
                    None => format!("class {} {{", name),
                };
                self.line(&head);
                self.indent += 1;
                for (fname, fexpr) in fields {
                    self.line(&format!("{} = {};", fname, self.expr(fexpr)));
                }
                for m in methods {
                    let mut ps = m.params.clone();
                    if let Some(r) = &m.rest {
                        ps.push(format!("...{}", r));
                    }
                    let acc_prefix = match m.accessor {
                        Accessor::Get => "get ",
                        Accessor::Set => "set ",
                        Accessor::None => "",
                    };
                    let prefix = if m.is_static { "static " } else { "" };
                    self.line(&format!(
                        "{}{}{}({}) {{",
                        prefix,
                        acc_prefix,
                        m.name,
                        ps.join(", ")
                    ));
                    self.indent += 1;
                    self.stmts(&m.body);
                    self.indent -= 1;
                    self.line("}");
                }
                self.indent -= 1;
                self.line("}");
            }
            JsStmt::ExprStmt(e) => {
                let x = self.expr(e);
                self.line(&format!("{};", x));
            }
            JsStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                let c = self.expr(cond);
                self.line(&format!("if ({}) {{", c));
                self.indent += 1;
                self.stmts(then_body);
                self.indent -= 1;
                if else_body.is_empty() {
                    self.line("}");
                } else {
                    self.line("} else {");
                    self.indent += 1;
                    self.stmts(else_body);
                    self.indent -= 1;
                    self.line("}");
                }
            }
            JsStmt::While { cond, body } => {
                let c = self.expr(cond);
                self.line(&format!("while ({}) {{", c));
                self.indent += 1;
                self.stmts(body);
                self.indent -= 1;
                self.line("}");
            }
            JsStmt::For {
                init,
                cond,
                step,
                body,
            } => {
                let init_s = match init {
                    Some(i) => self.stmt_inline(i),
                    None => String::new(),
                };
                let cond_s = match cond {
                    Some(c) => self.expr(c),
                    None => String::new(),
                };
                let step_s = match step {
                    Some(st) => self.expr(st),
                    None => String::new(),
                };
                self.line(&format!("for ({}; {}; {}) {{", init_s, cond_s, step_s));
                self.indent += 1;
                self.stmts(body);
                self.indent -= 1;
                self.line("}");
            }
            JsStmt::ForOf { name, iter, body } => {
                let it = self.expr(iter);
                self.line(&format!("for (const {} of {}) {{", name, it));
                self.indent += 1;
                self.stmts(body);
                self.indent -= 1;
                self.line("}");
            }
            JsStmt::ForIn { name, obj, body } => {
                let o = self.expr(obj);
                self.line(&format!("for (const {} in {}) {{", name, o));
                self.indent += 1;
                self.stmts(body);
                self.indent -= 1;
                self.line("}");
            }
            JsStmt::DoWhile { body, cond } => {
                self.line("do {");
                self.indent += 1;
                self.stmts(body);
                self.indent -= 1;
                let c = self.expr(cond);
                self.line(&format!("}} while ({});", c));
            }
            JsStmt::Switch { disc, cases } => {
                let d = self.expr(disc);
                self.line(&format!("switch ({}) {{", d));
                self.indent += 1;
                for c in cases {
                    match &c.test {
                        Some(t) => {
                            let ts = self.expr(t);
                            self.line(&format!("case {}:", ts));
                        }
                        None => self.line("default:"),
                    }
                    self.indent += 1;
                    self.stmts(&c.body);
                    self.indent -= 1;
                }
                self.indent -= 1;
                self.line("}");
            }
            JsStmt::Try {
                body,
                catch_name,
                catch_body,
                finally_body,
            } => {
                self.line("try {");
                self.indent += 1;
                self.stmts(body);
                self.indent -= 1;
                let has_catch = catch_name.is_some() || !catch_body.is_empty();
                if has_catch {
                    match catch_name {
                        Some(n) => self.line(&format!("}} catch ({}) {{", n)),
                        None => self.line("} catch {"),
                    }
                    self.indent += 1;
                    self.stmts(catch_body);
                    self.indent -= 1;
                }
                if !finally_body.is_empty() {
                    self.line("} finally {");
                    self.indent += 1;
                    self.stmts(finally_body);
                    self.indent -= 1;
                }
                self.line("}");
            }
            JsStmt::Throw(e) => {
                let x = self.expr(e);
                self.line(&format!("throw {};", x));
            }
            JsStmt::Return(v) => match v {
                Some(e) => {
                    let x = self.expr(e);
                    self.line(&format!("return {};", x));
                }
                None => self.line("return;"),
            },
            JsStmt::Break => self.line("break;"),
            JsStmt::Continue => self.line("continue;"),
            JsStmt::Block(b) => {
                self.line("{");
                self.indent += 1;
                self.stmts(b);
                self.indent -= 1;
                self.line("}");
            }
            JsStmt::Empty => self.line(";"),
        }
    }

    fn stmt_inline(&self, s: &JsStmt) -> String {
        match s {
            JsStmt::VarDecl { name, init, .. } => match init {
                Some(e) => format!("let {} = {}", name, self.expr(e)),
                None => format!("let {}", name),
            },
            JsStmt::ExprStmt(e) => self.expr(e),
            JsStmt::Empty => String::new(),
            _ => String::new(),
        }
    }

    fn expr(&self, e: &JsExpr) -> String {
        match e {
            JsExpr::Num(n) => {
                if n.is_nan() {
                    "NaN".to_string()
                } else if n.is_infinite() {
                    if *n > 0.0 {
                        "Infinity".to_string()
                    } else {
                        "-Infinity".to_string()
                    }
                } else if *n == 0.0 && n.is_sign_negative() {
                    "-0".to_string()
                } else {
                    format!("{:?}", n)
                }
            }
            JsExpr::Str(s) => quote(s),
            JsExpr::Bool(b) => {
                if *b {
                    "true".to_string()
                } else {
                    "false".to_string()
                }
            }
            JsExpr::Null => "null".to_string(),
            JsExpr::Undef => "undefined".to_string(),
            JsExpr::Ident(name) => name.clone(),
            JsExpr::Template(parts) => {
                let mut out = String::from("`");
                for p in parts {
                    match p {
                        TplPart::Text(t) => out.push_str(&template_text(t)),
                        TplPart::Expr(x) => {
                            out.push_str("${");
                            out.push_str(&self.expr(x));
                            out.push('}');
                        }
                    }
                }
                out.push('`');
                out
            }
            JsExpr::Array(items) => {
                let parts: Vec<String> = items.iter().map(|x| self.expr(x)).collect();
                format!("[{}]", parts.join(", "))
            }
            JsExpr::Object(items) => {
                let mut parts: Vec<String> = Vec::new();
                for it in items {
                    match it {
                        ObjItem::Prop(k, v) => {
                            let accessor = if k.starts_with("__qget_") {
                                Some(("get", &k[7..]))
                            } else if k.starts_with("__qset_") {
                                Some(("set", &k[7..]))
                            } else {
                                None
                            };
                            if let (Some((kind, name)), JsExpr::Func { params, rest, body, .. }) =
                                (accessor, v)
                            {
                                let mut ps = params.clone();
                                if let Some(r) = rest {
                                    ps.push(format!("...{}", r));
                                }
                                let mut g = Gen {
                                    out: String::new(),
                                    indent: self.indent + 1,
                                };
                                g.stmts(body);
                                let pad = "  ".repeat(self.indent);
                                parts.push(format!(
                                    "{} {}({}) {{\n{}{}}}",
                                    kind,
                                    property_key_text(name),
                                    ps.join(", "),
                                    g.out,
                                    pad
                                ));
                            } else {
                                parts.push(format!("{}: {}", prop_name(k), self.expr(v)));
                            }
                        }
                        ObjItem::Spread(x) => {
                            parts.push(format!("...{}", self.expr(x)));
                        }
                    }
                }
                format!("{{{}}}", parts.join(", "))
            }
            JsExpr::Unary { op, expr } => {
                if *op == UnOp::TypeOf {
                    return format!("(typeof {})", self.expr(expr));
                }
                let o = match op {
                    UnOp::Neg => "-",
                    UnOp::Not => "!",
                    UnOp::Plus => "+",
                    UnOp::BitNot => "~",
                    UnOp::TypeOf => "typeof ",
                };
                format!("({}{})", o, self.expr(expr))
            }
            JsExpr::Binary { op, left, right } => {
                let o = match op {
                    BinOp::Add => "+",
                    BinOp::Sub => "-",
                    BinOp::Mul => "*",
                    BinOp::Div => "/",
                    BinOp::Rem => "%",
                    BinOp::Pow => "**",
                    BinOp::Eq => "==",
                    BinOp::Ne => "!=",
                    BinOp::StrictEq => "===",
                    BinOp::StrictNe => "!==",
                    BinOp::Lt => "<",
                    BinOp::Le => "<=",
                    BinOp::Gt => ">",
                    BinOp::Ge => ">=",
                    BinOp::InstanceOf => "instanceof",
                    BinOp::BitAnd => "&",
                    BinOp::BitOr => "|",
                    BinOp::BitXor => "^",
                    BinOp::Shl => "<<",
                    BinOp::Shr => ">>",
                    BinOp::UShr => ">>>",
                };
                format!("({} {} {})", self.expr(left), o, self.expr(right))
            }
            JsExpr::Logical { op, left, right } => {
                let o = match op {
                    LogOp::And => "&&",
                    LogOp::Or => "||",
                };
                format!("({} {} {})", self.expr(left), o, self.expr(right))
            }
            JsExpr::Cond {
                cond,
                then_e,
                else_e,
            } => format!(
                "({} ? {} : {})",
                self.expr(cond),
                self.expr(then_e),
                self.expr(else_e)
            ),
            JsExpr::Update {
                inc,
                prefix,
                target,
            } => {
                let o = if *inc { "++" } else { "--" };
                if *prefix {
                    format!("({}{})", o, self.expr(target))
                } else {
                    format!("({}{})", self.expr(target), o)
                }
            }
            JsExpr::Assign { op, target, value } => {
                let o = match op {
                    AssignOp::Assign => "=",
                    AssignOp::Add => "+=",
                    AssignOp::Sub => "-=",
                    AssignOp::Mul => "*=",
                    AssignOp::Div => "/=",
                    AssignOp::Rem => "%=",
                };
                format!("({} {} {})", self.expr(target), o, self.expr(value))
            }
            JsExpr::Call { callee, args, .. } => {
                let parts: Vec<String> = args.iter().map(|a| self.expr(a)).collect();
                format!("{}({})", self.expr(callee), parts.join(", "))
            }
            JsExpr::New { callee, args, .. } => {
                let parts: Vec<String> = args.iter().map(|a| self.expr(a)).collect();
                format!("new {}({})", self.expr(callee), parts.join(", "))
            }
            JsExpr::Member { obj, prop } => {
                if is_ident_name(prop) {
                    format!("{}.{}", self.expr(obj), prop)
                } else {
                    format!("{}[{}]", self.expr(obj), quote(prop))
                }
            }
            JsExpr::Index { obj, index } => {
                format!("{}[{}]", self.expr(obj), self.expr(index))
            }
            JsExpr::Arrow { params, rest, body } => {
                let mut ps = params.clone();
                if let Some(r) = rest {
                    ps.push(format!("...{}", r));
                }
                let plist = ps.join(", ");
                match body {
                    ArrowBody::Expr(x) => format!("({}) => ({})", plist, self.expr(x)),
                    ArrowBody::Block(b) => {
                        let mut g = Gen {
                            out: String::new(),
                            indent: self.indent + 1,
                        };
                        g.stmts(b);
                        let pad = "  ".repeat(self.indent);
                        format!("({}) => {{\n{}{}}}", plist, g.out, pad)
                    }
                }
            }
            JsExpr::Func {
                name,
                params,
                rest,
                body,
            } => {
                let mut ps = params.clone();
                if let Some(r) = rest {
                    ps.push(format!("...{}", r));
                }
                let fname = match name {
                    Some(n) => format!(" {}", n),
                    None => String::new(),
                };
                let mut g = Gen {
                    out: String::new(),
                    indent: self.indent + 1,
                };
                g.stmts(body);
                let pad = "  ".repeat(self.indent);
                format!("function{}({}) {{\n{}{}}}", fname, ps.join(", "), g.out, pad)
            }
            JsExpr::Delete(inner) => {
                format!("(delete ({}))", self.expr(inner))
            }
            JsExpr::FnRef { .. } => "undefined".to_string(),
            JsExpr::Spread(inner) => format!("...{}", self.expr(inner)),
        }
    }
}
