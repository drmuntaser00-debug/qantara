//! A tiny WebAssembly (version 1) binary assembler used by the direct WASM backend.

pub const I32: u8 = 0x7F;
pub const I64: u8 = 0x7E;
pub const F64: u8 = 0x7C;
pub const VOID: u8 = 0x40;

// opcode constants
pub const END: u8 = 0x0B;
pub const CALL: u8 = 0x10;
pub const DROP: u8 = 0x1A;
pub const LOCAL_GET: u8 = 0x20;
pub const LOCAL_SET: u8 = 0x21;

pub fn uleb(mut n: u64, out: &mut Vec<u8>) {
    loop {
        let mut b = (n & 0x7F) as u8;
        n >>= 7;
        if n != 0 {
            b |= 0x80;
            out.push(b);
        } else {
            out.push(b);
            return;
        }
    }
}

pub fn sleb(mut n: i64, out: &mut Vec<u8>) {
    loop {
        let b = (n & 0x7F) as u8;
        n >>= 7;
        if (n == 0 && (b & 0x40) == 0) || (n == -1 && (b & 0x40) != 0) {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

fn vec_bytes(items: &[Vec<u8>], out: &mut Vec<u8>) {
    uleb(items.len() as u64, out);
    for it in items {
        out.extend_from_slice(it);
    }
}

/// One function body being built (operation emitters append raw bytes).
#[derive(Clone, Debug)]
pub struct Func {
    pub params: Vec<u8>,
    pub result: Option<u8>,
    pub locals: Vec<u8>,
    pub code: Vec<u8>,
    /// Structured-control depth (block/loop/if), tracked automatically.
    pub depth: i32,
    pub breaks: Vec<i32>,
    pub conts: Vec<i32>,
}

impl Func {
    pub fn new(params: Vec<u8>, result: Option<u8>) -> Self {
        Func {
            params,
            result,
            locals: Vec::new(),
            code: Vec::new(),
            depth: 0,
            breaks: Vec::new(),
            conts: Vec::new(),
        }
    }

    pub fn new_local(&mut self, t: u8) -> u32 {
        self.locals.push(t);
        (self.params.len() + self.locals.len() - 1) as u32
    }

    fn b(&mut self, b: u8) {
        self.code.push(b);
    }
    fn bu(&mut self, b: u8, arg: u64) {
        self.code.push(b);
        uleb(arg, &mut self.code);
    }
    fn bs(&mut self, b: u8, arg: i64) {
        self.code.push(b);
        sleb(arg, &mut self.code);
    }

    pub fn unreachable(&mut self) {
        self.b(0x00);
    }
    pub fn block(&mut self) {
        self.b(0x02);
        self.b(VOID);
        self.depth += 1;
    }
    pub fn block_t(&mut self, t: u8) {
        self.b(0x02);
        self.b(t);
        self.depth += 1;
    }
    pub fn loop_(&mut self) {
        self.b(0x03);
        self.b(VOID);
        self.depth += 1;
    }
    pub fn if_(&mut self) {
        self.b(0x04);
        self.b(VOID);
        self.depth += 1;
    }
    pub fn if_t(&mut self, t: u8) {
        self.b(0x04);
        self.b(t);
        self.depth += 1;
    }
    pub fn else_(&mut self) {
        self.b(0x05);
    }
    pub fn end(&mut self) {
        self.depth -= 1;
        self.b(END);
    }
    pub fn br_(&mut self, d: u32) {
        self.bu(0x0C, d as u64);
    }
    pub fn br_if(&mut self, d: u32) {
        self.bu(0x0D, d as u64);
    }
    pub fn brk(&mut self) -> Result<(), String> {
        let target = *self.breaks.last().ok_or("break outside loop")?;
        let d = (self.depth - target) as u32;
        self.br_(d);
        Ok(())
    }
    pub fn cont(&mut self) -> Result<(), String> {
        let target = *self.conts.last().ok_or("continue outside loop")?;
        let d = (self.depth - target) as u32;
        self.br_(d);
        Ok(())
    }
    pub fn ret(&mut self) {
        self.b(0x0F);
    }
    pub fn call(&mut self, idx: u32) {
        self.bu(CALL, idx as u64);
    }
    pub fn drop(&mut self) {
        self.b(DROP);
    }
    pub fn get(&mut self, i: u32) {
        self.bu(LOCAL_GET, i as u64);
    }
    pub fn set(&mut self, i: u32) {
        self.bu(LOCAL_SET, i as u64);
    }
    pub fn i32_load(&mut self) {
        self.code.extend_from_slice(&[0x28, 2, 0]);
    }
    pub fn i64_load(&mut self) {
        self.code.extend_from_slice(&[0x29, 3, 0]);
    }
    pub fn f64_load(&mut self) {
        self.code.extend_from_slice(&[0x2B, 3, 0]);
    }
    pub fn load8u(&mut self) {
        self.code.extend_from_slice(&[0x2D, 0, 0]);
    }
    pub fn i32_store(&mut self) {
        self.code.extend_from_slice(&[0x36, 2, 0]);
    }
    pub fn i64_store(&mut self) {
        self.code.extend_from_slice(&[0x37, 3, 0]);
    }
    pub fn f64_store(&mut self) {
        self.code.extend_from_slice(&[0x39, 3, 0]);
    }
    pub fn store8(&mut self) {
        self.code.extend_from_slice(&[0x3A, 0, 0]);
    }
    pub fn mem_size(&mut self) {
        self.code.extend_from_slice(&[0x3F, 0x00]);
    }
    pub fn mem_grow(&mut self) {
        self.code.extend_from_slice(&[0x40, 0x00]);
    }
    pub fn i32c(&mut self, n: i32) {
        self.bs(0x41, n as i64);
    }
    pub fn i64c(&mut self, n: i64) {
        self.bs(0x42, n);
    }
    pub fn f64c(&mut self, x: f64) {
        self.b(0x44);
        self.code.extend_from_slice(&x.to_le_bytes());
    }
    pub fn op(&mut self, opcode: u8) {
        self.b(opcode);
    }

    /// Raw truthiness of an i64 value: pushes i32 (1 when non-zero).
    pub fn raw_truthy(&mut self) {
        self.i64c(0);
        self.b(0x52); // i64.ne
    }

    pub fn encode(&self, out: &mut Vec<u8>) {
        let mut body: Vec<u8> = Vec::new();
        // local declarations grouped by consecutive type
        let mut groups: Vec<Vec<u8>> = Vec::new();
        let mut i = 0usize;
        while i < self.locals.len() {
            let t = self.locals[i];
            let mut j = i;
            while j < self.locals.len() && self.locals[j] == t {
                j += 1;
            }
            let mut g = Vec::new();
            uleb((j - i) as u64, &mut g);
            g.push(t);
            groups.push(g);
            i = j;
        }
        vec_bytes(&groups, &mut body);
        body.extend_from_slice(&self.code);
        body.push(END);
        uleb(body.len() as u64, out);
        out.extend_from_slice(&body);
    }
}

#[derive(Clone, Debug)]
pub struct Module {
    pub types: Vec<(Vec<u8>, Option<u8>)>,
    pub imports: Vec<(String, String, u32)>,
    pub funcs: Vec<u32>, // type index per defined function
    pub exports: Vec<(String, u8, u32)>,
    pub memory_pages: Option<u32>,
    pub data: Vec<(u32, Vec<u8>)>,
}

impl Module {
    pub fn new() -> Self {
        Module {
            types: Vec::new(),
            imports: Vec::new(),
            funcs: Vec::new(),
            exports: Vec::new(),
            memory_pages: None,
            data: Vec::new(),
        }
    }
    pub fn type_idx(&mut self, params: &[u8], result: Option<u8>) -> u32 {
        let key = (params.to_vec(), result);
        for (i, t) in self.types.iter().enumerate() {
            if *t == key {
                return i as u32;
            }
        }
        self.types.push(key);
        (self.types.len() - 1) as u32
    }
    pub fn add_import(&mut self, module: &str, name: &str, params: &[u8], result: Option<u8>) -> u32 {
        let ti = self.type_idx(params, result);
        let idx = self.imports.len() as u32;
        self.imports.push((module.to_string(), name.to_string(), ti));
        idx
    }
    pub fn add_func(&mut self, params: &[u8], result: Option<u8>) -> u32 {
        let ti = self.type_idx(params, result);
        let idx = self.imports.len() as u32 + self.funcs.len() as u32;
        self.funcs.push(ti);
        idx
    }
    pub fn export(&mut self, name: &str, kind: u8, idx: u32) {
        self.exports.push((name.to_string(), kind, idx));
    }
    pub fn add_data(&mut self, offset: u32, data: Vec<u8>) {
        self.data.push((offset, data));
    }

    pub fn build(&self, bodies: &[Func]) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(b"\0asm\x01\x00\x00\x00");
        let section = |out: &mut Vec<u8>, id: u8, payload: Vec<u8>| {
            if !payload.is_empty() {
                out.push(id);
                uleb(payload.len() as u64, out);
                out.extend_from_slice(&payload);
            }
        };
        // 1 types
        let mut tparts: Vec<Vec<u8>> = Vec::new();
        for (params, result) in &self.types {
            let mut p = Vec::new();
            p.push(0x60);
            uleb(params.len() as u64, &mut p);
            p.extend_from_slice(params);
            match result {
                None => {
                    uleb(0, &mut p);
                }
                Some(r) => {
                    uleb(1, &mut p);
                    p.push(*r);
                }
            }
            tparts.push(p);
        }
        let mut pay = Vec::new();
        vec_bytes(&tparts, &mut pay);
        section(&mut out, 1, pay);
        // 2 imports
        if !self.imports.is_empty() {
            let mut iparts: Vec<Vec<u8>> = Vec::new();
            for (m, n, ti) in &self.imports {
                let mut p = Vec::new();
                uleb(m.len() as u64, &mut p);
                p.extend_from_slice(m.as_bytes());
                uleb(n.len() as u64, &mut p);
                p.extend_from_slice(n.as_bytes());
                p.push(0x00);
                uleb(*ti as u64, &mut p);
                iparts.push(p);
            }
            let mut pay = Vec::new();
            vec_bytes(&iparts, &mut pay);
            section(&mut out, 2, pay);
        }
        // 3 functions
        if !self.funcs.is_empty() {
            let mut pay = Vec::new();
            uleb(self.funcs.len() as u64, &mut pay);
            for ti in &self.funcs {
                uleb(*ti as u64, &mut pay);
            }
            section(&mut out, 3, pay);
        }
        // 5 memory
        if let Some(pages) = self.memory_pages {
            let mut pay = Vec::new();
            uleb(1, &mut pay);
            pay.push(0x00);
            uleb(pages as u64, &mut pay);
            section(&mut out, 5, pay);
        }
        // 7 exports
        if !self.exports.is_empty() {
            let mut eparts: Vec<Vec<u8>> = Vec::new();
            for (name, kind, idx) in &self.exports {
                let mut p = Vec::new();
                uleb(name.len() as u64, &mut p);
                p.extend_from_slice(name.as_bytes());
                p.push(*kind);
                uleb(*idx as u64, &mut p);
                eparts.push(p);
            }
            let mut pay = Vec::new();
            vec_bytes(&eparts, &mut pay);
            section(&mut out, 7, pay);
        }
        // 10 code
        if !bodies.is_empty() {
            let mut cparts: Vec<Vec<u8>> = Vec::new();
            for f in bodies {
                let mut p = Vec::new();
                f.encode(&mut p);
                cparts.push(p);
            }
            let mut pay = Vec::new();
            vec_bytes(&cparts, &mut pay);
            section(&mut out, 10, pay);
        }
        // 11 data
        if !self.data.is_empty() {
            let mut dparts: Vec<Vec<u8>> = Vec::new();
            for (off, data) in &self.data {
                let mut p = Vec::new();
                p.push(0x00);
                p.push(0x41);
                sleb(*off as i64, &mut p);
                p.push(END);
                uleb(data.len() as u64, &mut p);
                p.extend_from_slice(data);
                dparts.push(p);
            }
            let mut pay = Vec::new();
            vec_bytes(&dparts, &mut pay);
            section(&mut out, 11, pay);
        }
        out
    }
}
