//! Direct Python -> x86-64 Linux assembly code generator (v0.46.0).
//!
//! The parsed Python AST (qantara's declared subset) is lowered to GNU as
//! (AT&T syntax) x86-64 assembly. Values are uniformly tagged i64 exactly as
//! in the WASM backend: int (low 3 bits 0, 61-bit payload), bool (tag 1),
//! None (tag 2), float (tag 3, pointer to f64), str (tag 4, pointer to
//! [len u32][bytes]), list (tag 5, pointer to [len u32][cap u32][data ptr]).
//! The runtime is the same raw-int Python-subset runtime source used by the
//! WASM backend; its `wasm_*` intrinsics are emitted as native x86-64
//! instructions over a flat region allocated with mmap and kept in %r14.
//! No libc is needed: print uses the write syscall and exit uses exit_group.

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
                            "x86-64 asm backend: function '{}' uses default/*args/**kwargs parameters, which are not supported yet",
                            name
                        ));
                    }
                }
                if body.iter().any(|st| matches!(st, Stmt::FuncDef { .. })) {
                    return Err(format!(
                        "x86-64 asm backend: nested function definitions are not supported yet (in '{}')",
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
        // mmap(NULL-hint 0x10000000, 256 MiB, RW, PRIVATE|ANON|NORESERVE, -1, 0)
        out.push_str("  movq $9, %rax\n");
        out.push_str("  movl $0x10000000, %edi\n");
        out.push_str("  movl $0x10000000, %esi\n");
        out.push_str("  movl $3, %edx\n");
        out.push_str("  movl $0x4022, %r10d\n");
        out.push_str("  movq $-1, %r8\n");
        out.push_str("  xorl %r9d, %r9d\n");
        out.push_str("  syscall\n");
        out.push_str("  testq %rax, %rax\n  js .Lfail_map\n  movq %rax, %r14\n");
        out.push_str(&format!(
            "  leaq q_data(%rip), %rsi\n  leaq {}(%r14), %rdi\n  movq ${}, %rcx\n  rep movsb\n",
            STATIC_BASE,
            self.data.len()
        ));
        out.push_str(&format!(
            "  movl ${}, 16(%r14)\n  movl $0, 20(%r14)\n",
            self.heap_start
        ));
        out.push_str("  call qf___q_top\n");
        out.push_str("  movq $231, %rax\n  xorl %edi, %edi\n  syscall\n");
        out.push_str("  ud2\n");
        out.push_str(".Lfail_map:\n  movq $231, %rax\n  movq $2, %rdi\n  syscall\n  ud2\n");
        // float box helper: arg0 = f64 bits (raw i64) -> tagged float pointer
        out.push_str(concat!(
            "qf___w_box:\n",
            "  pushq %rbp\n",
            "  movq %rsp, %rbp\n",
            "  movq 16(%rbp), %rax\n",
            "  pushq %rax\n",
            "  movq $8, %rax\n",
            "  pushq %rax\n",
            "  call qf___q_alloc\n",
            "  addq $8, %rsp\n",
            "  popq %rdx\n",
            "  movq %rdx, (%r14,%rax)\n",
            "  orq $3, %rax\n",
            "  leave\n",
            "  ret\n"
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
        out.push_str(".data\nq_memsize:\n  .quad 4096\nq_data:\n");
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
    locals: HashMap<String, i64>,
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
        self.next_slot += 8;
        self.next_slot
    }

    fn imm(&mut self, n: i64, reg: &str) {
        if n >= i32::MIN as i64 && n <= i32::MAX as i64 {
            self.ins(format!("movq ${}, %{}", n, reg));
        } else {
            self.ins(format!("movabsq ${:#x}, %{}", n as u64, reg));
        }
    }

    fn rt_label(&self, name: &str) -> Result<String, String> {
        match self.c.funcs.get(name) {
            Some((l, _)) => Ok(l.clone()),
            None => Err(format!("internal: runtime function '{}' missing", name)),
        }
    }

    fn call_rt_on_rax(&mut self, name: &str) -> Result<(), String> {
        let l = self.rt_label(name)?;
        self.ins("pushq %rax".to_string());
        self.ins(format!("call {}", l));
        self.ins("addq $8, %rsp".to_string());
        Ok(())
    }

    fn box_rax(&mut self) {
        self.ins("pushq %rax".to_string());
        self.ins("call qf___w_box".to_string());
        self.ins("addq $8, %rsp".to_string());
    }

    fn finish(&self, label: &str, epilogue_val: i64) -> String {
        let frame = ((self.next_slot + 15) / 16) * 16;
        let mut s = String::new();
        s.push_str(&format!("{}:\n  pushq %rbp\n  movq %rsp, %rbp\n", label));
        if frame > 0 {
            s.push_str(&format!("  subq ${}, %rsp\n", frame));
        }
        s.push_str(&self.body);
        s.push_str(&format!("  movq ${}, %rax\n  leave\n  ret\n", epilogue_val));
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
            let src = 16 + 8 * (n - 1 - i);
            self.ins(format!("movq {}(%rbp), %rax", src));
            self.ins(format!("movq %rax, -{}(%rbp)", slot));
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
            self.ins(format!("movq -{}(%rbp), %rax", slot));
            return Ok(());
        }
        let glob = self.c.global_slots.get(name).copied();
        if let Some(slot) = glob {
            self.imm(slot, "rcx");
            self.ins("movq (%r14,%rcx), %rax".to_string());
            return Ok(());
        }
        Err(format!("x86-64 asm backend: unknown name '{}'", name))
    }

    fn store_name(&mut self, name: &str) -> Result<(), String> {
        let local = self.locals.get(name).copied();
        if let Some(slot) = local {
            self.ins(format!("movq %rax, -{}(%rbp)", slot));
            return Ok(());
        }
        let glob = self.c.global_slots.get(name).copied();
        if let Some(slot) = glob {
            self.imm(slot, "rcx");
            self.ins("movq %rax, (%r14,%rcx)".to_string());
            return Ok(());
        }
        Err(format!("x86-64 asm backend: cannot assign to '{}'", name))
    }

    fn cond_test(&mut self) -> Result<(), String> {
        if self.raw {
            self.ins("testq %rax, %rax".to_string());
        } else {
            let l = self.rt_label("__q_truthy")?;
            self.ins("pushq %rax".to_string());
            self.ins(format!("call {}", l));
            self.ins("addq $8, %rsp".to_string());
            self.ins("testq %rax, %rax".to_string());
        }
        Ok(())
    }

    fn stmt(&mut self, s: &Stmt) -> Result<(), String> {
        match s {
            Stmt::Pass => Ok(()),
            Stmt::FuncDef { .. } => Err("x86-64 asm backend: nested function definitions are not supported yet".to_string()),
            Stmt::Assign { name, value } => {
                self.expr(value)?;
                self.store_name(name)
            }
            Stmt::IndexAssign { obj, idx, value } => {
                self.expr(obj)?;
                let t1 = self.alloc_slot();
                self.ins(format!("movq %rax, -{}(%rbp)", t1));
                self.expr(idx)?;
                let t2 = self.alloc_slot();
                self.ins(format!("movq %rax, -{}(%rbp)", t2));
                self.expr(value)?;
                let t3 = self.alloc_slot();
                self.ins(format!("movq %rax, -{}(%rbp)", t3));
                for t in [t1, t2, t3] {
                    self.ins(format!("movq -{}(%rbp), %rax", t));
                    self.ins("pushq %rax".to_string());
                }
                let l = self.rt_label("__q_list_set")?;
                self.ins(format!("call {}", l));
                self.ins("addq $24, %rsp".to_string());
                Ok(())
            }
            Stmt::AugAssign { target, op, value } => {
                let name = match target {
                    Expr::Name(n) => n.clone(),
                    _ => {
                        return Err(
                            "x86-64 asm backend: augmented assignment to a non-name target is not supported yet"
                                .to_string(),
                        )
                    }
                };
                self.load_name(&name)?;
                self.ins("pushq %rax".to_string());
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
                self.cond_test()?;
                self.ins(format!("je {}", l_else));
                for st in body {
                    self.stmt(st)?;
                }
                if orelse.is_empty() {
                    self.ins(format!("{}:", l_else));
                } else {
                    self.ins(format!("jmp {}", l_end));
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
                self.cond_test()?;
                self.ins(format!("je {}", l_end));
                for st in body {
                    self.stmt(st)?;
                }
                self.ins(format!("jmp {}", l_start));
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
                    None => self.imm(if self.raw { 0 } else { 2 }, "rax"),
                }
                self.ins("leave".to_string());
                self.ins("ret".to_string());
                Ok(())
            }
            Stmt::Break => {
                let l = self.breaks.last().cloned().ok_or("break outside loop")?;
                self.ins(format!("jmp {}", l));
                Ok(())
            }
            Stmt::Continue => {
                let l = self.conts.last().cloned().ok_or("continue outside loop")?;
                self.ins(format!("jmp {}", l));
                Ok(())
            }
            Stmt::Import { .. } | Stmt::FromImport { .. } => {
                Err("x86-64 asm backend: imports / stdlib modules are not supported yet".to_string())
            }
            Stmt::ClassDef { .. } => Err("x86-64 asm backend: classes are not supported yet".to_string()),
            Stmt::Try { .. } => Err("x86-64 asm backend: try/except is not supported yet".to_string()),
            Stmt::Match { .. } => Err("x86-64 asm backend: match statements are not supported yet".to_string()),
            Stmt::With { .. } => Err("x86-64 asm backend: with statements are not supported yet".to_string()),
            Stmt::Raise { .. } => Err("x86-64 asm backend: raise is not supported yet".to_string()),
            Stmt::Yield(_) => Err("x86-64 asm backend: yield / generators are not supported yet".to_string()),
            Stmt::TupleAssign { .. } => Err("x86-64 asm backend: tuple assignment is not supported yet".to_string()),
            Stmt::AttrAssign { .. } => Err("x86-64 asm backend: attribute assignment is not supported yet".to_string()),
            Stmt::Assert(_) => Err("x86-64 asm backend: assert is not supported yet".to_string()),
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
        self.ins(format!("movq %rax, -{}(%rbp)", st));
        self.expr(end)?;
        let en = self.alloc_slot();
        self.ins(format!("movq %rax, -{}(%rbp)", en));
        let sp = self.alloc_slot();
        match step {
            None => self.imm(if self.raw { 1 } else { 8 }, "rax"),
            Some(s) => self.expr(s)?,
        }
        self.ins(format!("movq %rax, -{}(%rbp)", sp));
        let vr = self.alloc_slot();
        self.ins(format!("movq -{}(%rbp), %rax", st));
        self.ins(format!("movq %rax, -{}(%rbp)", vr));
        let l_start = self.new_label("fstart");
        let l_end = self.new_label("fend");
        let l_cont = self.new_label("fcont");
        self.breaks.push(l_end.clone());
        self.conts.push(l_cont.clone());
        self.ins(format!("{}:", l_start));
        if self.raw {
            let l_neg = self.new_label("fneg");
            let l_done = self.new_label("fdone");
            self.ins(format!("cmpq $0, -{}(%rbp)", sp));
            self.ins(format!("jle {}", l_neg));
            self.ins(format!("movq -{}(%rbp), %rax", vr));
            self.ins(format!("cmpq -{}(%rbp), %rax", en));
            self.ins("setl %al".to_string());
            self.ins("movzbq %al, %rax".to_string());
            self.ins(format!("jmp {}", l_done));
            self.ins(format!("{}:", l_neg));
            self.ins(format!("movq -{}(%rbp), %rax", vr));
            self.ins(format!("cmpq -{}(%rbp), %rax", en));
            self.ins("setg %al".to_string());
            self.ins("movzbq %al, %rax".to_string());
            self.ins(format!("{}:", l_done));
            self.ins("testq %rax, %rax".to_string());
            self.ins(format!("je {}", l_end));
        } else {
            let l_else = self.new_label("felse");
            let l_done = self.new_label("fdone");
            let l_gt = self.rt_label("__q_gt")?;
            let l_truth = self.rt_label("__q_truthy")?;
            let l_lt = self.rt_label("__q_lt")?;
            self.ins(format!("movq -{}(%rbp), %rax", sp));
            self.ins("pushq %rax".to_string());
            self.imm(0, "rax");
            self.ins("pushq %rax".to_string());
            self.ins(format!("call {}", l_gt));
            self.ins("addq $16, %rsp".to_string());
            self.ins("pushq %rax".to_string());
            self.ins(format!("call {}", l_truth));
            self.ins("addq $8, %rsp".to_string());
            self.ins("testq %rax, %rax".to_string());
            self.ins(format!("je {}", l_else));
            self.ins(format!("movq -{}(%rbp), %rax", vr));
            self.ins("pushq %rax".to_string());
            self.ins(format!("movq -{}(%rbp), %rax", en));
            self.ins("pushq %rax".to_string());
            self.ins(format!("call {}", l_lt));
            self.ins("addq $16, %rsp".to_string());
            self.ins(format!("jmp {}", l_done));
            self.ins(format!("{}:", l_else));
            self.ins(format!("movq -{}(%rbp), %rax", vr));
            self.ins("pushq %rax".to_string());
            self.ins(format!("movq -{}(%rbp), %rax", en));
            self.ins("pushq %rax".to_string());
            self.ins(format!("call {}", l_gt));
            self.ins("addq $16, %rsp".to_string());
            self.ins(format!("{}:", l_done));
            self.ins("pushq %rax".to_string());
            self.ins(format!("call {}", l_truth));
            self.ins("addq $8, %rsp".to_string());
            self.ins("testq %rax, %rax".to_string());
            self.ins(format!("je {}", l_end));
        }
        self.ins(format!("movq -{}(%rbp), %rax", vr));
        self.store_name(var)?;
        for stx in body {
            self.stmt(stx)?;
        }
        self.ins(format!("{}:", l_cont));
        if self.raw {
            self.ins(format!("movq -{}(%rbp), %rax", vr));
            self.ins(format!("addq -{}(%rbp), %rax", sp));
            self.ins(format!("movq %rax, -{}(%rbp)", vr));
        } else {
            let l_add = self.rt_label("__q_add")?;
            self.ins(format!("movq -{}(%rbp), %rax", vr));
            self.ins("pushq %rax".to_string());
            self.ins(format!("movq -{}(%rbp), %rax", sp));
            self.ins("pushq %rax".to_string());
            self.ins(format!("call {}", l_add));
            self.ins("addq $16, %rsp".to_string());
            self.ins(format!("movq %rax, -{}(%rbp)", vr));
        }
        self.ins(format!("jmp {}", l_start));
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
            return Err("x86-64 asm backend: tuple for-loop targets are not supported yet".to_string());
        }
        let var = &vars[0];
        self.expr(iter)?;
        let lst = self.alloc_slot();
        self.ins(format!("movq %rax, -{}(%rbp)", lst));
        let idx = self.alloc_slot();
        self.ins(format!("movq $0, -{}(%rbp)", idx));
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
        self.ins(format!("movq -{}(%rbp), %rax", idx));
        self.ins("pushq %rax".to_string());
        self.ins(format!("movq -{}(%rbp), %rax", lst));
        self.ins("pushq %rax".to_string());
        self.ins(format!("call {}", l_len));
        self.ins("addq $8, %rsp".to_string());
        self.ins("pushq %rax".to_string());
        self.ins(format!("call {}", l_lt));
        self.ins("addq $16, %rsp".to_string());
        self.ins("pushq %rax".to_string());
        self.ins(format!("call {}", l_truth));
        self.ins("addq $8, %rsp".to_string());
        self.ins("testq %rax, %rax".to_string());
        self.ins(format!("je {}", l_end));
        self.ins(format!("movq -{}(%rbp), %rax", lst));
        self.ins("pushq %rax".to_string());
        self.ins(format!("movq -{}(%rbp), %rax", idx));
        self.ins("pushq %rax".to_string());
        self.ins(format!("call {}", l_get));
        self.ins("addq $16, %rsp".to_string());
        self.store_name(var)?;
        for stx in body {
            self.stmt(stx)?;
        }
        self.ins(format!("{}:", l_cont));
        self.ins(format!("movq -{}(%rbp), %rax", idx));
        self.ins("pushq %rax".to_string());
        self.imm(8, "rax");
        self.ins("pushq %rax".to_string());
        self.ins(format!("call {}", l_add));
        self.ins("addq $16, %rsp".to_string());
        self.ins(format!("movq %rax, -{}(%rbp)", idx));
        self.ins(format!("jmp {}", l_start));
        self.ins(format!("{}:", l_end));
        self.breaks.pop();
        self.conts.pop();
        Ok(())
    }

    fn finish_binop(&mut self, op: BinOp) -> Result<(), String> {
        if self.raw {
            self.ins("popq %rcx".to_string());
            match op {
                BinOp::Add => self.ins("addq %rcx, %rax".to_string()),
                BinOp::Sub => {
                    self.ins("subq %rax, %rcx".to_string());
                    self.ins("movq %rcx, %rax".to_string());
                }
                BinOp::Mul => self.ins("imulq %rcx, %rax".to_string()),
                BinOp::FloorDiv => {
                    self.ins("movq %rax, %r8".to_string());
                    self.ins("movq %rcx, %rax".to_string());
                    self.ins("cqto".to_string());
                    self.ins("idivq %r8".to_string());
                }
                BinOp::Mod => {
                    self.ins("movq %rax, %r8".to_string());
                    self.ins("movq %rcx, %rax".to_string());
                    self.ins("cqto".to_string());
                    self.ins("idivq %r8".to_string());
                    self.ins("movq %rdx, %rax".to_string());
                }
                BinOp::BitAnd => self.ins("andq %rcx, %rax".to_string()),
                BinOp::BitOr => self.ins("orq %rcx, %rax".to_string()),
                BinOp::BitXor => self.ins("xorq %rcx, %rax".to_string()),
                _ => {
                    return Err(format!(
                        "internal: operator {:?} is not supported in the runtime source",
                        op
                    ))
                }
            }
            Ok(())
        } else {
            self.ins("pushq %rax".to_string());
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
                        "x86-64 asm backend: operator {:?} is not supported yet",
                        other
                    ))
                }
            };
            let l = self.rt_label(name)?;
            self.ins(format!("call {}", l));
            self.ins("addq $16, %rsp".to_string());
            Ok(())
        }
    }

    fn emit_builtin(&mut self, name: &str, args: &[Expr]) -> Result<(), String> {
        if name == "print" {
            for (i, a) in args.iter().enumerate() {
                if i > 0 {
                    let l = self.rt_label("__q_print_space")?;
                    self.ins(format!("call {}", l));
                }
                self.expr(a)?;
                let l = self.rt_label("__q_print_val")?;
                self.ins("pushq %rax".to_string());
                self.ins(format!("call {}", l));
                self.ins("addq $8, %rsp".to_string());
            }
            let l = self.rt_label("__q_print_nl")?;
            self.ins(format!("call {}", l));
            self.imm(2, "rax");
            return Ok(());
        }
        if args.len() != 1 {
            return Err(format!("x86-64 asm backend: {}() takes exactly one argument here", name));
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
            self.ins("testq %rax, %rax".to_string());
            self.ins("setne %al".to_string());
            self.ins("movzbq %al, %rax".to_string());
            self.ins("shlq $3, %rax".to_string());
            self.ins("orq $1, %rax".to_string());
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
            return Err("x86-64 asm backend: internal intrinsic arity error".to_string());
        }
        for a in args {
            self.expr(a)?;
            self.ins("pushq %rax".to_string());
        }
        match name {
            "wasm_trap" => {
                self.ins("movq $231, %rax".to_string());
                self.ins("movq $1, %rdi".to_string());
                self.ins("syscall".to_string());
                self.ins("ud2".to_string());
            }
            "wasm_memsize" => {
                self.ins("movq q_memsize(%rip), %rax".to_string());
            }
            "wasm_memgrow" => {
                let l_fail = self.new_label("mgfail");
                let l_done = self.new_label("mgdone");
                self.ins("popq %rax".to_string());
                self.ins("movq q_memsize(%rip), %rcx".to_string());
                self.ins("movq %rcx, %rdx".to_string());
                self.ins("addq %rax, %rdx".to_string());
                self.ins(format!("cmpq ${}, %rdx", REGION_PAGES));
                self.ins(format!("jg {}", l_fail));
                self.ins("movq %rdx, q_memsize(%rip)".to_string());
                self.ins("movq %rcx, %rax".to_string());
                self.ins(format!("jmp {}", l_done));
                self.ins(format!("{}:", l_fail));
                self.ins("movq $-1, %rax".to_string());
                self.ins(format!("{}:", l_done));
            }
            "wasm_load8" => {
                self.ins("popq %rax".to_string());
                self.ins("movzbq (%r14,%rax), %rax".to_string());
            }
            "wasm_store8" => {
                self.ins("popq %rcx".to_string());
                self.ins("popq %rdx".to_string());
                self.ins("movb %cl, (%r14,%rdx)".to_string());
                self.ins("xorl %eax, %eax".to_string());
            }
            "wasm_load32" => {
                self.ins("popq %rax".to_string());
                self.ins("movl (%r14,%rax), %eax".to_string());
            }
            "wasm_load32s" => {
                self.ins("popq %rax".to_string());
                self.ins("movslq (%r14,%rax), %rax".to_string());
            }
            "wasm_store32" => {
                self.ins("popq %rcx".to_string());
                self.ins("popq %rdx".to_string());
                self.ins("movl %ecx, (%r14,%rdx)".to_string());
                self.ins("xorl %eax, %eax".to_string());
            }
            "wasm_load64" => {
                self.ins("popq %rax".to_string());
                self.ins("movq (%r14,%rax), %rax".to_string());
            }
            "wasm_store64" => {
                self.ins("popq %rcx".to_string());
                self.ins("popq %rdx".to_string());
                self.ins("movq %rcx, (%r14,%rdx)".to_string());
                self.ins("xorl %eax, %eax".to_string());
            }
            "wasm_fd_write" => {
                self.ins("popq %rdx".to_string());
                self.ins("popq %rax".to_string());
                self.ins("leaq (%r14,%rax), %rsi".to_string());
                self.ins("movq $1, %rax".to_string());
                self.ins("movq $1, %rdi".to_string());
                self.ins("syscall".to_string());
                self.ins("xorl %eax, %eax".to_string());
            }
            "wasm_f_from_int" => {
                self.ins("popq %rax".to_string());
                let l = self.rt_label("__q_val_int")?;
                self.ins("pushq %rax".to_string());
                self.ins(format!("call {}", l));
                self.ins("addq $8, %rsp".to_string());
                self.ins("cvtsi2sdq %rax, %xmm0".to_string());
                self.ins("movq %xmm0, %rax".to_string());
                self.box_rax();
            }
            "wasm_f_from_raw_int" => {
                self.ins("popq %rax".to_string());
                self.ins("cvtsi2sdq %rax, %xmm0".to_string());
                self.ins("movq %xmm0, %rax".to_string());
                self.box_rax();
            }
            "wasm_f_to_int" => {
                self.ins("popq %rax".to_string());
                self.ins("andq $-8, %rax".to_string());
                self.ins("movq (%r14,%rax), %xmm0".to_string());
                self.ins("cvttsd2siq %xmm0, %rax".to_string());
                self.ins("shlq $3, %rax".to_string());
            }
            "wasm_f_add" | "wasm_f_sub" | "wasm_f_mul" | "wasm_f_div" => {
                self.ins("popq %rcx".to_string());
                self.ins("popq %rdx".to_string());
                self.ins("andq $-8, %rcx".to_string());
                self.ins("andq $-8, %rdx".to_string());
                self.ins("movsd (%r14,%rdx), %xmm0".to_string());
                let opstr = match name {
                    "wasm_f_add" => "addsd",
                    "wasm_f_sub" => "subsd",
                    "wasm_f_mul" => "mulsd",
                    _ => "divsd",
                };
                self.ins(format!("{} (%r14,%rcx), %xmm0", opstr));
                self.ins("movq %xmm0, %rax".to_string());
                self.box_rax();
            }
            "wasm_f_neg" => {
                self.ins("popq %rax".to_string());
                self.ins("andq $-8, %rax".to_string());
                self.ins("movq (%r14,%rax), %rax".to_string());
                self.ins("movabsq $0x8000000000000000, %rcx".to_string());
                self.ins("xorq %rcx, %rax".to_string());
                self.box_rax();
            }
            "wasm_f_abs" => {
                self.ins("popq %rax".to_string());
                self.ins("andq $-8, %rax".to_string());
                self.ins("movq (%r14,%rax), %rax".to_string());
                self.ins("movabsq $0x7fffffffffffffff, %rcx".to_string());
                self.ins("andq %rcx, %rax".to_string());
                self.box_rax();
            }
            "wasm_f_floor" | "wasm_f_trunc" => {
                self.ins("popq %rax".to_string());
                self.ins("andq $-8, %rax".to_string());
                self.ins("movsd (%r14,%rax), %xmm0".to_string());
                let mode = if name == "wasm_f_floor" { 1 } else { 3 };
                self.ins(format!("roundsd ${}, %xmm0, %xmm0", mode));
                self.ins("movq %xmm0, %rax".to_string());
                self.box_rax();
            }
            "wasm_f_eq" | "wasm_f_ne" | "wasm_f_lt" | "wasm_f_le" | "wasm_f_gt" | "wasm_f_ge" => {
                self.ins("popq %rcx".to_string());
                self.ins("popq %rdx".to_string());
                self.ins("andq $-8, %rcx".to_string());
                self.ins("andq $-8, %rdx".to_string());
                self.ins("movsd (%r14,%rdx), %xmm0".to_string());
                self.ins("ucomisd (%r14,%rcx), %xmm0".to_string());
                match name {
                    "wasm_f_eq" => {
                        self.ins("sete %al".to_string());
                        self.ins("setnp %cl".to_string());
                        self.ins("andb %cl, %al".to_string());
                    }
                    "wasm_f_ne" => {
                        self.ins("setne %al".to_string());
                        self.ins("setp %cl".to_string());
                        self.ins("orb %cl, %al".to_string());
                    }
                    "wasm_f_lt" => {
                        self.ins("setb %al".to_string());
                        self.ins("setnp %cl".to_string());
                        self.ins("andb %cl, %al".to_string());
                    }
                    "wasm_f_le" => {
                        self.ins("setbe %al".to_string());
                        self.ins("setnp %cl".to_string());
                        self.ins("andb %cl, %al".to_string());
                    }
                    "wasm_f_gt" => self.ins("seta %al".to_string()),
                    _ => self.ins("setae %al".to_string()),
                }
                self.ins("movzbq %al, %rax".to_string());
            }
            "wasm_f_is_zero" => {
                self.ins("popq %rax".to_string());
                self.ins("andq $-8, %rax".to_string());
                self.ins("movsd (%r14,%rax), %xmm0".to_string());
                self.ins("xorpd %xmm1, %xmm1".to_string());
                self.ins("ucomisd %xmm1, %xmm0".to_string());
                self.ins("sete %al".to_string());
                self.ins("setnp %cl".to_string());
                self.ins("andb %cl, %al".to_string());
                self.ins("movzbq %al, %rax".to_string());
            }
            "wasm_f_bits_hi" => {
                self.ins("popq %rax".to_string());
                self.ins("andq $-8, %rax".to_string());
                self.ins("movq (%r14,%rax), %rax".to_string());
                self.ins("shrq $32, %rax".to_string());
            }
            "wasm_f_bits_lo" => {
                self.ins("popq %rax".to_string());
                self.ins("andq $-8, %rax".to_string());
                self.ins("movl (%r14,%rax), %eax".to_string());
            }
            _ => return Err(format!("internal: unknown intrinsic {}", name)),
        }
        Ok(())
    }

    fn expr(&mut self, e: &Expr) -> Result<(), String> {
        match e {
            Expr::Int(n) => {
                if self.raw {
                    self.imm(*n, "rax");
                } else {
                    const LIM: i64 = 1 << 60;
                    if *n < -LIM || *n >= LIM {
                        return Err(format!(
                            "x86-64 asm backend: integer literal {} is out of the 61-bit range (±2^60)",
                            n
                        ));
                    }
                    self.imm(*n * 8, "rax");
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
                self.ins(format!("movl ${}, %eax", addr));
                Ok(())
            }
            Expr::Str(s) => {
                let addr = self
                    .c
                    .strings
                    .get(s)
                    .copied()
                    .ok_or("internal: string literal missing from data")?;
                self.ins(format!("movl ${}, %eax", addr));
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
                self.imm(v, "rax");
                Ok(())
            }
            Expr::None => {
                self.imm(if self.raw { 0 } else { 2 }, "rax");
                Ok(())
            }
            Expr::Name(n) => self.load_name(n),
            Expr::Bin { op, l, r } => {
                self.expr(l)?;
                self.ins("pushq %rax".to_string());
                self.expr(r)?;
                self.finish_binop(*op)
            }
            Expr::BoolOp { op, l, r } => {
                let res = self.alloc_slot();
                self.expr(l)?;
                self.ins(format!("movq %rax, -{}(%rbp)", res));
                if self.raw {
                    self.ins("testq %rax, %rax".to_string());
                } else {
                    let l = self.rt_label("__q_truthy")?;
                    self.ins("pushq %rax".to_string());
                    self.ins(format!("call {}", l));
                    self.ins("addq $8, %rsp".to_string());
                    self.ins("testq %rax, %rax".to_string());
                }
                let end = self.new_label("bop");
                match op {
                    BoolOp::And => self.ins(format!("je {}", end)),
                    BoolOp::Or => self.ins(format!("jne {}", end)),
                }
                self.expr(r)?;
                self.ins(format!("movq %rax, -{}(%rbp)", res));
                self.ins(format!("{}:", end));
                self.ins(format!("movq -{}(%rbp), %rax", res));
                Ok(())
            }
            Expr::Unary { op, e } => match op {
                UnOp::Neg => {
                    self.expr(e)?;
                    if self.raw {
                        self.ins("movq %rax, %rcx".to_string());
                        self.ins("xorq %rax, %rax".to_string());
                        self.ins("subq %rcx, %rax".to_string());
                    } else {
                        self.call_rt_on_rax("__q_neg")?;
                    }
                    Ok(())
                }
                UnOp::Not => {
                    self.expr(e)?;
                    if self.raw {
                        self.ins("testq %rax, %rax".to_string());
                        self.ins("sete %al".to_string());
                        self.ins("movzbq %al, %rax".to_string());
                    } else {
                        self.call_rt_on_rax("__q_truthy")?;
                        self.ins("testq %rax, %rax".to_string());
                        self.ins("sete %al".to_string());
                        self.ins("movzbq %al, %rax".to_string());
                        self.ins("shlq $3, %rax".to_string());
                        self.ins("orq $1, %rax".to_string());
                    }
                    Ok(())
                }
                UnOp::BitNot => Err("x86-64 asm backend: '~' is not supported yet".to_string()),
            },
            Expr::Compare { op, l, r } => {
                self.expr(l)?;
                self.ins("pushq %rax".to_string());
                self.expr(r)?;
                if self.raw {
                    self.ins("popq %rcx".to_string());
                    self.ins("cmpq %rax, %rcx".to_string());
                    let set = match op {
                        CmpOp::Eq => "sete",
                        CmpOp::Ne => "setne",
                        CmpOp::Lt => "setl",
                        CmpOp::Le => "setle",
                        CmpOp::Gt => "setg",
                        CmpOp::Ge => "setge",
                        _ => {
                            return Err("internal: comparison not supported in the runtime source".to_string())
                        }
                    };
                    self.ins(format!("{} %al", set));
                    self.ins("movzbq %al, %rax".to_string());
                    Ok(())
                } else {
                    self.ins("pushq %rax".to_string());
                    let name = match op {
                        CmpOp::Eq => "__q_eq",
                        CmpOp::Ne => "__q_ne",
                        CmpOp::Lt => "__q_lt",
                        CmpOp::Le => "__q_le",
                        CmpOp::Gt => "__q_gt",
                        CmpOp::Ge => "__q_ge",
                        other => {
                            return Err(format!(
                                "x86-64 asm backend: comparison {:?} is not supported yet",
                                other
                            ))
                        }
                    };
                    let l = self.rt_label(name)?;
                    self.ins(format!("call {}", l));
                    self.ins("addq $16, %rsp".to_string());
                    Ok(())
                }
            }
            Expr::Call { name, args, kwargs } => {
                if !kwargs.is_empty() {
                    return Err("x86-64 asm backend: keyword arguments are not supported yet".to_string());
                }
                if is_intrinsic(name) {
                    if !self.raw {
                        return Err(format!(
                            "x86-64 asm backend: internal function '{}' cannot be called from Python code",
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
                        return Err(format!("x86-64 asm backend: '{}' is internal to the runtime", name));
                    }
                    if self.raw && !fraw {
                        return Err("internal: runtime calling a user function".to_string());
                    }
                    let expected = self.c.params.get(name).copied().unwrap_or(0);
                    if args.len() != expected {
                        return Err(format!(
                            "x86-64 asm backend: function '{}' expects {} argument(s), got {}",
                            name,
                            expected,
                            args.len()
                        ));
                    }
                    for a in args {
                        self.expr(a)?;
                        self.ins("pushq %rax".to_string());
                    }
                    self.ins(format!("call {}", label));
                    if !args.is_empty() {
                        self.ins(format!("addq ${}, %rsp", args.len() * 8));
                    }
                    Ok(())
                } else {
                    Err(format!(
                        "x86-64 asm backend: unknown function '{}' (stdlib functions are not available yet)",
                        name
                    ))
                }
            }
            Expr::MethodCall { obj, name, args, kwargs } => {
                if self.raw {
                    return Err("internal: method call in runtime".to_string());
                }
                if !kwargs.is_empty() {
                    return Err("x86-64 asm backend: keyword arguments are not supported yet".to_string());
                }
                if name == "append" && args.len() == 1 {
                    self.expr(obj)?;
                    self.ins("pushq %rax".to_string());
                    self.expr(&args[0])?;
                    self.ins("pushq %rax".to_string());
                    let l = self.rt_label("__q_list_push")?;
                    self.ins(format!("call {}", l));
                    self.ins("addq $16, %rsp".to_string());
                    self.imm(2, "rax");
                    return Ok(());
                }
                Err(format!(
                    "x86-64 asm backend: method '.{}()' is not supported yet (only list.append)",
                    name
                ))
            }
            Expr::List(items) => {
                self.imm((items.len() as i64) * 8, "rax");
                self.ins("pushq %rax".to_string());
                let lnew = self.rt_label("__q_list_new")?;
                self.ins(format!("call {}", lnew));
                self.ins("addq $8, %rsp".to_string());
                let lst = self.alloc_slot();
                self.ins(format!("movq %rax, -{}(%rbp)", lst));
                for it in items {
                    self.ins(format!("movq -{}(%rbp), %rax", lst));
                    self.ins("pushq %rax".to_string());
                    self.expr(it)?;
                    self.ins("pushq %rax".to_string());
                    let lpush = self.rt_label("__q_list_push")?;
                    self.ins(format!("call {}", lpush));
                    self.ins("addq $16, %rsp".to_string());
                }
                self.ins(format!("movq -{}(%rbp), %rax", lst));
                Ok(())
            }
            Expr::Index { obj, idx } => {
                if self.raw {
                    return Err("internal: indexing in runtime".to_string());
                }
                self.expr(obj)?;
                self.ins("pushq %rax".to_string());
                self.expr(idx)?;
                self.ins("pushq %rax".to_string());
                let l = self.rt_label("__q_list_get")?;
                self.ins(format!("call {}", l));
                self.ins("addq $16, %rsp".to_string());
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
                    self.ins(format!("movl ${}, %eax", addr));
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
                            self.ins(format!("movl ${}, %eax", addr));
                        }
                        FStrPart::Expr { expr, spec } => {
                            if spec.is_some() {
                                return Err(
                                    "x86-64 asm backend: f-string format specs (like {x:.2f}) are not supported yet"
                                        .to_string(),
                                );
                            }
                            self.expr(expr)?;
                            self.call_rt_on_rax("__q_value_to_str")?;
                        }
                    }
                    if first {
                        self.ins(format!("movq %rax, -{}(%rbp)", res));
                        first = false;
                    } else {
                        let part = self.alloc_slot();
                        self.ins(format!("movq %rax, -{}(%rbp)", part));
                        self.ins(format!("movq -{}(%rbp), %rax", res));
                        self.ins("pushq %rax".to_string());
                        self.ins(format!("movq -{}(%rbp), %rax", part));
                        self.ins("pushq %rax".to_string());
                        let l = self.rt_label("__q_str_concat")?;
                        self.ins(format!("call {}", l));
                        self.ins("addq $16, %rsp".to_string());
                        self.ins(format!("movq %rax, -{}(%rbp)", res));
                    }
                }
                self.ins(format!("movq -{}(%rbp), %rax", res));
                Ok(())
            }
            Expr::Tuple(_)
            | Expr::Set(_)
            | Expr::Dict(_)
            | Expr::ListComp { .. }
            | Expr::Lambda { .. }
            | Expr::Attr { .. }
            | Expr::Slice { .. } => Err(format!(
                "x86-64 asm backend: this expression is not supported yet ({})",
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
