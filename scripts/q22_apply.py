#!/usr/bin/env python3
"""v0.22.0 patch script: lenient mode + raw-rust escape hatch."""
import os

def read(p):
    return open(p, encoding="utf-8").read()

def write(p, s):
    d = os.path.dirname(p)
    if d:
        os.makedirs(d, exist_ok=True)
    open(p, "w", encoding="utf-8").write(s)

def patch(path, old, new, count=1):
    s = read(path)
    if new in s:
        print("SKIP already applied:", path, new.strip().splitlines()[0][:60])
        return
    n = s.count(old)
    if n != count:
        raise SystemExit("ANCHOR %d (want %d) in %s: %r" % (n, count, path, old[:140]))
    write(path, s.replace(old, new, count))
    print("PATCHED", path, "->", new.strip().splitlines()[0][:60])

def append(path, text):
    s = read(path)
    if text.strip() in s:
        print("SKIP append:", path)
        return
    if not s.endswith("\n"):
        s += "\n"
    write(path, s + text)
    print("APPENDED", path)

RAW_RS = r'''//! Source-level escape hatches for code qantara cannot translate itself:
//!
//! * `# qantara: raw-rust begin` ... `# qantara: raw-rust end`: the lines in
//!   between are copied verbatim into the generated Rust (module level, right
//!   before `fn main`) and removed from the Python source before parsing. The
//!   removed lines become blank lines so diagnostics keep their line numbers.
//! * `# qantara: rust-fn` on the line before a `def`: the function is still
//!   type-checked so call sites keep their types, but no Rust is generated for
//!   it; the hand-written Rust version comes from a raw-rust block.

pub struct RawExtract {
    pub source: String,
    pub blocks: Vec<String>,
    pub rust_fns: Vec<String>,
}

const BEGIN: &str = "# qantara: raw-rust begin";
const END: &str = "# qantara: raw-rust end";
const RUST_FN: &str = "# qantara: rust-fn";

pub fn extract(source: &str) -> Result<RawExtract, String> {
    let lines: Vec<&str> = source.lines().collect();
    let trailing_newline = source.ends_with('\n');
    let mut kept: Vec<&str> = Vec::new();
    let mut blocks: Vec<String> = Vec::new();
    let mut rust_fns: Vec<String> = Vec::new();
    let mut in_block = false;
    let mut cur: Vec<&str> = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed == BEGIN {
            if in_block {
                return Err(
                    "nested '# qantara: raw-rust begin' block is not allowed".to_string()
                );
            }
            in_block = true;
            cur.clear();
            kept.push("");
            i += 1;
            continue;
        }
        if trimmed == END {
            if !in_block {
                return Err(
                    "'# qantara: raw-rust end' without a matching '# qantara: raw-rust begin'"
                        .to_string(),
                );
            }
            in_block = false;
            blocks.push(cur.join("\n"));
            kept.push("");
            i += 1;
            continue;
        }
        if in_block {
            cur.push(line);
            kept.push("");
            i += 1;
            continue;
        }
        if trimmed == RUST_FN {
            let mut j = i + 1;
            while j < lines.len() {
                let t = lines[j].trim();
                if t.is_empty() || t.starts_with('#') {
                    j += 1;
                } else {
                    break;
                }
            }
            if j >= lines.len() || !lines[j].trim_start().starts_with("def ") {
                return Err(
                    "'# qantara: rust-fn' must be followed by a 'def' line".to_string()
                );
            }
            let rest = lines[j].trim_start()[4..].trim_start();
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if name.is_empty() {
                return Err(
                    "'# qantara: rust-fn' must be followed by a named 'def'".to_string()
                );
            }
            rust_fns.push(name);
            kept.push(line);
            i += 1;
            continue;
        }
        kept.push(line);
        i += 1;
    }
    if in_block {
        return Err("unterminated raw-rust block (missing '# qantara: raw-rust end')".to_string());
    }
    let mut out = kept.join("\n");
    if trailing_newline {
        out.push('\n');
    }
    Ok(RawExtract {
        source: out,
        blocks,
        rust_fns,
    })
}
'''
write("src/raw.rs", RAW_RS)
print("WROTE src/raw.rs")

patch(
    "src/lib.rs",
    "pub mod project_v2;\npub mod stdlib2;",
    "pub mod project_v2;\npub mod raw;\npub mod stdlib2;",
)

patch(
    "src/lib.rs",
    "    /// Maximum number of diagnostics reported per file (default 20).\n    pub max_errors: usize,\n}",
    "    /// Maximum number of diagnostics reported per file (default 20).\n    pub max_errors: usize,\n    /// Lenient mode: emit a panicking stub for functions/methods that fail\n    /// translation and print a warning (E010) instead of refusing the file.\n    pub lenient: bool,\n}",
)

patch(
    "src/lib.rs",
    "        Options {\n            jobs: default_jobs,\n            cache_dir,\n            cache_stats,\n            optimize: true,\n            max_errors: 20,\n        }",
    "        let lenient = std::env::var(\"QANTARA_LENIENT\")\n            .map(|v| v == \"1\" || v == \"true\")\n            .unwrap_or(false);\n        Options {\n            jobs: default_jobs,\n            cache_dir,\n            cache_stats,\n            optimize: true,\n            max_errors: 20,\n            lenient,\n        }",
)

patch(
    "src/lib.rs",
    "pub fn convert_file_opts(\n    source: &str,\n    path: &Path,\n    opts: &Options,\n) -> Result<String, Vec<String>> {\n    let stmts = project_v2::convert_project_opts(source, path, opts)?;\n    codegen::generate_collect(&stmts, opts.optimize, opts.max_errors)\n}",
    "pub fn convert_file_opts(\n    source: &str,\n    path: &Path,\n    opts: &Options,\n) -> Result<String, Vec<String>> {\n    let raw = raw::extract(source).map_err(|e| vec![e])?;\n    let stmts = project_v2::convert_project_opts(&raw.source, path, opts)?;\n    codegen::generate_collect_full(\n        &stmts,\n        opts.optimize,\n        opts.max_errors,\n        opts.lenient,\n        &raw.blocks,\n        &raw.rust_fns,\n        &path.display().to_string(),\n    )\n}",
)

patch(
    "src/main.rs",
    "    println!(\"    --no-optimize  disable the IR optimizer (constant folding + dead code removal)\");",
    "    println!(\"    --no-optimize  disable the IR optimizer (constant folding + dead code removal)\");\n    println!(\"    --lenient      translate what can be translated; stub functions that fail with a panic and print a warning (or QANTARA_LENIENT=1)\");",
)

patch(
    "src/main.rs",
    "    let mut optimize = true;\n    let mut i = 1usize;",
    "    let mut optimize = true;\n    let mut lenient = false;\n    let mut i = 1usize;",
)

patch(
    "src/main.rs",
    "        } else if a == \"--json-diagnostics\" {",
    "        } else if a == \"--lenient\" {\n            lenient = true;\n            i += 1;\n        } else if a == \"--json-diagnostics\" {",
)

patch(
    "src/main.rs",
    "    opts.max_errors = max_errors;\n    if check_only {",
    "    opts.max_errors = max_errors;\n    if lenient {\n        opts.lenient = true;\n    }\n    if check_only {",
)

patch(
    "src/codegen/mod.rs",
    "    pub(crate) errors: Vec<String>,\n    pub(crate) max_errors: usize,\n}",
    "    pub(crate) errors: Vec<String>,\n    pub(crate) max_errors: usize,\n    pub(crate) lenient: bool,\n    pub(crate) warnings: Vec<String>,\n}",
)

patch(
    "src/codegen/mod.rs",
    "pub fn generate_collect(\n    stmts: &[Stmt],\n    optimize: bool,\n    max_errors: usize,\n) -> Result<String, Vec<String>> {\n    let max_errors = max_errors.max(1);\n    let hoisted = match crate::hoist::hoist_local_functions(stmts) {",
    "pub fn generate_collect(\n    stmts: &[Stmt],\n    optimize: bool,\n    max_errors: usize,\n) -> Result<String, Vec<String>> {\n    generate_collect_full(stmts, optimize, max_errors, false, &[], &[], \"main.py\")\n}\n\n/// Full codegen entry point used by `convert_file_opts`: adds lenient-stub\n/// mode, verbatim raw-rust blocks and functions marked `# qantara: rust-fn`.\n#[allow(clippy::too_many_arguments)]\npub fn generate_collect_full(\n    stmts: &[Stmt],\n    optimize: bool,\n    max_errors: usize,\n    lenient: bool,\n    raw_blocks: &[String],\n    rust_fns: &[String],\n    label: &str,\n) -> Result<String, Vec<String>> {\n    let max_errors = max_errors.max(1);\n    let hoisted = match crate::hoist::hoist_local_functions(stmts) {",
)

patch(
    "src/codegen/mod.rs",
    "        optimize,\n        errors: Vec::new(),\n        max_errors,\n    };",
    "        optimize,\n        errors: Vec::new(),\n        max_errors,\n        lenient,\n        warnings: Vec::new(),\n    };",
)

patch(
    "src/codegen/mod.rs",
    "    for s in stmts {\n        if g.errors.len() >= g.max_errors {\n            break;\n        }\n        if let Stmt::FuncDef { .. } = s {\n            g.try_stmt(s);\n        }\n    }",
    "    for s in stmts {\n        if let Stmt::FuncDef { name, .. } = s {\n            if rust_fns.iter().any(|n| n == name) {\n                continue;\n            }\n            if g.lenient {\n                g.lenient_top_func(s);\n                continue;\n            }\n        }\n        if g.errors.len() >= g.max_errors {\n            break;\n        }\n        if let Stmt::FuncDef { .. } = s {\n            g.try_stmt(s);\n        }\n    }",
)

patch(
    "src/codegen/mod.rs",
    "    if !g.errors.is_empty() {\n        return Err(std::mem::take(&mut g.errors));\n    }\n    g.out.push_str(\"}\\n\");\n    let body = std::mem::take(&mut g.out);\n    let extra_req = runtime2::extra_requirements(&body);",
    "    if !g.errors.is_empty() {\n        return Err(std::mem::take(&mut g.errors));\n    }\n    g.out.push_str(\"}\\n\");\n    let body = std::mem::take(&mut g.out);\n    if lenient {\n        for w in &g.warnings {\n            eprintln!(\"{}: warning[E010]: {}\", label, w);\n        }\n    }\n    let body = {\n        let mut b = body;\n        if !raw_blocks.is_empty() {\n            let main_pos = match b.find(\"\\nfn main() {\") {\n                Some(i) => i + 1,\n                None if b.starts_with(\"fn main() {\") => 0,\n                None => b.len(),\n            };\n            let mut combined = String::new();\n            combined.push_str(&b[..main_pos]);\n            for blk in raw_blocks {\n                combined.push_str(\"// raw-rust block (from '# qantara: raw-rust')\\n\");\n                combined.push_str(blk);\n                combined.push('\\n');\n            }\n            combined.push_str(&b[main_pos..]);\n            b = combined;\n        }\n        b\n    };\n    let extra_req = runtime2::extra_requirements(&body);",
)

patch(
    "src/codegen/func.rs",
    "use crate::ast::{BinOp, BoolOp, CmpOp, Expr, FStrPart, Pattern, Stmt, UnOp};",
    "use crate::ast::{BinOp, BoolOp, CmpOp, Expr, FStrPart, Param, Pattern, Stmt, UnOp};",
)

patch(
    "src/codegen/func.rs",
    "            self.gen_one_method(&info.name, &owner, &mname, &mi, None)?;\n        }\n        let mut ancestors: Vec<String> = Vec::new();",
    "            if self.lenient {\n                self.lenient_one_method(&info.name, &owner, &mname, &mi, None);\n            } else {\n                self.gen_one_method(&info.name, &owner, &mname, &mi, None)?;\n            }\n        }\n        let mut ancestors: Vec<String> = Vec::new();",
)

patch(
    "src/codegen/func.rs",
    "            self.gen_one_method(&info.name, &owner, &mname, &mi, body_ir)?;",
    "            if self.lenient {\n                self.lenient_one_method(&info.name, &owner, &mname, &mi, body_ir);\n            } else {\n                self.gen_one_method(&info.name, &owner, &mname, &mi, body_ir)?;\n            }",
)

patch(
    "src/codegen/func.rs",
    "                        self.gen_one_method(&info.name, anc, &alias, &mi, None)?;",
    "                        if self.lenient {\n                            self.lenient_one_method(&info.name, anc, &alias, &mi, None);\n                        } else {\n                            self.gen_one_method(&info.name, anc, &alias, &mi, None)?;\n                        }",
    count=2,
)

LENIENT_IMPL = r'''
impl Gen {
    /// Lenient mode: translate one top-level function; on failure roll back
    /// what was written, record a warning and emit a panicking stub instead.
    pub(crate) fn lenient_top_func(&mut self, s: &Stmt) {
        let (name, params) = match s {
            Stmt::FuncDef { name, params, .. } => (name.clone(), params.clone()),
            _ => return,
        };
        let saved_out = self.out.len();
        let saved_env = self.env.clone();
        let saved_decl = self.declared.clone();
        let saved_ret = self.cur_ret.clone();
        let saved_class = self.cur_class.clone();
        let saved_def = self.cur_def_class.clone();
        let saved_indent = self.indent;
        let saved_inits = self.init_field_values.clone();
        let saved_gen_buf = self.gen_buf.clone();
        let saved_gen_elem = self.gen_elem.clone();
        let saved_exc = self.exc_stack.clone();
        let err_before = self.errors.len();
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.gen_stmt(s)));
        let mut reason: Option<String> = None;
        match res {
            Ok(Ok(())) => {
                if self.errors.len() > err_before {
                    reason = Some(self.errors[err_before].clone());
                }
            }
            Ok(Err(e)) => reason = Some(e),
            Err(_) => {
                reason = Some("internal codegen error while translating this function".to_string())
            }
        }
        let reason = match reason {
            Some(r) => r,
            None => return,
        };
        self.errors.truncate(err_before);
        self.out.truncate(saved_out);
        self.env = saved_env;
        self.declared = saved_decl;
        self.cur_ret = saved_ret;
        self.cur_class = saved_class;
        self.cur_def_class = saved_def;
        self.indent = saved_indent;
        self.init_field_values = saved_inits;
        self.gen_buf = saved_gen_buf;
        self.gen_elem = saved_gen_elem;
        self.exc_stack = saved_exc;
        self.warnings.push(format!(
            "qantara could not translate function '{}': {} (emitted as a stub that panics at runtime)",
            name, reason
        ));
        self.emit_func_stub(&name, &params, &reason);
    }

    pub(crate) fn emit_func_stub(&mut self, name: &str, params: &[Param], reason: &str) {
        let sig = match self.funcs.get(name).cloned() {
            Some(s) => s,
            None => return,
        };
        let mut ps: Vec<String> = Vec::new();
        for (i, p) in params.iter().enumerate() {
            let t = match sig.params.get(i) {
                Some(t) => t.clone(),
                None => continue,
            };
            if p.vararg {
                ps.push(format!("mut {}: Vec<{}>", p.name, t.rust()));
            } else if p.varkw {
                ps.push(format!("mut {}: HashMap<String, {}>", p.name, t.rust()));
            } else {
                ps.push(format!("mut {}: {}", p.name, t.rust()));
            }
        }
        let msg = format!(
            "NotImplementedError: qantara could not translate function {}: {}",
            name, reason
        );
        self.line(&format!(
            "fn {}({}) -> {} {{",
            name,
            ps.join(", "),
            sig.ret.rust()
        ));
        self.indent += 1;
        self.line(&format!("panic!(\"{}\");", escape_str_lit(&msg)));
        self.indent -= 1;
        self.line("}");
    }

    /// Lenient mode for class methods: on failure roll back and emit a stub.
    pub(crate) fn lenient_one_method(
        &mut self,
        struct_class: &str,
        owner_class: &str,
        emit_name: &str,
        mi: &MethodInfo,
        body_ir: Option<&[IrStmt]>,
    ) {
        let saved_out = self.out.len();
        let saved_env = self.env.clone();
        let saved_decl = self.declared.clone();
        let saved_ret = self.cur_ret.clone();
        let saved_class = self.cur_class.clone();
        let saved_def = self.cur_def_class.clone();
        let saved_indent = self.indent;
        let saved_inits = self.init_field_values.clone();
        let saved_gen_buf = self.gen_buf.clone();
        let saved_gen_elem = self.gen_elem.clone();
        let saved_exc = self.exc_stack.clone();
        let err_before = self.errors.len();
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.gen_one_method(struct_class, owner_class, emit_name, mi, body_ir)
        }));
        let mut reason: Option<String> = None;
        match res {
            Ok(Ok(())) => {
                if self.errors.len() > err_before {
                    reason = Some(self.errors[err_before].clone());
                }
            }
            Ok(Err(e)) => reason = Some(e),
            Err(_) => {
                reason = Some("internal codegen error while translating this method".to_string())
            }
        }
        let reason = match reason {
            Some(r) => r,
            None => return,
        };
        self.errors.truncate(err_before);
        self.out.truncate(saved_out);
        self.env = saved_env;
        self.declared = saved_decl;
        self.cur_ret = saved_ret;
        self.cur_class = saved_class;
        self.cur_def_class = saved_def;
        self.indent = saved_indent;
        self.init_field_values = saved_inits;
        self.gen_buf = saved_gen_buf;
        self.gen_elem = saved_gen_elem;
        self.exc_stack = saved_exc;
        self.warnings.push(format!(
            "qantara could not translate method '{}.{}': {} (emitted as a stub that panics at runtime)",
            struct_class, emit_name, reason
        ));
        self.emit_method_stub(struct_class, emit_name, mi, &reason);
    }

    pub(crate) fn emit_method_stub(
        &mut self,
        struct_class: &str,
        emit_name: &str,
        mi: &MethodInfo,
        reason: &str,
    ) {
        let mut ps: Vec<String> = Vec::new();
        if !mi.is_static {
            let self_param = if mi.is_property || !mi.mutates {
                "&self"
            } else {
                "&mut self"
            };
            ps.push(self_param.to_string());
        }
        for (i, (n, t)) in mi.def.params.iter().zip(mi.params.iter()).enumerate() {
            if Some(i) == mi.def.vararg {
                ps.push(format!("mut {}: Vec<{}>", n, t.rust()));
            } else if Some(i) == mi.def.varkw {
                ps.push(format!("mut {}: HashMap<String, {}>", n, t.rust()));
            } else {
                ps.push(format!("mut {}: {}", n, t.rust()));
            }
        }
        let msg = format!(
            "NotImplementedError: qantara could not translate function {}.{}: {}",
            struct_class, emit_name, reason
        );
        self.line(&format!(
            "fn {}({}) -> {} {{",
            emit_name,
            ps.join(", "),
            mi.ret.rust()
        ));
        self.indent += 1;
        self.line(&format!("panic!(\"{}\");", escape_str_lit(&msg)));
        self.indent -= 1;
        self.line("}");
    }
}
'''
append("src/codegen/func.rs", LENIENT_IMPL)

CLI_TESTS = r'''

#[test]
fn lenient_mode_stubs_unsupported_function_and_warns() {
    let src = "def add(a, b):\n    return a + b\n\ndef broken(x):\n    x = 1\n    x = \"two\"\n    return x\n\nprint(add(2, 3))\n";
    let strict = run_qantara(&["-"], src);
    assert!(!strict.status.success(), "strict mode should refuse the file");
    let out = run_qantara(&["--lenient", "-"], src);
    assert!(
        out.status.success(),
        "lenient mode should succeed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rust = String::from_utf8_lossy(&out.stdout);
    assert!(
        rust.contains("NotImplementedError: qantara could not translate function broken"),
        "panic stub message missing: {}",
        rust
    );
    assert!(rust.contains("fn broken("), "stub signature missing: {}", rust);
    assert!(rust.contains("fn add("), "good function missing: {}", rust);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("warning[E010]"), "warning code missing: {}", err);
    assert!(err.contains("broken"), "warning should name the function: {}", err);
}

#[test]
fn lenient_mode_env_var_enables_stubs() {
    let src = "def broken(x):\n    x = 1\n    x = \"two\"\n    return x\nprint(1)\n";
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("-")
        .env("QANTARA_LENIENT", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(src.as_bytes()).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "QANTARA_LENIENT=1 should succeed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rust = String::from_utf8_lossy(&out.stdout);
    assert!(
        rust.contains("NotImplementedError: qantara could not translate function broken"),
        "stub missing: {}",
        rust
    );
}

#[test]
fn raw_rust_block_is_copied_and_rust_fn_is_skipped() {
    let src = "# qantara: rust-fn\ndef half(x):\n    return x // 2\n\n# qantara: raw-rust begin\nfn half(x: i64) -> i64 {\n    x / 2\n}\n# qantara: raw-rust end\n\nprint(half(10))\n";
    let out = run_qantara(&["-"], src);
    assert!(
        out.status.success(),
        "raw-rust program should convert: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rust = String::from_utf8_lossy(&out.stdout);
    assert!(
        rust.contains("fn half(x: i64) -> i64 {\n    x / 2\n}"),
        "raw rust block not copied verbatim: {}",
        rust
    );
    assert_eq!(
        rust.matches("fn half(").count(),
        1,
        "the Python def marked rust-fn should not be emitted: {}",
        rust
    );
}
'''
append("tests/cli.rs", CLI_TESTS)

FIX_TESTS = r'''

#[test]
fn raw_rust_escape_hatch_compiles_and_runs_like_python() {
    let src = "# qantara: rust-fn\ndef half(x):\n    return x // 2\n\n# qantara: raw-rust begin\nfn half(x: i64) -> i64 {\n    x / 2\n}\n# qantara: raw-rust end\n\ndef triple(x):\n    return x * 3\n\nfor n in [4, 6, 10]:\n    print(half(n) + triple(n))\n";
    let rust = qantara::convert(src).expect("raw-rust source converts");
    assert!(
        rust.contains("fn half(x: i64) -> i64 {\n    x / 2\n}"),
        "raw block missing:\n{}",
        rust
    );
    let tmp = std::env::temp_dir().join(format!("qantara_raw_{}", std::process::id()));
    fs::create_dir_all(&tmp).unwrap();
    let bin = rustc_build("raw_rust_escape", &tmp, &rust);
    let out = Command::new(&bin).output().unwrap();
    assert!(
        out.status.success(),
        "raw-rust binary failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "14\n21\n35\n",
        "raw-rust output differs from python output"
    );
}

#[test]
fn lenient_stub_output_compiles_and_panics_at_runtime() {
    let src = "def add(a, b):\n    return a + b\n\ndef broken(x):\n    x = 1\n    x = \"two\"\n    return x\n\nprint(add(2, 3))\n";
    let mut opts = qantara::Options::new();
    opts.lenient = true;
    let rust = qantara::convert_file_opts(src, Path::new("main.py"), &opts)
        .expect("lenient conversion succeeds");
    let tmp = std::env::temp_dir().join(format!("qantara_lenient_{}", std::process::id()));
    fs::create_dir_all(&tmp).unwrap();
    let bin = rustc_build("lenient_stub", &tmp, &rust);
    let out = Command::new(&bin).output().unwrap();
    assert!(
        out.status.success(),
        "lenient binary failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "5");

    let src2 = "def broken():\n    x = 1\n    x = \"two\"\n    return x\nprint(broken())\n";
    let rust2 = qantara::convert_file_opts(src2, Path::new("main.py"), &opts)
        .expect("lenient conversion succeeds for the panic case");
    let bin2 = rustc_build("lenient_panic", &tmp, &rust2);
    let out2 = Command::new(&bin2).output().unwrap();
    assert!(!out2.status.success(), "stub should panic at runtime");
    let err2 = String::from_utf8_lossy(&out2.stderr);
    assert!(
        err2.contains("NotImplementedError: qantara could not translate function broken"),
        "panic message missing: {}",
        err2
    );
}
'''
append("tests/fixtures.rs", FIX_TESTS)

for p in ["Cargo.toml", "Cargo.lock"]:
    s = read(p)
    if '0.21.0' in s:
        write(p, s.replace('0.21.0', '0.22.0'))
        print("VERSION BUMP", p)

CHANGELOG_ENTRY = '''
## v0.22.0 (2026-12-30)

بدل الرفض — الجزء الأول:

- **الوضع المتسامح `--lenient`** (وكمان `QANTARA_LENIENT=1`): لو جسم دالة أو ميثود فشل في الترجمة (نوع مش واضح أو تركيبة غير مدعومة) قنطرة ما ترفضش الملف كله؛ بتطلع الدالة stub في Rust بيرمي `panic!("NotImplementedError: qantara could not translate function <name>: <reason>")` وتسجّل تحذير `warning[E010]` على stderr باسم الدالة والسبب. الافتراضي لسه صارم (رفض كامل).
- **escape hatch لـ Rust يدوي**: بلوك بين `# qantara: raw-rust begin` و `# qantara: raw-rust end` بيتنسخ حرفيًا للـ Rust المولّد عند مستوى الموديول قبل `fn main`، ودالة عليها `# qantara: rust-fn` قنطرة تفحص توقيعها وتتجاهل توليد جسمها فتقدر تكتب نسختها بـ Rust في البلوك.
- **QVal (الوضع الدينامي)**: مؤجّل — التصميم محتاج تعديل في كل ops/types/codegen وهنعمله في مرحلة جاية.
- اختبارات جديدة: الوضع المتسامح (stub + تحذير + تجميع الكود المولّد وتشغيله)، بلوك raw-rust مع دالة rust-fn، و`QANTARA_LENIENT=1`.
'''
ch = read("CHANGELOG.md")
if "v0.22.0" not in ch:
    idx = ch.find("\n## ")
    if idx < 0:
        idx = len(ch)
    write("CHANGELOG.md", ch[:idx] + "\n\n" + CHANGELOG_ENTRY.strip("\n") + "\n" + ch[idx:])
    print("CHANGELOG updated")

README_SECTION = '''
## بدل الرفض: الوضع المتسامح والـescape hatch

قنطرة لسه صارمة افتراضيًا: أي حاجة مش مدعومة بتوقف الملف برسالة واضحة. من v0.22 فيه بديلين لما تكون عايز تكمل رغم كده:

### 1) الوضع المتسامح `--lenient`

شغّل `qantara --lenient file.py` أو صدّر `QANTARA_LENIENT=1`. لو جسم دالة أو ميثود فشل (نوع متغير بيتغير، عملية غير مدعومة، ...) قنطرة:

- تكمل باقي الملف؛
- تطلع للدالة stub بـ Rust يرمي خطأ واضح وقت التشغيل: `panic!("NotImplementedError: qantara could not translate function <name>: <reason>")`؛
- تطبع تحذير على stderr بصيغة `<file>: warning[E010]: ...` وتخرج بكود 0 لو الباقي اترجم صح.

مثال:

    def add(a, b):
        return a + b

    def broken(x):
        x = 1
        x = "two"
        return x

    print(add(2, 3))

`qantara --lenient example.py` بيطلع `add` عادي و`broken` كـ stub، والبرنامج يطبع 5.

### 2) حقن Rust يدوي (escape hatch)

- بلوك بين `# qantara: raw-rust begin` و `# qantara: raw-rust end` بيتنسخ حرفيًا في الـ Rust المولّد عند مستوى الموديول (بعد الـ helpers وقبل `fn main`).
- حط `# qantara: rust-fn` على السطر اللي قبل `def` فأي دالة كده قنطرة تفحص توقيعها للنداءات بس ما تولّدش جسمها؛ اكتب نسختها بـ Rust في البلوك وبنفس الاسم.

مثال:

    # qantara: rust-fn
    def half(x):
        return x // 2

    # qantara: raw-rust begin
    fn half(x: i64) -> i64 {
        x / 2
    }
    # qantara: raw-rust end

    print(half(10))

الـ Rust المولّد فيه `fn half(...)` اللي كتبتها وتحتها دوال بايثون التانية، والاتنين بيطبعوا 5.
'''
rd = read("README.md")
if "بدل الرفض: الوضع المتسامح" not in rd:
    write("README.md", rd.rstrip("\n") + "\n" + README_SECTION)
    print("README updated")

print("all patches applied")
