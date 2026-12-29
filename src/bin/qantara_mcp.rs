use std::env;
use std::process;

fn print_help() {
    println!("qantara-mcp {}", env!("CARGO_PKG_VERSION"));
    println!("MCP (Model Context Protocol) server for Qantara over stdio (newline-delimited JSON-RPC 2.0).");
    println!();
    println!("USAGE:");
    println!("    qantara-mcp [--stdio]");
    println!();
    println!("OPTIONS:");
    println!("    --stdio         speak JSON-RPC on stdin/stdout (the default)");
    println!("    -h, --help      show this help");
    println!("    -V, --version   show the version");
    println!();
    println!("TOOLS: convert, check, verify, version");
    println!("Only JSON-RPC messages go to stdout; logs go to stderr only.");
}

fn main() {
    let args: Vec<String> = env::args().collect();
    for a in &args[1..] {
        match a.as_str() {
            "-h" | "--help" => {
                print_help();
                return;
            }
            "-V" | "--version" => {
                println!("qantara-mcp {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--stdio" => {}
            other => {
                eprintln!("error: unknown argument '{}'", other);
                eprintln!("usage: qantara-mcp [--stdio] | --help | --version");
                process::exit(2);
            }
        }
    }
    let code = qantara::mcp::run_stdio();
    process::exit(code);
}
