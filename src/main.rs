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
    println!();
    println!("OPTIONS:");
    println!("    -o <file.rs>   write generated Rust to this file instead of stdout");
    println!("                   (everything is merged into one Rust file; a directory is not supported)");
    println!("    --check        only validate syntax, print nothing else on success");
    println!("    -h, --help     show this help");
    println!("    -V, --version  show the version");
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut input: Option<String> = None;
    let mut out_path: Option<String> = None;
    let mut check_only = false;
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
        } else if a == "-o" {
            if i + 1 >= args.len() {
                eprintln!("error: -o needs an output file");
                process::exit(2);
            }
            out_path = Some(args[i + 1].clone());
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
    if check_only {
        match qantara::check(&src) {
            Ok(()) => {
                println!("ok");
            }
            Err(e) => {
                eprintln!("error: {}", e);
                process::exit(1);
            }
        }
        return;
    }
    let result = if path == "-" {
        qantara::convert(&src)
    } else {
        qantara::convert_project(&src, Path::new(&path))
    };
    match result {
        Ok(stmts) => {
            let code = match qantara::codegen::generate(&stmts) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("error: {}", e);
                    process::exit(1);
                }
            };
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
            eprintln!("error: {}", e);
            process::exit(1);
        }
    }
}
