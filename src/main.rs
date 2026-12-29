use std::env;
use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::process;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn print_help() {
    println!("qantara {}", VERSION);
    println!("Translate a Python subset into Rust.");
    println!();
    println!("USAGE:");
    println!("    qantara <file.py> [-o out.rs]      translate a file (local imports are merged)");
    println!("    qantara - [-o out.rs]              read Python source from stdin");
    println!("    qantara --check <file.py>          validate syntax only");
    println!("    qantara <file.py> --emit-dir <dir> write a full Cargo project");
    println!();
    println!("OPTIONS:");
    println!("    -o <file.rs>   write generated Rust to this file instead of stdout");
    println!("                   (everything is merged into one Rust file; a directory is not supported)");
    println!("    --check        only validate syntax, print nothing else on success");
    println!("    --emit-dir <dir>  write a Cargo project (Cargo.toml + src/main.rs)");
    println!("    --json-diagnostics  print each error as one JSON object (alias: --error-format json)");
    println!("    --error-format <text|json>  choose plain diagnostics or JSON diagnostics");
    println!("    -h, --help     show this help");
    println!("    -V, --version  show the version");
}

fn report_error(raw: &str, src: &str, file: &str, json_diag: bool) {
    let d = qantara::diag::from_error(raw, src, file);
    if json_diag {
        eprintln!("{}", qantara::diag::to_json(&d));
    } else {
        eprint!("{}", qantara::diag::render(&d));
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut input: Option<String> = None;
    let mut out_path: Option<String> = None;
    let mut check_only = false;
    let mut emit_dir: Option<String> = None;
    let mut json_diag = false;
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
            eprintln!("error: unexpected argument '{}'", a);
            process::exit(2);
        }
    }
    let path = match input {
        Some(p) => p,
        None => {
            eprintln!("usage: qantara <file.py> [-o out.rs]");
            process::exit(2);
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
    if check_only {
        match qantara::check(&src) {
            Ok(()) => {
                println!("ok");
            }
            Err(e) => {
                report_error(&e, &src, &file_label, json_diag);
                process::exit(1);
            }
        }
        return;
    }
    let result = if path == "-" {
        qantara::convert(&src)
    } else {
        qantara::convert_file(&src, Path::new(&path))
    };
    match result {
        Ok(code) => {
            if let Some(dir) = emit_dir {
                let root = Path::new(&dir);
                let src_dir = root.join("src");
                if let Err(e) = fs::create_dir_all(&src_dir) {
                    eprintln!("cannot create {}: {}", src_dir.display(), e);
                    process::exit(1);
                }
                let cargo = "[package]\nname = \"qantara_app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n";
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
        Err(e) => {
            report_error(&e, &src, &file_label, json_diag);
            process::exit(1);
        }
    }
}
