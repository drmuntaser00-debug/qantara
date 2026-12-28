use std::env;
use std::fs;
use std::process;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: qantara <file.py> [-o out.rs]");
        process::exit(2);
    }
    let path = &args[1];
    let mut out_path: Option<String> = None;
    if args.len() >= 4 && args[2] == "-o" {
        out_path = Some(args[3].clone());
    }
    let src = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cannot read {}: {}", path, e);
            process::exit(1);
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
