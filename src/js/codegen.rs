//! JavaScript (subset) → standalone Rust codegen (v0.25.0).
//!
//! Every JavaScript value is represented by the generated `JsVal` runtime
//! enum, so the generated program follows JavaScript semantics. Functions
//! and arrows become entries of a generated function table; closures are
//! `JsVal::Fn` values carrying the captured free variables. Classes become
//! constructor functions that build a plain object (`Rc<RefCell<..>>`) and
//! attach method closures. Exceptions use unwinding with a tiny marker
//! payload, so `throw`/`try`/`catch`/`finally` work through any call depth.

use std::collections::{HashMap, HashSet};

use super::ast::*;

const RUNTIME: &str = include_str!("runtime.txt");

const BUILTINS: &[&str] = &[
    "console",
    "Math",
    "JSON",
    "Object",
    "Array",
    "Number",
    "String",
    "Boolean",
    "parseInt",
    "parseFloat",
    "isNaN",
    "isFinite",
    "Error",
    "TypeError",
    "RangeError",
    "undefined",
];

#[derive(Clone)]
struct FnDef {
    params: Vec<String>,
    rest: Option<String>,
    body: Vec<JsStmt>,
    free: Vec<String>,
    extra_used: HashSet<String>,
    extra_edges: Vec<usize>,
    is_ctor: bool,
}

#[derive(Clone)]
struct ClassShape {
    fields: Vec<(String, JsExpr)>,
    inst_methods: Vec<JsMethod>,
    ctor: Option<JsMethod>,
    statics: Vec<JsMethod>,
}

struct Lower {
    defs: Vec<FnDef>,
    fn_ids: HashMap<String, usize>,
    class_ids: HashMap<String, usize>,
    class_shapes: HashMap<String, ClassShape>,
    class_fields: HashMap<usize, Vec<(String, JsExpr)>>,
    class_attached: HashMap<usize, Vec<(String, usize)>>,
    class_chains_id: HashMap<usize, Vec<String>>,
    class_chains_name: HashMap<String, Vec<String>>,
    errors: Vec<String>,
    declared: HashSet<String>,
}

struct Walk {
    locals: HashSet<String>,
    used: HashSet<String>,
    edges: Vec<usize>,
}

fn collect_locals(stmts: &[JsStmt], out: &mut HashSet<String>) {
    for s in stmts {
        match s {
            JsStmt::VarDecl { name, .. } => {
                out.insert(name.clone());
            }
            JsStmt::FuncDecl { name, .. } => {
                out.insert(name.clone());
            }
            JsStmt::ClassDecl { name, .. } => {
                out.insert(name.clone());
            }
            JsStmt::If {
                then_body,
                else_body,
                ..
            } => {
                collect_locals(then_body, out);
                collect_locals(else_body, out);
            }
            JsStmt::While { body, .. } => collect_locals(body, out),
            JsStmt::For { init, body, .. } => {
                if let Some(i) = init {
                    collect_locals(std::slice::from_ref(i.as_ref()), out);
                }
                collect_locals(body, out);
            }
            JsStmt::ForOf { name, body, .. } => {
                out.insert(name.clone());
                collect_locals(body, out);
            }
            JsStmt::ForIn { name, body, .. } => {
                out.insert(name.clone());
                collect_locals(body, out);
            }
            JsStmt::DoWhile { body, .. } => collect_locals(body, out),
            JsStmt::Switch { cases, .. } => {
                for c in cases {
                    collect_locals(&c.body, out);
                }
            }
            JsStmt::Try {
                body,
                catch_name,
                catch_body,
                finally_body,
            } => {
                if let Some(n) = catch_name {
                    out.insert(n.clone());
                }
                collect_locals(body, out);
                collect_locals(catch_body, out);
                collect_locals(finally_body, out);
            }
            JsStmt::Block(b) => collect_locals(b, out),
            _ => {}
        }
    }
}

impl Walk {
    fn ident(&mut self, name: &str, fn_ids: &HashMap<String, usize>) {
        if BUILTINS.contains(&name) {
            return;
        }
        if fn_ids.contains_key(name) {
            return;
        }
        if self.locals.contains(name) {
            return;
        }
        self.used.insert(name.to_string());
    }

    fn expr(
        &mut self,
        e: &JsExpr,
        fn_ids: &HashMap<String, usize>,
        class_ids: &HashMap<String, usize>,
    ) {
        match e {
            JsExpr::Ident(name) => self.ident(name, fn_ids),
            JsExpr::Template(parts) => {
                for p in parts {
                    if let TplPart::Expr(x) = p {
                        self.expr(x, fn_ids, class_ids);
                    }
                }
            }
            JsExpr::Array(items) => {
                for x in items {
                    self.expr(x, fn_ids, class_ids);
                }
            }
            JsExpr::Object(items) => {
                for it in items {
                    match it {
                        ObjItem::Prop(_, x) => self.expr(x, fn_ids, class_ids),
                        ObjItem::Spread(x) => self.expr(x, fn_ids, class_ids),
                    }
                }
            }
            JsExpr::Unary { expr, .. } => self.expr(expr, fn_ids, class_ids),
            JsExpr::Update { target, .. } => self.expr(target, fn_ids, class_ids),
            JsExpr::Binary { left, right, .. } => {
                self.expr(left, fn_ids, class_ids);
                self.expr(right, fn_ids, class_ids);
            }
            JsExpr::Logical { left, right, .. } => {
                self.expr(left, fn_ids, class_ids);
                self.expr(right, fn_ids, class_ids);
            }
            JsExpr::Cond {
                cond,
                then_e,
                else_e,
            } => {
                self.expr(cond, fn_ids, class_ids);
                self.expr(then_e, fn_ids, class_ids);
                self.expr(else_e, fn_ids, class_ids);
            }
            JsExpr::Assign { target, value, .. } => {
                self.expr(target, fn_ids, class_ids);
                self.expr(value, fn_ids, class_ids);
            }
            JsExpr::Call { callee, args, .. } => {
                match &**callee {
                    JsExpr::Ident(name) => {
                        if let Some(&id) = fn_ids.get(name) {
                            self.edges.push(id);
                        } else {
                            self.ident(name, fn_ids);
                        }
                    }
                    other => self.expr(other, fn_ids, class_ids),
                }
                for a in args {
                    self.expr(a, fn_ids, class_ids);
                }
            }
            JsExpr::New { callee, args, .. } => {
                if let JsExpr::Ident(name) = &**callee {
                    if let Some(&id) = class_ids.get(name) {
                        self.edges.push(id);
                    }
                }
                for a in args {
                    self.expr(a, fn_ids, class_ids);
                }
            }
            JsExpr::Member { obj, .. } => self.expr(obj, fn_ids, class_ids),
            JsExpr::Index { obj, index } => {
                self.expr(obj, fn_ids, class_ids);
                self.expr(index, fn_ids, class_ids);
            }
            JsExpr::Arrow { body, .. } => match body {
                ArrowBody::Expr(x) => self.expr(x, fn_ids, class_ids),
                ArrowBody::Block(b) => self.stmts(b, fn_ids, class_ids),
            },
            JsExpr::Func { body, .. } => self.stmts(body, fn_ids, class_ids),
            JsExpr::Delete(inner) => self.expr(inner, fn_ids, class_ids),
            JsExpr::FnRef { id } => self.edges.push(*id),
            JsExpr::Spread(inner) => self.expr(inner, fn_ids, class_ids),
            _ => {}
        }
    }

    fn stmts(
        &mut self,
        stmts: &[JsStmt],
        fn_ids: &HashMap<String, usize>,
        class_ids: &HashMap<String, usize>,
    ) {
        for s in stmts {
            self.stmt(s, fn_ids, class_ids);
        }
    }

    fn stmt(
        &mut self,
        s: &JsStmt,
        fn_ids: &HashMap<String, usize>,
        class_ids: &HashMap<String, usize>,
    ) {
        match s {
            JsStmt::VarDecl { init, .. } => {
                if let Some(e) = init {
                    self.expr(e, fn_ids, class_ids);
                }
            }
            JsStmt::FuncDecl { .. } => {}
            JsStmt::ClassDecl { .. } => {}
            JsStmt::ExprStmt(e) => self.expr(e, fn_ids, class_ids),
            JsStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                self.expr(cond, fn_ids, class_ids);
                self.stmts(then_body, fn_ids, class_ids);
                self.stmts(else_body, fn_ids, class_ids);
            }
            JsStmt::While { cond, body } => {
                self.expr(cond, fn_ids, class_ids);
                self.stmts(body, fn_ids, class_ids);
            }
            JsStmt::For {
                init,
                cond,
                step,
                body,
            } => {
                if let Some(i) = init {
                    self.stmt(i, fn_ids, class_ids);
                }
                if let Some(c) = cond {
                    self.expr(c, fn_ids, class_ids);
                }
                if let Some(st) = step {
                    self.expr(st, fn_ids, class_ids);
                }
                self.stmts(body, fn_ids, class_ids);
            }
            JsStmt::ForOf { iter, body, .. } => {
                self.expr(iter, fn_ids, class_ids);
                self.stmts(body, fn_ids, class_ids);
            }
            JsStmt::ForIn { obj, body, .. } => {
                self.expr(obj, fn_ids, class_ids);
                self.stmts(body, fn_ids, class_ids);
            }
            JsStmt::DoWhile { body, cond } => {
                self.stmts(body, fn_ids, class_ids);
                self.expr(cond, fn_ids, class_ids);
            }
            JsStmt::Switch { disc, cases } => {
                self.expr(disc, fn_ids, class_ids);
                for c in cases {
                    if let Some(t) = &c.test {
                        self.expr(t, fn_ids, class_ids);
                    }
                    self.stmts(&c.body, fn_ids, class_ids);
                }
            }
            JsStmt::Try {
                body,
                catch_body,
                finally_body,
                ..
            } => {
                self.stmts(body, fn_ids, class_ids);
                self.stmts(catch_body, fn_ids, class_ids);
                self.stmts(finally_body, fn_ids, class_ids);
            }
            JsStmt::Throw(e) => self.expr(e, fn_ids, class_ids),
            JsStmt::Return(v) => {
                if let Some(e) = v {
                    self.expr(e, fn_ids, class_ids);
                }
            }
            JsStmt::Block(b) => self.stmts(b, fn_ids, class_ids),
            _ => {}
        }
    }
}

fn compute_free(
    defs: &mut Vec<FnDef>,
    fn_ids: &HashMap<String, usize>,
    class_ids: &HashMap<String, usize>,
) {
    let n = defs.len();
    let mut frees: Vec<HashSet<String>> = vec![HashSet::new(); n];
    let mut localsv: Vec<HashSet<String>> = vec![HashSet::new(); n];
    let mut edgesv: Vec<Vec<usize>> = vec![Vec::new(); n];
    for i in 0..n {
        let mut w = Walk {
            locals: HashSet::new(),
            used: HashSet::new(),
            edges: Vec::new(),
        };
        for p in defs[i].params.iter() {
            w.locals.insert(p.clone());
        }
        if let Some(r) = &defs[i].rest {
            w.locals.insert(r.clone());
        }
        collect_locals(&defs[i].body, &mut w.locals);
        w.stmts(&defs[i].body, fn_ids, class_ids);
        for u in defs[i].extra_used.iter() {
            if !w.locals.contains(u) && !BUILTINS.contains(&u.as_str()) && !fn_ids.contains_key(u)
            {
                w.used.insert(u.clone());
            }
        }
        edgesv[i].extend(defs[i].extra_edges.iter().cloned());
        edgesv[i].extend(w.edges.iter().cloned());
        localsv[i] = w.locals;
        frees[i] = w.used;
    }
    loop {
        let mut changed = false;
        for i in 0..n {
            let mut add: Vec<String> = Vec::new();
            for &j in edgesv[i].iter() {
                if j >= n {
                    continue;
                }
                let fj = frees[j].clone();
                for v in fj {
                    if !localsv[i].contains(&v) && !frees[i].contains(&v) {
                        add.push(v);
                    }
                }
            }
            for v in add {
                if frees[i].insert(v) {
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    for i in 0..n {
        let mut v: Vec<String> = frees[i].iter().cloned().collect();
        v.sort();
        defs[i].free = v;
    }
}

impl Lower {
    fn new_def(&mut self) -> usize {
        let id = self.defs.len();
        self.defs.push(FnDef {
            params: Vec::new(),
            rest: None,
            body: Vec::new(),
            free: Vec::new(),
            extra_used: HashSet::new(),
            extra_edges: Vec::new(),
            is_ctor: false,
        });
        id
    }

    fn note_params(&mut self, params: &[String], rest: &Option<String>) {
        for p in params {
            self.declared.insert(p.clone());
        }
        if let Some(r) = rest {
            self.declared.insert(r.clone());
        }
    }

    fn lower_stmts(&mut self, stmts: &[JsStmt]) -> Vec<JsStmt> {
        let mut out = Vec::new();
        for s in stmts {
            out.push(self.lower_stmt(s));
        }
        out
    }

    fn lower_stmt(&mut self, s: &JsStmt) -> JsStmt {
        match s {
            JsStmt::VarDecl {
                name,
                init,
                line,
                col,
            } => {
                self.declared.insert(name.clone());
                JsStmt::VarDecl {
                    name: name.clone(),
                    init: init.as_ref().map(|e| self.lower_expr(e)),
                    line: *line,
                    col: *col,
                }
            }
            JsStmt::FuncDecl {
                name,
                params,
                rest,
                body,
                line,
                col,
            } => {
                self.note_params(params, rest);
                let id = self.new_def();
                self.fn_ids.insert(name.clone(), id);
                let lb = self.lower_stmts(body);
                let mut d = self.defs[id].clone();
                d.params = params.clone();
                d.rest = rest.clone();
                d.body = lb.clone();
                self.defs[id] = d;
                JsStmt::FuncDecl {
                    name: name.clone(),
                    params: params.clone(),
                    rest: rest.clone(),
                    body: lb,
                    line: *line,
                    col: *col,
                }
            }
            JsStmt::ClassDecl {
                name,
                parent,
                fields,
                methods,
                line,
                col,
            } => self.lower_class(name, parent.as_deref(), fields, methods, *line, *col),
            JsStmt::ExprStmt(e) => JsStmt::ExprStmt(self.lower_expr(e)),
            JsStmt::If {
                cond,
                then_body,
                else_body,
            } => JsStmt::If {
                cond: self.lower_expr(cond),
                then_body: self.lower_stmts(then_body),
                else_body: self.lower_stmts(else_body),
            },
            JsStmt::While { cond, body } => JsStmt::While {
                cond: self.lower_expr(cond),
                body: self.lower_stmts(body),
            },
            JsStmt::For {
                init,
                cond,
                step,
                body,
            } => JsStmt::For {
                init: init.as_ref().map(|i| Box::new(self.lower_stmt(i))),
                cond: cond.as_ref().map(|c| self.lower_expr(c)),
                step: step.as_ref().map(|c| self.lower_expr(c)),
                body: self.lower_stmts(body),
            },
            JsStmt::ForOf { name, iter, body } => JsStmt::ForOf {
                name: name.clone(),
                iter: self.lower_expr(iter),
                body: self.lower_stmts(body),
            },
            JsStmt::ForIn { name, obj, body } => JsStmt::ForIn {
                name: name.clone(),
                obj: self.lower_expr(obj),
                body: self.lower_stmts(body),
            },
            JsStmt::DoWhile { body, cond } => JsStmt::DoWhile {
                body: self.lower_stmts(body),
                cond: self.lower_expr(cond),
            },
            JsStmt::Switch { disc, cases } => JsStmt::Switch {
                disc: self.lower_expr(disc),
                cases: cases
                    .iter()
                    .map(|c| JsCase {
                        test: c.test.as_ref().map(|t| self.lower_expr(t)),
                        body: self.lower_stmts(&c.body),
                    })
                    .collect(),
            },
            JsStmt::Try {
                body,
                catch_name,
                catch_body,
                finally_body,
            } => JsStmt::Try {
                body: self.lower_stmts(body),
                catch_name: catch_name.clone(),
                catch_body: self.lower_stmts(catch_body),
                finally_body: self.lower_stmts(finally_body),
            },
            JsStmt::Throw(e) => JsStmt::Throw(self.lower_expr(e)),
            JsStmt::Return(v) => JsStmt::Return(v.as_ref().map(|e| self.lower_expr(e))),
            JsStmt::Block(b) => JsStmt::Block(self.lower_stmts(b)),
            JsStmt::Break => JsStmt::Break,
            JsStmt::Continue => JsStmt::Continue,
            JsStmt::Empty => JsStmt::Empty,
        }
    }

    fn lower_expr(&mut self, e: &JsExpr) -> JsExpr {
        match e {
            JsExpr::Num(n) => JsExpr::Num(*n),
            JsExpr::Str(s) => JsExpr::Str(s.clone()),
            JsExpr::Bool(b) => JsExpr::Bool(*b),
            JsExpr::Null => JsExpr::Null,
            JsExpr::Undef => JsExpr::Undef,
            JsExpr::Ident(s) => JsExpr::Ident(s.clone()),
            JsExpr::Template(parts) => JsExpr::Template(
                parts
                    .iter()
                    .map(|p| match p {
                        TplPart::Text(t) => TplPart::Text(t.clone()),
                        TplPart::Expr(x) => TplPart::Expr(self.lower_expr(x)),
                    })
                    .collect(),
            ),
            JsExpr::Array(items) => {
                JsExpr::Array(items.iter().map(|x| self.lower_expr(x)).collect())
            }
            JsExpr::Object(items) => JsExpr::Object(
                items
                    .iter()
                    .map(|it| match it {
                        ObjItem::Prop(k, x) => ObjItem::Prop(k.clone(), self.lower_expr(x)),
                        ObjItem::Spread(x) => ObjItem::Spread(self.lower_expr(x)),
                    })
                    .collect(),
            ),
            JsExpr::Unary { op, expr } => JsExpr::Unary {
                op: *op,
                expr: Box::new(self.lower_expr(expr)),
            },
            JsExpr::Binary { op, left, right } => JsExpr::Binary {
                op: *op,
                left: Box::new(self.lower_expr(left)),
                right: Box::new(self.lower_expr(right)),
            },
            JsExpr::Logical { op, left, right } => JsExpr::Logical {
                op: *op,
                left: Box::new(self.lower_expr(left)),
                right: Box::new(self.lower_expr(right)),
            },
            JsExpr::Cond {
                cond,
                then_e,
                else_e,
            } => JsExpr::Cond {
                cond: Box::new(self.lower_expr(cond)),
                then_e: Box::new(self.lower_expr(then_e)),
                else_e: Box::new(self.lower_expr(else_e)),
            },
            JsExpr::Update {
                inc,
                prefix,
                target,
            } => JsExpr::Update {
                inc: *inc,
                prefix: *prefix,
                target: Box::new(self.lower_expr(target)),
            },
            JsExpr::Assign { op, target, value } => JsExpr::Assign {
                op: *op,
                target: Box::new(self.lower_expr(target)),
                value: Box::new(self.lower_expr(value)),
            },
            JsExpr::Call {
                callee,
                args,
                line,
                col,
            } => JsExpr::Call {
                callee: Box::new(self.lower_expr(callee)),
                args: args.iter().map(|a| self.lower_expr(a)).collect(),
                line: *line,
                col: *col,
            },
            JsExpr::New {
                callee,
                args,
                line,
                col,
            } => JsExpr::New {
                callee: Box::new(self.lower_expr(callee)),
                args: args.iter().map(|a| self.lower_expr(a)).collect(),
                line: *line,
                col: *col,
            },
            JsExpr::Member { obj, prop } => JsExpr::Member {
                obj: Box::new(self.lower_expr(obj)),
                prop: prop.clone(),
            },
            JsExpr::Index { obj, index } => JsExpr::Index {
                obj: Box::new(self.lower_expr(obj)),
                index: Box::new(self.lower_expr(index)),
            },
            JsExpr::Arrow { params, rest, body } => {
                self.note_params(params, rest);
                let id = self.new_def();
                let body_stmts = match body {
                    ArrowBody::Expr(x) => vec![JsStmt::Return(Some((**x).clone()))],
                    ArrowBody::Block(b) => b.clone(),
                };
                let lb = self.lower_stmts(&body_stmts);
                let mut d = self.defs[id].clone();
                d.params = params.clone();
                d.rest = rest.clone();
                d.body = lb;
                self.defs[id] = d;
                JsExpr::FnRef { id }
            }
            JsExpr::Func {
                name,
                params,
                rest,
                body,
            } => {
                self.note_params(params, rest);
                let id = self.new_def();
                let lb = self.lower_stmts(body);
                let mut d = self.defs[id].clone();
                d.params = params.clone();
                d.rest = rest.clone();
                d.body = lb;
                self.defs[id] = d;
                let _ = name;
                JsExpr::FnRef { id }
            }
            JsExpr::Delete(inner) => JsExpr::Delete(Box::new(self.lower_expr(inner))),
            JsExpr::FnRef { id } => JsExpr::FnRef { id: *id },
            JsExpr::Spread(inner) => JsExpr::Spread(Box::new(self.lower_expr(inner))),
        }
    }

    fn lower_class(
        &mut self,
        name: &str,
        parent: Option<&str>,
        fields: &[(String, JsExpr)],
        methods: &[JsMethod],
        line: usize,
        col: usize,
    ) -> JsStmt {
        self.declared.insert(name.to_string());
        let mut shape = ClassShape {
            fields: Vec::new(),
            inst_methods: Vec::new(),
            ctor: None,
            statics: Vec::new(),
        };
        if let Some(p) = parent {
            let pshape = self.class_shapes.get(p).cloned();
            match pshape {
                Some(ps) => {
                    shape.fields = ps.fields.clone();
                    shape.inst_methods = ps.inst_methods.clone();
                    shape.ctor = ps.ctor.clone();
                }
                None => self
                    .errors
                    .push(format!("unknown parent class '{}'", p)),
            }
        }
        for (fname, fexpr) in fields {
            let mut found = false;
            for f in shape.fields.iter_mut() {
                if f.0 == *fname {
                    f.1 = fexpr.clone();
                    found = true;
                    break;
                }
            }
            if !found {
                shape.fields.push((fname.clone(), fexpr.clone()));
            }
        }
        let mut own_ctor: Option<JsMethod> = None;
        for m in methods {
            if m.is_static {
                let mut found = false;
                for sm in shape.statics.iter_mut() {
                    if sm.name == m.name {
                        *sm = m.clone();
                        found = true;
                        break;
                    }
                }
                if !found {
                    shape.statics.push(m.clone());
                }
                continue;
            }
            if m.name == "constructor" && m.accessor == Accessor::None {
                own_ctor = Some(m.clone());
                continue;
            }
            let mut found = false;
            for im in shape.inst_methods.iter_mut() {
                if im.name == m.name && im.accessor == m.accessor {
                    *im = m.clone();
                    found = true;
                    break;
                }
            }
            if !found {
                shape.inst_methods.push(m.clone());
            }
        }
        let eff_ctor: JsMethod = match &own_ctor {
            Some(c) => {
                let mut body: Vec<JsStmt> = Vec::new();
                if parent.is_some() {
                    if let Some(pc) = &shape.ctor {
                        body.extend(pc.body.clone());
                    }
                }
                body.extend(c.body.clone());
                JsMethod {
                    name: "constructor".to_string(),
                    params: c.params.clone(),
                    rest: c.rest.clone(),
                    body,
                    is_static: false,
                    accessor: Accessor::None,
                }
            }
            None => match &shape.ctor {
                Some(pc) => pc.clone(),
                None => JsMethod {
                    name: "constructor".to_string(),
                    params: Vec::new(),
                    rest: None,
                    body: Vec::new(),
                    is_static: false,
                    accessor: Accessor::None,
                },
            },
        };
        shape.ctor = Some(eff_ctor.clone());
        let lowered_fields: Vec<(String, JsExpr)> = shape
            .fields
            .iter()
            .map(|(n, e)| (n.clone(), self.lower_expr(e)))
            .collect();
        let mut field_used: HashSet<String> = HashSet::new();
        let mut field_edges: Vec<usize> = Vec::new();
        for (_, fe) in lowered_fields.iter() {
            let mut w = Walk {
                locals: HashSet::new(),
                used: HashSet::new(),
                edges: Vec::new(),
            };
            w.expr(fe, &self.fn_ids, &self.class_ids);
            field_used.extend(w.used);
            field_edges.extend(w.edges);
        }
        let inst = shape.inst_methods.clone();
        let mut attached: Vec<(String, usize)> = Vec::new();
        let mut method_ids: Vec<usize> = Vec::new();
        for m in inst.iter() {
            self.note_params(&m.params, &m.rest);
            let id = self.new_def();
            let lb = self.lower_stmts(&m.body);
            let mut d = self.defs[id].clone();
            d.params = m.params.clone();
            d.rest = m.rest.clone();
            d.body = lb;
            self.defs[id] = d;
            let attach_name = match m.accessor {
                Accessor::Get => format!("__qget_{}", m.name),
                Accessor::Set => format!("__qset_{}", m.name),
                Accessor::None => m.name.clone(),
            };
            attached.push((attach_name, id));
            method_ids.push(id);
        }
        self.note_params(&eff_ctor.params, &eff_ctor.rest);
        let cid = self.new_def();
        let lb = self.lower_stmts(&eff_ctor.body);
        let mut d = self.defs[cid].clone();
        d.params = eff_ctor.params.clone();
        d.rest = eff_ctor.rest.clone();
        d.body = lb;
        d.is_ctor = true;
        d.extra_used = field_used;
        d.extra_edges = method_ids;
        d.extra_edges.extend(field_edges);
        self.defs[cid] = d;
        self.class_ids.insert(name.to_string(), cid);
        self.class_fields.insert(cid, lowered_fields);
        self.class_attached.insert(cid, attached);
        let mut chain: Vec<String> = vec![name.to_string()];
        if let Some(p) = parent {
            if let Some(pc) = self.class_chains_name.get(p) {
                chain.extend(pc.clone());
            }
        }
        self.class_chains_name.insert(name.to_string(), chain.clone());
        self.class_chains_id.insert(cid, chain);
        let statics = shape.statics.clone();
        let mut static_entries: Vec<ObjItem> = vec![ObjItem::Prop(
            "__qname".to_string(),
            JsExpr::Str(name.to_string()),
        )];
        for m in statics.iter() {
            self.note_params(&m.params, &m.rest);
            let id = self.new_def();
            let lb = self.lower_stmts(&m.body);
            let mut d = self.defs[id].clone();
            d.params = m.params.clone();
            d.rest = m.rest.clone();
            d.body = lb;
            self.defs[id] = d;
            static_entries.push(ObjItem::Prop(m.name.clone(), JsExpr::FnRef { id }));
        }
        self.class_shapes.insert(name.to_string(), shape);
        JsStmt::VarDecl {
            name: name.to_string(),
            init: Some(JsExpr::Object(static_entries)),
            line,
            col,
        }
    }
}

#[derive(Clone)]
enum LoopKind {
    Plain,
    Labeled { brk: String, cont: String },
    Switch { label: String },
}

struct Gen {
    out: String,
    indent: usize,
    tmp: usize,
    fn_ids: HashMap<String, usize>,
    class_ids: HashMap<String, usize>,
    var_names: HashSet<String>,
    free: Vec<Vec<String>>,
    boxed: HashSet<String>,
    errors: Vec<String>,
    loop_stack: Vec<LoopKind>,
    try_depth: usize,
    class_fields: HashMap<usize, Vec<(String, JsExpr)>>,
    class_attached: HashMap<usize, Vec<(String, usize)>>,
    class_chains: HashMap<usize, Vec<String>>,
    defs: Vec<FnDef>,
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

thread_local! {
    static PROJECT_LINKS: std::cell::Cell<bool> = std::cell::Cell::new(false);
}

/// Project mode: emit `__qantara_fn_ids()` (function name -> dispatch id) so
/// cross-file linking can resolve imported functions.
pub fn set_project_links(v: bool) {
    PROJECT_LINKS.with(|c| c.set(v));
}

fn project_links_enabled() -> bool {
    PROJECT_LINKS.with(|c| c.get())
}

pub fn generate(stmts: &[JsStmt], label: &str) -> Result<String, Vec<String>> {
    let mut lower = Lower {
        defs: Vec::new(),
        fn_ids: HashMap::new(),
        class_ids: HashMap::new(),
        class_shapes: HashMap::new(),
        class_fields: HashMap::new(),
        class_attached: HashMap::new(),
        class_chains_id: HashMap::new(),
        class_chains_name: HashMap::new(),
        errors: Vec::new(),
        declared: HashSet::new(),
    };
    let lowered = lower.lower_stmts(stmts);
    compute_free(&mut lower.defs, &lower.fn_ids, &lower.class_ids);
    let defs_len = lower.defs.len();
    let free: Vec<Vec<String>> = lower.defs.iter().map(|d| d.free.clone()).collect();
    let mut boxed: HashSet<String> = HashSet::new();
    for d in lower.defs.iter() {
        for f in d.free.iter() {
            if f != "this" {
                boxed.insert(f.clone());
            }
        }
    }
    let mut g = Gen {
        out: String::new(),
        indent: 0,
        tmp: 0,
        fn_ids: lower.fn_ids,
        class_ids: lower.class_ids,
        var_names: lower.declared,
        free,
        boxed,
        errors: lower.errors,
        loop_stack: Vec::new(),
        try_depth: 0,
        class_fields: lower.class_fields,
        class_attached: lower.class_attached,
        class_chains: lower.class_chains_id,
        defs: lower.defs,
    };
    g.emit_header(label);
    g.indent = 0;
    g.line("fn __js_dispatch(id: usize, env: &[(String, EnvEntry)], args: &[JsVal]) -> JsVal {");
    g.indent += 1;
    g.line("match id {");
    for i in 0..defs_len {
        g.line(&format!("{} => __f_{}(env, args),", i, i));
    }
    g.line("_ => JsVal::Undef,");
    g.line("}");
    g.indent -= 1;
    g.line("}");
    g.out.push('\n');
    if project_links_enabled() {
        let mut ids: Vec<(String, usize)> = g
            .fn_ids
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        ids.sort();
        let parts: Vec<String> = ids
            .iter()
            .map(|(n, i)| format!("({}, {}usize)", rust_string(n), i))
            .collect();
        g.indent = 0;
        g.line(&format!(
            "pub fn __qantara_fn_ids() -> &'static [(&'static str, usize)] {{ &[{}] }}",
            parts.join(", ")
        ));
    }
    for i in 0..defs_len {
        g.emit_function(i);
    }
    g.indent = 0;
    g.line("fn main() {");
    g.indent += 1;
    g.line("std::panic::set_hook(Box::new(|_: &std::panic::PanicHookInfo| {}));");
    g.line("let mut __v_this: JsVal = JsVal::Undef;");
    g.emit_stmts(&lowered);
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
        self.out.push_str("#![allow(dead_code, unused_variables, unused_mut, unused_assignments, non_snake_case, unused_parens, unreachable_code, unreachable_patterns, unused_braces, unused_imports)]\n");
        self.out.push_str("// Generated by Qantara (JavaScript frontend) from ");
        let clean: String = label
            .chars()
            .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
            .collect();
        self.out.push_str(&clean);
        self.out.push_str("\n\n");
        self.out.push_str(RUNTIME);
        if !self.out.ends_with('\n') {
            self.out.push('\n');
        }
        self.out.push('\n');
    }

    fn env_expr(&mut self, fid: usize) -> String {
        let vars = if fid < self.free.len() {
            self.free[fid].clone()
        } else {
            Vec::new()
        };
        let mut parts: Vec<String> = Vec::new();
        for v in vars {
            if v == "this" {
                parts.push(format!(
                    "({}.to_string(), EnvEntry::Val(__v_this.clone()))",
                    rust_string(&v)
                ));
            } else {
                parts.push(format!(
                    "({}.to_string(), EnvEntry::Cell(__v_{}.clone()))",
                    rust_string(&v),
                    rname(&v)
                ));
            }
        }
        format!("vec![{}]", parts.join(", "))
    }

    fn emit_function(&mut self, id: usize) {
        let def = self.defs[id].clone();
        self.indent = 0;
        self.line(&format!(
            "fn __f_{}(__env: &[(String, EnvEntry)], __args: &[JsVal]) -> JsVal {{",
            id
        ));
        self.indent += 1;
        if def.is_ctor {
            self.line("let mut __v_this: JsVal = js_obj(Vec::new());");
        } else {
            self.line("let mut __v_this: JsVal = js_env_get(__env, \"this\");");
        }
        for f in def.free.clone() {
            if f == "this" {
                continue;
            }
            if self.boxed.contains(&f) {
                self.line(&format!(
                    "let __v_{}: JsCell = js_env_cell(__env, {});",
                    rname(&f),
                    rust_string(&f)
                ));
            } else {
                self.line(&format!(
                    "let mut __v_{} = js_env_get(__env, {});",
                    rname(&f),
                    rust_string(&f)
                ));
            }
        }
        self.line("match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> JsVal {");
        self.indent += 1;
        if def.is_ctor {
            let fields = self.class_fields.get(&id).cloned().unwrap_or_default();
            for (fname, fexpr) in fields {
                let v = self.emit_expr(&fexpr);
                let fid = self.new_tmp();
                let fv = format!("__fv{}", fid);
                self.line(&format!("let {} = {};", fv, v));
                self.line(&format!(
                    "js_set_member(&mut __v_this, &JsVal::Str({}.to_string()), {});",
                    rust_string(&fname),
                    fv
                ));
            }
            let attached = self.class_attached.get(&id).cloned().unwrap_or_default();
            for (mname, mid) in attached {
                let env = self.env_expr(mid);
                let mid_tmp = self.new_tmp();
                let mv = format!("__mf{}", mid_tmp);
                self.line(&format!("let {} = __make_fn({}, {});", mv, mid, env));
                self.line(&format!(
                    "js_set_member(&mut __v_this, &JsVal::Str({}.to_string()), {});",
                    rust_string(&mname),
                    mv
                ));
            }
            let chain = self.class_chains.get(&id).cloned().unwrap_or_default();
            let chparts: Vec<String> = chain
                .iter()
                .map(|n| format!("JsVal::Str({}.to_string())", rust_string(n)))
                .collect();
            let qk = rust_string("__qclass");
            self.line(&format!(
                "js_set_member(&mut __v_this, &JsVal::Str({}.to_string()), JsVal::Arr(vec![{}]));",
                qk,
                chparts.join(", ")
            ));
        }
        for (i, p) in def.params.iter().enumerate() {
            if self.boxed.contains(p) {
                self.line(&format!(
                    "let __v_{}: JsCell = Rc::new(RefCell::new(__args.get({}).cloned().unwrap_or(JsVal::Undef)));",
                    rname(p),
                    i
                ));
            } else {
                self.line(&format!(
                    "let mut __v_{} = __args.get({}).cloned().unwrap_or(JsVal::Undef);",
                    rname(p),
                    i
                ));
            }
        }
        if let Some(r) = &def.rest {
            if self.boxed.contains(r) {
                self.line(&format!(
                    "let __v_{}: JsCell = Rc::new(RefCell::new(js_rest(__args, {})));",
                    rname(r),
                    def.params.len()
                ));
            } else {
                self.line(&format!(
                    "let mut __v_{} = js_rest(__args, {});",
                    rname(r),
                    def.params.len()
                ));
            }
        }
        let prev_try = self.try_depth;
        self.try_depth = 0;
        self.emit_stmts(&def.body);
        self.try_depth = prev_try;
        if def.is_ctor {
            self.line("__v_this.clone()");
        } else {
            self.line("JsVal::Undef");
        }
        self.indent -= 1;
        self.line("})) {");
        self.indent += 1;
        self.line("Ok(v) => v,");
        self.line("Err(p) => js_func_unwind(p),");
        self.indent -= 1;
        self.line("}");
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
            JsStmt::ClassDecl { .. } => {}
            JsStmt::VarDecl { name, init, .. } => {
                let val = match init {
                    Some(e) => self.emit_expr(e),
                    None => "JsVal::Undef".to_string(),
                };
                if self.boxed.contains(name) {
                    self.line(&format!(
                        "let __v_{}: JsCell = Rc::new(RefCell::new({}));",
                        rname(name),
                        val
                    ));
                } else {
                    self.line(&format!("let mut __v_{}: JsVal = {};", rname(name), val));
                }
            }
            JsStmt::ExprStmt(e) => {
                let v = self.emit_expr(e);
                self.line(&format!("let _ = {};", v));
            }
            JsStmt::Block(body) => {
                self.emit_stmts(body);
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
                if self.boxed.contains(name) {
                    self.line(&format!(
                        "let __v_{}: JsCell = Rc::new(RefCell::new({}.clone()));",
                        rname(name),
                        iv
                    ));
                } else {
                    self.line(&format!(
                        "let mut __v_{} = {}.clone();",
                        rname(name),
                        iv
                    ));
                }
                self.loop_stack.push(LoopKind::Plain);
                self.emit_stmts(body);
                self.loop_stack.pop();
                self.indent -= 1;
                self.line("}");
            }
            JsStmt::ForIn { name, obj, body } => {
                let id = self.new_tmp();
                let iv = format!("__ik{}", id);
                let it = self.emit_expr(obj);
                self.line(&format!("for {} in js_for_in_keys(&{}) {{", iv, it));
                self.indent += 1;
                if self.boxed.contains(name) {
                    self.line(&format!(
                        "let __v_{}: JsCell = Rc::new(RefCell::new({}.clone()));",
                        rname(name),
                        iv
                    ));
                } else {
                    self.line(&format!(
                        "let mut __v_{} = {}.clone();",
                        rname(name),
                        iv
                    ));
                }
                self.loop_stack.push(LoopKind::Plain);
                self.emit_stmts(body);
                self.loop_stack.pop();
                self.indent -= 1;
                self.line("}");
            }
            JsStmt::DoWhile { body, cond } => {
                let id = self.new_tmp();
                let brk = format!("'o{}", id);
                let cont = format!("'i{}", id);
                self.line("{");
                self.indent += 1;
                self.line(&format!("{}: loop {{", brk));
                self.indent += 1;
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
                let c = self.emit_expr(cond);
                self.line(&format!("if !js_truthy(&{}) {{ break {}; }}", c, brk));
                self.indent -= 1;
                self.line("}");
                self.indent -= 1;
                self.line("}");
            }
            JsStmt::Switch { disc, cases } => {
                let id = self.new_tmp();
                let sv = format!("__sw{}", id);
                let cv = format!("__sc{}", id);
                let lbl = format!("'sw{}", id);
                self.line("{");
                self.indent += 1;
                let d = self.emit_expr(disc);
                self.line(&format!("let {} = {};", sv, d));
                self.line(&format!("let mut {}: i64 = -1;", cv));
                for (i, c) in cases.iter().enumerate() {
                    if let Some(t) = &c.test {
                        let tv = self.emit_expr(t);
                        self.line(&format!(
                            "if {} < 0 && js_strict_eq(&{}, &{}) {{ {} = {}; }}",
                            cv, sv, tv, cv, i
                        ));
                    }
                }
                if let Some(di) = cases.iter().position(|c| c.test.is_none()) {
                    self.line(&format!("if {} < 0 {{ {} = {}; }}", cv, cv, di));
                }
                self.line(&format!("{}: {{", lbl));
                self.indent += 1;
                self.loop_stack.push(LoopKind::Switch {
                    label: lbl.clone(),
                });
                for (i, c) in cases.iter().enumerate() {
                    self.line(&format!("if {} >= 0 && {} <= {} {{", cv, cv, i));
                    self.indent += 1;
                    self.emit_stmts(&c.body);
                    self.indent -= 1;
                    self.line("}");
                }
                self.loop_stack.pop();
                self.indent -= 1;
                self.line("}");
                self.indent -= 1;
                self.line("}");
            }
            JsStmt::Try {
                body,
                catch_name,
                catch_body,
                finally_body,
            } => {
                let id = self.new_tmp();
                let resv = format!("__tr{}", id);
                let pv = format!("__tp{}", id);
                let qv = format!("__tq{}", id);
                let cv = format!("__tc{}", id);
                let has_catch = catch_name.is_some() || !catch_body.is_empty();
                self.line("{");
                self.indent += 1;
                self.line(&format!(
                    "let {} = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {{",
                    resv
                ));
                self.indent += 1;
                self.try_depth += 1;
                self.emit_stmts(body);
                self.try_depth -= 1;
                self.indent -= 1;
                self.line("}));");
                self.line(&format!("match {} {{", resv));
                self.indent += 1;
                self.line("Ok(_) => {");
                self.indent += 1;
                self.emit_stmts(finally_body);
                self.indent -= 1;
                self.line("}");
                self.line(&format!("Err({}) => {{", pv));
                self.indent += 1;
                if has_catch {
                    self.line(&format!("if js_is_return_marker({}.as_ref()) {{", pv));
                    self.indent += 1;
                    self.emit_stmts(finally_body);
                    self.line(&format!("std::panic::resume_unwind({});", pv));
                    self.indent -= 1;
                    self.line("}");
                    if let Some(n) = catch_name {
                        if self.boxed.contains(n) {
                            self.line(&format!(
                                "let __v_{}: JsCell = Rc::new(RefCell::new(js_exc_value({}.as_ref())));",
                                rname(n),
                                pv
                            ));
                        } else {
                            self.line(&format!(
                                "let mut __v_{} = js_exc_value({}.as_ref());",
                                rname(n),
                                pv
                            ));
                        }
                    }
                    self.line(&format!(
                        "let {} = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {{",
                        cv
                    ));
                    self.indent += 1;
                    self.try_depth += 1;
                    self.emit_stmts(catch_body);
                    self.try_depth -= 1;
                    self.indent -= 1;
                    self.line("}));");
                    self.emit_stmts(finally_body);
                    self.line(&format!(
                        "if let Err({}) = {} {{ std::panic::resume_unwind({}); }}",
                        qv, cv, qv
                    ));
                } else {
                    self.emit_stmts(finally_body);
                    self.line(&format!("std::panic::resume_unwind({});", pv));
                }
                self.indent -= 1;
                self.line("}");
                self.indent -= 1;
                self.line("}");
                self.indent -= 1;
                self.line("}");
            }
            JsStmt::Throw(e) => {
                let v = self.emit_expr(e);
                self.line(&format!("js_throw_val(&{});", v));
            }
            JsStmt::Return(v) => {
                let val = match v {
                    Some(e) => self.emit_expr(e),
                    None => "JsVal::Undef".to_string(),
                };
                if self.try_depth > 0 {
                    self.line(&format!("js_return({});", val));
                } else {
                    self.line(&format!("return {};", val));
                }
            }
            JsStmt::Break => {
                let code = match self.loop_stack.last() {
                    Some(LoopKind::Labeled { brk, .. }) => format!("break {};", brk),
                    Some(LoopKind::Switch { label }) => format!("break {};", label),
                    _ => "break;".to_string(),
                };
                self.line(&code);
            }
            JsStmt::Continue => {
                let mut code = "continue;".to_string();
                for k in self.loop_stack.iter().rev() {
                    match k {
                        LoopKind::Switch { .. } => continue,
                        LoopKind::Labeled { cont, .. } => {
                            code = format!("break {};", cont);
                            break;
                        }
                        LoopKind::Plain => {
                            code = "continue;".to_string();
                            break;
                        }
                    }
                }
                self.line(&code);
            }
        }
    }

    fn emit_args(&mut self, args: &[JsExpr]) -> String {
        if args.iter().any(|a| matches!(a, JsExpr::Spread(_))) {
            let id = self.new_tmp();
            let v = format!("__va{}", id);
            let mut code = format!("&{{ let mut {}: Vec<JsVal> = Vec::new(); ", v);
            for a in args {
                match a {
                    JsExpr::Spread(inner) => {
                        let e = self.emit_expr(inner);
                        code.push_str(&format!("{}.extend(js_iter(&{})); ", v, e));
                    }
                    other => {
                        let e = self.emit_expr(other);
                        code.push_str(&format!("{}.push({}); ", v, e));
                    }
                }
            }
            code.push_str(&format!("{} }}", v));
            return code;
        }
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
                if name == "this" {
                    "__v_this.clone()".to_string()
                } else if let Some(&id) = self.fn_ids.get(name) {
                    format!("__fn_val({})", id)
                } else if self.boxed.contains(name) {
                    format!("js_cell_get(&__v_{})", rname(name))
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
                if items.iter().any(|x| matches!(x, JsExpr::Spread(_))) {
                    let id = self.new_tmp();
                    let v = format!("__ar{}", id);
                    let mut code = format!("{{ let mut {}: Vec<JsVal> = Vec::new(); ", v);
                    for it in items {
                        match it {
                            JsExpr::Spread(inner) => {
                                let e = self.emit_expr(inner);
                                code.push_str(&format!("{}.extend(js_iter(&{})); ", v, e));
                            }
                            other => {
                                let e = self.emit_expr(other);
                                code.push_str(&format!("{}.push({}); ", v, e));
                            }
                        }
                    }
                    code.push_str(&format!("JsVal::Arr({}) }}", v));
                    return code;
                }
                let mut parts: Vec<String> = Vec::new();
                for it in items {
                    parts.push(self.emit_expr(it));
                }
                format!("JsVal::Arr(vec![{}])", parts.join(", "))
            }
            JsExpr::Object(items) => {
                let has_spread = items.iter().any(|x| matches!(x, ObjItem::Spread(_)));
                if has_spread {
                    let id = self.new_tmp();
                    let v = format!("__ob{}", id);
                    let mut code = format!("{{ let mut {}: Vec<(String, JsVal)> = Vec::new(); ", v);
                    for it in items {
                        match it {
                            ObjItem::Prop(k, ex) => {
                                let e = self.emit_expr(ex);
                                code.push_str(&format!(
                                    "js_obj_set(&mut {}, {}, {}); ",
                                    v,
                                    rust_string(k),
                                    e
                                ));
                            }
                            ObjItem::Spread(inner) => {
                                let e = self.emit_expr(inner);
                                code.push_str(&format!(
                                    "for (__ek{}, __ev{}) in js_obj_entries(&{}) {{ js_obj_set(&mut {}, &__ek{}, __ev{}); }} ",
                                    id, id, e, v, id, id
                                ));
                            }
                        }
                    }
                    code.push_str(&format!("JsVal::Obj(Rc::new(RefCell::new({}))) }}", v));
                    return code;
                }
                let mut parts: Vec<String> = Vec::new();
                for it in items {
                    if let ObjItem::Prop(k, ex) = it {
                        let ev = self.emit_expr(ex);
                        parts.push(format!("({}.to_string(), {})", rust_string(k), ev));
                    }
                }
                format!("js_obj(vec![{}])", parts.join(", "))
            }
            JsExpr::Unary { op, expr } => {
                let v = self.emit_expr(expr);
                match op {
                    UnOp::Neg => format!("JsVal::Num(-js_num(&{}))", v),
                    UnOp::Plus => format!("JsVal::Num(js_num(&{}))", v),
                    UnOp::Not => format!("JsVal::Bool(!js_truthy(&{}))", v),
                    UnOp::TypeOf => {
                        format!("JsVal::Str(js_typeof(&{}).to_string())", v)
                    }
                    UnOp::BitNot => format!("JsVal::Num(js_bit_not(&{}))", v),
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
                    BinOp::BitAnd => format!("JsVal::Num(js_bit_and(&{}, &{}))", l, r),
                    BinOp::BitOr => format!("JsVal::Num(js_bit_or(&{}, &{}))", l, r),
                    BinOp::BitXor => format!("JsVal::Num(js_bit_xor(&{}, &{}))", l, r),
                    BinOp::Shl => format!("JsVal::Num(js_bit_shl(&{}, &{}))", l, r),
                    BinOp::Shr => format!("JsVal::Num(js_bit_shr(&{}, &{}))", l, r),
                    BinOp::UShr => format!("JsVal::Num(js_bit_ushr(&{}, &{}))", l, r),
                    BinOp::InstanceOf => {
                        if matches!(&**right, JsExpr::Ident(n) if n == "Array") {
                            format!("JsVal::Bool(matches!(&{}, JsVal::Arr(_)))", l)
                        } else {
                            format!("JsVal::Bool(js_instanceof(&{}, &{}))", l, r)
                        }
                    }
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
            JsExpr::Cond {
                cond,
                then_e,
                else_e,
            } => {
                let c = self.emit_expr(cond);
                let a = self.emit_expr(then_e);
                let b = self.emit_expr(else_e);
                format!(
                    "{{ if js_truthy(&{}) {{ {} }} else {{ {} }} }}",
                    c, a, b
                )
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
                        if self.boxed.contains(name) {
                            if *prefix {
                                format!(
                                    "{{ let __uv = JsVal::Num(js_num(&js_cell_get(&__v_{n})) {d} 1.0); js_cell_set(&__v_{n}, __uv) }}",
                                    n = n,
                                    d = delta
                                )
                            } else {
                                let id = self.new_tmp();
                                let old = format!("__u{}", id);
                                format!(
                                    "{{ let {old} = js_cell_get(&__v_{n}); let __uv = JsVal::Num(js_num(&{old}) {d} 1.0); js_cell_set(&__v_{n}, __uv); {old} }}",
                                    old = old,
                                    n = n,
                                    d = delta
                                )
                            }
                        } else if *prefix {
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
                            let val = format!("JsVal::Num(js_num(&{}) {} 1.0)", read, delta);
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
                            AssignOp::Sub => {
                                format!("JsVal::Num(js_num(&{}) - js_num(&{}))", cur, rhs)
                            }
                            AssignOp::Mul => {
                                format!("JsVal::Num(js_num(&{}) * js_num(&{}))", cur, rhs)
                            }
                            AssignOp::Div => {
                                format!("JsVal::Num(js_num(&{}) / js_num(&{}))", cur, rhs)
                            }
                            AssignOp::Rem => {
                                format!("JsVal::Num(js_num(&{}) % js_num(&{}))", cur, rhs)
                            }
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
            JsExpr::New {
                callee,
                args,
                line,
                col,
            } => {
                let arr = self.emit_args(args);
                match &**callee {
                    JsExpr::Ident(name) => {
                        if name == "Error" || name == "TypeError" || name == "RangeError" {
                            return format!(
                                "{{ let __na: &[JsVal] = {}; js_error({}, &js_str(&js_arg(__na, 0))) }}",
                                arr,
                                rust_string(name)
                            );
                        }
                        if let Some(&cid) = self.class_ids.get(name) {
                            let env = self.env_expr(cid);
                            return format!("__f_{}(&{}, {})", cid, env, arr);
                        }
                        self.err(*line, *col, &format!("unknown class '{}'", name));
                        "JsVal::Undef".to_string()
                    }
                    _ => {
                        self.err(*line, *col, "unsupported new expression");
                        "JsVal::Undef".to_string()
                    }
                }
            }
            JsExpr::Member { obj, prop } => {
                if let JsExpr::Ident(oname) = &**obj {
                    if oname == "Math" {
                        match prop.as_str() {
                            "PI" => return "JsVal::Num(std::f64::consts::PI)".to_string(),
                            "E" => return "JsVal::Num(std::f64::consts::E)".to_string(),
                            "LN2" => return "JsVal::Num(std::f64::consts::LN_2)".to_string(),
                            "LN10" => return "JsVal::Num(std::f64::consts::LN_10)".to_string(),
                            "SQRT2" => {
                                return "JsVal::Num(std::f64::consts::SQRT_2)".to_string()
                            }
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
            JsExpr::Delete(inner) => match &**inner {
                JsExpr::Member { obj, prop } => {
                    let obj_code = self.emit_expr(obj);
                    let id = self.new_tmp();
                    let tmp = format!("__dl{}", id);
                    let wb = self.write_back(obj, &tmp);
                    format!(
                        "{{ let mut {tmp} = {oc}; let __dr = js_delete_key(&mut {tmp}, &JsVal::Str({key}.to_string())); {wb} JsVal::Bool(__dr) }}",
                        tmp = tmp,
                        oc = obj_code,
                        key = rust_string(prop),
                        wb = wb
                    )
                }
                JsExpr::Index { obj, index } => {
                    let obj_code = self.emit_expr(obj);
                    let idx_code = self.emit_expr(index);
                    let id = self.new_tmp();
                    let tmp = format!("__dl{}", id);
                    let wb = self.write_back(obj, &tmp);
                    format!(
                        "{{ let mut {tmp} = {oc}; let __dr = js_delete_key(&mut {tmp}, &{ic}); {wb} JsVal::Bool(__dr) }}",
                        tmp = tmp,
                        oc = obj_code,
                        ic = idx_code,
                        wb = wb
                    )
                }
                other => {
                    let e = self.emit_expr(other);
                    format!("{{ let _ = {}; JsVal::Bool(true) }}", e)
                }
            },
            JsExpr::Func { .. } => {
                self.errors
                    .push("internal: unlowered function expression".to_string());
                "JsVal::Undef".to_string()
            }
            JsExpr::Arrow { .. } => {
                self.errors.push("internal: unlowered arrow function".to_string());
                "JsVal::Undef".to_string()
            }
            JsExpr::FnRef { id } => {
                let env = self.env_expr(*id);
                format!("__make_fn({}, {})", id, env)
            }
            JsExpr::Spread(inner) => self.emit_expr(inner),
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
                if let Some(&id) = self.fn_ids.get(name) {
                    let env = self.env_expr(id);
                    if env == "vec![]" {
                        return format!("__f_{}(&[], {})", id, arr);
                    }
                    return format!("__f_{}(&{}, {})", id, env, arr);
                }
                match name.as_str() {
                    "parseInt" => format!("js_parse_int({})", arr),
                    "parseFloat" => format!("js_parse_float({})", arr),
                    "Number" => format!("JsVal::Num(js_num(&js_arg({}, 0)))", arr),
                    "String" => format!("JsVal::Str(js_str(&js_arg({}, 0)))", arr),
                    "Boolean" => format!("JsVal::Bool(js_truthy(&js_arg({}, 0)))", arr),
                    "isNaN" => format!("JsVal::Bool(js_num(&js_arg({}, 0)).is_nan())", arr),
                    "isFinite" => {
                        format!("JsVal::Bool(js_num(&js_arg({}, 0)).is_finite())", arr)
                    }
                    _ => {
                        if self.var_names.contains(name) {
                            if self.boxed.contains(name) {
                                return format!(
                                    "js_call(&js_cell_get(&__v_{}), {})",
                                    rname(name),
                                    arr
                                );
                            }
                            return format!(
                                "js_call(&__v_{}.clone(), {})",
                                rname(name),
                                arr
                            );
                        }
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
                        if prop == "random" {
                            self.err(
                                line,
                                col,
                                "Math.random is not supported: generated programs must be deterministic",
                            );
                            return "JsVal::Undef".to_string();
                        }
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
                    if oname == "Array" && prop == "from" {
                        let arr = self.emit_args(args);
                        return format!(
                            "js_array_from(&js_arg({}, 0), &js_arg({}, 1))",
                            arr, arr
                        );
                    }
                    if oname == "Object" {
                        let arr = self.emit_args(args);
                        match prop.as_str() {
                            "keys" => {
                                return format!("js_object_keys(&js_arg({}, 0))", arr);
                            }
                            "values" => {
                                return format!("js_object_values(&js_arg({}, 0))", arr);
                            }
                            "entries" => {
                                return format!("js_object_entries(&js_arg({}, 0))", arr);
                            }
                            "assign" => {
                                return format!(
                                    "{{ let __oa: &[JsVal] = {arr}; if __oa.is_empty() {{ JsVal::Undef }} else {{ js_object_assign(&__oa[0], &__oa[1..]) }} }}",
                                    arr = arr
                                );
                            }
                            _ => {}
                        }
                    }
                    if oname == "Number" && prop == "isInteger" {
                        let arr = self.emit_args(args);
                        return format!(
                            "JsVal::Bool(js_number_is_integer(&js_arg({}, 0)))",
                            arr
                        );
                    }
                    if oname == "JSON" {
                        if prop == "stringify" {
                            let arr = self.emit_args(args);
                            return format!("js_json_stringify(&js_arg({}, 0))", arr);
                        }
                        if prop == "parse" {
                            let arr = self.emit_args(args);
                            return format!("js_json_parse(&js_str(&js_arg({}, 0)))", arr);
                        }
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
                    JsExpr::Ident(name) if !self.boxed.contains(name) => {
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
                if self.boxed.contains(name) {
                    format!("js_cell_set(&__v_{n}, {v})", n = n, v = value)
                } else {
                    format!("{{ __v_{n} = {v}; __v_{n}.clone() }}", n = n, v = value)
                }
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
            JsExpr::Ident(name) => {
                if self.boxed.contains(name) {
                    format!("js_cell_set(&__v_{}, {}.clone());", rname(name), val)
                } else {
                    format!("__v_{} = {}.clone();", rname(name), val)
                }
            }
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
