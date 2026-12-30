//! Assembles the generated Cargo project from a Plan (deterministic output).

use crate::plan::knowledge::find_capability;
use crate::plan::planner::Plan;
use crate::plan::sources;
use crate::plan::sources2;
use crate::plan::webgen;

pub struct GeneratedFile {
    pub path: String,
    pub content: String,
}

fn has(plan: &Plan, id: &str) -> bool {
    plan.chosen.iter().any(|c| c.id == id)
}

fn has_lib(plan: &Plan) -> bool {
    plan.mode == "lib" || has(plan, "unit_tests")
}

fn module_names(plan: &Plan) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in &plan.order {
        if let Some(cap) = find_capability(id) {
            for &m in cap.modules {
                if !out.iter().any(|x| x == m) {
                    out.push(m.to_string());
                }
            }
        }
    }
    out
}

fn decl_block(plan: &Plan) -> String {
    let mut s = String::new();
    let names = module_names(plan);
    if has_lib(plan) {
        for m in &names {
            s.push_str(&format!("use {}::{};\n", plan.crate_name, m));
        }
    } else {
        for m in &names {
            s.push_str(&format!("mod {};\n", m));
        }
    }
    s
}

fn cargo_toml(crate_name: &str) -> String {
    format!(
        "[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        crate_name
    )
}

fn lib_rs(plan: &Plan) -> String {
    let mut s = String::from("#![allow(dead_code)]\n\n");
    for m in module_names(plan) {
        s.push_str(&format!("pub mod {};\n", m));
    }
    s
}

const TODO_MAIN_HEAD: &str = r##"    let args: Vec<String> = std::env::args().skip(1).collect();
"##;

const TODO_MAIN_CLI: &str = r##"    if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") {
        cli::print_help("__CRATE__", &[
            ("add <text>", "add a task"),
            ("list", "list all tasks"),
            ("done <id>", "mark a task as done"),
            ("remove <id>", "delete a task"),
            ("clear", "delete all tasks"),
            ("help", "show this help"),
        ]);
        return;
    }
"##;

const TODO_MAIN_TAIL: &str = r##"    std::process::exit(todo::run(&args));
"##;

const CALC_MAIN_HEAD: &str = r##"    let args: Vec<String> = std::env::args().skip(1).collect();
"##;

const CALC_MAIN_CLI: &str = r##"    if args.iter().any(|a| a == "--help" || a == "-h") {
        cli::print_help("__CRATE__", &[
            ("<expression>", "evaluate an expression, for example 2 + 3 * 4"),
            ("", "run with no arguments for an interactive REPL"),
        ]);
        return;
    }
"##;

const CALC_MAIN_TAIL: &str = r##"    if !args.is_empty() {
        match calculator::eval(&args.join(" ")) {
            Ok(value) => {
                println!("{}", calculator::format_number(value));
                return;
            }
            Err(err) => {
                eprintln!("error: {}", err);
                std::process::exit(1);
            }
        }
    }
    std::process::exit(calculator::run());
"##;

const SERVER_MAIN_HEAD: &str = r##"    let args: Vec<String> = std::env::args().skip(1).collect();
"##;

const SERVER_MAIN_CLI: &str = r##"    if args.iter().any(|a| a == "--help" || a == "-h") {
        cli::print_help("__CRATE__", &[
            ("--addr <host:port>", "listen address (default 127.0.0.1:8080)"),
            ("--file <path>", "data file (default items.tsv)"),
        ]);
        return;
    }
"##;

const SERVER_MAIN_ARGS: &str = r##"    let mut addr = "127.0.0.1:8080".to_string();
    let mut data_file = "items.tsv".to_string();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--addr" && i + 1 < args.len() {
            addr = args[i + 1].clone();
            i += 2;
        } else if args[i] == "--file" && i + 1 < args.len() {
            data_file = args[i + 1].clone();
            i += 2;
        } else if let Some(v) = args[i].strip_prefix("--addr=") {
            addr = v.to_string();
            i += 1;
        } else if let Some(v) = args[i].strip_prefix("--file=") {
            data_file = v.to_string();
            i += 1;
        } else {
            i += 1;
        }
    }
"##;

const SERVER_MAIN_API_AUTH: &str = r##"    let mut store = store::Store::open(&data_file);
    let mut auth = auth::Auth::new();
    println!("REST API listening on http://{} (data: {})", addr, data_file);
    println!("  POST /api/register {{\"user\":\"...\",\"password\":\"...\"}}");
    println!("  POST /api/login    {{\"user\":\"...\",\"password\":\"...\"}} -> token");
    println!("  GET/POST/PUT/DELETE /api/items (header: Authorization: Bearer <token>)");
    match server::serve(&addr, |req| api::handle(req, &mut store, &mut auth)) {
        Ok(()) => {}
        Err(err) => {
            eprintln!("server error: {}", err);
            std::process::exit(1);
        }
    }
"##;

const SERVER_MAIN_API: &str = r##"    let mut store = store::Store::open(&data_file);
    println!("REST API listening on http://{} (data: {})", addr, data_file);
    match server::serve(&addr, |req| api::handle(req, &mut store)) {
        Ok(()) => {}
        Err(err) => {
            eprintln!("server error: {}", err);
            std::process::exit(1);
        }
    }
"##;

const SERVER_MAIN_PLAIN: &str = r##"    match server::serve_store(&addr, &data_file) {
        Ok(()) => {}
        Err(err) => {
            eprintln!("server error: {}", err);
            std::process::exit(1);
        }
    }
"##;

const CRUD_MAIN_HEAD: &str = r##"    let args: Vec<String> = std::env::args().skip(1).collect();
"##;

const CRUD_MAIN_CLI: &str = r##"    if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") {
        cli::print_help("__CRATE__", &[
            ("add <value>", "create an item"),
            ("list", "list items"),
            ("get <id>", "show one item"),
            ("remove <id>", "delete an item"),
            ("count", "number of items"),
        ]);
        return;
    }
"##;

const CRUD_MAIN_GUARD: &str = r##"    if args.is_empty() {
        println!("usage: add <value> | list | get <id> | remove <id> | count");
        return;
    }
"##;

const CRUD_MAIN_TAIL: &str = r##"    let mut repo = repo::Repository::new("items.tsv");
    match args[0].as_str() {
        "add" => {
            let value = args[1..].join(" ");
            if value.trim().is_empty() {
                eprintln!("error: add needs a value");
                std::process::exit(1);
            }
            let id = repo.create(value.trim());
            println!("added #{}: {}", id, value.trim());
        }
        "list" => {
            let items = repo.all();
            if items.is_empty() {
                println!("no items");
            }
            for (id, value) in items {
                println!("#{} {}", id, value);
            }
        }
        "get" => match args.get(1) {
            Some(id) => match repo.get(id) {
                Some(value) => println!("#{} {}", id, value),
                None => {
                    eprintln!("error: no item #{}", id);
                    std::process::exit(1);
                }
            },
            None => {
                eprintln!("error: get needs an id");
                std::process::exit(1);
            }
        },
        "remove" | "delete" | "rm" => match args.get(1) {
            Some(id) => {
                if repo.delete(id) {
                    println!("removed #{}", id);
                } else {
                    eprintln!("error: no item #{}", id);
                    std::process::exit(1);
                }
            }
            None => {
                eprintln!("error: remove needs an id");
                std::process::exit(1);
            }
        },
        "count" => println!("{}", repo.count()),
        other => {
            eprintln!("unknown command '{}'", other);
            std::process::exit(2);
        }
    }
"##;

const CLI_MAIN_TAIL: &str = r##"    let args = cli::args();
    if cli::has_flag(&args, "--version") || cli::has_flag(&args, "-V") {
        println!("__CRATE__ 0.1.0");
        return;
    }
    if args.is_empty() || cli::has_flag(&args, "--help") || cli::has_flag(&args, "-h") {
        cli::print_help("__CRATE__", &[
            ("hello", "print a greeting"),
            ("echo <text>", "print the given text"),
        ]);
        return;
    }
    match args[0].as_str() {
        "hello" => println!("hello from __CRATE__"),
        "echo" => println!("{}", args[1..].join(" ")),
        other => {
            eprintln!("unknown command '{}'", other);
            std::process::exit(2);
        }
    }
"##;

fn main_rs(plan: &Plan) -> String {
    let mut s = String::from("#![allow(dead_code)]\n\n");
    s.push_str(&decl_block(plan));
    s.push_str("\nfn main() {\n");
    let mut body = String::new();
    if has(plan, "web_ui") {
        body.push_str(&webgen::web_main(plan));
    } else {
    if has(plan, "theme") {
        body.push_str(&format!("    println!(\"{{}}\", theme::banner(\"{}\"));\n", plan.crate_name));
    }
    if has(plan, "todo_cli") {
        body.push_str(TODO_MAIN_HEAD);
        if has(plan, "cli_app") {
            body.push_str(TODO_MAIN_CLI);
        }
        body.push_str(TODO_MAIN_TAIL);
    } else if has(plan, "calculator") {
        body.push_str(CALC_MAIN_HEAD);
        if has(plan, "cli_app") {
            body.push_str(CALC_MAIN_CLI);
        }
        body.push_str(CALC_MAIN_TAIL);
    } else if has(plan, "rest_api") || has(plan, "http_server") {
        body.push_str(SERVER_MAIN_HEAD);
        if has(plan, "cli_app") {
            body.push_str(SERVER_MAIN_CLI);
        }
        body.push_str(SERVER_MAIN_ARGS);
        if has(plan, "rest_api") {
            if has(plan, "auth") {
                body.push_str(SERVER_MAIN_API_AUTH);
            } else {
                body.push_str(SERVER_MAIN_API);
            }
        } else {
            if has(plan, "auth") {
                body.push_str("    let _ = auth::Auth::new();\n");
            }
            body.push_str(SERVER_MAIN_PLAIN);
        }
    } else if has(plan, "crud") {
        body.push_str(CRUD_MAIN_HEAD);
        if has(plan, "cli_app") {
            body.push_str(CRUD_MAIN_CLI);
        } else {
            body.push_str(CRUD_MAIN_GUARD);
        }
        body.push_str(CRUD_MAIN_TAIL);
    } else if has(plan, "cli_app") {
        body.push_str(CLI_MAIN_TAIL);
    } else {
        body.push_str("    println!(\"generated by qantara\");\n");
    }
    }
    s.push_str(&body.replace("__CRATE__", &plan.crate_name));
    s.push_str("}\n");
    s
}

const TEST_CLI: &str = r##"use __CRATE__::cli;

#[test]
fn cli_flags_and_values() {
    let args = vec!["--verbose".to_string(), "--name".to_string(), "pally".to_string()];
    assert!(cli::has_flag(&args, "--verbose"));
    assert!(!cli::has_flag(&args, "--quiet"));
    assert_eq!(cli::flag_value(&args, "--name"), Some("pally".to_string()));
    assert_eq!(cli::flag_value(&args, "--other"), None);
}

"##;

const TEST_STORE: &str = r##"use __CRATE__::store::Store;

#[test]
fn store_roundtrip() {
    let path = temp_path("store");
    let mut store = Store::open(&path);
    let id = store.insert("first");
    assert_eq!(store.get(&id), Some("first".to_string()));
    assert!(store.update(&id, "updated"));
    assert_eq!(store.get(&id), Some("updated".to_string()));
    assert_eq!(store.list().len(), 1);
    let reloaded = Store::open(&path);
    assert_eq!(reloaded.get(&id), Some("updated".to_string()));
    assert!(store.remove(&id));
    assert_eq!(store.len(), 0);
    let _ = std::fs::remove_file(&path);
}

"##;

const TEST_AUTH: &str = r##"use __CRATE__::auth::Auth;

#[test]
fn auth_register_login_logout() {
    let mut auth = Auth::new();
    assert!(auth.register("maya", "secret"));
    assert!(!auth.register("maya", "other"));
    assert!(auth.login("maya", "wrong").is_none());
    let token = auth.login("maya", "secret").unwrap();
    assert_eq!(auth.check(&token), Some("maya".to_string()));
    assert!(auth.logout(&token));
    assert!(auth.check(&token).is_none());
    assert_eq!(auth.user_count(), 1);
}

"##;

const TEST_REPO: &str = r##"use __CRATE__::repo::Repository;

#[test]
fn repository_crud() {
    let path = temp_path("repo");
    let mut repo = Repository::new(&path);
    let id = repo.create("alpha");
    assert_eq!(repo.count(), 1);
    assert_eq!(repo.get(&id), Some("alpha".to_string()));
    assert!(repo.update(&id, "beta"));
    assert_eq!(repo.get(&id), Some("beta".to_string()));
    assert_eq!(repo.all().len(), 1);
    assert!(repo.delete(&id));
    assert!(repo.get(&id).is_none());
    let _ = std::fs::remove_file(&path);
}

"##;

const TEST_TODO: &str = r##"use __CRATE__::store::Store;
use __CRATE__::todo;

#[test]
fn todo_add_done_remove() {
    let path = temp_path("todo");
    let mut store = Store::open(&path);
    let id = todo::add_task(&mut store, "buy milk");
    assert_eq!(todo::list_tasks(&store).len(), 1);
    assert!(todo::done_task(&mut store, &id));
    let items = todo::list_tasks(&store);
    assert!(items[0].1.starts_with("[x] "));
    assert!(todo::remove_task(&mut store, &id));
    assert!(todo::list_tasks(&store).is_empty());
    let _ = std::fs::remove_file(&path);
}

"##;

const TEST_CALC: &str = r##"use __CRATE__::calculator;

#[test]
fn calculator_evaluates_expressions() {
    assert_eq!(calculator::eval("2 + 3 * 4").unwrap(), 14.0);
    assert_eq!(calculator::eval("(2 + 3) * 4").unwrap(), 20.0);
    assert_eq!(calculator::eval("-3 + 1").unwrap(), -2.0);
    assert_eq!(calculator::eval("2 ^ 3 ^ 2").unwrap(), 512.0);
    assert_eq!(calculator::eval("7 % 4").unwrap(), 3.0);
    assert!(calculator::eval("1 / 0").is_err());
    assert!(calculator::eval("2 +").is_err());
    assert_eq!(calculator::format_number(2.5), "2.5");
    assert_eq!(calculator::format_number(2.0), "2");
}

"##;

const TEST_SERVER: &str = r##"use __CRATE__::server;
use __CRATE__::store::Store;

#[test]
fn http_handle_health_and_items() {
    let path = temp_path("http");
    let mut store = Store::open(&path);
    let health = server::Request { method: "GET".to_string(), path: "/health".to_string(), body: String::new(), headers: Vec::new() };
    assert_eq!(server::handle(&health, &mut store).status, 200);
    let create = server::Request { method: "POST".to_string(), path: "/items".to_string(), body: "buy bread".to_string(), headers: Vec::new() };
    assert_eq!(server::handle(&create, &mut store).status, 201);
    let list = server::Request { method: "GET".to_string(), path: "/items".to_string(), body: String::new(), headers: Vec::new() };
    let response = server::handle(&list, &mut store);
    assert_eq!(response.status, 200);
    assert!(response.body.contains("buy bread"));
    let missing = server::Request { method: "GET".to_string(), path: "/nope".to_string(), body: String::new(), headers: Vec::new() };
    assert_eq!(server::handle(&missing, &mut store).status, 404);
    let _ = std::fs::remove_file(&path);
}

"##;

const TEST_JSON: &str = r##"use __CRATE__::json;

#[test]
fn json_roundtrip() {
    let value = json::parse("{\"a\":1,\"b\":[true,null,\"x\"]}").unwrap();
    assert_eq!(value.get("a").and_then(|v| v.as_f64()), Some(1.0));
    let text = value.stringify();
    let again = json::parse(&text).unwrap();
    assert_eq!(again.get("a").and_then(|v| v.as_f64()), Some(1.0));
    assert!(json::parse("{bad").is_err());
}

"##;

const TEST_API: &str = r##"use __CRATE__::api;
use __CRATE__::server;
use __CRATE__::store::Store;

#[test]
fn api_health_and_items() {
    let path = temp_path("api");
    let mut store = Store::open(&path);
    let health = server::Request { method: "GET".to_string(), path: "/api/health".to_string(), body: String::new(), headers: Vec::new() };
    assert_eq!(api::handle(&health, &mut store).status, 200);
    let create = server::Request { method: "POST".to_string(), path: "/api/items".to_string(), body: "{\"value\":\"first item\"}".to_string(), headers: Vec::new() };
    assert_eq!(api::handle(&create, &mut store).status, 201);
    let list = server::Request { method: "GET".to_string(), path: "/api/items".to_string(), body: String::new(), headers: Vec::new() };
    let response = api::handle(&list, &mut store);
    assert_eq!(response.status, 200);
    assert!(response.body.contains("first item"));
    let _ = std::fs::remove_file(&path);
}

"##;

const TEST_API_AUTH: &str = r##"use __CRATE__::api;
use __CRATE__::auth::Auth;
use __CRATE__::json;
use __CRATE__::server;
use __CRATE__::store::Store;

#[test]
fn api_requires_auth() {
    let path = temp_path("api");
    let mut store = Store::open(&path);
    let mut auth = Auth::new();
    let register = server::Request { method: "POST".to_string(), path: "/api/register".to_string(), body: "{\"user\":\"maya\",\"password\":\"secret\"}".to_string(), headers: Vec::new() };
    assert_eq!(api::handle(&register, &mut store, &mut auth).status, 201);
    let login = server::Request { method: "POST".to_string(), path: "/api/login".to_string(), body: "{\"user\":\"maya\",\"password\":\"secret\"}".to_string(), headers: Vec::new() };
    let login_response = api::handle(&login, &mut store, &mut auth);
    assert_eq!(login_response.status, 200);
    let token = json::parse(&login_response.body)
        .unwrap()
        .get("token")
        .and_then(|v| v.as_str())
        .unwrap()
        .to_string();
    let anonymous = server::Request { method: "GET".to_string(), path: "/api/items".to_string(), body: String::new(), headers: Vec::new() };
    assert_eq!(api::handle(&anonymous, &mut store, &mut auth).status, 401);
    let create = server::Request { method: "POST".to_string(), path: "/api/items".to_string(), body: "{\"value\":\"first item\"}".to_string(), headers: vec![("authorization".to_string(), format!("Bearer {}", token))] };
    assert_eq!(api::handle(&create, &mut store, &mut auth).status, 201);
    let list = server::Request { method: "GET".to_string(), path: "/api/items".to_string(), body: String::new(), headers: vec![("authorization".to_string(), format!("Bearer {}", token))] };
    let response = api::handle(&list, &mut store, &mut auth);
    assert_eq!(response.status, 200);
    assert!(response.body.contains("first item"));
    let _ = std::fs::remove_file(&path);
}

"##;

fn tests_rs(plan: &Plan) -> String {
    let c = &plan.crate_name;
    let mut s = String::new();
    if has(plan, "file_store") || has(plan, "todo_cli") || has(plan, "crud") || has(plan, "http_server") || has(plan, "rest_api") {
        s.push_str("fn temp_path(name: &str) -> String {\n");
        s.push_str("    let mut path = std::env::temp_dir();\n");
        s.push_str("    path.push(format!(\"");
        s.push_str(c);
        s.push_str("_{}_{}.data\", name, std::process::id()));\n");
        s.push_str("    let _ = std::fs::remove_file(&path);\n");
        s.push_str("    path.to_string_lossy().to_string()\n");
        s.push_str("}\n\n");
    }
    let blocks: [(&str, bool); 9] = [
        ("cli_app", false),
        ("file_store", false),
        ("auth", false),
        ("crud", false),
        ("todo_cli", false),
        ("calculator", false),
        ("http_server", false),
        ("rest_api", true),
        ("rest_api_auth", true),
    ];
    for (id, is_rest) in blocks {
        if is_rest {
            if !has(plan, "rest_api") {
                continue;
            }
            if id == "rest_api" && has(plan, "auth") {
                continue;
            }
            if id == "rest_api_auth" && !has(plan, "auth") {
                continue;
            }
        } else if !has(plan, id) {
            continue;
        }
        let template = match id {
            "cli_app" => TEST_CLI,
            "file_store" => TEST_STORE,
            "auth" => TEST_AUTH,
            "crud" => TEST_REPO,
            "todo_cli" => TEST_TODO,
            "calculator" => TEST_CALC,
            "http_server" => TEST_SERVER,
            "rest_api" | "rest_api_auth" => TEST_API,
            _ => "",
        };
        if id == "rest_api_auth" {
            s.push_str(&TEST_API_AUTH.replace("__CRATE__", c));
            s.push_str(&TEST_JSON.replace("__CRATE__", c));
        } else if id == "rest_api" {
            s.push_str(&TEST_API.replace("__CRATE__", c));
            s.push_str(&TEST_JSON.replace("__CRATE__", c));
        } else {
            s.push_str(&template.replace("__CRATE__", c));
        }
    }
    if has(plan, "theme") {
        s.push_str(&webgen::theme_test(plan));
    }
    if has(plan, "web_ui") {
        s.push_str(&webgen::web_test(plan));
    }
    let mut seen: Vec<String> = Vec::new();
    let mut out = String::new();
    for line in s.lines() {
        if line.starts_with("use ") {
            if seen.iter().any(|u| u == line) {
                continue;
            }
            seen.push(line.to_string());
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn readme_md(plan: &Plan) -> String {
    let mut s = String::new();
    s.push_str(&format!("# {}\n\n", plan.crate_name));
    s.push_str(&format!(
        "Generated by `qantara new` from the goal: `{}`.\n\n",
        plan.goal
    ));
    s.push_str("## Capabilities\n\n");
    for id in &plan.order {
        if let Some(cap) = find_capability(id) {
            s.push_str(&format!("- `{}` - {}\n", cap.id, cap.summary));
        }
    }
    if !plan.params.explicit.is_empty() {
        s.push_str("\n## Parameters\n\n");
        for (key, value) in plan.params.resolved_pairs() {
            if plan.params.is_explicit(&key) {
                s.push_str(&format!("- `{}` = `{}`\n", key, value));
            }
        }
    }
    s.push_str("\n## Build and run\n\n    cargo build\n");
    if plan.mode == "binary" {
        s.push_str("    cargo run\n");
    }
    if has(plan, "unit_tests") {
        s.push_str("    cargo test\n");
    }
    s
}

pub fn generate_files(plan: &Plan) -> Vec<GeneratedFile> {
    let mut files: Vec<GeneratedFile> = Vec::new();
    files.push(GeneratedFile {
        path: "Cargo.toml".to_string(),
        content: cargo_toml(&plan.crate_name),
    });
    if has_lib(plan) {
        files.push(GeneratedFile {
            path: "src/lib.rs".to_string(),
            content: lib_rs(plan),
        });
    }
    if plan.mode == "binary" {
        files.push(GeneratedFile {
            path: "src/main.rs".to_string(),
            content: main_rs(plan),
        });
    }
    for id in &plan.order {
        match id.as_str() {
            "cli_app" => files.push(GeneratedFile {
                path: "src/cli.rs".to_string(),
                content: sources::CLI_RS.to_string(),
            }),
            "file_store" => files.push(GeneratedFile {
                path: "src/store.rs".to_string(),
                content: sources::STORE_RS.to_string(),
            }),
            "http_server" => files.push(GeneratedFile {
                path: "src/server.rs".to_string(),
                content: sources2::SERVER_RS.to_string(),
            }),
            "auth" => files.push(GeneratedFile {
                path: "src/auth.rs".to_string(),
                content: sources::AUTH_RS.to_string(),
            }),
            "rest_api" => {
                files.push(GeneratedFile {
                    path: "src/json.rs".to_string(),
                    content: sources2::JSON_RS.to_string(),
                });
                let api = if has(plan, "auth") {
                    sources2::API_AUTH_RS
                } else {
                    sources2::API_RS
                };
                files.push(GeneratedFile {
                    path: "src/api.rs".to_string(),
                    content: api.to_string(),
                });
            }
            "crud" => files.push(GeneratedFile {
                path: "src/repo.rs".to_string(),
                content: sources::REPO_RS.to_string(),
            }),
            "todo_cli" => files.push(GeneratedFile {
                path: "src/todo.rs".to_string(),
                content: sources::TODO_RS.to_string(),
            }),
            "calculator" => files.push(GeneratedFile {
                path: "src/calculator.rs".to_string(),
                content: sources::CALCULATOR_RS.to_string(),
            }),
            "unit_tests" => files.push(GeneratedFile {
                path: "tests/generated.rs".to_string(),
                content: tests_rs(plan),
            }),
            "readme" => files.push(GeneratedFile {
                path: "README.md".to_string(),
                content: readme_md(plan),
            }),
            "theme" => files.push(GeneratedFile {
                path: "src/theme.rs".to_string(),
                content: webgen::theme_rs(&plan.params),
            }),
            "web_ui" => files.push(GeneratedFile {
                path: "src/web.rs".to_string(),
                content: webgen::web_rs(plan),
            }),
            _ => {}
        }
    }
    files.push(GeneratedFile {
        path: "plan.json".to_string(),
        content: plan.to_json(),
    });
    files
}
