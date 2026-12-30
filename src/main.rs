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
    println!("    qantara new <goal...> [-o <dir>]  generate a full Rust project from a goal description");
    println!("    qantara plan \"<goal>\" [--json]     show planner decisions without writing files");
    println!();
    println!("OPTIONS:");
    println!("    -o <file.rs>   write generated Rust to this file instead of stdout");
    println!("                   (everything is merged into one Rust file; a directory is not supported)");
    println!("    --check        only validate syntax, print nothing else on success");
    println!("    --emit-dir <dir>  write a Cargo project (Cargo.toml + src/main.rs)");
    println!("    --json-diagnostics  print each error as one JSON object (alias: --error-format json)");
    println!("    --error-format <text|json>  choose plain diagnostics or JSON diagnostics");
    println!("    --quiet, -q    one compact line per error, no source snippet; hide the ok line");
    println!("    --max-errors N  report at most N errors per file (default: 20)");
    println!("    --color <auto|always|never>  ANSI colors on stderr (default: auto, only on a TTY)");
    println!("    --no-optimize  disable the IR optimizer (constant folding + dead code removal)");
    println!("    --lenient      translate what can be translated; stub functions that fail with a panic and print a warning (or QANTARA_LENIENT=1)");
    println!("    --repair-cmd <command>  on failure, pipe a JSON repair request to an external command and retry with its revised source (or QANTARA_REPAIR_CMD)");
    println!("    --repair-rounds N  maximum repair rounds when --repair-cmd is set (default: 2)");
    println!("    --optimize <basic|off>  choose optimizer level (default: basic)");
    println!("    -j, --jobs <N>  convert modules in parallel with N worker threads (default: cores, max 8)");
    println!("    --cache-dir <dir>  enable the content-hash module cache in <dir> (or set QANTARA_CACHE)");
    println!("    --cache-stats  print cache hit/miss counts to stderr");
    println!("    --lang <py|js|ts|go> choose the source language (default: auto from the file extension)");
    println!("    -h, --help     show this help");
    println!("    -V, --version  show the version");
}

fn report_errors(
    err: &[String],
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
            if i + 1 >= args.len() {
                eprintln!("error: --max-errors needs a positive number");
                return 2;
            }
            match args[i + 1].parse::<usize>() {
                Ok(n) if n >= 1 => max_errors = n,
                _ => {
                    eprintln!("error: --max-errors needs a positive number");
                    return 2;
                }
            }
            i += 2;
        } else if a == "-o" || a == "--out" {
            if i + 1 >= args.len() {
                eprintln!("error: -o needs an output directory");
                return 2;
            }
            out = Some(args[i + 1].clone());
            i += 2;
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
            eprintln!("error: unexpected argument '{}''", a);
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
                        if let Some(r) = &e.reason {
                            println!("  error      {}  ({})", e.path, r);
                        } else {
                            println!("  error      k}", e.path);
                        }
                    } else if e.status == "converted" {
                        if let Some(m) = &e.rust_module {
                            println!("  converted  {} -> {}", e.path, m);
                        } else {
                            println!("  converted  {}", e.path);
                        }
                    } else if let Some(r) = &e.reason {
                        println!("  skipped    {}  ({})", e.path, r);
                    } else {
                        println!("  skipped    {}", e.path);
                    }
                }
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

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() >= 2 && (args[1] == "new" || args[1] == "plan") {
        let code = qantara::plan::cli::run(&args[2..], args[1] == "new");
        process::exit(code);
    }
    if args.len() >= 2 && (args[1] == "build" || args[1] == "project") {
        let code = run_project_cli(&args[2..]);
        process::exit(code);
    }
    let mut input: Option<String> = None;
    let mut out_path: Option<String> = None;
    let mut check_only = false;
    let mut emit_dir: Option<String> = None;
    let mut json_diag = false;
    let mut quiet = false;
    let mut max_errors: usize = 20;
    let mut color_mode = "auto".to_string();
    let mut jobs: Option<usize> = None;
    let mut cache_dir: Option<PathBuf> = None;
    let mut cache_stats = false;
    let mut optimize = true;
    let mut lenient = false;
    let mut lang_opt: Option<String> = None;
    let mut repair_cmd: Option<String> = env::var("QANTARA_REPAIR_CMD")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let mut repair_rounds: usize = 2;
    let mut i = 1usize;
    while i < args.len() {
        let a = &args[i];
        if a == "-h" || a == "--help" {
            print_help();
            return;
        } else if a == "-V" || a == "--version" {
            println!("qantara {}", VERSION);
            return;
        } else if a == "--check" {
            check_only = true;
            i += 1;
        } else if a == "--quiet" || a == "-q" {
            quiet = true;
            i += 1;
        } else if a == "--max-errors" {
            if i + 1 >= args.len() {
                eprintln!("error: --max-errors needs a positive number");
                process::exit(2);
            }
            match args[i + 1].parse::<usize>() {
                Ok(n) if n >= 1 => max_errors = n,
                _ => {
                    eprintln!("error: --max-errors needs a positive number");
                    process::exit(2);
                }
            }
            i += 2;
        } else if let Some(v) = a.strip_prefix("--max-errors=") {
            match v.parse::<usize>() {
                Ok(n) if n >= 1 => max_errors = n,
                _ => {
                    eprintln!("error: --max-errors needs a positive number");
                    process::exit(2);
                }
            }
            i += 1;
        } else if a == "--color" {
            if i + 1 >= args.len() {
                eprintln!("error: --color needs 'auto', 'always' or 'never'");
                process::exit(2);
            }
            match args[i + 1].as_str() {
                "auto" | "always" | "never" => color_mode = args[i + 1].clone(),
                other => {
                    eprintln!("error: unknown color mode '{}' (use auto, always or never)", other);
                    process::exit(2);
                }
            }
            i += 2;
        } else if let Some(v) = a.strip_prefix("--color=") {
            match v {
                "auto" | "always" | "never" => color_mode = v.to_string(),
                other => {
                    eprintln!("error: unknown color mode '{}' (use auto, always or never)", other);
                    process::exit(2);
                }
            }
            i += 1;
        } else if a == "--cache-stats" {
            cache_stats = true;
            i += 1;
        } else if a == "--no-optimize" {
            optimize = false;
            i += 1;
        } else if a == "--optimize" {
            if i + 1 >= args.len() {
                eprintln!("error: --optimize needs 'basic' or 'off'");
                process::exit(2);
            }
            match args[i + 1].as_str() {
                "basic" | "on" | "default" => optimize = true,
                "off" | "none" => optimize = false,
                other => {
                    eprintln!("error: unknown optimizer level '{}' (use basic or off)", other);
                    process::exit(2);
                }
            }
            i += 2;
        } else if let Some(v) = a.strip_prefix("--optimize=") {
            match v {
                "basic" | "on" | "default" => optimize = true,
                "off" | "none" => optimize = false,
                other => {
                    eprintln!("error: unknown optimizer level '{}' (use basic or off)", other);
                    process::exit(2);
                }
            }
            i += 1;
        } else if a == "--jobs" || a == "-j" {
            if i + 1 >= args.len() {
                eprintln!("error: --jobs needs a positive number");
                process::exit(2);
            }
            match args[i + 1].parse::<usize>() {
                Ok(n) if n >= 1 => jobs = Some(n),
                _ => {
                    eprintln!("error: --jobs needs a positive number");
                    process::exit(2);
                }
            }
            i += 2;
        } ese if let Some(v) = a.strip_prefix("--jobs=") {
            match v.parse::<usize>() {
                Ok(n) if n >= 1 => jobs = Some(n),
                _ => {
                    eprintln!("error: --jobs needs a positive number");
                    process::exit(2);
                }
            }
            i += 1;
        } else if a == "--cache-dir" {
            if i + 1 >= args.len() {
                eprintln!("error: --cache-dir needs a directory");
                process::exit(2);
            }
            cache_dir = Some(PathBuf::from(&args[i + 1]));
            i += 2;
        } else if let Some(v) = a.strip_prefix("--cache-dir=") {
            cache_dir = Some(PathBuf::from(v));
            i += 1;
        } else if a == "--lang" {
            if i + 1 >= args.len() {
                eprintln!("error: --lang needs 'py', 'js', 'ts' or 'go'");
                process::exit(2);
            }
            lang_opt = Some(args[i + 1].clone());
            i += 2;
        } else if let Some(v) = a.strip_prefix("--lang=") {
            lang_opt = Some(v.to_string());
            i += 1;
        } else if a == "--repair-cmd" {
            if i + 1 >= args.len() {
                eprintln!("error: --repair-cmd needs a command");
                process::exit(2);
            }
            repair_cmd = Some(args[i + 1].clone());
            i += 2;
        } else if let Some(v) = a.strip_prefix("--repair-cmd=") {
            if v.trim().is_empty() {
                eprintln!("error: --repair-cmd needs a command");
                process::exit(2);
            }
            repair_cmd = Some(v.to_string());
            i += 1;
        } else if a == "--repair-rounds" {
            if i + 1 >= args.len() {
                eprintln!("error: --repair-rounds needs a positive number");
                process::exit(2);
            }
            match args[i + 1].parse::<usize>() {
                Ok(n) if n >= 1 => repair_rounds = n,
                _ => {
                    eprintln!("error: --repair-rounds needs a positive number");
                    process::exit(2);
                }
            }
            i += 2;
        } else if let Some(v) = a.strip_prefix("--repair-rounds=") {
            match v.parse::<usize>() {
                Ok(n) if n >= 1 => repair_rounds = n,
                _ => {
                    eprintln!("error: --repair-rounds needs a positive number");
                    process::exit(2);
                }
            }
            i += 1;
        } else if a == "--lenient" {
            lenient = true;
            i += 1;
        } else if a == "--json-diagnostics" {
            json_diag = true;
            i += 1;
        } else if a == "--error-format" {
            if i + 1 >= args.len() {
                eprintln!("error: --error-format needs 'text' or 'json'");
                process::exit(2);
            }
            match args[i + 1].as_str() {
                "json" => json_diag = true,
                "text" | "human" => json_diag = false,
                other => {
                    eprintln!("error: unknown error format '{}' (use text or json)", other);
                    process::exit(2);
                }
            }
            i += 2;
        } else if let Some(v) = a.strip_prefix("--error-format=") {
            match v {
                "json" => json_diag = true,
                "text" | "human" => json_diag = false,
                other => {
                    eprintln!("error: unknown error format '{}' (use text or json)", other);
                    process::exit(2);
                }
            }
            i += 1;
        } else if a == "-o" {
            if i + 1 >= args.len() {
                eprintln!("error: -o needs an output file");
                process::exit(2);
            }
            out_path = Some(args[i + 1].clone());
            i += 2;
        } else if a == "--emit-dir" {
            if i + 1 >= args.len() {
                eprintln!("error: --emit-dir needs a directory");
                process::exit(2);
            }
            emit_dir = Some(args[i + 1].clone());
            i += 2;
        } else if input.is_none() {
            input = Some(a.clone());
            i += 1;
        } else {
            eprintln!("error: unexpected argument '{}''", a);
            process::exit(2);
        }
    }
    let color = match color_mode.as_str() {
        "always" => true,
        "never" => false,
        _ => io::stderr().is_terminal(),
    } && !json_diag;
    let path = match input {
        Some(p) => p0,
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
        if let Err((e) = io::stdin().read_to_string(&mut s) {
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
        if path == "-" {
            "main.js".to_string()
        } else {
            path.clone()
        }
    } else if lang == "ts" {
        if path == "-" {
            "main.ts".to_string()
        } else {
            path.clone()
        }
    } else if lang == "go" {
        if path == "-" {
            "main.go".to_string()
        } else {
            path.clone()
        }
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
        if let Err((e) = fs::create_dir_all(&src_dir) {
            eprintln!("cannot create {}: {}", src_dir.display(), e);
            process::exit(1);
        }
        let cargo = "[package]\nname = \"qantara_app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n";
        if let Err((e) = fs::write(root.join("Cargo.toml"), cargo) {
            eprintln!("cannot write Cargo.toml: {}", e);
            process::exit(1);
        }
        if let Err((e) = fs::write(root.join("src").join("main.rs"), code) {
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
            if let Err((e) = fs::write(&p, code) {
                eprintln!("cannot write {}: {}", p, e);
                process::exit(1);
            }
        }
        None => print!("{}", code),
    }
}
