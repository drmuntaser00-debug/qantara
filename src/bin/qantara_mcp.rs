use std::env;
use std::process;

const DEFAULT_HTTP_ADDR: &str = "127.0.0.1:8765";

fn print_help() {
    println!("qantara-mcp {}", env!("CARGO_PKG_VERSION"));
    println!("MCP (Model Context Protocol) server for Qantara.");
    println!();
    println!("USAGE:");
    println!("    qantara-mcp [--stdio]");
    println!("    qantara-mcp --http [addr:port]");
    println!();
    println!("OPTIONS:");
    println!("    --stdio         speak JSON-RPC on stdin/stdout (the default)");
    println!("    --http [addr]   serve MCP over HTTP/1.1 (default {}):", DEFAULT_HTTP_ADDR);
    println!("                    POST /mcp (JSON-RPC, JSON response), GET /mcp -> 405,");
    println!("                    OPTIONS preflight, GET /health -> ok");
    println!("    -h, --help      show this help");
    println!("    -V, --version   show the version");
    println!();
    println!("ENVIRONMENT (HTTP mode):");
    println!("    QANTARA_MCP_TOKEN        require Authorization: Bearer <token> (or ?token=<token>)");
    println!("    QANTARA_MCP_ALLOW_ORIGIN allow one extra Origin value, or * for any origin");
    println!();
    println!("TOOLS: convert, check, verify, version");
    println!("Only JSON-RPC messages go to stdout; logs go to stderr only.");
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut http_addr: Option<String> = None;
    let mut i = 1usize;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "-h" || a == "--help" {
            print_help();
            return;
        } else if a == "-V" || a == "--version" {
            println!("qantara-mcp {}", env!("CARGO_PKG_VERSION"));
            return;
        } else if a == "--stdio" {
            i += 1;
        } else if a == "--http" {
            if i + 1 < args.len() && !args[i + 1].starts_with('-') {
                http_addr = Some(args[i + 1].clone());
                i += 2;
            } else {
                http_addr = Some(DEFAULT_HTTP_ADDR.to_string());
                i += 1;
            }
        } else if let Some(v) = a.strip_prefix("--http=") {
            http_addr = Some(if v.is_empty() {
                DEFAULT_HTTP_ADDR.to_string()
            } else {
                v.to_string()
            });
            i += 1;
        } else {
            eprintln!("error: unknown argument '{}'", a);
            eprintln!("usage: qantara-mcp [--stdio] | --http [addr:port] | --help | --version");
            process::exit(2);
        }
    }
    if let Some(addr) = http_addr {
        process::exit(qantara::http::run_http(&addr));
    }
    let code = qantara::mcp::run_stdio();
    process::exit(code);
}
