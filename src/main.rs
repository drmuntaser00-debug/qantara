use std::env;
use std::fs;
use std::io::{self, Read};
use std::process;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn print_help() {
    println!("qantara {}", VERSION);
    println!("Translate a Python subset into Rust.");
    println!();
    println!("USAGE:");
    println!("    qantara <file.py> [-o out.rs]");
    println!("    qantara - [-o out.rs]        read Python source from stdin");
    println!();
    println!("OPTIONS:");
    println!("    -o <file>      write generated Rust to this file instead of stdout");
    println!("    -h, --help     show this help");
    println!("    -V, --version  show the version");
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut input: Option<String> = None;
    let mut out_path: Option<String> = None;
    let mut i = 1usize;
    while i < args.len() {
        let a = &args[i];
        if a == "-h" || a == "--help" {
            print_help();
            return;
        } else if a == "-V" || a == "--version" {
            println!("qantara {}", VERSION);
            return;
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
    match qantara::convert(&src) {
        Ok(code) => match out_path {
            Some(p) => {
                if let Err(e) = fs::write(&p, code) {
                    eprintln!("cannot write {}: {}", p, e);
                    process::exit(1);
                }
            }
            None => print!("{}", code),
        },
        Err(e) => {
            eprintln!("error: {}", e);
            process::exit(1);
        }
    }
}
