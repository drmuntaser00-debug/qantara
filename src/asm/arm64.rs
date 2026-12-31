//! Direct Python -> ARM64 (AArch64) Linux assembly code generator (v0.47.0).
//!
//! The parsed Python AST (qantara's declared subset) is lowered to GNU as
//! AArch64 assembly for Linux. Values are uniformly tagged i64 exactly as in
//! the WASM and x86-64 backends: int (low 3 bits 0, 61-bit payload), bool
//! (tag 1), None (tag 2), float (tag 3, pointer to f64), str (tag 4, pointer
//! to [len u32][bytes]), list (tag 5, pointer to [len u32][cap u32][data]).
//! The runtime is the same raw-int Python-subset runtime source used by the
//! WASM and x86-64 backends; its `wasm_*` intrinsics are emitted as native
//! AArch64 instructions over a flat region allocated with mmap and kept in
//! x21. No libc is needed: print uses the write syscall (svc #0, x8=64) and
//! exit uses exit_group (x8=94).
//!
//! Register conventions inside generated code:
//!   x0        expression result / primary scratch
//!   x1, x2    binary-op and intrinsic scratch
//!   x19       frame locals base (slot k at [x19, #8*k]); callee-saved
//!   x21       memory region base (mmap result); never written outside _start
//!   x29, x30  frame pointer / link register
//! Arguments are pushed on the stack in 16-byte slots left to right, so the
//! first argument sits deepest and the last is on top at the call.

use std::cell::Cell;
use std::collections::HashMap;

use crate::ast::*;

const STATIC_BASE: i64 = 0x10000;
// 4096 pages of 64 KiB = 256 MiB mapped at startup.
const REGION_PAGES: i64 = 4096;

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

fn mov_imm_lines(reg: &str, v: i64) -> String {
    if v >= -65536 && v <= 65535 {
        return format!("mov {}, #{}", reg, v);
    }
    let u = v as u64;
    let mut out = String::new();
    let mut first = true;
    let mut k = 0;
    while k < 4 {
        let part = ((u >> (16 * k)) & 0xffff) as u32;
        if part != 0 {
            let sh = if k == 0 {
                String::new()
            } else {
                format!(", lsl #{}", 16 * k)
            };
            if first {
                out.push_str(&format!("movz {}, #{}{}\n", reg, part, sh));
                first = false;
            } else {
                out.push_str(&format!("movk {}, #{}{}\n", reg, part, sh));
            }
        }
        k += 1;
    }
    if first {
        out.push_str(&format!("movz {}, #0", reg));
    }
    out.trim_end().to_string()
}

fn add_sp_lines(delta: i64) -> String {
    if delta == 0 {
        return "add sp, sp, #0".to_string();
    }
    if delta <= 4095 {
        return format!("add sp, sp, #{}", delta);
    }
    format!("{}\nadd sp, sp, x16", mov_imm_lines("x16", delta))
}

fn sub_sp_lines(delta: i64) -> String {
    if delta == 0 {
        return "sub sp, sp, #0".to_string();
    }
    if delta <= 4095 {
        return format!("sub sp, sp, #{}", delta);
    }
    format!("{}\nsub sp, sp, x16", mov_imm_lines("x16", delta))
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

pub struct Compiler {
    funcs: HashMap<String, (String, bool)>, // name -> (asm label, raw mode)
    params: HashMap<String, usize>,
    strings: HashMap<String, i64>,
    floats: HashMap<u64, i64>,
    global_slots: HashMap<String, i64>,
    heap_start: i64,
    data: Vec<u8>,
    labels: Cell<u64>,
}

impl Compiler {
    pub fn new(user: &[Stmt], rt_stmts: &[Stmt]) -> Result<Self, String> {
        let mut lits = LitCollector::new();
        for s in rt_stmts {
            lits.stmt(s);
        }
        for s in user {
            lits.stmt(s);
        }
        lits.add_str("");
        let mut globals: Vec<String> = Vec::new();
        collect_globals(user, &mut globals);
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
        let mut funcs: HashMap<String, (String, bool)> = HashMap::new();
        let mut params: HashMap<String, usize> = HashMap::new();
        funcs.insert("__w_box".to_string(), ("qf___w_box".to_string(), true));
        params.insert("__w_box".to_string(), 1);
        funcs.insert("__q_top".to_string(), ("qf___q_top".to_string(), false));
        params.insert("__q_top".to_string(), 0);
        for s in rt_stmts {
            if let Stmt::FuncDef { name, params: p, .. } = s {
                if funcs.contains_key(name) {
                    return Err(format!("duplicate function '{}'", name));
                }
                funcs.insert(name.clone(), (format!("qf_{}", name), true));
                params.insert(name.clone(), p.len());
            }
        }
        for s in user {
            if let Stmt::FuncDef { name, params: p, body, .. } = s {
                if funcs.contains_key(name) {
                    return Err(format!(
                        "function '{}' clashes with a runtime function name (reserved prefix __q_/__w_)",
                        name
                    ));
                }
                for prm in p {
                    if prm.default.is_some() || prm.vararg || prm.varkw || prm.kwonly {
                        return Err(format!(
                            "ARM64 asm backend: function '{}' uses default/*args/**kwargs parameters, which are not supported yet",
                            name
                        ));
                    }
                }
                if body.iter().any(|st| matches!(st, Stmt::FuncDef { .. })) {
                    return Err(format!(
                        "ARM64 asm backend: nested function definitions are not supported yet (in '{}')",
                        name
                    ));
                }
                funcs.insert(name.clone(), (format!("qf_{}", name), false));
                params.insert(name.clone(), p.len());
            }
        }
        Ok(Compiler {
            funcs,
            params,
            strings,
            floats,
            global_slots,
            heap_start,
            data: blob,
            labels: Cell::new(0),
        })
    }

    pub fn compile(&self, user: &[Stmt], rt_stmts: &[Stmt]) -> Result<String, String> {
        let mut out = String::new();
        out.push_str(".text\n.globl _start\n_start:\n");
        // mmap(0x10000000, 256 MiB, PROT_READ|PROT_WRITE, MAP_PRIVATE|MAP_ANON|MAP_NORESERVE, -1, 0)
        out.push_str("mov x8, #222\n");
        out.push_str(&format!("{}\n", mov_imm_lines("x0", 0x10000000)));
        out.push_str(&format!("{}\n", mov_imm_lines("x1", 0x10000000)));
        out.push_str("mov x2, #3\n");
        out.push_str(&format!("{}\n", mov_imm_lines("x3", 0x4022)));
        out.push_str("mov x4, #-1\n");
        out.push_str("mov x5, #0\n");
        out.push_str("svc #0\n");
        out.push_str("cmp x0, #0\n");
        out.push_str("b.lt .Lfail_map\n");
        out.push_str("mov x21, x0\n");
        // copy static data to region + STATIC_BASE (length is a multiple of 8)
        out.push_str("adrp x1, q_data\n");
        out.push_str("add x1, x1, :lo12:q_data\n");
        out.push_str(&format!("{}\n", mov_imm_lines("x9", STATIC_BASE)));
        out.push_str("add x2, x21, x9\n");
        out.push_str(&format!("{}\n", mov_imm_lines("x3", self.data.len() as i64)));
        out.push_str(".Lcopy_data:\n");
        out.push_str("cbz x3, .Lcopy_done\n");
        out.push_str("ldr x4, [x1], #8\n");
        out.push_str("str x4, [x2], #8\n");
        out.push_str("sub x3, x3, #8\n");
        out.push_str("b .Lcopy_data\n");
        out.push_str(".Lcopy_done:\n");
        // heap pointer at region+16, output buffer length at region+20
        out.push_str(&format!("{}\n", mov_imm_lines("x1", 16)));
        out.push_str(&format!("{}\n", mov_imm_lines("x0", self.heap_start)));
        out.push_str("str w0, [x21, x1]\n");
        out.push_str(&format!("{}\n", mov_imm_lines("x1", 20)));
        out.push_str("str wzr, [x21, x1]\n");
        out.push_str("bl qf___q_top\n");
        out.push_str("mov x8, #94\n");
        out.push_str("mov x0, #0\n");
        out.push_str("svc #0\n");
        out.push_str("brk #0\n");
        out.push_str(".Lfail_map:\n");
        out.push_str("mov x8, #94\n");
        out.push_str("mov x0, #2\n");
        out.push_str("svc #0\n");
        out.push_str("brk #0\n");
        // float box helper: arg0 = f64 bits (raw i64) -> tagged float pointer
        out.push_str(concat!(
            "qf___w_box:\n",
            "stp x29, x30, [sp, #-16]!\n",
            "mov x29, sp\n",
            "ldr x0, [x29, #16]\n",
            "str x0, [sp, #-16]!\n",
            "mov x0, #8\n",
            "str x0, [sp, #-16]!\n",
            "bl qf___q_alloc\n",
            "add sp, sp, #16\n",
            "ldr x1, [sp], #16\n",
            "str x1, [x21, x0]\n",
            "orr x0, x0, #3\n",
            "ldp x29, x30, [sp], #16\n",
            "ret\n"
        ));
        for s in rt_stmts {
            if let Stmt::FuncDef { name, params: p, body, .. } = s {
                let label = match self.funcs.get(name) {
                    Some((l, _)) => l.clone(),
                    None => return Err(format!("internal: missing function {}", name)),
                };
                let mut g = Gen::new(self, true);
                let text = g.compile_fn(&label, p, body)?;
                out.push_str(&text);
            }
        }
        for s in user {
            if let Stmt::FuncDef { name, params: p, body, .. } = s {
                let label = match self.funcs.get(name) {
                    Some((l, _)) => l.clone(),
                    None => return Err(format!("internal: missing function {}", name)),
                };
                let mut g = Gen::new(self, false);
                let text = g.compile_fn(&label, p, body)?;
                out.push_str(&text);
            }
        }
        {
            let mut g = Gen::new(self, false);
            let text = g.compile_top("qf___q_top", user)?;
            out.push_str(&text);
        }
        out.push_str(".data\n.balign 8\nq_memsize:\n  .quad 4096\n.balign 8\nq_data:\n");
        if self.data.is_empty() {
            out.push_str("  .byte 0\n");
        } else {
            let mut i = 0usize;
            while i < self.data.len() {
                let end = (i + 16).min(self.data.len());
                out.push_str("  .byte ");
                for j in i..end {
                    if j > i {
                        out.push(',');
                    }
                    out.push_str(&self.data[j].to_string());
                }
                out.push('\n');
                i = end;
            }
        }
        out.push_str(".section .note.GNU-stack,\"\",@progbits\n");
        Ok(out)
    }
}

struct Gen<'a> {
    c: &'a Compiler,
    raw: bool,
    locals: HashMap<String, i64>, // name -> slot offset from x19
    next_slot: i64,
    body: String,
    breaks: Vec<String>,
    conts: Vec<String>,
}

impl<'a> Gen<'a> {
    fn new(c: &'a Compiler, raw: bool) -> Self {
        Gen {
            c,
            raw,
            locals: HashMap::new(),
            next_slot: 0,
            body: String::new(),
            breaks: Vec::new(),
            conts: Vec::new(),
        }
    }

    fn ins(&mut self, s: String) {
        self.body.push_str(&s);
        self.body.push('\n');
    }

    fn new_label(&self, tag: &str) -> String {
        let n = self.c.labels.get();
        self.c.labels.set(n + 1);
        format!(".L{}_{}", tag, n)
    }

    fn alloc_slot(&mut self) -> i64 {
        let off = self.next_slot;
        self.next_slot += 8;
        off
    }

    fn mov_imm(&mut self, v: i64, reg: &str) {
        let s = mov_imm_lines(reg, v);
        self.ins(s);
    }

    fn push_x0(&mut self) {
        self.ins("str x0, [sp, #-16]!".to_string());
    }

    fn pop(&mut self, reg: &str) {
        self.ins(format!("ldr {}, [sp], #16", reg));
    }

    fn add_sp(&mut self, delta: i64) {
        let s = add_sp_lines(delta);
        self.ins(s);
    }

    fn ld_local(&mut self, off: i64) {
        self.ins(format!("ldr x0, [x19, #{}]", off));
    }

    fn st_local(&mut self, off: i64) {
        self.ins(format!("str x0, [x19, #{}]", off));
    }

    fn rt_label(&self, name: &str) -> Result<String, String> {
        match self.c.funcs.get(name) {
            Some((l, _)) => Ok(l.clone()),
            None => Err(format!("internal: runtime function '{}' missing", name)),
        }
    }

    fn call_rt_on_rax(&mut self, name: &str) -> Result<(), String> {
        let l = self.rt_label(name)?;
        self.push_x0();
        self.ins(format!("bl {}", l));
        self.add_sp(16);
        Ok(())
    }

    fn box_rax(&mut self) {
        self.push_x0();
        self.ins("bl qf___w_box".to_string());
        self.add_sp(16);
    }

    fn truthy_branch_false(&mut self, label: &str) -> Result<(), String> {
        if self.raw {
            self.ins(format!("cbz x0, {}", label));
        } else {
            let l = self.rt_label("__q_truthy")?;
            self.push_x0();
            self.ins(format!("bl {}", l));
            self.add_sp(16);
            self.ins(format!("cbz x0, {}", label));
        }
        Ok(())
    }

    fn truthy_branch_true(&mut self, label: &str) -> Result<(), String> {
        if self.raw {
            self.ins(format!("cbnz x0, {}", label));
        } else {
            let l = self.rt_label("__q_truthy")?;
            self.push_x0();
            self.ins(format!("bl {}", l));
            self.add_sp(16);
            self.ins(format!("cbnz x0, {}", label));
        }
        Ok(())
    }

    fn epilogue(&mut self) {
        self.ins("mov sp, x19".to_string());
        self.ins("@@FRAME@@".to_string());
        self.ins("ldp x19, x20, [sp], #16".to_string());
        self.ins("ldp x29, x30, [sp], #16".to_string());
        self.ins("ret".to_string());
    }

    fn finish(&self, label: &str, epilogue_val: i64) -> String {
        let frame = ((self.next_slot + 15) / 16) * 16;
        let body = self.body.replace("@@FRAME@@", &add_sp_lines(frame));
        let mut s = String::new();
        s.push_str(&format!("{}:\n", label));
        s.push_str("stp x29, x30, [sp, #-16]!\n");
        s.push_str("mov x29, sp\n");
        s.push_str("stp x19, x20, [sp, #-16]!\n");
        s.push_str(&sub_sp_lines(frame));
        s.push('\n');
        s.push_str("mov x19, sp\n");
        s.push_str(&body);
        s.push_str(&format!("{}\n", mov_imm_lines("x0", epilogue_val)));
        s.push_str("mov sp, x19\n");
        s.push_str(&add_sp_lines(frame));
        s.push('\n');
        s.push_str("ldp x19, x20, [sp], #16\n");
        s.push_str("ldp x29, x30, [sp], #16\n");
        s.push_str("ret\n");
        s
    }

    fn compile_fn(&mut self, label: &str, params: &[Param], body: &[Stmt]) -> Result<String, String> {
        let mut pslots: Vec<i64> = Vec::new();
        for p in params {
            let slot = self.alloc_slot();
            pslots.push(slot);
            self.locals.insert(p.name.clone(), slot);
        }
        let mut names: Vec<String> = Vec::new();
        collect_assigned(body, &mut names);
        for n in names {
            if !self.locals.contains_key(&n) {
                let slot = self.alloc_slot();
                self.locals.insert(n, slot);
            }
        }
        let n = params.len();
        for (i, slot) in pslots.iter().enumerate() {
            let src = 16 + 16 * (n - 1 - i);
            self.ins(format!("ldr x0, [x29, #{}]", src));
            self.ins(format!("str x0, [x19, #{}]", slot));
        }
        for s in body {
            self.stmt(s)?;
        }
        Ok(self.finish(label, if self.raw { 0 } else { 2 }))
    }

    fn compile_top(&mut self, label: &str, stmts: &[Stmt]) -> Result<String, String> {
        for s in stmts {
            if !matches!(s, Stmt::FuncDef { .. }) {
                self.stmt(s)?;
            }
        }
        Ok(self.finish(label, 2))
    }

    fn load_name(&mut self, name: &str) -> Result<(), String> {
        let local = self.locals.get(name).copied();
        if let Some(slot) = local {
            self.ins(format!("ldr x0, [x19, #{}]", slot));
            return Ok(());
        }
        let glob = self.c.global_slots.get(name).copied();
        if let Some(slot) = glob {
            self.mov_imm(slot, "x1");
            self.ins("ldr x0, [x21, x1]".to_string());
            return Ok(());
        }
        Err(format!("ARM64 asm backend: unknown name '{}'", name))
    }

    fn store_name(&mut self, name: &str) -> Result<(), String> {
        let local = self.locals.get(name).copied();
        if let Some(slot) = local {
            self.ins(format!("str x0, [x19, #{}]", slot));
            return Ok(());
        }
        let glob = self.c.global_slots.get(name).copied();
        if let Some(slot) = glob {
            self.mov_imm(slot, "x1");
            self.ins("str x0, [x21, x1]".to_string());
            return Ok(());
        }
        Err(format!("ARM64 asm backend: cannot assign to '{}'", name))
    }

    fn stmt(&mut self, s: &Stmt) -> Result<(), String> {
        match s {
            Stmt::Pass => Ok(()),
            Stmt::FuncDef { .. } => Err(
                "ARM64 asm backend: nested function definitions are not supported yet".to_string(),
            ),
            Stmt::Assign { name, value } => {
                self.expr(value)?;
                self.store_name(name)
            }
            Stmt::IndexAssign { obj, idx, value } => {
                self.expr(obj)?;
                let t1 = self.alloc_slot();
                self.st_local(t1);
                self.expr(idx)?;
                let t2 = self.alloc_slot();
                self.st_local(t2);
                self.expr(value)?;
                let t3 = self.alloc_slot();
                self.st_local(t3);
                for t in [t1, t2, t3] {
                    self.ld_local(t);
                    self.push_x0();
                }
                let l = self.rt_label("__q_list_set")?;
                self.ins(format!("bl {}", l));
                self.add_sp(48);
                Ok(())
            }
            Stmt::AugAssign { target, op, value } => {
                let name = match target {
                    Expr::Name(n) => n.clone(),
                    _ => {
                        return Err(
                            "ARM64 asm backend: augmented assignment to a non-name target is not supported yet"
                                .to_string(),
                        )
                    }
                };
                self.load_name(&name)?;
                self.push_x0();
                self.expr(value)?;
                self.finish_binop(*op)?;
                self.store_name(&name)
            }
            Stmt::AnnAssign { name, default, .. } => {
                if let Some(v) = default {
                    self.expr(v)?;
                    self.store_name(name)?;
                }
                Ok(())
            }
            Stmt::ExprStmt(e) => {
                self.expr(e)?;
                Ok(())
            }
            Stmt::If { cond, body, orelse } => {
                let l_else = self.new_label("else");
                let l_end = self.new_label("endif");
                self.expr(cond)?;
                self.truthy_branch_false(&l_else)?;
                for st in body {
                    self.stmt(st)?;
                }
                if orelse.is_empty() {
                    self.ins(format!("{}:", l_else));
                } else {
                    self.ins(format!("b {}", l_end));
                    self.ins(format!("{}:", l_else));
                    for st in orelse {
                        self.stmt(st)?;
                    }
                    self.ins(format!("{}:", l_end));
                }
                Ok(())
            }
            Stmt::While { cond, body } => {
                let l_start = self.new_label("wstart");
                let l_end = self.new_label("wend");
                self.breaks.push(l_end.clone());
                self.conts.push(l_start.clone());
                self.ins(format!("{}:", l_start));
                self.expr(cond)?;
                self.truthy_branch_false(&l_end)?;
                for st in body {
                    self.stmt(st)?;
                }
                self.ins(format!("b {}", l_start));
                self.ins(format!("{}:", l_end));
                self.breaks.pop();
                self.conts.pop();
                Ok(())
            }
            Stmt::ForRange { var, start, end, step, body } => {
                self.compile_for_range(var, start, end, step.as_ref(), body)
            }
            Stmt::ForIn { vars, iter, body } => self.compile_for_in(vars, iter, body),
            Stmt::Return(v) => {
                match v {
                    Some(e) => self.expr(e)?,
                    None => self.mov_imm(if self.raw { 0 } else { 2 }, "x0"),
                }
                self.epilogue();
                Ok(())
            }
            Stmt::Break => {
                let l = self.breaks.last().cloned().ok_or("break outside loop")?;
                self.ins(format!("b {}", l));
                Ok(())
            }
            Stmt::Continue => {
                let l = self.conts.last().cloned().ok_or("continue outside loop")?;
                self.ins(format!("b {}", l));
                Ok(())
            }
            Stmt::Import { .. } | Stmt::FromImport { .. } => {
                Err("ARM64 asm backend: imports / stdlib modules are not supported yet".to_string())
            }
            Stmt::ClassDef { .. } => Err("ARM64 asm backend: classes are not supported yet".to_string()),
            Stmt::Try { .. } => Err("ARM64 asm backend: try/except is not supported yet".to_string()),
            Stmt::Match { .. } => Err("ARM64 asm backend: match statements are not supported yet".to_string()),
            Stmt::With { .. } => Err("ARM64 asm backend: with statements are not supported yet".to_string()),
            Stmt::Raise { .. } => Err("ARM64 asm backend: raise is not supported yet".to_string()),
            Stmt::Yield(_) => Err("ARM64 asm backend: yield / generators are not supported yet".to_string()),
            Stmt::TupleAssign { .. } => Err("ARM64 asm backend: tuple assignment is not supported yet".to_string()),
            Stmt::AttrAssign { .. } => Err("ARM64 asm backend: attribute assignment is not supported yet".to_string()),
            Stmt::Assert(_) => Err("ARM64 asm backend: assert is not supported yet".to_string()),
        }
    }

    fn compile_for_range(
        &mut self,
        var: &str,
        start: &Expr,
        end: &Expr,
        step: Option<&Expr>,
        body: &[Stmt],
    ) -> Result<(), String> {
        self.expr(start)?;
        let st = self.alloc_slot();
        self.st_local(st);
        self.expr(end)?;
        let en = self.alloc_slot();
        self.st_local(en);
        let sp = self.alloc_slot();
        match step {
            None => self.mov_imm(if self.raw { 1 } else { 8 }, "x0"),
            Some(s) => self.expr(s)?,
        }
        self.st_local(sp);
        let vr = self.alloc_slot();
        self.ld_local(st);
        self.st_local(vr);
        let l_start = self.new_label("fstart");
        let l_end = self.new_label("fend");
        let l_cont = self.new_label("fcont");
        self.breaks.push(l_end.clone());
        self.conts.push(l_cont.clone());
        self.ins(format!("{}:", l_start));
        if self.raw {
            let l_neg = self.new_label("fneg");
            let l_done = self.new_label("fdone");
            self.ld_local(sp);
            self.ins("cmp x0, #0".to_string());
            self.ins(format!("b.le {}", l_neg));
            self.ld_local(vr);
            self.ins(format!("ldr x1, [x19, #{}]", en));
            self.ins("cmp x0, x1".to_string());
            self.ins("cset x0, lt".to_string());
            self.ins(format!("b {}", l_done));
            self.ins(format!("{}:", l_neg));
            self.ld_local(vr);
            self.ins(format!("ldr x1, [x19, #{}]", en));
            self.ins("cmp x0, x1".to_string());
            self.ins("cset x0, gt".to_string());
            self.ins(format!("{}:", l_done));
            self.ins(format!("cbz x0, {}", l_end));
        } else {
            let l_else = self.new_label("felse");
            let l_done = self.new_label("fdone");
            let l_gt = self.rt_label("__q_gt")?;
            let l_truth = self.rt_label("__q_truthy")?;
            let l_lt = self.rt_label("__q_lt")?;
            self.ld_local(sp);
            self.push_x0();
            self.mov_imm(0, "x0");
            self.push_x0();
            self.ins(format!("bl {}", l_gt));
            self.add_sp(32);
            self.push_x0();
            self.ins(format!("bl {}", l_truth));
            self.add_sp(16);
            self.ins(format!("cbz x0, {}", l_else));
            self.ld_local(vr);
            self.push_x0();
            self.ld_local(en);
            self.push_x0();
            self.ins(format!("bl {}", l_lt));
            self.add_sp(32);
            self.ins(format!("b {}", l_done));
            self.ins(format!("{}:", l_else));
            self.ld_local(vr);
            self.push_x0();
            self.ld_local(en);
            self.push_x0();
            self.ins(format!("bl {}", l_gt));
            self.add_sp(32);
            self.ins(format!("{}:", l_done));
            self.push_x0();
            self.ins(format!("bl {}", l_truth));
            self.add_sp(16);
            self.ins(format!("cbz x0, {}", l_end));
        }
        self.ld_local(vr);
        self.store_name(var)?;
        for stx in body {
            self.stmt(stx)?;
        }
        self.ins(format!("{}:", l_cont));
        if self.raw {
            self.ld_local(vr);
            self.ins(format!("ldr x1, [x19, #{}]", sp));
            self.ins("add x0, x0, x1".to_string());
            self.st_local(vr);
        } else {
            let l_add = self.rt_label("__q_add")?;
            self.ld_local(vr);
            self.push_x0();
            self.ld_local(sp);
            self.push_x0();
            self.ins(format!("bl {}", l_add));
            self.add_sp(32);
            self.st_local(vr);
        }
        self.ins(format!("b {}", l_start));
        self.ins(format!("{}:", l_end));
        self.breaks.pop();
        self.conts.pop();
        Ok(())
    }

    fn compile_for_in(&mut self, vars: &[String], iter: &Expr, body: &[Stmt]) -> Result<(), String> {
        if self.raw {
            return Err("internal: for-in-list in runtime not supported".to_string());
        }
        if vars.len() != 1 {
            return Err("ARM64 asm backend: tuple for-loop targets are not supported yet".to_string());
        }
        let var = &vars[0];
        self.expr(iter)?;
        let lst = self.alloc_slot();
        self.st_local(lst);
        let idx = self.alloc_slot();
        self.ins(format!("mov x0, #0"));
        self.st_local(idx);
        let l_start = self.new_label("istart");
        let l_end = self.new_label("iend");
        let l_cont = self.new_label("icont");
        self.breaks.push(l_end.clone());
        self.conts.push(l_cont.clone());
        let l_len = self.rt_label("__q_len")?;
        let l_lt = self.rt_label("__q_lt")?;
        let l_truth = self.rt_label("__q_truthy")?;
        let l_get = self.rt_label("__q_list_get")?;
        let l_add = self.rt_label("__q_add")?;
        self.ins(format!("{}:", l_start));
        self.ld_local(idx);
        self.push_x0();
        self.ld_local(lst);
        self.push_x0();
        self.ins(format!("bl {}", l_len));
        self.add_sp(16);
        self.push_x0();
        self.ins(format!("bl {}", l_lt));
        self.add_sp(32);
        self.push_x0();
        self.ins(format!("bl {}", l_truth));
        self.add_sp(16);
        self.ins(format!("cbz x0, {}", l_end));
        self.ld_local(lst);
        self.push_x0();
        self.ld_local(idx);
        self.push_x0();
        self.ins(format!("bl {}", l_get));
        self.add_sp(32);
        self.store_name(var)?;
        for stx in body {
            self.stmt(stx)?;
        }
        self.ins(format!("{}:", l_cont));
        self.ld_local(idx);
        self.push_x0();
        self.mov_imm(8, "x0");
        self.push_x0();
        self.ins(format!("bl {}", l_add));
        self.add_sp(32);
        self.st_local(idx);
        self.ins(format!("b {}", l_start));
        self.ins(format!("{}:", l_end));
        self.breaks.pop();
        self.conts.pop();
        Ok(())
    }

    fn trap_on_zero(&mut self, reg: &str) {
        // if reg == 0: exit_group(1) (same nonzero-exit trap as x86-64's #DE)
        let l_ok = self.new_label("nz");
        self.ins(format!("cbnz {}, {}", reg, l_ok));
        self.ins("mov x8, #94".to_string());
        self.ins("mov x0, #1".to_string());
        self.ins("svc #0".to_string());
        self.ins("brk #0".to_string());
        self.ins(format!("{}:", l_ok));
    }

    fn finish_binop(&mut self, op: BinOp) -> Result<(), String> {
        if self.raw {
            self.pop("x1");
            match op {
                BinOp::Add => self.ins("add x0, x1, x0".to_string()),
                BinOp::Sub => self.ins("sub x0, x1, x0".to_string()),
                BinOp::Mul => self.ins("mul x0, x1, x0".to_string()),
                BinOp::FloorDiv => {
                    self.trap_on_zero("x0");
                    self.ins("sdiv x0, x1, x0".to_string());
                }
                BinOp::Mod => {
                    self.trap_on_zero("x0");
                    self.ins("sdiv x2, x1, x0".to_string());
                    self.ins("msub x0, x2, x0, x1".to_string());
                }
                BinOp::BitAnd => self.ins("and x0, x1, x0".to_string()),
                BinOp::BitOr => self.ins("orr x0, x1, x0".to_string()),
                BinOp::BitXor => self.ins("eor x0, x1, x0".to_string()),
                _ => {
                    return Err(format!(
                        "internal: operator {:?} is not supported in the runtime source",
                        op
                    ))
                }
            }
            Ok(())
        } else {
            self.push_x0();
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
                        "ARM64 asm backend: operator {:?} is not supported yet",
                        other
                    ))
                }
            };
            let l = self.rt_label(name)?;
            self.ins(format!("bl {}", l));
            self.add_sp(32);
            Ok(())
        }
    }

    fn emit_builtin(&mut self, name: &str, args: &[Expr]) -> Result<(), String> {
        if name == "print" {
            for (i, a) in args.iter().enumerate() {
                if i > 0 {
                    let l = self.rt_label("__q_print_space")?;
                    self.ins(format!("bl {}", l));
                }
                self.expr(a)?;
                let l = self.rt_label("__q_print_val")?;
                self.push_x0();
                self.ins(format!("bl {}", l));
                self.add_sp(16);
            }
            let l = self.rt_label("__q_print_nl")?;
            self.ins(format!("bl {}", l));
            self.mov_imm(2, "x0");
            return Ok(());
        }
        if args.len() != 1 {
            return Err(format!("ARM64 asm backend: {}() takes exactly one argument here", name));
        }
        self.expr(&args[0])?;
        let rtname = match name {
            "str" => "__q_value_to_str",
            "int" => "__q_int_conv",
            "float" => "__q_float_conv",
            "len" => "__q_len",
            "abs" => "__q_abs",
            "bool" => "__q_truthy",
            _ => unreachable!(),
        };
        self.call_rt_on_rax(rtname)?;
        if name == "bool" {
            self.ins("cmp x0, #0".to_string());
            self.ins("cset x0, ne".to_string());
            self.ins("lsl x0, x0, #3".to_string());
            self.ins("orr x0, x0, #1".to_string());
        }
        Ok(())
    }

    fn intrinsic(&mut self, name: &str, args: &[Expr]) -> Result<(), String> {
        let expected = match name {
            "wasm_trap" | "wasm_memsize" => 0usize,
            "wasm_memgrow"
            | "wasm_load8"
            | "wasm_load32"
            | "wasm_load32s"
            | "wasm_load64"
            | "wasm_f_from_int"
            | "wasm_f_from_raw_int"
            | "wasm_f_to_int"
            | "wasm_f_neg"
            | "wasm_f_floor"
            | "wasm_f_abs"
            | "wasm_f_trunc"
            | "wasm_f_is_zero"
            | "wasm_f_bits_hi"
            | "wasm_f_bits_lo" => 1,
            "wasm_store8"
            | "wasm_store32"
            | "wasm_store64"
            | "wasm_fd_write"
            | "wasm_f_add"
            | "wasm_f_sub"
            | "wasm_f_mul"
            | "wasm_f_div"
            | "wasm_f_eq"
            | "wasm_f_ne"
            | "wasm_f_lt"
            | "wasm_f_le"
            | "wasm_f_gt"
            | "wasm_f_ge" => 2,
            _ => return Err(format!("internal: unknown intrinsic {}", name)),
        };
        if args.len() != expected {
            return Err("ARM64 asm backend: internal intrinsic arity error".to_string());
        }
        for a in args {
            self.expr(a)?;
            self.push_x0();
        }
        match name {
            "wasm_trap" => {
                self.ins("mov x8, #94".to_string());
                self.ins("mov x0, #1".to_string());
                self.ins("svc #0".to_string());
                self.ins("brk #0".to_string());
            }
            "wasm_memsize" => {
                self.ins("adrp x1, q_memsize".to_string());
                self.ins("ldr x0, [x1, :lo12:q_memsize]".to_string());
            }
            "wasm_memgrow" => {
                let l_fail = self.new_label("mgfail");
                let l_done = self.new_label("mgdone");
                self.pop("x0");
                self.ins("adrp x1, q_memsize".to_string());
                self.ins("ldr x3, [x1, :lo12:q_memsize]".to_string());
                self.ins("add x2, x3, x0".to_string());
                self.mov_imm(REGION_PAGES, "x4");
                self.ins("cmp x2, x4".to_string());
                self.ins(format!("b.gt {}", l_fail));
                self.ins("str x2, [x1, :lo12:q_memsize]".to_string());
                self.ins("mov x0, x3".to_string());
                self.ins(format!("b {}", l_done));
                self.ins(format!("{}:", l_fail));
                self.ins("mov x0, #-1".to_string());
                self.ins(format!("{}:", l_done));
            }
            "wasm_load8" => {
                self.pop("x1");
                self.ins("ldrb w0, [x21, x1]".to_string());
            }
            "wasm_store8" => {
                self.pop("x1");
                self.pop("x2");
                self.ins("strb w1, [x21, x2]".to_string());
                self.ins("mov x0, #0".to_string());
            }
            "wasm_load32" => {
                self.pop("x1");
                self.ins("ldr w0, [x21, x1]".to_string());
            }
            "wasm_load32s" => {
                self.pop("x1");
                self.ins("ldrsw x0, [x21, x1]".to_string());
            }
            "wasm_store32" => {
                self.pop("x1");
                self.pop("x2");
                self.ins("str w1, [x21, x2]".to_string());
                self.ins("mov x0, #0".to_string());
            }
            "wasm_load64" => {
                self.pop("x1");
                self.ins("ldr x0, [x21, x1]".to_string());
            }
            "wasm_store64" => {
                self.pop("x1");
                self.pop("x2");
                self.ins("str x1, [x21, x2]".to_string());
                self.ins("mov x0, #0".to_string());
            }
            "wasm_fd_write" => {
                self.pop("x2");
                self.pop("x1");
                self.ins("add x1, x21, x1".to_string());
                self.ins("mov x0, #1".to_string());
                self.ins("mov x8, #64".to_string());
                self.ins("svc #0".to_string());
                self.ins("mov x0, #0".to_string());
            }
            "wasm_f_from_int" => {
                self.pop("x0");
                let l = self.rt_label("__q_val_int")?;
                self.push_x0();
                self.ins(format!("bl {}", l));
                self.add_sp(16);
                self.ins("scvtf d0, x0".to_string());
                self.ins("fmov x0, d0".to_string());
                self.box_rax();
            }
            "wasm_f_from_raw_int" => {
                self.pop("x0");
                self.ins("scvtf d0, x0".to_string());
                self.ins("fmov x0, d0".to_string());
                self.box_rax();
            }
            "wasm_f_to_int" => {
                self.pop("x0");
                self.ins("bic x1, x0, #7".to_string());
                self.ins("ldr d0, [x21, x1]".to_string());
                self.ins("fcvtzs x0, d0".to_string());
                self.ins("lsl x0, x0, #3".to_string());
            }
            "wasm_f_add" | "wasm_f_sub" | "wasm_f_mul" | "wasm_f_div" => {
                self.pop("x1");
                self.pop("x2");
                self.ins("bic x1, x1, #7".to_string());
                self.ins("bic x2, x2, #7".to_string());
                self.ins("ldr d0, [x21, x2]".to_string());
                self.ins("ldr d1, [x21, x1]".to_string());
                let opstr = match name {
                    "wasm_f_add" => "fadd",
                    "wasm_f_sub" => "fsub",
                    "wasm_f_mul" => "fmul",
                    _ => "fdiv",
                };
                self.ins(format!("{} d0, d0, d1", opstr));
                self.ins("fmov x0, d0".to_string());
                self.box_rax();
            }
            "wasm_f_neg" => {
                self.pop("x0");
                self.ins("bic x1, x0, #7".to_string());
                self.ins("ldr d0, [x21, x1]".to_string());
                self.ins("fneg d0, d0".to_string());
                self.ins("fmov x0, d0".to_string());
                self.box_rax();
            }
            "wasm_f_abs" => {
                self.pop("x0");
                self.ins("bic x1, x0, #7".to_string());
                self.ins("ldr d0, [x21, x1]".to_string());
                self.ins("fabs d0, d0".to_string());
                self.ins("fmov x0, d0".to_string());
                self.box_rax();
            }
            "wasm_f_floor" | "wasm_f_trunc" => {
                self.pop("x0");
                self.ins("bic x1, x0, #7".to_string());
                self.ins("ldr d0, [x21, x1]".to_string());
                if name == "wasm_f_floor" {
                    self.ins("frintm d0, d0".to_string());
                } else {
                    self.ins("frintz d0, d0".to_string());
                }
                self.ins("fmov x0, d0".to_string());
                self.box_rax();
            }
            "wasm_f_eq" | "wasm_f_ne" | "wasm_f_lt" | "wasm_f_le" | "wasm_f_gt" | "wasm_f_ge" => {
                self.pop("x1");
                self.pop("x2");
                self.ins("bic x1, x1, #7".to_string());
                self.ins("bic x2, x2, #7".to_string());
                self.ins("ldr d0, [x21, x2]".to_string());
                self.ins("ldr d1, [x21, x1]".to_string());
                self.ins("fcmp d0, d1".to_string());
                let cond = match name {
                    "wasm_f_eq" => "eq",
                    "wasm_f_ne" => "ne",
                    "wasm_f_lt" => "mi",
                    "wasm_f_le" => "ls",
                    "wasm_f_gt" => "gt",
                    _ => "ge",
                };
                self.ins(format!("cset x0, {}", cond));
            }
            "wasm_f_is_zero" => {
                self.pop("x0");
                self.ins("bic x1, x0, #7".to_string());
                self.ins("ldr d0, [x21, x1]".to_string());
                self.ins("fmov d1, xzr".to_string());
                self.ins("fcmp d0, d1".to_string());
                self.ins("cset x0, eq".to_string());
            }
            "wasm_f_bits_hi" => {
                self.pop("x1");
                self.ins("bic x1, x1, #7".to_string());
                self.ins("ldr x0, [x21, x1]".to_string());
                self.ins("lsr x0, x0, #32".to_string());
            }
            "wasm_f_bits_lo" => {
                self.pop("x1");
                self.ins("bic x1, x1, #7".to_string());
                self.ins("ldr w0, [x21, x1]".to_string());
            }
            _ => return Err(format!("internal: unknown intrinsic {}", name)),
        }
        Ok(())
    }

    fn expr(&mut self, e: &Expr) -> Result<(), String> {
        match e {
            Expr::Int(n) => {
                if self.raw {
                    self.mov_imm(*n, "x0");
                } else {
                    const LIM: i64 = 1 << 60;
                    if *n < -LIM || *n >= LIM {
                        return Err(format!(
                            "ARM64 asm backend: integer literal {} is out of the 61-bit range (±2^60)",
                            n
                        ));
                    }
                    self.mov_imm(*n * 8, "x0");
                }
                Ok(())
            }
            Expr::Float(x) => {
                let addr = self
                    .c
                    .floats
                    .get(&x.to_bits())
                    .copied()
                    .ok_or("internal: float literal missing from data")?;
                self.mov_imm(addr, "x0");
                Ok(())
            }
            Expr::Str(s) => {
                let addr = self
                    .c
                    .strings
                    .get(s)
                    .copied()
                    .ok_or("internal: string literal missing from data")?;
                self.mov_imm(addr, "x0");
                Ok(())
            }
            Expr::Bool(b) => {
                let v = if self.raw {
                    if *b { 1 } else { 0 }
                } else if *b {
                    9
                } else {
                    1
                };
                self.mov_imm(v, "x0");
                Ok(())
            }
            Expr::None => {
                self.mov_imm(if self.raw { 0 } else { 2 }, "x0");
                Ok(())
            }
            Expr::Name(n) => self.load_name(n),
            Expr::Bin { op, l, r } => {
                self.expr(l)?;
                self.push_x0();
                self.expr(r)?;
                self.finish_binop(*op)
            }
            Expr::BoolOp { op, l, r } => {
                let res = self.alloc_slot();
                self.expr(l)?;
                self.st_local(res);
                let end = self.new_label("bop");
                match op {
                    BoolOp::And => self.truthy_branch_false(&end)?,
                    BoolOp::Or => self.truthy_branch_true(&end)?,
                }
                self.expr(r)?;
                self.st_local(res);
                self.ins(format!("{}:", end));
                self.ld_local(res);
                Ok(())
            }
            Expr::Unary { op, e } => match op {
                UnOp::Neg => {
                    self.expr(e)?;
                    if self.raw {
                        self.ins("neg x0, x0".to_string());
                    } else {
                        self.call_rt_on_rax("__q_neg")?;
                    }
                    Ok(())
                }
                UnOp::Not => {
                    self.expr(e)?;
                    if self.raw {
                        self.ins("cmp x0, #0".to_string());
                        self.ins("cset x0, eq".to_string());
                    } else {
                        self.call_rt_on_rax("__q_truthy")?;
                        self.ins("cmp x0, #0".to_string());
                        self.ins("cset x0, eq".to_string());
                        self.ins("lsl x0, x0, #3".to_string());
                        self.ins("orr x0, x0, #1".to_string());
                    }
                    Ok(())
                }
                UnOp::BitNot => Err("ARM64 asm backend: '~' is not supported yet".to_string()),
            },
            Expr::Compare { op, l, r } => {
                self.expr(l)?;
                self.push_x0();
                self.expr(r)?;
                if self.raw {
                    self.pop("x1");
                    self.ins("cmp x1, x0".to_string());
                    let cond = match op {
                        CmpOp::Eq => "eq",
                        CmpOp::Ne => "ne",
                        CmpOp::Lt => "lt",
                        CmpOp::Le => "le",
                        CmpOp::Gt => "gt",
                        CmpOp::Ge => "ge",
                        _ => {
                            return Err("internal: comparison not supported in the runtime source".to_string())
                        }
                    };
                    self.ins(format!("cset x0, {}", cond));
                    Ok(())
                } else {
                    self.push_x0();
                    let name = match op {
                        CmpOp::Eq => "__q_eq",
                        CmpOp::Ne => "__q_ne",
                        CmpOp::Lt => "__q_lt",
                        CmpOp::Le => "__q_le",
                        CmpOp::Gt => "__q_gt",
                        CmpOp::Ge => "__q_ge",
                        other => {
                            return Err(format!(
                                "ARM64 asm backend: comparison {:?} is not supported yet",
                                other
                            ))
                        }
                    };
                    let l = self.rt_label(name)?;
                    self.ins(format!("bl {}", l));
                    self.add_sp(32);
                    Ok(())
                }
            }
            Expr::Call { name, args, kwargs } => {
                if !kwargs.is_empty() {
                    return Err("ARM64 asm backend: keyword arguments are not supported yet".to_string());
                }
                if is_intrinsic(name) {
                    if !self.raw {
                        return Err(format!(
                            "ARM64 asm backend: internal function '{}' cannot be called from Python code",
                            name
                        ));
                    }
                    return self.intrinsic(name, args);
                }
                if !self.raw {
                    match name.as_str() {
                        "print" | "str" | "int" | "float" | "len" | "bool" | "abs" => {
                            return self.emit_builtin(name, args);
                        }
                        _ => {}
                    }
                }
                let info = self.c.funcs.get(name).cloned();
                if let Some((label, fraw)) = info {
                    if !self.raw && fraw {
                        return Err(format!("ARM64 asm backend: '{}' is internal to the runtime", name));
                    }
                    if self.raw && !fraw {
                        return Err("internal: runtime calling a user function".to_string());
                    }
                    let expected = self.c.params.get(name).copied().unwrap_or(0);
                    if args.len() != expected {
                        return Err(format!(
                            "ARM64 asm backend: function '{}' expects {} argument(s), got {}",
                            name,
                            expected,
                            args.len()
                        ));
                    }
                    for a in args {
                        self.expr(a)?;
                        self.push_x0();
                    }
                    self.ins(format!("bl {}", label));
                    if !args.is_empty() {
                        self.add_sp((args.len() as i64) * 16);
                    }
                    Ok(())
                } else {
                    Err(format!(
                        "ARM64 asm backend: unknown function '{}' (stdlib functions are not available yet)",
                        name
                    ))
                }
            }
            Expr::MethodCall { obj, name, args, kwargs } => {
                if self.raw {
                    return Err("internal: method call in runtime".to_string());
                }
                if !kwargs.is_empty() {
                    return Err("ARM64 asm backend: keyword arguments are not supported yet".to_string());
                }
                if name == "append" && args.len() == 1 {
                    self.expr(obj)?;
                    self.push_x0();
                    self.expr(&args[0])?;
                    self.push_x0();
                    let l = self.rt_label("__q_list_push")?;
                    self.ins(format!("bl {}", l));
                    self.add_sp(32);
                    self.mov_imm(2, "x0");
                    return Ok(());
                }
                Err(format!(
                    "ARM64 asm backend: method '.{}()' is not supported yet (only list.append)",
                    name
                ))
            }
            Expr::List(items) => {
                self.mov_imm((items.len() as i64) * 8, "x0");
                self.push_x0();
                let lnew = self.rt_label("__q_list_new")?;
                self.ins(format!("bl {}", lnew));
                self.add_sp(16);
                let lst = self.alloc_slot();
                self.st_local(lst);
                for it in items {
                    self.ld_local(lst);
                    self.push_x0();
                    self.expr(it)?;
                    self.push_x0();
                    let lpush = self.rt_label("__q_list_push")?;
                    self.ins(format!("bl {}", lpush));
                    self.add_sp(32);
                }
                self.ld_local(lst);
                Ok(())
            }
            Expr::Index { obj, idx } => {
                if self.raw {
                    return Err("internal: indexing in runtime".to_string());
                }
                self.expr(obj)?;
                self.push_x0();
                self.expr(idx)?;
                self.push_x0();
                let l = self.rt_label("__q_list_get")?;
                self.ins(format!("bl {}", l));
                self.add_sp(32);
                Ok(())
            }
            Expr::FStr(parts) => {
                if parts.is_empty() {
                    let addr = self
                        .c
                        .strings
                        .get("")
                        .copied()
                        .ok_or("internal: empty string missing")?;
                    self.mov_imm(addr, "x0");
                    return Ok(());
                }
                let res = self.alloc_slot();
                let mut first = true;
                for p in parts {
                    match p {
                        FStrPart::Lit(s) => {
                            let addr = self
                                .c
                                .strings
                                .get(s)
                                .copied()
                                .ok_or("internal: f-string literal missing")?;
                            self.mov_imm(addr, "x0");
                        }
                        FStrPart::Expr { expr, spec } => {
                            if spec.is_some() {
                                return Err(
                                    "ARM64 asm backend: f-string format specs (like {x:.2f}) are not supported yet"
                                        .to_string(),
                                );
                            }
                            self.expr(expr)?;
                            self.call_rt_on_rax("__q_value_to_str")?;
                        }
                    }
                    if first {
                        self.st_local(res);
                        first = false;
                    } else {
                        let part = self.alloc_slot();
                        self.st_local(part);
                        self.ld_local(res);
                        self.push_x0();
                        self.ld_local(part);
                        self.push_x0();
                        let l = self.rt_label("__q_str_concat")?;
                        self.ins(format!("bl {}", l));
                        self.add_sp(32);
                        self.st_local(res);
                    }
                }
                self.ld_local(res);
                Ok(())
            }
            Expr::Tuple(_)
            | Expr::Set(_)
            | Expr::Dict(_)
            | Expr::ListComp { .. }
            | Expr::Lambda { .. }
            | Expr::Attr { .. }
            | Expr::Slice { .. } => Err(format!(
                "ARM64 asm backend: this expression is not supported yet ({})",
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
