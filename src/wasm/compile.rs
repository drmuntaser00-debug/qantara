//! Direct Python -> WebAssembly backend (v0.45.0).
//!
//! The compiler lowers the parsed Python AST (qantara's declared subset) to a
//! self-contained WebAssembly module: linear memory with a bump allocator, a
//! runtime written in our own raw-int Python subset (embedded in `runtime.rs`),
//! and WASI `fd_write` for `print()`. Values are uniformly tagged i64:
//! int (low 3 bits 0, 61-bit payload), bool (tag 1, payload bit 3), None (tag 2),
//! float (tag 3, pointer to f64), str (tag 4, pointer to [len u32][bytes]),
//! list (tag 5, pointer to [len u32][cap u32][data ptr u32]).

use std::collections::HashMap;

use super::asm::*;
use crate::ast::*;

// opcodes used by the code generator
const I32_EQZ: u8 = 0x45;
const I32_EQ: u8 = 0x46;
const I32_NE: u8 = 0x47;
const I32_GT_S: u8 = 0x4A;
const I32_GE_S: u8 = 0x4E;
const I32_AND: u8 = 0x71;
const I64_EQ: u8 = 0x51;
const I64_NE: u8 = 0x52;
const I64_LT_S: u8 = 0x53;
const I64_GT_S: u8 = 0x55;
const I64_LE_S: u8 = 0x57;
const I64_GE_S: u8 = 0x59;
const I64_ADD: u8 = 0x7C;
const I64_SUB: u8 = 0x7D;
const I64_MUL: u8 = 0x7E;
const I64_DIV_S: u8 = 0x7F;
const I64_REM_S: u8 = 0x81;
const I64_AND: u8 = 0x83;
const I64_OR: u8 = 0x84;
const I64_XOR: u8 = 0x85;
const I64_SHL: u8 = 0x86;
const I64_SHR_S: u8 = 0x87;
const I64_SHR_U: u8 = 0x88;
const F64_EQ: u8 = 0x61;
const F64_NE: u8 = 0x62;
const F64_LT: u8 = 0x63;
const F64_GT: u8 = 0x64;
const F64_LE: u8 = 0x65;
const F64_GE: u8 = 0x66;
const F64_ABS: u8 = 0x99;
const F64_NEG: u8 = 0x9A;
const F64_FLOOR: u8 = 0x9C;
const F64_TRUNC: u8 = 0x9D;
const F64_ADD: u8 = 0xA0;
const F64_SUB: u8 = 0xA1;
const F64_MUL: u8 = 0xA2;
const F64_DIV: u8 = 0xA3;
const I32_WRAP_I64: u8 = 0xA7;
const I64_EXTEND_I32_S: u8 = 0xAC;
const I64_EXTEND_I32_U: u8 = 0xAD;
const I64_TRUNC_F64_S: u8 = 0xB0;
const F64_CONVERT_I64_S: u8 = 0xB9;
const I64_REINTERPRET_F64: u8 = 0xBD;
const F64_REINTERPRET_I64: u8 = 0xBF;

const STATIC_BASE: i64 = 0x10000;

const INTRINSICS: &[&str] = &[
    "wasm_trap",
    "wasm_memsize",
    "wasm_memgrow",
    "wasm_load8",
    "wasm_store8",
    "wasm_load32",
    "wasm_load32s",
    "wasm_store32",
    "wasm_load64",
    "wasm_store64",
    "wasm_fd_write",
    "wasm_f_from_int",
    "wasm_f_from_raw_int",
    "wasm_f_to_int",
    "wasm_f_add",
    "wasm_f_sub",
    "wasm_f_mul",
    "wasm_f_div",
    "wasm_f_neg",
    "wasm_f_floor",
    "wasm_f_trunc",
    "wasm_f_abs",
    "wasm_f_eq",
    "wasm_f_ne",
    "wasm_f_lt",
    "wasm_f_le",
    "wasm_f_gt",
    "wasm_f_ge",
    "wasm_f_is_zero",
    "wasm_f_bits_hi",
    "wasm_f_bits_lo",
];

fn is_intrinsic(name: &str) -> bool {
    INTRINSICS.contains(&name)
}

pub struct Compiler {
    funcs: HashMap<String, (u32, bool)>, // name -> (function index, raw mode)
    rt: HashMap<String, u32>,
    fd_write: u32,
    strings: HashMap<String, i64>,
    floats: HashMap<u64, i64>,
    global_slots: HashMap<String, i64>,
    heap_start: i64,
    module: Module,
    start_idx: u32,
    param_counts: Vec<usize>, // per defined function index (idx - 1)
    results: Vec<Option<u8>>,
}

struct LitCollector {
    strings: Vec<String>,
    seen_s: HashMap<String, ()>,
    floats: Vec<u64>,
    seen_f: HashMap<u64, ()>,
}

impl LitCollector {
    fn new() -> Self {
        LitCollector {
            strings: Vec::new(),
            seen_s: HashMap::new(),
            floats: Vec::new(),
            seen_f: HashMap::new(),
        }
    }
    fn add_str(&mut self, s: &str) {
        if !self.seen_s.contains_key(s) {
            self.seen_s.insert(s.to_string(), ());
            self.strings.push(s.to_string());
        }
    }
    fn add_float(&mut self, f: f64) {
        let b = f.to_bits();
        if !self.seen_f.contains_key(&b) {
            self.seen_f.insert(b, ());
            self.floats.push(b);
        }
    }
    fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Assign { value, .. } => self.expr(value),
            Stmt::TupleAssign { value, .. } => self.expr(value),
            Stmt::AttrAssign { obj, value, .. } => {
                self.expr(obj);
                self.expr(value);
            }
            Stmt::IndexAssign { obj, idx, value } => {
                self.expr(obj);
                self.expr(idx);
                self.expr(value);
            }
            Stmt::AugAssign { target, value, .. } => {
                self.expr(target);
                self.expr(value);
            }
            Stmt::If { cond, body, orelse } => {
                self.expr(cond);
                for b in body {
                    self.stmt(b);
                }
                for b in orelse {
                    self.stmt(b);
                }
            }
            Stmt::While { cond, body } => {
                self.expr(cond);
                for b in body {
                    self.stmt(b);
                }
            }
            Stmt::ForRange {
                start,
                end,
                step,
                body,
                ..
            } => {
                self.expr(start);
                self.expr(end);
                if let Some(st) = step {
                    self.expr(st);
                }
                for b in body {
                    self.stmt(b);
                }
            }
            Stmt::ForIn { iter, body, .. } => {
                self.expr(iter);
                for b in body {
                    self.stmt(b);
                }
            }
            Stmt::FuncDef { body, .. } => {
                for b in body {
                    self.stmt(b);
                }
            }
            Stmt::ClassDef { body, .. } => {
                for b in body {
                    self.stmt(b);
                }
            }
            Stmt::AnnAssign { default, .. } => {
                if let Some(d) = default {
                    self.expr(d);
                }
            }
            Stmt::Return(Some(e)) => self.expr(e),
            Stmt::ExprStmt(e) => self.expr(e),
            Stmt::Try {
                body,
                handlers,
                orelse,
                finally,
            } => {
                for b in body {
                    self.stmt(b);
                }
                for h in handlers {
                    for b in &h.body {
                        self.stmt(b);
                    }
                }
                for b in orelse {
                    self.stmt(b);
                }
                for b in finally {
                    self.stmt(b);
                }
            }
            Stmt::Match { subject, cases } => {
                self.expr(subject);
                for c in cases {
                    if let Some(g) = &c.guard {
                        self.expr(g);
                    }
                    for b in &c.body {
                        self.stmt(b);
                    }
                }
            }
            Stmt::Raise { msg, .. } => {
                if let Some(m) = msg {
                    self.expr(m);
                }
            }
            Stmt::Yield(e) => self.expr(e),
            Stmt::With { path, mode, body, .. } => {
                self.expr(path);
                if let Some(m) = mode {
                    self.expr(m);
                }
                for b in body {
                    self.stmt(b);
                }
            }
            Stmt::Assert(e) => self.expr(e),
            Stmt::Return(None)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Pass
            | Stmt::Import { .. }
            | Stmt::FromImport { .. } => {}
        }
    }
    fn expr(&mut self, e: &Expr) {
        match e {
            Expr::Int(_) | Expr::Bool(_) | Expr::None | Expr::Name(_) => {}
            Expr::Float(f) => self.add_float(*f),
            Expr::Str(s) => self.add_str(s),
            Expr::Bin { l, r, .. } => {
                self.expr(l);
                self.expr(r);
            }
            Expr::BoolOp { l, r, .. } => {
                self.expr(l);
                self.expr(r);
            }
            Expr::Unary { e, .. } => self.expr(e),
            Expr::Compare { l, r, .. } => {
                self.expr(l);
                self.expr(r);
            }
            Expr::Call { args, kwargs, .. } => {
                for a in args {
                    self.expr(a);
                }
                for (_, v) in kwargs {
                    self.expr(v);
                }
            }
            Expr::MethodCall { obj, args, kwargs, .. } => {
                self.expr(obj);
                for a in args {
                    self.expr(a);
                }
                for (_, v) in kwargs {
                    self.expr(v);
                }
            }
            Expr::Attr { obj, .. } => self.expr(obj),
            Expr::List(items) | Expr::Tuple(items) | Expr::Set(items) => {
                for it in items {
                    self.expr(it);
                }
            }
            Expr::Dict(pairs) => {
                for (k, v) in pairs {
                    self.expr(k);
                    self.expr(v);
                }
            }
            Expr::ListComp { elem, iter, cond, .. } => {
                self.expr(elem);
                self.expr(iter);
                if let Some(c) = cond {
                    self.expr(c);
                }
            }
            Expr::Lambda { body, .. } => self.expr(body),
            Expr::FStr(parts) => {
                for p in parts {
                    match p {
                        FStrPart::Lit(s) => self.add_str(s),
                        FStrPart::Expr { expr, .. } => self.expr(expr),
                    }
                }
            }
            Expr::Index { obj, idx } => {
                self.expr(obj);
                self.expr(idx);
            }
            Expr::Slice {
                obj,
                start,
                stop,
                step,
            } => {
                self.expr(obj);
                if let Some(x) = start {
                    self.expr(x);
                }
                if let Some(x) = stop {
                    self.expr(x);
                }
                if let Some(x) = step {
                    self.expr(x);
                }
            }
        }
    }
}

fn collect_globals(stmts: &[Stmt], names: &mut Vec<String>) {
    fn add(names: &mut Vec<String>, n: &str) {
        if !names.iter().any(|x| x == n) {
            names.push(n.to_string());
        }
    }
    fn walk(stmts: &[Stmt], names: &mut Vec<String>) {
        for s in stmts {
            match s {
                Stmt::FuncDef { .. } | Stmt::ClassDef { .. } => {}
                Stmt::Assign { name, .. } => add(names, name),
                Stmt::AnnAssign { name, default, .. } => {
                    add(names, name);
                    let _ = default;
                }
                Stmt::AugAssign { target, .. } => {
                    if let Expr::Name(n) = target {
                        add(names, n);
                    }
                }
                Stmt::ForRange { var, body, .. } => {
                    add(names, var);
                    walk(body, names);
                }
                Stmt::ForIn { vars, body, .. } => {
                    for v in vars {
                        add(names, v);
                    }
                    walk(body, names);
                }
                Stmt::If { body, orelse, .. } => {
                    walk(body, names);
                    walk(orelse, names);
                }
                Stmt::While { body, .. } => walk(body, names),
                _ => {}
            }
        }
    }
    walk(stmts, names);
}

fn collect_assigned(stmts: &[Stmt], names: &mut Vec<String>) {
    fn add(names: &mut Vec<String>, n: &str) {
        if !names.iter().any(|x| x == n) {
            names.push(n.to_string());
        }
    }
    fn walk(stmts: &[Stmt], names: &mut Vec<String>) {
        for s in stmts {
            match s {
                Stmt::FuncDef { .. } => {}
                Stmt::Assign { name, .. } => add(names, name),
                Stmt::AnnAssign { name, .. } => add(names, name),
                Stmt::AugAssign { target, .. } => {
                    if let Expr::Name(n) = target {
                        add(names, n);
                    }
                }
                Stmt::ForRange { var, body, .. } => {
                    add(names, var);
                    walk(body, names);
                }
                Stmt::ForIn { vars, body, .. } => {
                    for v in vars {
                        add(names, v);
                    }
                    walk(body, names);
                }
                Stmt::If { body, orelse, .. } => {
                    walk(body, names);
                    walk(orelse, names);
                }
                Stmt::While { body, .. } => walk(body, names),
                _ => {}
            }
        }
    }
    walk(stmts, names);
}

impl Compiler {
    pub fn new(user: &[Stmt], rt_stmts: &[Stmt]) -> Result<Self, String> {
        // 1. collect literals (runtime first, then user)
        let mut lits = LitCollector::new();
        for s in rt_stmts {
            lits.stmt(s);
        }
        for s in user {
            lits.stmt(s);
        }
        lits.add_str("");
        // 2. globals from user top level
        let mut globals: Vec<String> = Vec::new();
        collect_globals(user, &mut globals);
        // 3. layout data
        let mut blob: Vec<u8> = vec![0u8; 8 * globals.len()];
        let mut global_slots: HashMap<String, i64> = HashMap::new();
        for (i, g) in globals.iter().enumerate() {
            global_slots.insert(g.clone(), STATIC_BASE + (i as i64) * 8);
        }
        let mut strings: HashMap<String, i64> = HashMap::new();
        for s in &lits.strings {
            while (STATIC_BASE + blob.len() as i64) % 8 != 0 {
                blob.push(0);
            }
            let addr = STATIC_BASE + blob.len() as i64;
            strings.insert(s.clone(), addr | 4);
            let data = s.as_bytes();
            blob.extend_from_slice(&(data.len() as u32).to_le_bytes());
            blob.extend_from_slice(data);
        }
        let mut floats: HashMap<u64, i64> = HashMap::new();
        for b in &lits.floats {
            while (STATIC_BASE + blob.len() as i64) % 8 != 0 {
                blob.push(0);
            }
            let addr = STATIC_BASE + blob.len() as i64;
            floats.insert(*b, addr | 3);
            blob.extend_from_slice(&b.to_le_bytes());
        }
        while (STATIC_BASE + blob.len() as i64) % 8 != 0 {
            blob.push(0);
        }
        let heap_start = STATIC_BASE + blob.len() as i64;
        let mut module = Module::new();
        module.add_data(STATIC_BASE as u32, blob);
        let mut hp = Vec::new();
        hp.extend_from_slice(&(heap_start as u32).to_le_bytes());
        hp.extend_from_slice(&0u32.to_le_bytes());
        module.add_data(16, hp);
        let pages = (((heap_start + 65535) / 65536) + 1) as u32;
        module.memory_pages = Some(pages.max(4));

        // 4. imports & function registration
        let fd_write =
            module.add_import("wasi_snapshot_preview1", "fd_write", &[I32, I32, I32, I32], Some(I32));
        let mut funcs: HashMap<String, (u32, bool)> = HashMap::new();
        let mut rt: HashMap<String, u32> = HashMap::new();
        let mut param_counts: Vec<usize> = Vec::new();
        let mut results: Vec<Option<u8>> = Vec::new();
        // box helper: (i64) -> i64
        let box_idx = module.add_func(&[I64], Some(I64));
        funcs.insert("__w_box".to_string(), (box_idx, true));
        param_counts.push(1);
        results.push(Some(I64));
        // runtime functions
        for s in rt_stmts {
            if let Stmt::FuncDef { name, params, .. } = s {
                if funcs.contains_key(name) {
                    return Err(format!("duplicate function '{}'", name));
                }
                let idx = module.add_func(&vec![I64; params.len()], Some(I64));
                funcs.insert(name.clone(), (idx, true));
                rt.insert(name.clone(), idx);
                param_counts.push(params.len());
                results.push(Some(I64));
            }
        }
        // user functions
        for s in user {
            if let Stmt::FuncDef { name, params, body, .. } = s {
                if funcs.contains_key(name) {
                    return Err(format!(
                        "function '{}' clashes with a runtime function name (reserved prefix __q_/__w_)",
                        name
                    ));
                }
                for p in params {
                    if p.default.is_some() || p.vararg || p.varkw || p.kwonly {
                        return Err(format!(
                            "WASM backend: function '{}' uses default/*args/**kwargs parameters, which are not supported yet",
                            name
                        ));
                    }
                }
                if body.iter().any(|st| matches!(st, Stmt::FuncDef { .. })) {
                    return Err(format!(
                        "WASM backend: nested function definitions are not supported yet (in '{}')",
                        name
                    ));
                }
                let idx = module.add_func(&vec![I64; params.len()], Some(I64));
                funcs.insert(name.clone(), (idx, false));
                param_counts.push(params.len());
                results.push(Some(I64));
            }
        }
        // _start
        let start_idx = module.add_func(&[], None);
        param_counts.push(0);
        results.push(None);

        Ok(Compiler {
            funcs,
            rt,
            fd_write,
            strings,
            floats,
            global_slots,
            heap_start,
            module,
            start_idx,
            param_counts,
            results,
        })
    }

    pub fn compile(&self, user: &[Stmt], rt_stmts: &[Stmt]) -> Result<Vec<u8>, String> {
        let total = self.param_counts.len();
        let mut bodies: Vec<Func> = Vec::with_capacity(total);
        for i in 0..total {
            bodies.push(Func::new(vec![I64; self.param_counts[i]], self.results[i]));
        }
        // box helper body: box_f64(bits:i64) -> float value
        {
            let f = &mut bodies[0];
            let p = f.new_local(I64);
            f.i64c(8);
            f.call(self.rt["__q_alloc"]);
            f.set(p);
            f.get(p);
            f.op(I32_WRAP_I64);
            f.get(0);
            f.op(F64_REINTERPRET_I64);
            f.f64_store();
            f.get(p);
            f.i64c(3);
            f.op(I64_OR);
        }
        // runtime functions (raw mode)
        for s in rt_stmts {
            if let Stmt::FuncDef { name, params, body, .. } = s {
                let idx = self.funcs[name].0 as usize - 1;
                let mut cg = Codegen {
                    c: self,
                    raw: true,
                    is_start: false,
                    locals: HashMap::new(),
                };
                cg.compile_function(&mut bodies[idx], params, body)?;
            }
        }
        // user functions (value mode)
        for s in user {
            if let Stmt::FuncDef { name, params, body, .. } = s {
                let idx = self.funcs[name].0 as usize - 1;
                let mut cg = Codegen {
                    c: self,
                    raw: false,
                    is_start: false,
                    locals: HashMap::new(),
                };
                cg.compile_function(&mut bodies[idx], params, body)?;
            }
        }
        // _start: module-level statements
        {
            let idx = self.start_idx as usize - 1;
            let mut cg = Codegen {
                c: self,
                raw: false,
                is_start: true,
                locals: HashMap::new(),
            };
            let f = &mut bodies[idx];
            for s in user {
                if !matches!(s, Stmt::FuncDef { .. }) {
                    cg.stmt(f, s)?;
                }
            }
        }
        let mut m = self.module.clone();
        m.export("_start", 0, self.start_idx);
        m.export("memory", 2, 0);
        Ok(m.build(&bodies))
    }
}

struct Codegen<'a> {
    c: &'a Compiler,
    raw: bool,
    is_start: bool,
    locals: HashMap<String, u32>,
}

impl<'a> Codegen<'a> {
    fn rt(&self, name: &str) -> u32 {
        *self.c.rt.get(name).expect("runtime function missing")
    }
    fn call_rt(&self, f: &mut Func, name: &str) {
        f.call(self.rt(name));
    }

    fn compile_function(&mut self, f: &mut Func, params: &[Param], body: &[Stmt]) -> Result<(), String> {
        self.locals.clear();
        for (i, p) in params.iter().enumerate() {
            self.locals.insert(p.name.clone(), i as u32);
        }
        let mut names: Vec<String> = Vec::new();
        collect_assigned(body, &mut names);
        for n in names {
            if !self.locals.contains_key(&n) {
                let idx = f.new_local(I64);
                self.locals.insert(n, idx);
            }
        }
        for s in body {
            self.stmt(f, s)?;
        }
        if self.raw {
            f.i64c(0);
        } else {
            f.i64c(2); // None
        }
        Ok(())
    }

    fn load_name(&self, f: &mut Func, name: &str) -> Result<(), String> {
        if let Some(&loc) = self.locals.get(name) {
            f.get(loc);
            return Ok(());
        }
        if let Some(&slot) = self.c.global_slots.get(name) {
            f.i32c(slot as i32);
            f.i64_load();
            return Ok(());
        }
        Err(format!("WASM backend: unknown name '{}'", name))
    }

    fn store_name(&self, f: &mut Func, name: &str) -> Result<(), String> {
        if let Some(&loc) = self.locals.get(name) {
            f.set(loc);
            return Ok(());
        }
        if let Some(&slot) = self.c.global_slots.get(name) {
            let t = f.new_local(I64);
            f.set(t);
            f.i32c(slot as i32);
            f.get(t);
            f.i64_store();
            return Ok(());
        }
        Err(format!("WASM backend: cannot assign to '{}'", name))
    }

    fn cond(&self, f: &mut Func) {
        // consumes a value/raw i64 and pushes an i32 wasm condition
        if self.raw {
            f.raw_truthy();
        } else {
            self.call_rt(f, "__q_truthy");
            f.op(I32_WRAP_I64);
        }
    }

    fn encode_bool_from_i32(&self, f: &mut Func) {
        // consumes i32 0/1 -> pushes bool value ((c << 3) | 1)
        f.op(I64_EXTEND_I32_U);
        f.i64c(3);
        f.op(I64_SHL);
        f.i64c(1);
        f.op(I64_OR);
    }

    fn stmt(&mut self, f: &mut Func, s: &Stmt) -> Result<(), String> {
        match s {
            Stmt::Pass => Ok(()),
            Stmt::FuncDef { .. } => {
                Err("WASM backend: nested function definitions are not supported yet".to_string())
            }
            Stmt::Assign { name, value } => {
                self.expr(f, value)?;
                self.store_name(f, name)
            }
            Stmt::IndexAssign { obj, idx, value } => {
                self.expr(f, obj)?;
                self.expr(f, idx)?;
                self.expr(f, value)?;
                self.call_rt(f, "__q_list_set");
                f.drop();
                Ok(())
            }
            Stmt::AugAssign { target, op, value } => {
                let name = match target {
                    Expr::Name(n) => n.clone(),
                    _ => {
                        return Err(
                            "WASM backend: augmented assignment to a non-name target is not supported yet"
                                .to_string(),
                        )
                    }
                };
                self.load_name(f, &name)?;
                self.expr(f, value)?;
                let t = f.new_local(I64);
                f.set(t);
                let l = f.new_local(I64);
                f.set(l);
                f.get(l);
                f.get(t);
                self.emit_binop(f, *op)?;
                self.store_name(f, &name)
            }
            Stmt::AnnAssign { name, default, .. } => {
                if let Some(v) = default {
                    self.expr(f, v)?;
                    self.store_name(f, name)?;
                }
                Ok(())
            }
            Stmt::ExprStmt(e) => {
                self.expr(f, e)?;
                f.drop();
                Ok(())
            }
            Stmt::If { cond, body, orelse } => {
                self.expr(f, cond)?;
                self.cond(f);
                f.if_();
                for st in body {
                    self.stmt(f, st)?;
                }
                if !orelse.is_empty() {
                    f.else_();
                    for st in orelse {
                        self.stmt(f, st)?;
                    }
                }
                f.end();
                Ok(())
            }
            Stmt::While { cond, body } => {
                f.block();
                let bd = f.depth;
                f.breaks.push(bd);
                f.loop_();
                let cd = f.depth;
                f.conts.push(cd);
                self.expr(f, cond)?;
                self.cond(f);
                f.op(I32_EQZ);
                f.br_if(1);
                for st in body {
                    self.stmt(f, st)?;
                }
                f.br_(0);
                f.end();
                f.conts.pop();
                f.breaks.pop();
                f.end();
                Ok(())
            }
            Stmt::ForRange {
                var,
                start,
                end,
                step,
                body,
            } => self.compile_for_range(f, var, start, end, step.as_ref(), body),
            Stmt::ForIn { vars, iter, body } => self.compile_for_in(f, vars, iter, body),
            Stmt::Return(v) => {
                match v {
                    Some(e) => self.expr(f, e)?,
                    None => f.i64c(if self.raw { 0 } else { 2 }),
                }
                f.ret();
                Ok(())
            }
            Stmt::Break => f.brk(),
            Stmt::Continue => f.cont(),
            Stmt::Import { .. } | Stmt::FromImport { .. } => {
                Err("WASM backend: imports / stdlib modules are not supported yet".to_string())
            }
            Stmt::ClassDef { .. } => {
                Err("WASM backend: classes are not supported yet".to_string())
            }
            Stmt::Try { .. } => Err("WASM backend: try/except is not supported yet".to_string()),
            Stmt::Match { .. } => Err("WASM backend: match statements are not supported yet".to_string()),
            Stmt::With { .. } => Err("WASM backend: with statements are not supported yet".to_string()),
            Stmt::Raise { .. } => Err("WASM backend: raise is not supported yet".to_string()),
            Stmt::Yield(_) => {
                Err("WASM backend: yield / generators are not supported yet".to_string())
            }
            Stmt::TupleAssign { .. } => {
                Err("WASM backend: tuple assignment is not supported yet".to_string())
            }
            Stmt::AttrAssign { .. } => {
                Err("WASM backend: attribute assignment is not supported yet".to_string())
            }
            Stmt::Assert(_) => Err("WASM backend: assert is not supported yet".to_string()),
        }
    }

    fn compile_for_range(
        &mut self,
        f: &mut Func,
        var: &str,
        start: &Expr,
        end: &Expr,
        step: Option<&Expr>,
        body: &[Stmt],
    ) -> Result<(), String> {
        self.expr(f, start)?;
        let st = f.new_local(I64);
        f.set(st);
        self.expr(f, end)?;
        let en = f.new_local(I64);
        f.set(en);
        match step {
            None => f.i64c(if self.raw { 1 } else { 8 }),
            Some(s) => self.expr(f, s)?,
        }
        let sp = f.new_local(I64);
        f.set(sp);
        let vr = f.new_local(I64);
        f.get(st);
        f.set(vr);
        f.block();
        let bd = f.depth;
        f.breaks.push(bd);
        f.loop_();
        if self.raw {
            f.get(sp);
            f.i64c(0);
            f.op(I64_GT_S);
            f.if_t(I32);
            f.get(vr);
            f.get(en);
            f.op(I64_LT_S);
            f.else_();
            f.get(vr);
            f.get(en);
            f.op(I64_GT_S);
            f.end();
        } else {
            f.get(sp);
            f.i64c(0);
            self.call_rt(f, "__q_gt");
            self.call_rt(f, "__q_truthy");
            f.op(I32_WRAP_I64);
            f.if_t(I32);
            f.get(vr);
            f.get(en);
            self.call_rt(f, "__q_lt");
            self.call_rt(f, "__q_truthy");
            f.op(I32_WRAP_I64);
            f.else_();
            f.get(vr);
            f.get(en);
            self.call_rt(f, "__q_gt");
            self.call_rt(f, "__q_truthy");
            f.op(I32_WRAP_I64);
            f.end();
        }
        f.op(I32_EQZ);
        f.br_if(1);
        f.block();
        let cd = f.depth;
        f.conts.push(cd);
        f.get(vr);
        self.store_name(f, var)?;
        for stx in body {
            self.stmt(f, stx)?;
        }
        f.end();
        f.conts.pop();
        if self.raw {
            f.get(vr);
            f.get(sp);
            f.op(I64_ADD);
            f.set(vr);
        } else {
            f.get(vr);
            f.get(sp);
            self.call_rt(f, "__q_add");
            f.set(vr);
        }
        f.br_(0);
        f.end();
        f.breaks.pop();
        f.end();
        Ok(())
    }

    fn compile_for_in(
        &mut self,
        f: &mut Func,
        vars: &[String],
        iter: &Expr,
        body: &[Stmt],
    ) -> Result<(), String> {
        if self.raw {
            return Err("internal: for-in-list in runtime not supported".to_string());
        }
        if vars.len() != 1 {
            return Err("WASM backend: tuple for-loop targets are not supported yet".to_string());
        }
        let var = &vars[0];
        self.expr(f, iter)?;
        let lst = f.new_local(I64);
        f.set(lst);
        let idx = f.new_local(I64);
        f.i64c(0);
        f.set(idx);
        f.block();
        let bd = f.depth;
        f.breaks.push(bd);
        f.loop_();
        f.get(idx);
        f.get(lst);
        self.call_rt(f, "__q_len");
        self.call_rt(f, "__q_lt");
        self.call_rt(f, "__q_truthy");
        f.op(I32_WRAP_I64);
        f.op(I32_EQZ);
        f.br_if(1);
        f.block();
        let cd = f.depth;
        f.conts.push(cd);
        f.get(lst);
        f.get(idx);
        self.call_rt(f, "__q_list_get");
        self.store_name(f, var)?;
        for stx in body {
            self.stmt(f, stx)?;
        }
        f.end();
        f.conts.pop();
        f.get(idx);
        f.i64c(8);
        self.call_rt(f, "__q_add");
        f.set(idx);
        f.br_(0);
        f.end();
        f.breaks.pop();
        f.end();
        Ok(())
    }

    fn emit_binop(&mut self, f: &mut Func, op: BinOp) -> Result<(), String> {
        if self.raw {
            let opcode = match op {
                BinOp::Add => I64_ADD,
                BinOp::Sub => I64_SUB,
                BinOp::Mul => I64_MUL,
                BinOp::FloorDiv => I64_DIV_S,
                BinOp::Mod => I64_REM_S,
                BinOp::BitAnd => I64_AND,
                BinOp::BitOr => I64_OR,
                BinOp::BitXor => I64_XOR,
                _ => {
                    return Err(format!(
                        "internal: operator {:?} is not supported in the runtime source",
                        op
                    ))
                }
            };
            f.op(opcode);
            Ok(())
        } else {
            let name = match op {
                BinOp::Add => "__q_add",
                BinOp::Sub => "__q_sub",
                BinOp::Mul => "__q_mul",
                BinOp::Div => "__q_div",
                BinOp::FloorDiv => "__q_floordiv",
                BinOp::Mod => "__q_mod",
                BinOp::Pow => "__q_pow",
                other => {
                    return Err(format!(
                        "WASM backend: operator {:?} is not supported yet",
                        other
                    ))
                }
            };
            self.call_rt(f, name);
            Ok(())
        }
    }

    fn emit_cmp(&mut self, f: &mut Func, op: CmpOp) -> Result<(), String> {
        if self.raw {
            let opcode = match op {
                CmpOp::Eq => I64_EQ,
                CmpOp::Ne => I64_NE,
                CmpOp::Lt => I64_LT_S,
                CmpOp::Le => I64_LE_S,
                CmpOp::Gt => I64_GT_S,
                CmpOp::Ge => I64_GE_S,
                _ => return Err("internal: comparison not supported in the runtime source".to_string()),
            };
            f.op(opcode);
            f.op(I64_EXTEND_I32_U);
            Ok(())
        } else {
            let name = match op {
                CmpOp::Eq => "__q_eq",
                CmpOp::Ne => "__q_ne",
                CmpOp::Lt => "__q_lt",
                CmpOp::Le => "__q_le",
                CmpOp::Gt => "__q_gt",
                CmpOp::Ge => "__q_ge",
                other => {
                    return Err(format!(
                        "WASM backend: comparison {:?} is not supported yet",
                        other
                    ))
                }
            };
            self.call_rt(f, name);
            Ok(())
        }
    }

    fn emit_builtin(&mut self, f: &mut Func, name: &str, args: &[Expr]) -> Result<(), String> {
        if name == "print" {
            for (i, a) in args.iter().enumerate() {
                if i > 0 {
                    self.call_rt(f, "__q_print_space");
                    f.drop();
                }
                self.expr(f, a)?;
                self.call_rt(f, "__q_print_val");
                f.drop();
            }
            self.call_rt(f, "__q_print_nl");
            f.drop();
            f.i64c(2);
            return Ok(());
        }
        if args.len() != 1 {
            return Err(format!(
                "WASM backend: {}() takes exactly one argument here",
                name
            ));
        }
        self.expr(f, &args[0])?;
        match name {
            "str" => self.call_rt(f, "__q_value_to_str"),
            "int" => self.call_rt(f, "__q_int_conv"),
            "float" => self.call_rt(f, "__q_float_conv"),
            "len" => self.call_rt(f, "__q_len"),
            "abs" => self.call_rt(f, "__q_abs"),
            "bool" => {
                self.call_rt(f, "__q_truthy");
                f.op(I32_WRAP_I64);
                self.encode_bool_from_i32(f);
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    fn arg(&mut self, f: &mut Func, args: &[Expr], i: usize) -> Result<(), String> {
        if i >= args.len() {
            return Err("WASM backend: internal intrinsic arity error".to_string());
        }
        self.expr(f, &args[i])
    }

    fn fload(&mut self, f: &mut Func, args: &[Expr], i: usize) -> Result<(), String> {
        self.arg(f, args, i)?;
        f.i64c(-8);
        f.op(I64_AND);
        f.op(I32_WRAP_I64);
        f.f64_load();
        Ok(())
    }

    fn intrinsic(&mut self, f: &mut Func, name: &str, args: &[Expr]) -> Result<(), String> {
        match name {
            "wasm_trap" => {
                f.unreachable();
            }
            "wasm_memsize" => {
                f.mem_size();
                f.op(I64_EXTEND_I32_U);
            }
            "wasm_memgrow" => {
                self.arg(f, args, 0)?;
                f.op(I32_WRAP_I64);
                f.mem_grow();
                f.op(I64_EXTEND_I32_S);
            }
            "wasm_load8" => {
                self.arg(f, args, 0)?;
                f.op(I32_WRAP_I64);
                f.load8u();
                f.op(I64_EXTEND_I32_U);
            }
            "wasm_store8" => {
                self.arg(f, args, 0)?;
                f.op(I32_WRAP_I64);
                self.arg(f, args, 1)?;
                f.op(I32_WRAP_I64);
                f.store8();
                f.i64c(0);
            }
            "wasm_load32" => {
                self.arg(f, args, 0)?;
                f.op(I32_WRAP_I64);
                f.i32_load();
                f.op(I64_EXTEND_I32_U);
            }
            "wasm_load32s" => {
                self.arg(f, args, 0)?;
                f.op(I32_WRAP_I64);
                f.i32_load();
                f.op(I64_EXTEND_I32_S);
            }
            "wasm_store32" => {
                self.arg(f, args, 0)?;
                f.op(I32_WRAP_I64);
                self.arg(f, args, 1)?;
                f.op(I32_WRAP_I64);
                f.i32_store();
                f.i64c(0);
            }
            "wasm_load64" => {
                self.arg(f, args, 0)?;
                f.op(I32_WRAP_I64);
                f.i64_load();
            }
            "wasm_store64" => {
                self.arg(f, args, 0)?;
                f.op(I32_WRAP_I64);
                self.arg(f, args, 1)?;
                f.i64_store();
                f.i64c(0);
            }
            "wasm_fd_write" => {
                let t = f.new_local(I64);
                self.arg(f, args, 0)?;
                f.set(t);
                f.i32c(0);
                f.get(t);
                f.op(I32_WRAP_I64);
                f.i32_store();
                f.i32c(4);
                self.arg(f, args, 1)?;
                f.op(I32_WRAP_I64);
                f.i32_store();
                f.i32c(1);
                f.i32c(0);
                f.i32c(1);
                f.i32c(8);
                f.call(self.c.fd_write);
                f.drop();
                f.i64c(0);
            }
            "wasm_f_from_int" => {
                self.arg(f, args, 0)?;
                self.call_rt(f, "__q_val_int");
                f.op(F64_CONVERT_I64_S);
                f.op(I64_REINTERPRET_F64);
                f.call(self.c.funcs["__w_box"].0);
            }
            "wasm_f_from_raw_int" => {
                self.arg(f, args, 0)?;
                f.op(F64_CONVERT_I64_S);
                f.op(I64_REINTERPRET_F64);
                f.call(self.c.funcs["__w_box"].0);
            }
            "wasm_f_to_int" => {
                self.fload(f, args, 0)?;
                f.op(I64_TRUNC_F64_S);
                f.i64c(3);
                f.op(I64_SHL);
            }
            "wasm_f_add" | "wasm_f_sub" | "wasm_f_mul" | "wasm_f_div" => {
                self.fload(f, args, 0)?;
                self.fload(f, args, 1)?;
                let opcode = match name {
                    "wasm_f_add" => F64_ADD,
                    "wasm_f_sub" => F64_SUB,
                    "wasm_f_mul" => F64_MUL,
                    _ => F64_DIV,
                };
                f.op(opcode);
                f.op(I64_REINTERPRET_F64);
                f.call(self.c.funcs["__w_box"].0);
            }
            "wasm_f_neg" | "wasm_f_floor" | "wasm_f_abs" | "wasm_f_trunc" => {
                self.fload(f, args, 0)?;
                let opcode = match name {
                    "wasm_f_neg" => F64_NEG,
                    "wasm_f_floor" => F64_FLOOR,
                    "wasm_f_abs" => F64_ABS,
                    _ => F64_TRUNC,
                };
                f.op(opcode);
                f.op(I64_REINTERPRET_F64);
                f.call(self.c.funcs["__w_box"].0);
            }
            "wasm_f_eq" | "wasm_f_ne" | "wasm_f_lt" | "wasm_f_le" | "wasm_f_gt" | "wasm_f_ge" => {
                self.fload(f, args, 0)?;
                self.fload(f, args, 1)?;
                let opcode = match name {
                    "wasm_f_eq" => F64_EQ,
                    "wasm_f_ne" => F64_NE,
                    "wasm_f_lt" => F64_LT,
                    "wasm_f_le" => F64_LE,
                    "wasm_f_gt" => F64_GT,
                    _ => F64_GE,
                };
                f.op(opcode);
                f.op(I64_EXTEND_I32_U);
            }
            "wasm_f_is_zero" => {
                self.fload(f, args, 0)?;
                f.f64c(0.0);
                f.op(F64_EQ);
                f.op(I64_EXTEND_I32_U);
            }
            "wasm_f_bits_hi" => {
                self.arg(f, args, 0)?;
                f.i64c(-8);
                f.op(I64_AND);
                f.op(I32_WRAP_I64);
                f.i64_load();
                f.i64c(32);
                f.op(I64_SHR_U);
                f.i64c(0xFFFF_FFFF);
                f.op(I64_AND);
            }
            "wasm_f_bits_lo" => {
                self.arg(f, args, 0)?;
                f.i64c(-8);
                f.op(I64_AND);
                f.op(I32_WRAP_I64);
                f.i64_load();
                f.i64c(0xFFFF_FFFF);
                f.op(I64_AND);
            }
            _ => return Err(format!("internal: unknown intrinsic {}", name)),
        }
        Ok(())
    }

    fn expr(&mut self, f: &mut Func, e: &Expr) -> Result<(), String> {
        match e {
            Expr::Int(n) => {
                if self.raw {
                    f.i64c(*n);
                } else {
                    const LIM: i64 = 1 << 60;
                    if *n < -LIM || *n >= LIM {
                        return Err(format!(
                            "WASM backend: integer literal {} is out of the 61-bit range (±2^60)",
                            n
                        ));
                    }
                    f.i64c(*n << 3);
                }
                Ok(())
            }
            Expr::Float(x) => {
                let b = x.to_bits();
                let addr = *self
                    .c
                    .floats
                    .get(&b)
                    .ok_or("internal: float literal missing from data")?;
                f.i64c(addr);
                Ok(())
            }
            Expr::Str(s) => {
                let addr = *self
                    .c
                    .strings
                    .get(s)
                    .ok_or("internal: string literal missing from data")?;
                f.i64c(addr);
                Ok(())
            }
            Expr::Bool(b) => {
                if self.raw {
                    f.i64c(if *b { 1 } else { 0 });
                } else {
                    f.i64c(if *b { 9 } else { 1 });
                }
                Ok(())
            }
            Expr::None => {
                f.i64c(if self.raw { 0 } else { 2 });
                Ok(())
            }
            Expr::Name(n) => self.load_name(f, n),
            Expr::Bin { op, l, r } => {
                self.expr(f, l)?;
                self.expr(f, r)?;
                self.emit_binop(f, *op)
            }
            Expr::BoolOp { op, l, r } => {
                let res = f.new_local(I64);
                self.expr(f, l)?;
                f.set(res);
                f.get(res);
                if self.raw {
                    f.i64c(0);
                    f.op(I64_NE);
                } else {
                    self.call_rt(f, "__q_truthy");
                    f.op(I32_WRAP_I64);
                }
                match op {
                    BoolOp::And => {
                        f.if_();
                        self.expr(f, r)?;
                        f.set(res);
                        f.end();
                    }
                    BoolOp::Or => {
                        f.op(I32_EQZ);
                        f.if_();
                        self.expr(f, r)?;
                        f.set(res);
                        f.end();
                    }
                }
                f.get(res);
                Ok(())
            }
            Expr::Unary { op, e } => match op {
                UnOp::Neg => {
                    self.expr(f, e)?;
                    if self.raw {
                        let t = f.new_local(I64);
                        f.set(t);
                        f.i64c(0);
                        f.get(t);
                        f.op(I64_SUB);
                    } else {
                        self.call_rt(f, "__q_neg");
                    }
                    Ok(())
                }
                UnOp::Not => {
                    self.expr(f, e)?;
                    if self.raw {
                        f.raw_truthy();
                        f.op(I32_EQZ);
                        f.op(I64_EXTEND_I32_U);
                    } else {
                        self.call_rt(f, "__q_truthy");
                        f.op(I32_WRAP_I64);
                        f.op(I32_EQZ);
                        self.encode_bool_from_i32(f);
                    }
                    Ok(())
                }
                UnOp::BitNot => Err("WASM backend: '~' is not supported yet".to_string()),
            },
            Expr::Compare { op, l, r } => {
                self.expr(f, l)?;
                self.expr(f, r)?;
                self.emit_cmp(f, *op)
            }
            Expr::Call { name, args, kwargs } => {
                if !kwargs.is_empty() {
                    return Err("WASM backend: keyword arguments are not supported yet".to_string());
                }
                if is_intrinsic(name) {
                    if !self.raw {
                        return Err(format!(
                            "WASM backend: internal function '{}' cannot be called from Python code",
                            name
                        ));
                    }
                    return self.intrinsic(f, name, args);
                }
                if !self.raw {
                    match name.as_str() {
                        "print" | "str" | "int" | "float" | "len" | "bool" | "abs" => {
                            return self.emit_builtin(f, name, args);
                        }
                        _ => {}
                    }
                }
                if let Some(&(idx, fraw)) = self.c.funcs.get(name) {
                    if !self.raw && fraw {
                        return Err(format!(
                            "WASM backend: '{}' is internal to the runtime",
                            name
                        ));
                    }
                    if self.raw && !fraw {
                        return Err("internal: runtime calling a user function".to_string());
                    }
                    let expected = self.c.param_counts[idx as usize - 1];
                    if args.len() != expected {
                        return Err(format!(
                            "WASM backend: function '{}' expects {} argument(s), got {}",
                            name,
                            expected,
                            args.len()
                        ));
                    }
                    for a in args {
                        self.expr(f, a)?;
                    }
                    f.call(idx);
                    return Ok(());
                }
                Err(format!(
                    "WASM backend: unknown function '{}' (stdlib functions are not available yet)",
                    name
                ))
            }
            Expr::MethodCall { obj, name, args, kwargs } => {
                if self.raw {
                    return Err("internal: method call in runtime".to_string());
                }
                if !kwargs.is_empty() {
                    return Err("WASM backend: keyword arguments are not supported yet".to_string());
                }
                if name == "append" && args.len() == 1 {
                    self.expr(f, obj)?;
                    self.expr(f, &args[0])?;
                    self.call_rt(f, "__q_list_push");
                    f.drop();
                    f.i64c(2);
                    return Ok(());
                }
                Err(format!(
                    "WASM backend: method '.{}()' is not supported yet (only list.append)",
                    name
                ))
            }
            Expr::List(items) => {
                f.i64c((items.len() as i64) << 3);
                self.call_rt(f, "__q_list_new");
                let lst = f.new_local(I64);
                f.set(lst);
                for it in items {
                    f.get(lst);
                    self.expr(f, it)?;
                    self.call_rt(f, "__q_list_push");
                    f.drop();
                }
                f.get(lst);
                Ok(())
            }
            Expr::Index { obj, idx } => {
                if self.raw {
                    return Err("internal: indexing in runtime".to_string());
                }
                self.expr(f, obj)?;
                self.expr(f, idx)?;
                self.call_rt(f, "__q_list_get");
                Ok(())
            }
            Expr::FStr(parts) => {
                if parts.is_empty() {
                    let addr = *self
                        .c
                        .strings
                        .get("")
                        .ok_or("internal: empty string missing")?;
                    f.i64c(addr);
                    return Ok(());
                }
                let res = f.new_local(I64);
                let mut first = true;
                for p in parts {
                    match p {
                        FStrPart::Lit(s) => {
                            let addr = *self
                                .c
                                .strings
                                .get(s)
                                .ok_or("internal: f-string literal missing")?;
                            f.i64c(addr);
                        }
                        FStrPart::Expr { expr, spec } => {
                            if spec.is_some() {
                                return Err(
                                    "WASM backend: f-string format specs (like {x:.2f}) are not supported yet"
                                        .to_string(),
                                );
                            }
                            self.expr(f, expr)?;
                            self.call_rt(f, "__q_value_to_str");
                        }
                    }
                    if first {
                        f.set(res);
                        first = false;
                    } else {
                        let tv = f.new_local(I64);
                        f.set(tv);
                        f.get(res);
                        f.get(tv);
                        self.call_rt(f, "__q_str_concat");
                        f.set(res);
                    }
                }
                f.get(res);
                Ok(())
            }
            Expr::Tuple(_)
            | Expr::Set(_)
            | Expr::Dict(_)
            | Expr::ListComp { .. }
            | Expr::Lambda { .. }
            | Expr::Attr { .. }
            | Expr::Slice { .. } => Err(format!(
                "WASM backend: this expression is not supported yet ({})",
                expr_kind(e)
            )),
        }
    }
}

fn expr_kind(e: &Expr) -> &'static str {
    match e {
        Expr::Tuple(_) => "tuple",
        Expr::Set(_) => "set",
        Expr::Dict(_) => "dict",
        Expr::ListComp { .. } => "list comprehension",
        Expr::Lambda { .. } => "lambda",
        Expr::Attr { .. } => "attribute access",
        Expr::Slice { .. } => "slice",
        _ => "expression",
    }
}

#[allow(dead_code)]
fn _unused(_: i64) -> i64 {
    STATIC_BASE
}
