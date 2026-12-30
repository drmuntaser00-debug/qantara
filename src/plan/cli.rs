use crate::plan::planner::{
    generate_project, plan_goal_with_params, render_text, sanitize_crate_name, summary,
    verify_project,
};
use std::path::PathBuf;

pub fn print_help() {
    println!("qantara new <goal...> [-o <dir>] [--json] [--verify|--no-verify] [--name <crate>] [--set key=value]...");
    println!("Build a complete std-only Rust project from a short goal description.");
    println!();
    println!("USAGE:");
    println!("    qantara new <goal...>      plan, write the project and verify it with cargo");
    println!("    qantara plan \"<goal>\"      show the plan (chosen capabilities and reasons)");
    println!();
    println!("OPTIONS:");
    println!("    -o, --out <dir>   output directory (default: ./<crate_name>)");
    println!("    --json            print the plan object as JSON to stdout");
    println!("    --verify          run cargo build (and cargo test) on the output (default when cargo is available)");
    println!("    --no-verify       skip cargo verification");
    println!("    --name <crate>    override the crate name");
    println!("    --set key=value   set a parameter (repeatable); keys: {}", crate::plan::params::valid_keys_line());
    println!("    inline specs      key=value tokens inside the goal text, e.g. \"web ui primary=#FF6347 sidebar=true\"");
    println!("    -h, --help        show this help");
}

pub fn run(args: &[String], create: bool) -> i32 {
    let mut out: Option<String> = None;
    let mut json_out = false;
    let mut verify = true;
    let mut verify_explicit = false;
    let mut name_opt: Option<String> = None;
    let mut set_pairs: Vec<(String, String)> = Vec::new();
    let mut goal_parts: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        let a = &args[i];
        if a == "-h" || a == "--help" {
            print_help();
            return 0;
        } else if a == "--json" {
            json_out = true;
            i += 1;
        } else if a == "--verify" {
            verify = true;
            verify_explicit = true;
            i += 1;
        } else if a == "--no-verify" {
            verify = false;
            i += 1;
        } else if a == "--out" || a == "-o" {
            if i + 1 >= args.len() {
                eprintln!("error: {} needs a directory", a);
                return 2;
            }
            out = Some(args[i + 1].clone());
            i += 2;
        } else if let Some(v) = a.strip_prefix("--out=") {
            out = Some(v.to_string());
            i += 1;
        } else if a == "--name" {
            if i + 1 >= args.len() {
                eprintln!("error: --name needs a crate name");
                return 2;
            }
            name_opt = Some(args[i + 1].clone());
            i += 2;
        } else if let Some(v) = a.strip_prefix("--name=") {
            name_opt = Some(v.to_string());
            i += 1;
        } else if a == "--set" {
            if i + 1 >= args.len() {
                eprintln!("error: --set needs key=value");
                return 2;
            }
            let spec = &args[i + 1];
            match spec.split_once('=') {
                Some((k, v)) if !k.trim().is_empty() => {
                    set_pairs.push((k.trim().to_string(), v.to_string()));
                }
                _ => {
                    eprintln!("error: --set needs key=value (got '{}')", spec);
                    return 2;
                }
            }
            i += 2;
        } else if let Some(v) = a.strip_prefix("--set=") {
            match v.split_once('=') {
                Some((k, val)) if !k.trim().is_empty() => {
                    set_pairs.push((k.trim().to_string(), val.to_string()));
                }
                _ => {
                    eprintln!("error: --set needs key=value (got '{}')", v);
                    return 2;
                }
            }
            i += 1;
        } else if a.starts_with('-') && a.len() > 1 {
            eprintln!("error: unknown option '{}' (try `qantara new --help`)", a);
            return 2;
        } else {
            goal_parts.push(a.clone());
            i += 1;
        }
    }
    let goal = goal_parts.join(" ");
    let mut plan = match plan_goal_with_params(&goal, &set_pairs) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{}", e);
            return 1;
        }
    };
    if let Some(n) = name_opt {
        match sanitize_crate_name(&n) {
            Some(clean) => plan.crate_name = clean,
            None => {
                eprintln!("error: invalid crate name '{}'", n);
                return 2;
            }
        }
    }
    plan.params.set_app_name_default(&plan.crate_name);
    eprintln!("{}", summary(&plan));
    if json_out {
        println!("{}", plan.to_json());
    } else if !create {
        print!("{}", render_text(&plan));
    }
    if create || out.is_some() {
        let dir = match out {
            Some(o) => PathBuf::from(o),
            None => PathBuf::from(&plan.crate_name),
        };
        let written = match generate_project(&plan, &dir) {
            Ok(files) => files,
            Err(e) => {
                eprintln!("error: {}", e);
                return 1;
            }
        };
        if !json_out {
            println!("created {} files in {}", written.len(), dir.display());
        } else {
            eprintln!("created {} files in {}", written.len(), dir.display());
        }
        if create && verify {
            let cargo_ok = std::process::Command::new("cargo")
                .arg("--version")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            if !cargo_ok {
                if verify_explicit {
                    eprintln!("error: --verify requested but cargo is not available");
                    return 1;
                }
                eprintln!("note: cargo not available; skipped verification");
            } else {
                match verify_project(&plan, &dir) {
                    Ok(msg) => eprintln!("verify: {}", msg),
                    Err(e) => {
                        eprintln!("verify failed:\n{}", e);
                        return 1;
                    }
                }
            }
        }
    }
    0
}
