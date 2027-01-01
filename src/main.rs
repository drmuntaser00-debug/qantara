use std::env;
use std::fs;
use std::io::{self, IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process;

use qantara::Options;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn print_help() {
    println!("qantara {}", VERSION);
    println!("Translate a Python (or JavaScript / TypeScript / Go) subset into Rust.");
    println!();
    println!("USAGE:");
    println!("    qantara <file.py> [-o out.rs]      translate a file (local imports are merged)");
    println!("    qantara <file.js> [-o out.rs]      translate a JavaScript subset file (.js is auto-detected)");
    println!("    qantara <file.ts> [-o out.rs]      translate a TypeScript subset file (.ts is auto-detected)");
    println!("    qantara <file.go> [-o out.rs]      translate a Go subset file (.go is auto-detected)");
    println!("    qantara - [-o out.rs]              read Python source from stdin");
    println!("    qantara --check <file.py>          validate syntax only");
    println!("    qantara <file.py> --emit-dir <dir> write a full Cargo project");
    println!("    qantara build <dir> [-o <outdir>]   convert a mixed-language project into one Rust crate");
    println!("    qantara project <dir> [-o <outdir>] alias of `build` (see `qantara build --help`)");
    println!("    qantara verify <file>              compile with rustc and compare output with python3/node/go");
    println!("    qantara new <goal...> [-o <dir>]    generate a full Rust project from a goal description");
    println!("    qantara plan \"<goal>\" [--json]      show planner decisions without writing files");
    println!("    qantara emit-wasm <file.py> [-o out.wasm]  compile a Python subset to a standalone WebAssembly (WASI) module");
    println!("    qantara emit-asm <file.py> [-o out.s] [--arch x86_64|arm64]  compile a Python subset to Linux assembly (GNU as)");
    println!();
    println!("OPTIONS:");
    println!("    -o <file.rs>   write generated Rust to this file instead of stdout (a directory is not supported)");
    println!("    --check        only validate syntax, print nothing else on success");
    println!("    --emit-dir <dir>  write a Cargo project (Cargo.toml + src/main.rs)");
    println!("    --json-diagnostics  print each error as one JSON object (alias: --error-format json)");
    println!("    --error-format <text|json>  choose plain diagnostics or JSON diagnostics");
    println!("    --quiet, -q    one compact line per error, no source snippet; hide the ok line");
    println!("    --max-errors N  report at most N errors per file (default: 20)");
    println!("    --color <auto|always|never>  ANSI colors on stderr (default: auto, only on a TTY)");
    println!("    --no-optimize  disable the IR optimizer (constant folding + dead code removal)");
    println!("    --lenient      translate what can be translated; stub failing functions with a panic");
    println!("    --repair-cmd <command>  on failure, pipe a JSON repair request to an external command and retry");
    println!("    --repair-rounds N  maximum repair rounds when --repair-cmd is set (default: 2)");
    println!("    --optimize <basic|off>  choose optimizer level (default: basic)");
    println!("    -j, --jobs <N>  convert modules in parallel with N worker threads (default: cores, max 8)");
    println!("    --cache-dir <dir>  enable the content-hash module cache in <dir> (or QANTARA_CACHE)");
    println!("    --cache-stats  print cache hit/miss counts to stderr");
    println!("    --lang <py|js|ts|go> choose the source language (default: auto from the file extension)");
    println!("    --target <rust|wasm|asm>  output backend (default: rust; wasm = direct WebAssembly, asm = direct x86-64/ARM64 assembly, Python only)");
    println!("    --arch <x86_64|arm64>  target arch for --target asm / emit-asm (default: x86_64)");
    println!("    -h, --help     show this help");
    println!("    -V, --version  show the version");
}

fn parse_usize(v: &str, what: &str) -> usize {
    match v.parse::<usize>() {
        Ok(n) if n >= 1 => n,
        _ => {
            eprintln!("error: {} needs a positive number", what);
            process::exit(2);
        }
    }
}

fn report_errors(
    errs: &[String],
    src: &str,
    file: &str,
    json_diag: bool,
    quiet: bool,
    color: bool,
) {
    for e in errs {
        let d = qantara::diag::from_error(e, src, file);
        if json_diag {
            eprintln!("{}", qantara::diag::to_json(&d));
        } else if quiet {
            eprintln!("{}", qantara::diag::render_compact(&d));
        } else {
            eprint!("{}", qantara::diag::render_colored(&d, color));
        }
    }
    if !json_diag && !errs.is_empty() {
        let n = errs.len();
        eprintln!("{} {}", n, if n == 1 { "error" } else { "errors" });
    }
}

fn print_project_help() {
    println!("qantara build <dir> [-o <outdir>]");
    println!("Convert a mixed-language project directory into one Rust crate (project mode).");
    println!();
    println!("USAGE:");
    println!("    qantara build <dir> [-o <outdir>]      convert a project into one Cargo crate");
    println!("    qantara project <dir> [-o <outdir>]    alias of `build`");
    println!();
    println!("Recognised extensions: .py, .js/.mjs, .ts/.mts, .go. Other files are listed as skipped.");
    println!();
    println!("OPTIONS:");
    println!("    -o, --out <outdir>   output crate directory (default: <dir>/qantara_out)");
    println!("    --lenient            stub files that fail conversion with a panic instead of an error");
    println!("    --no-optimize        disable the IR optimizer");
    println!("    --max-errors N       report at most N errors per file (default: 20)");
    println!("    -q, --quiet          only print the summary line");
    println!("    -h, --help           show this help");
}

fn run_project_cli(args: &[String]) -> i32 {
    let mut dir: Option<String> = None;
    let mut out: Option<String> = None;
    let mut lenient = false;
    let mut optimize = true;
    let mut quiet = false;
    let mut max_errors: usize = 20;
    let mut i = 0usize;
    while i < args.len() {
        let a = &args[i];
        if a == "-h" || a == "--help" {
            print_project_help();
            return 0;
        } else if a == "--lenient" {
            lenient = true;
            i += 1;
        } else if a == "--no-optimize" {
            optimize = false;
            i += 1;
        } else if a == "--quiet" || a == "-q" {
            quiet = true;
            i += 1;
        } else if a == "--max-errors" {
            let v = match args.get(i + 1) {
                Some(v) => v,
                None => {
                    eprintln!("error: --max-errors needs a positive number");
                    return 2;
                }
            };
            match v.parse::<usize>() {
                Ok(n) if n >= 1 => max_errors = n,
                _ => {
                    eprintln!("error: --max-errors needs a positive number");
                    return 2;
                }
            }
            i += 2;
        } else if a == "-o" || a == "--out" {
            match args.get(i + 1) {
                Some(v) => {
                    out = Some(v.clone());
                    i += 2;
                }
                None => {
                    eprintln!("error: -o needs an output directory");
                    return 2;
                }
            }
        } else if let Some(v) = a.strip_prefix("--out=") {
            out = Some(v.to_string());
            i += 1;
        } else if a.starts_with('-') {
            eprintln!("error: unknown option '{}' for project mode", a);
            return 2;
        } else if dir.is_none() {
            dir = Some(a.clone());
            i += 1;
        } else {
            eprintln!("error: unexpected argument '{}'", a);
            return 2;
        }
    }
    let dir_path = match dir {
        Some(d) => PathBuf::from(d),
        None => PathBuf::from("."),
    };
    let out_path = match out {
        Some(o) => PathBuf::from(o),
        None => dir_path.join("qantara_out"),
    };
    let mut opts = Options::new();
    opts.optimize = optimize;
    opts.max_errors = max_errors;
    opts.lenient = lenient;
    match qantara::project_mode::build_project(&dir_path, &out_path, &opts, lenient) {
        Ok(summary) => {
            println!(
                "qantara project: {} converted, {} skipped, {} error{} -> {}",
                summary.converted,
                summary.skipped,
                summary.errors,
                if summary.errors == 1 { "" } else { "s" },
                out_path.display()
            );
            if !quiet {
                for e in &summary.files {
                    if e.status == "error" {
                        match &e.reason {
                            Some(r) => println!("  error      {}  ({})", e.path, r),
                            None => println!("  error      {}", e.path),
                        }
                    } else if e.status == "converted" {
                        match &e.rust_module {
                            Some(m) => println!("  converted  {} -> {}", e.path, m),
                            None => println!("  converted  {}", e.path),
                        }
                    } else {
                        match &e.reason {
                            Some(r) => println!("  skipped    {}  ({})", e.path, r),
                            None => println!("  skipped    {}", e.path),
                        }
                    }
                }
            }
            if lenient && summary.stubs > 0 {
                eprintln!("warning: {} file(s) became stubs in --lenient mode; the generated crate will compile but panic if their code is run (see report.json)", summary.stubs);
            }
            if !summary.third_party.is_empty() {
                let third_only = summary.third_party.iter().filter(|t| t.category == "third-party").count();
                let test_only = summary.third_party.iter().filter(|t| t.category == "test-only").count();
                eprintln!(
                    "note: {} third-party import(s) and {} test-only import(s) recorded in report.json (__future__ imports are ignored)",
                    third_only, test_only
                );
            }
            if summary.errors > 0 && !lenient {
                1
            } else {
                0
            }
        }
        Err(e) => {
            eprintln!("error: {}", e);
            1
        }
    }
}

fn run_verify_cli(args: &[String]) -> i32 {
    let mut file: Option<String> = None;
    let mut expected: Option<String> = None;
    let mut call: Option<String> = None;
    let mut call_args: Option<String> = None;
    let mut i = 0usize;
    while i < args.len() {
        let a = &args[i];
        if a == "-h" || a == "--help" {
            println!("qantara verify <file> [--expected <text>] [--call <func> --args 'a,b']");
            println!("Translate <file>, compile the generated Rust with rustc, run it, and compare its");
            println!("output with python3 (Python), node (JavaScript / stripped TypeScript) or go run (Go),");
            println!("or with --expected <text> when given. Prints a JSON summary.");
            return 0;
        } else if a == "--expected" {
            match args.get(i + 1) {
                Some(v) => { expected = Some(v.clone()); i += 2; }
                None => { eprintln!("error: --expected needs a value"); return 2; }
            }
        } else if let Some(v) = a.strip_prefix("--expected=") {
            expected = Some(v.to_string()); i += 1;
        } else if a == "--call" {
            match args.get(i + 1) {
                Some(v) => { call = Some(v.clone()); i += 2; }
                None => { eprintln!("error: --call needs a function name"); return 2; }
            }
        } else if let Some(v) = a.strip_prefix("--call=") {
            call = Some(v.to_string()); i += 1;
        } else if a == "--args" {
            match args.get(i + 1) {
                Some(v) => { call_args = Some(v.clone()); i += 2; }
                None => { eprintln!("error: --args needs a comma-separated value"); return 2; }
            }
        } else if let Some(v) = a.strip_prefix("--args=") {
            call_args = Some(v.to_string()); i += 1;
        } else if a.starts_with('-') {
            eprintln!("error: unknown option '{}' for verify", a);
            return 2;
        } else if file.is_none() {
            file = Some(a.clone()); i += 1;
        } else {
            eprintln!("error: unexpected argument '{}'", a);
            return 2;
        }
    }
    if call_args.is_some() && call.is_none() {
        eprintln!("error: --args only works with --call <func>");
        return 2;
    }
    let file = match file {
        Some(f) => f,
        None => { eprintln!("error: verify needs a file"); return 2; }
    };
    let mut obj: Vec<(String, qantara::json::Json)> = Vec::new();
    obj.push(("path".to_string(), qantara::json::Json::Str(file)));
    if let Some(e) = expected {
        obj.push(("expected_stdout".to_string(), qantara::json::Json::Str(e)));
    }
    if let Some(c) = call {
        obj.push(("call".to_string(), qantara::json::Json::Str(c)));
    }
    if let Some(a) = call_args {
        obj.push(("call_args".to_string(), qantara::json::Json::Str(a)));
    }
    let args_json = qantara::json::Json::Obj(obj);
    let (summary, tool_error) = qantara::mcp::verify_request(&args_json);
    println!("{}", summary);
    if tool_error { return 1; }
    let compiled_ok = summary.contains("\"compiled\":true");
    let match_failed = summary.contains("\"output_match\":false");
    let explicit_fail = summary.contains("\"ok\":false");
    if compiled_ok && !match_failed && !explicit_fail { 0 } else { 1 }
}


fn default_wasm_out(path: &str) -> String {
    if path == "-" {
        "out.wasm".to_string()
    } else {
        Path::new(path).with_extension("wasm").display().to_string()
    }
}


fn default_asm_out(path: &str) -> String {
    if path == "-" {
        "out.s".to_string()
    } else {
        Path::new(path).with_extension("s").display().to_string()
    }
}

fn print_asm_help() {
    println!("qantara emit-asm <file.py> [-o out.s] [--arch x86_64|arm64]");
    println!("Compile a Python subset directly into GNU as Linux assembly (x86-64 AT&T syntax, or AArch64).");
    println!();
    println!("USAGE:");
    println!("    qantara emit-asm <file.py> [-o out.s]   emit x86-64 assembly (Python only for now)");
    println!("    qantara emit-asm <file.py> --arch arm64 [-o out.s]   emit ARM64 (AArch64) assembly");
    println!("    qantara <file.py> --target asm [-o out.s] [--arch arm64]   same thing from the main command");
    println!("    cc -nostdlib -static -o app out.s && ./app    assemble and run natively (x86-64)");
    println!("    aarch64-linux-gnu-gcc -nostdlib -static -o app out.s && qemu-aarch64 app");
    println!();
    println!("The emitted program is standalone (no libc): values are tagged i64, print() uses");
    println!("the write syscall and exit uses exit_group. Supported subset:");
    println!("  int/float/str/bool/None literals, variables, functions (recursion),");
    println!("  + - * / // % **, comparisons, and/or/not, if/elif/else, while,");
    println!("  for-range, break/continue, print(), str()/int()/float()/len()/abs()/bool(),");
    println!("  f-strings without format specs, lists (append/index/iteration/len).");
    println!("Not supported yet (clear error): imports/stdlib, classes, try/except, with,");
    println!("match, generators/lambda/comprehensions/dicts/tuples/sets, ints outside ±2^60.");
    println!();
    println!("OPTIONS:");
    println!("    -o, --out <file>   output .s path (default: <input>.s)");
    println!("    --arch <arch>      target architecture: x86_64 (default) or arm64 (alias: aarch64)");
    println!("    --lang <py>        source language (Python only for the asm backend)");
    println!("    -h, --help         show this help");
}

fn is_supported_asm_arch(arch: &str) -> bool {
    matches!(arch, "x86_64" | "x86-64" | "arm64" | "aarch64" | "arm64-v8a" | "armv8")
}

fn emit_asm_for(src: &str, arch: &str) -> Result<String, String> {
    if matches!(arch, "arm64" | "aarch64" | "arm64-v8a" | "armv8") {
        qantara::emit_asm_arm64(src)
    } else {
        qantara::emit_asm(src)
    }
}

fn run_asm_cli(args: &[String]) -> i32 {
    let mut input: Option<String> = None;
    let mut out: Option<String> = None;
    let mut lang: Option<String> = None;
    let mut arch = String::from("x86_64");
    let mut i = 0usize;
    while i < args.len() {
        let a = &args[i];
        if a == "-h" || a == "--help" {
            print_asm_help();
            return 0;
        } else if a == "-o" || a == "--out" {
            match args.get(i + 1) {
                Some(v) => {
                    out = Some(v.clone());
                    i += 2;
                }
                None => {
                    eprintln!("error: -o needs an output file");
                    return 2;
                }
            }
        } else if let Some(v) = a.strip_prefix("--out=") {
            out = Some(v.to_string());
            i += 1;
        } else if a == "--lang" {
            match args.get(i + 1) {
                Some(v) => {
                    lang = Some(v.clone());
                    i += 2;
                }
                None => {
                    eprintln!("error: --lang needs a language");
                    return 2;
                }
            }
        } else if let Some(v) = a.strip_prefix("--lang=") {
            lang = Some(v.to_string());
            i += 1;
        } else if a == "--arch" {
            match args.get(i + 1) {
                Some(v) => {
                    arch = v.clone();
                    i += 2;
                }
                None => {
                    eprintln!("error: --arch needs an architecture");
                    return 2;
                }
            }
        } else if let Some(v) = a.strip_prefix("--arch=") {
            arch = v.to_string();
            i += 1;
        } else if a == "--target" {
            match args.get(i + 1) {
                Some(v) if v == "asm" => {
                    i += 2;
                }
                Some(v) => {
                    eprintln!("error: emit-asm only supports --target asm (got '{}')", v);
                    return 2;
                }
                None => {
                    eprintln!("error: --target needs a value");
                    return 2;
                }
            }
        } else if a == "--target=asm" {
            i += 1;
        } else if a.starts_with('-') && a != "-" {
            eprintln!("error: unknown option '{}' for emit-asm", a);
            return 2;
        } else if input.is_none() {
            input = Some(a.clone());
            i += 1;
        } else {
            eprintln!("error: unexpected argument '{}'", a);
            return 2;
        }
    }
    if !is_supported_asm_arch(&arch) {
        eprintln!(
            "error: the asm backend supports --arch x86_64 and arm64 (got '{}')",
            arch
        );
        return 2;
    }
    let path = match input {
        Some(p) => p,
        None => {
            eprintln!("usage: qantara emit-asm <file.py> -o out.s");
            return 2;
        }
    };
    let detected = match lang.as_deref() {
        Some("py") | Some("python") => "py",
        Some(other) => other,
        None => {
            if path != "-" && qantara::go::is_go_path(Path::new(&path)) {
                "go"
            } else if path != "-" && qantara::js::is_ts_path(Path::new(&path)) {
                "ts"
            } else if path != "-" && qantara::js::is_js_path(Path::new(&path)) {
                "js"
            } else {
                "py"
            }
        }
    };
    if detected != "py" {
        eprintln!(
            "error: the asm backend only supports Python for now ('{}' is not supported yet; direct JS/TS/Go assembly backends are planned)",
            detected
        );
        return 2;
    }
    let src = if path == "-" {
        let mut s = String::new();
        if let Err(e) = io::stdin().read_to_string(&mut s) {
            eprintln!("cannot read stdin: {}", e);
            return 1;
        }
        s
    } else {
        match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("cannot read {}: {}", path, e);
                return 1;
            }
        }
    };
    match emit_asm_for(&src, &arch) {
        Ok(text) => {
            let out = out.unwrap_or_else(|| default_asm_out(&path));
            if let Err(e) = fs::write(&out, &text) {
                eprintln!("cannot write {}: {}", out, e);
                return 1;
            }
            println!("wrote {} ({} bytes)", out, text.len());
            0
        }
        Err(e) => {
            eprintln!("error: {}", e);
            1
        }
    }
}


fn print_wasm_help() {
    println!("qantara emit-wasm <file.py> [-o out.wasm]");
    println!("Compile a Python subset directly into a standalone WebAssembly (WASI) module.");
    println!();
    println!("USAGE:");
    println!("    qantara emit-wasm <file.py> [-o out.wasm]   emit a .wasm binary (Python only for now)");
    println!("    qantara <file.py> --target wasm [-o out.wasm]   same thing from the main command");
    println!("    qantara emit-wasm - -o out.wasm             read Python source from stdin");
    println!();
    println!("The module exports `_start` (run entry point) and `memory`, and imports");
    println!("`wasi_snapshot_preview1.fd_write` for print(). Supported subset:");
    println!("  int/float/str/bool/None literals, variables, functions (recursion),");
    println!("  + - * / // % **, comparisons, and/or/not, if/elif/else, while,");
    println!("  for-range, break/continue, print(), str()/int()/float()/len()/abs()/bool(),");
    println!("  f-strings without format specs, lists (append/index/iteration/len).");
    println!("Not supported yet (clear error): imports/stdlib, classes, try/except, with,");
    println!("match, generators/lambda/comprehensions/dicts/tuples/sets, ints outside ±2^60.");
    println!();
    println!("OPTIONS:");
    println!("    -o, --out <file>   output .wasm path (default: <input>.wasm)");
    println!("    --lang <py>        source language (Python only for the WASM backend)");
    println!("    -h, --help         show this help");
}

fn run_wasm_cli(args: &[String]) -> i32 {
    let mut input: Option<String> = None;
    let mut out: Option<String> = None;
    let mut lang: Option<String> = None;
    let mut i = 0usize;
    while i < args.len() {
        let a = &args[i];
        if a == "-h" || a == "--help" {
            print_wasm_help();
            return 0;
        } else if a == "-o" || a == "--out" {
            match args.get(i + 1) {
                Some(v) => {
                    out = Some(v.clone());
                    i += 2;
                }
                None => {
                    eprintln!("error: -o needs an output file");
                    return 2;
                }
            }
        } else if let Some(v) = a.strip_prefix("--out=") {
            out = Some(v.to_string());
            i += 1;
        } else if a == "--lang" {
            match args.get(i + 1) {
                Some(v) => {
                    lang = Some(v.clone());
                    i += 2;
                }
                None => {
                    eprintln!("error: --lang needs a language");
                    return 2;
                }
            }
        } else if let Some(v) = a.strip_prefix("--lang=") {
            lang = Some(v.to_string());
            i += 1;
        } else if a == "--target" {
            match args.get(i + 1) {
                Some(v) if v == "wasm" => {
                    i += 2;
                }
                Some(v) => {
                    eprintln!("error: emit-wasm only supports --target wasm (got '{}')", v);
                    return 2;
                }
                None => {
                    eprintln!("error: --target needs a value");
                    return 2;
                }
            }
        } else if a == "--target=wasm" {
            i += 1;
        } else if a.starts_with('-') && a != "-" {
            eprintln!("error: unknown option '{}' for emit-wasm", a);
            return 2;
        } else if input.is_none() {
            input = Some(a.clone());
            i += 1;
        } else {
            eprintln!("error: unexpected argument '{}'", a);
            return 2;
        }
    }
    let path = match input {
        Some(p) => p,
        None => {
            eprintln!("usage: qantara emit-wasm <file.py> -o out.wasm");
            return 2;
        }
    };
    let detected = match lang.as_deref() {
        Some("py") | Some("python") => "py",
        Some(other) => other,
        None => {
            if path != "-" && qantara::go::is_go_path(Path::new(&path)) {
                "go"
            } else if path != "-" && qantara::js::is_ts_path(Path::new(&path)) {
                "ts"
            } else if path != "-" && qantara::js::is_js_path(Path::new(&path)) {
                "js"
            } else {
                "py"
            }
        }
    };
    if detected != "py" {
        eprintln!(
            "error: the WASM backend only supports Python for now ('{}' is not supported yet; direct JS/TS/Go WASM backends are planned)",
            detected
        );
        return 2;
    }
    let src = if path == "-" {
        let mut s = String::new();
        if let Err(e) = io::stdin().read_to_string(&mut s) {
            eprintln!("cannot read stdin: {}", e);
            return 1;
        }
        s
    } else {
        match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("cannot read {}: {}", path, e);
                return 1;
            }
        }
    };
    match qantara::emit_wasm(&src) {
        Ok(bytes) => {
            let out = out.unwrap_or_else(|| default_wasm_out(&path));
            if let Err(e) = fs::write(&out, &bytes) {
                eprintln!("cannot write {}: {}", out, e);
                return 1;
            }
            println!("wrote {} ({} bytes)", out, bytes.len());
            0
        }
        Err(e) => {
            eprintln!("error: {}", e);
            1
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() >= 2 && args[1] == "verify" {
        let code = run_verify_cli(&args[2..]);
        process::exit(code);
    }
    if args.len() >= 2 && (args[1] == "new" || args[1] == "plan") {
        let code = qantara::plan::cli::run(&args[2..], args[1] == "new");
        process::exit(code);
    }
    if args.len() >= 2 && (args[1] == "build" || args[1] == "project") {
        let code = run_project_cli(&args[2..]);
        process::exit(code);
    }
    if args.len() >= 2 && args[1] == "emit-wasm" {
        let code = run_wasm_cli(&args[2..]);
        process::exit(code);
    }
    if args.len() >= 2 && args[1] == "emit-asm" {
        let code = run_asm_cli(&args[2..]);
        process::exit(code);
    }
    let mut input: Option<String> = None;
    let mut out_path: Option<String> = None;
    let mut check_only = false;
    let mut emit_dir: Option<String> = None;
    let mut json_diag = false;
    let mut quiet = false;
    let mut max_errors: usize = 20;
    let mut color_mode = String::from("auto");
    let mut jobs: Option<usize> = None;
    let mut cache_dir: Option<PathBuf> = None;
    let mut cache_stats = false;
    let mut optimize = true;
    let mut lenient = false;
    let mut lang_opt: Option<String> = None;
    let mut target = String::from("rust");
    let mut arch = String::from("x86_64");
    let mut repair_cmd: Option<String> = env::var("QANTARA_REPAIR_CMD")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let mut repair_rounds: usize = 2;
    let mut i = 1usize;
    while i < args.len() {
        let a = args[i].clone();
        let next: Option<String> = if i + 1 < args.len() {
            Some(args[i + 1].clone())
        } else {
            None
        };
        match a.as_str() {
            "-h" | "--help" => {
                print_help();
                return;
            }
            "-V" | "--version" => {
                println!("qantara {}", VERSION);
                return;
            }
            "--check" => {
                check_only = true;
                i += 1;
            }
            "--quiet" | "-q" => {
                quiet = true;
                i += 1;
            }
            "--cache-stats" => {
                cache_stats = true;
                i += 1;
            }
            "--no-optimize" => {
                optimize = false;
                i += 1;
            }
            "--lenient" => {
                lenient = true;
                i += 1;
            }
            "--json-diagnostics" => {
                json_diag = true;
                i += 1;
            }
            "--max-errors" => match next {
                Some(v) => {
                    max_errors = parse_usize(&v, "--max-errors");
                    i += 2;
                }
                None => {
                    eprintln!("error: --max-errors needs a positive number");
                    process::exit(2);
                }
            },
            "--color" => match next {
                Some(v) => {
                    if v == "auto" || v == "always" || v == "never" {
                        color_mode = v;
                        i += 2;
                    } else {
                        eprintln!("error: unknown color mode '{}' (use auto, always or never)", v);
                        process::exit(2);
                    }
                }
                None => {
                    eprintln!("error: --color needs 'auto', 'always' or 'never'");
                    process::exit(2);
                }
            },
            "--optimize" => match next {
                Some(v) => {
                    match v.as_str() {
                        "basic" | "on" | "default" => optimize = true,
                        "off" | "none" => optimize = false,
                        other => {
                            eprintln!("error: unknown optimizer level '{}' (use basic or off)", other);
                            process::exit(2);
                        }
                    }
                    i += 2;
                }
                None => {
                    eprintln!("error: --optimize needs 'basic' or 'off'");
                    process::exit(2);
                }
            },
            "--jobs" | "-j" => match next {
                Some(v) => {
                    jobs = Some(parse_usize(&v, "--jobs"));
                    i += 2;
                }
                None => {
                    eprintln!("error: --jobs needs a positive number");
                    process::exit(2);
                }
            },
            "--cache-dir" => match next {
                Some(v) => {
                    cache_dir = Some(PathBuf::from(v));
                    i += 2;
                }
                None => {
                    eprintln!("error: --cache-dir needs a directory");
                    process::exit(2);
                }
            },
            "--target" => match next {
                Some(v) => {
                    if v == "rust" || v == "wasm" || v == "asm" {
                        target = v;
                        i += 2;
                    } else {
                        eprintln!("error: unknown target '{}' (use rust, wasm or asm)", v);
                        process::exit(2);
                    }
                }
                None => {
                    eprintln!("error: --target needs 'rust', 'wasm' or 'asm'");
                    process::exit(2);
                }
            },
            "--arch" => match next {
                Some(v) => {
                    arch = v;
                    i += 2;
                }
                None => {
                    eprintln!("error: --arch needs an architecture");
                    process::exit(2);
                }
            },
            "--lang" => match next {
                Some(v) => {
                    lang_opt = Some(v);
                    i += 2;
                }
                None => {
                    eprintln!("error: --lang needs 'py', 'js', 'ts' or 'go'");
                    process::exit(2);
                }
            },
            "--repair-cmd" => match next {
                Some(v) => {
                    repair_cmd = Some(v);
                    i += 2;
                }
                None => {
                    eprintln!("error: --repair-cmd needs a command");
                    process::exit(2);
                }
            },
            "--repair-rounds" => match next {
                Some(v) => {
                    repair_rounds = parse_usize(&v, "--repair-rounds");
                    i += 2;
                }
                None => {
                    eprintln!("error: --repair-rounds needs a positive number");
                    process::exit(2);
                }
            },
            "--error-format" => match next {
                Some(v) => {
                    match v.as_str() {
                        "json" => json_diag = true,
                        "text" | "human" => json_diag = false,
                        other => {
                            eprintln!("error: unknown error format '{}' (use text or json)", other);
                            process::exit(2);
                        }
                    }
                    i += 2;
                }
                None => {
                    eprintln!("error: --error-format needs 'text' or 'json'");
                    process::exit(2);
                }
            },
            "-o" => match next {
                Some(v) => {
                    out_path = Some(v);
                    i += 2;
                }
                None => {
                    eprintln!("error: -o needs an output file");
                    process::exit(2);
                }
            },
            "--emit-dir" => match next {
                Some(v) => {
                    emit_dir = Some(v);
                    i += 2;
                }
                None => {
                    eprintln!("error: --emit-dir needs a directory");
                    process::exit(2);
                }
            },
            other => {
                if let Some(v) = other.strip_prefix("--max-errors=") {
                    max_errors = parse_usize(v, "--max-errors");
                    i += 1;
                } else if let Some(v) = other.strip_prefix("--color=") {
                    if v == "auto" || v == "always" || v == "never" {
                        color_mode = v.to_string();
                    } else {
                        eprintln!("error: unknown color mode '{}' (use auto, always or never)", v);
                        process::exit(2);
                    }
                    i += 1;
                } else if let Some(v) = other.strip_prefix("--optimize=") {
                    match v {
                        "basic" | "on" | "default" => optimize = true,
                        "off" | "none" => optimize = false,
                        o => {
                            eprintln!("error: unknown optimizer level '{}' (use basic or off)", o);
                            process::exit(2);
                        }
                    }
                    i += 1;
                } else if let Some(v) = other.strip_prefix("--jobs=") {
                    jobs = Some(parse_usize(v, "--jobs"));
                    i += 1;
                } else if let Some(v) = other.strip_prefix("--cache-dir=") {
                    cache_dir = Some(PathBuf::from(v));
                    i += 1;
                } else if let Some(v) = other.strip_prefix("--target=") {
                    if v == "rust" || v == "wasm" || v == "asm" {
                        target = v.to_string();
                        i += 1;
                    } else {
                        eprintln!("error: unknown target '{}' (use rust, wasm or asm)", v);
                        process::exit(2);
                    }
                } else if let Some(v) = other.strip_prefix("--arch=") {
                    arch = v.to_string();
                    i += 1;
                } else if let Some(v) = other.strip_prefix("--lang=") {
                    lang_opt = Some(v.to_string());
                    i += 1;
                } else if let Some(v) = other.strip_prefix("--repair-cmd=") {
                    if v.trim().is_empty() {
                        eprintln!("error: --repair-cmd needs a command");
                        process::exit(2);
                    }
                    repair_cmd = Some(v.to_string());
                    i += 1;
                } else if let Some(v) = other.strip_prefix("--repair-rounds=") {
                    repair_rounds = parse_usize(v, "--repair-rounds");
                    i += 1;
                } else if let Some(v) = other.strip_prefix("--error-format=") {
                    match v {
                        "json" => json_diag = true,
                        "text" | "human" => json_diag = false,
                        o => {
                            eprintln!("error: unknown error format '{}' (use text or json)", o);
                            process::exit(2);
                        }
                    }
                    i += 1;
                } else if input.is_none() {
                    input = Some(other.to_string());
                    i += 1;
                } else {
                    eprintln!("error: unexpected argument '{}'", other);
                    process::exit(2);
                }
            }
        }
    }
    let color = match color_mode.as_str() {
        "always" => true,
        "never" => false,
        _ => io::stderr().is_terminal(),
    } && !json_diag;
    let path = match input {
        Some(p) => p,
        None => {
            eprintln!("usage: qantara <file.py|file.js|file.ts|file.go> [-o out.rs]");
            process::exit(2);
        }
    };
    let lang = match lang_opt.as_deref() {
        Some("js") | Some("javascript") => "js",
        Some("ts") | Some("typescript") => "ts",
        Some("go") | Some("golang") => "go",
        Some("py") | Some("python") => "py",
        Some(other) => {
            eprintln!("error: unknown language '{}' (use py, js, ts or go)", other);
            process::exit(2);
        }
        None => {
            if path != "-" && qantara::go::is_go_path(Path::new(&path)) {
                "go"
            } else if path != "-" && qantara::js::is_ts_path(Path::new(&path)) {
                "ts"
            } else if path != "-" && qantara::js::is_js_path(Path::new(&path)) {
                "js"
            } else {
                "py"
            }
        }
    };
    let src = if path == "-" {
        let mut s = String::new();
        if let Err(e) = io::stdin().read_to_string(&mut s) {
            eprintln!("cannot read stdin: {}", e);
            process::exit(1);
        }
        s
    } else {
        match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("cannot read {}: {}", path, e);
                process::exit(1);
            }
        }
    };
    let file_label = if path == "-" {
        "<stdin>".to_string()
    } else {
        path.clone()
    };
    if target == "asm" {
        if lang != "py" {
            eprintln!(
                "error: --target asm only supports Python for now ('{}' is not supported yet)",
                lang
            );
            process::exit(2);
        }
        if !is_supported_asm_arch(&arch) {
            eprintln!(
                "error: the asm backend supports --arch x86_64 and arm64 (got '{}')",
                arch
            );
            process::exit(2);
        }
        match emit_asm_for(&src, &arch) {
            Ok(text) => {
                let out = out_path.unwrap_or_else(|| default_asm_out(&path));
                if let Err(e) = fs::write(&out, &text) {
                    eprintln!("cannot write {}: {}", out, e);
                    process::exit(1);
                }
                println!("wrote {} ({} bytes)", out, text.len());
                return;
            }
            Err(e) => {
                eprintln!("error: {}", e);
                process::exit(1);
            }
        }
    }
    if target == "wasm" {
        if lang != "py" {
            eprintln!(
                "error: --target wasm only supports Python for now ('{}' is not supported yet)",
                lang
            );
            process::exit(2);
        }
        match qantara::emit_wasm(&src) {
            Ok(bytes) => {
                let out = out_path.unwrap_or_else(|| default_wasm_out(&path));
                if let Err(e) = fs::write(&out, &bytes) {
                    eprintln!("cannot write {}: {}", out, e);
                    process::exit(1);
                }
                println!("wrote {} ({} bytes)", out, bytes.len());
                return;
            }
            Err(e) => {
                eprintln!("error: {}", e);
                process::exit(1);
            }
        }
    }
    let mut opts = Options::new();
    if let Some(n) = jobs {
        opts.jobs = n;
    }
    if let Some(d) = cache_dir {
        opts.cache_dir = Some(d);
    }
    if cache_stats {
        opts.cache_stats = true;
    }
    opts.optimize = optimize;
    opts.max_errors = max_errors;
    if lenient {
        opts.lenient = true;
    }
    if check_only {
        let checked: Result<(), Vec<String>> = if lang == "js" {
            qantara::js::check_all(&src)
        } else if lang == "ts" {
            qantara::js::check_all_ts(&src)
        } else if lang == "go" {
            qantara::go::check_all(&src)
        } else {
            qantara::check_all_opts(&src, max_errors)
        };
        match checked {
            Ok(()) => {
                if !quiet {
                    println!("ok");
                }
            }
            Err(errs) => {
                report_errors(&errs, &src, &file_label, json_diag, quiet, color);
                process::exit(1);
            }
        }
        return;
    }
    let convert_label = if lang == "js" {
        if path == "-" { "main.js".to_string() } else { path.clone() }
    } else if lang == "ts" {
        if path == "-" { "main.ts".to_string() } else { path.clone() }
    } else if lang == "go" {
        if path == "-" { "main.go".to_string() } else { path.clone() }
    } else if path == "-" {
        "main.py".to_string()
    } else {
        path.clone()
    };
    let convert_once = |src_text: &str| -> Result<String, Vec<String>> {
        if lang == "js" {
            qantara::js::convert_opts(src_text, &convert_label)
        } else if lang == "ts" {
            qantara::js::convert_ts_opts(src_text, &convert_label)
        } else if lang == "go" {
            qantara::go::convert_opts(src_text, &convert_label)
        } else if path == "-" {
            qantara::convert_file_opts(src_text, Path::new("main.py"), &opts)
        } else {
            qantara::convert_file_opts(src_text, Path::new(&path), &opts)
        }
    };
    let outcome = qantara::repair::convert_with_repair(
        &src,
        &file_label,
        lang,
        repair_cmd.as_deref(),
        repair_rounds,
        convert_once,
        |current_src, errs| {
            report_errors(errs, current_src, &file_label, json_diag, quiet, color);
        },
    );
    let rounds_used = outcome.rounds_used;
    let repair_error = outcome.repair_error;
    let code = match outcome.rust {
        Some(code) => {
            if rounds_used > 0 {
                eprintln!(
                    "note: source repaired by external command ({} round{})",
                    rounds_used,
                    if rounds_used == 1 { "" } else { "s" }
                );
            }
            code
        }
        None => {
            if let Some(e) = &repair_error {
                eprintln!("note: repair failed: {}", e);
            }
            process::exit(1);
        }
    };
    if let Some(dir) = emit_dir {
        let root = Path::new(&dir);
        let src_dir = root.join("src");
        if let Err(e) = fs::create_dir_all(&src_dir) {
            eprintln!("cannot create {}: {}", src_dir.display(), e);
            process::exit(1);
        }
        let mut dep_lines2: Vec<&str> = Vec::new();
        if code.contains("ureq::") || code.contains("__qurlopen") || code.contains("QUrlResp") {
            dep_lines2.push("ureq = { version = \"2\", default-features = false, features = [\"tls\"] }");
        }
        if code.contains("__qsql_") || code.contains("QSql") {
            dep_lines2.push("rusqlite = { version = \"0.32\", features = [\"bundled\"] }");
        }
        let cargo = if !dep_lines2.is_empty() {
            format!(
                "# Note: this generated crate uses external crates from the generated shims (ureq for urllib.request/requests, rusqlite for sqlite3).\n# Qantara itself stays std-only; only this generated crate carries the dependencies.\n[package]\nname = \"qantara_app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n{}\n",
                dep_lines2.join("\n")
            )
        } else {
            "[package]\nname = \"qantara_app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n".to_string()
        };
        if let Err(e) = fs::write(root.join("Cargo.toml"), cargo) {
            eprintln!("cannot write Cargo.toml: {}", e);
            process::exit(1);
        }
        if let Err(e) = fs::write(root.join("src").join("main.rs"), code) {
            eprintln!("cannot write src/main.rs: {}", e);
            process::exit(1);
        }
        return;
    }
    match out_path {
        Some(p) => {
            if Path::new(&p).is_dir() {
                eprintln!(
                    "error: -o expects a .rs file, not a directory: qantara merges everything into one Rust file"
                );
                process::exit(2);
            }
            if let Err(e) = fs::write(&p, code) {
                eprintln!("cannot write {}: {}", p, e);
                process::exit(1);
            }
        }
        None => print!("{}", code),
    }
}
