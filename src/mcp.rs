//! Minimal MCP (Model Context Protocol) server over stdio for Qantara.
//!
//! Speaks newline-delimited JSON-RPC 2.0 on stdin/stdout (one JSON message per
//! line, flushed after every reply). No external crates. Nothing is ever written
//! to stdout except JSON-RPC messages; diagnostics go to stderr only.

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::repair;
use crate::{check, convert_file};
pub use crate::json::{parse_json, to_json_string, Json};

pub const SERVER_NAME: &str = "qantara-mcp";
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
const DEFAULT_PROTOCOL_VERSION: &str = "2024-11-05";
const PROTOCOL_INSTRUCTIONS: &str = "Qantara translates a declared subset of Python (or JavaScript / TypeScript / Go) to standalone Rust (std only). Use `convert` to translate source to Rust, `check` to validate syntax, `verify` to compile the generated Rust with rustc and compare its output with python3 (Python), node (JavaScript / stripped TypeScript) or go run (Go), or with expected_stdout, and `version` for the qantara version. Input can be a file path (`path`) or source text (`source`); the language is chosen by `lang` (py|js|ts|go) or auto-detected from a .js/.mjs/.ts/.mts/.go path or filename. When conversion fails, `repair_request` returns the JSON repair payload (source, structured errors, supported subset); rewrite the source to stay inside the subset and pass it to `try_fix`, which returns {ok, rust} or {ok, errors}.";

// ---------------------------------------------------------------------------
// JSON-RPC 2.0 / MCP
// ---------------------------------------------------------------------------

/// Run the MCP server on stdin/stdout until stdin closes. Returns a process exit code.
pub fn run_stdio() -> i32 {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let reader = stdin.lock();
    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(reply) = handle_message(trimmed) {
            if writeln!(out, "{}", reply).is_err() {
                break;
            }
            if out.flush().is_err() {
                break;
            }
        }
    }
    0
}

fn error_response(id: Json, code: i64, message: &str) -> String {
    let obj = Json::Obj(vec![
        ("jsonrpc".to_string(), Json::Str("2.0".to_string())),
        ("id".to_string(), id),
        (
            "error".to_string(),
            Json::Obj(vec![
                ("code".to_string(), Json::Num(code as f64)),
                ("message".to_string(), Json::Str(message.to_string())),
            ]),
        ),
    ]);
    to_json_string(&obj)
}

fn result_response(id: Json, result: Json) -> String {
    let obj = Json::Obj(vec![
        ("jsonrpc".to_string(), Json::Str("2.0".to_string())),
        ("id".to_string(), id),
        ("result".to_string(), result),
    ]);
    to_json_string(&obj)
}

/// Handle one JSON-RPC message line. Returns the reply line, or None for notifications.
pub fn handle_message(text: &str) -> Option<String> {
    let msg = match parse_json(text) {
        Ok(v) => v,
        Err(e) => return Some(error_response(Json::Null, -32700, &format!("parse error: {}", e))),
    };
    let id = msg.get("id").cloned();
    let method = match msg.get("method").and_then(|m| m.as_str()) {
        Some(m) => m.to_string(),
        None => {
            return match id {
                Some(id) => Some(error_response(id, -32600, "invalid request: missing method")),
                None => None,
            };
        }
    };
    if method.starts_with("notifications/") {
        return None;
    }
    let params = msg.get("params").cloned().unwrap_or(Json::Null);
    match method.as_str() {
        "initialize" => {
            let id = id?;
            let proto = params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(DEFAULT_PROTOCOL_VERSION)
                .to_string();
            let result = Json::Obj(vec![
                ("protocolVersion".to_string(), Json::Str(proto)),
                (
                    "capabilities".to_string(),
                    Json::Obj(vec![(
                        "tools".to_string(),
                        Json::Obj(vec![("listChanged".to_string(), Json::Bool(false))]),
                    )]),
                ),
                (
                    "serverInfo".to_string(),
                    Json::Obj(vec![
                        ("name".to_string(), Json::Str(SERVER_NAME.to_string())),
                        ("version".to_string(), Json::Str(SERVER_VERSION.to_string())),
                    ]),
                ),
                (
                    "instructions".to_string(),
                    Json::Str(PROTOCOL_INSTRUCTIONS.to_string()),
                ),
            ]);
            Some(result_response(id, result))
        }
        "ping" => {
            let id = id?;
            Some(result_response(id, Json::Obj(vec![])))
        }
        "tools/list" => {
            let id = id?;
            let result = Json::Obj(vec![("tools".to_string(), Json::Arr(tool_definitions()))]);
            Some(result_response(id, result))
        }
        "tools/call" => {
            let id = id?;
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or(Json::Obj(vec![]));
            let (text, is_error) = call_tool(name, &args);
            let result = Json::Obj(vec![
                (
                    "content".to_string(),
                    Json::Arr(vec![Json::Obj(vec![
                        ("type".to_string(), Json::Str("text".to_string())),
                        ("text".to_string(), Json::Str(text)),
                    ])]),
                ),
                ("isError".to_string(), Json::Bool(is_error)),
            ]);
            Some(result_response(id, result))
        }
        _ => match id {
            Some(id) => Some(error_response(id, -32601, &format!("method not found: {}", method))),
            None => None,
        },
    }
}

fn prop(name: &str, ty: &str, desc: &str) -> (String, Json) {
    (
        name.to_string(),
        Json::Obj(vec![
            ("type".to_string(), Json::Str(ty.to_string())),
            ("description".to_string(), Json::Str(desc.to_string())),
        ]),
    )
}

fn source_schema(extra: Vec<(String, Json)>) -> Json {
    let mut props = vec![
        prop(
            "path",
            "string",
            "Path to a Python file. Local imports next to the file are merged into one Rust file, like the CLI.",
        ),
        prop(
            "source",
            "string",
            "Python source code as text (used when path is not given).",
        ),
        prop(
            "filename",
            "string",
            "Optional filename for source text (default main.py); used to resolve relative imports and detect the language (.js/.mjs selects the JavaScript frontend, .ts/.mts selects TypeScript, .go selects Go).",
        ),
        prop(
            "lang",
            "string",
            "Source language: py (Python, default), js (JavaScript subset), ts (TypeScript subset) or go (Go subset). Auto-detected from a .js/.mjs/.ts/.mts/.go path or filename when omitted.",
        ),
    ];
    props.extend(extra);
    Json::Obj(vec![
        ("type".to_string(), Json::Str("object".to_string())),
        ("properties".to_string(), Json::Obj(props)),
    ])
}

fn tool_definitions() -> Vec<Json> {
    vec![
        Json::Obj(vec![
            ("name".to_string(), Json::Str("convert".to_string())),
            (
                "description".to_string(),
                Json::Str(
                    "Translate Python, JavaScript, TypeScript or Go source (the supported subset) to standalone Rust (std only). Returns the generated Rust code as text. The language follows the lang argument or a .js/.mjs/.ts/.mts/.go path/filename.".to_string(),
                ),
            ),
            ("inputSchema".to_string(), source_schema(vec![])),
        ]),
        Json::Obj(vec![
            ("name".to_string(), Json::Str("check".to_string())),
            (
                "description".to_string(),
                Json::Str(
                    "Validate Python, JavaScript, TypeScript or Go syntax (lexer + parser) without generating Rust. Returns ok or an error with the line and column.".to_string(),
                ),
            ),
            ("inputSchema".to_string(), source_schema(vec![])),
        ]),
        Json::Obj(vec![
            ("name".to_string(), Json::Str("verify".to_string())),
            (
                "description".to_string(),
                Json::Str(
                    "Convert to Rust, compile the generated Rust with rustc, run it, and compare its stdout with python3 (Python), node (JavaScript, or TypeScript after stripping types to a temporary JS file) or go run (Go), and with expected_stdout when given. Returns a compact JSON summary (compiled, output_match, diffs).".to_string(),
                ),
            ),
            (
                "inputSchema".to_string(),
                source_schema(vec![prop(
                    "expected_stdout",
                    "string",
                    "Expected program output to compare the Rust program's stdout against.",
                )]),
            ),
        ]),
        Json::Obj(vec![
            ("name".to_string(), Json::Str("repair_request".to_string())),
            (
                "description".to_string(),
                Json::Str(
                    "Build a JSON repair request for an AI model: {file, language, source, errors:[{code,line,column,message,help}], supported:[...]}. Accepts path or source, filename and lang (py|js|ts|go). Rewrite the source, then pass it to try_fix.".to_string(),
                ),
            ),
            ("inputSchema".to_string(), source_schema(vec![])),
        ]),
        Json::Obj(vec![
            ("name".to_string(), Json::Str("try_fix".to_string())),
            (
                "description".to_string(),
                Json::Str(
                    "Convert a revised source (from an AI or a repair hook) and return JSON {ok:true, rust:\"...\"} on success, or {ok:false, errors:[{code,line,column,message,help}]} on failure.".to_string(),
                ),
            ),
            ("inputSchema".to_string(), source_schema(vec![])),
        ]),
        Json::Obj(vec![
            ("name".to_string(), Json::Str("version".to_string())),
            (
                "description".to_string(),
                Json::Str("Return the qantara version.".to_string()),
            ),
            (
                "inputSchema".to_string(),
                Json::Obj(vec![
                    ("type".to_string(), Json::Str("object".to_string())),
                    ("properties".to_string(), Json::Obj(vec![])),
                ]),
            ),
        ]),
    ]
}

// ---------------------------------------------------------------------------
// Tools
// ---------------------------------------------------------------------------

fn call_tool(name: &str, args: &Json) -> (String, bool) {
    match name {
        "convert" => {
            let (src, path_opt, filename) = match resolve_source(args) {
                Ok(v) => v,
                Err(e) => return (e, true),
            };
            let lang = lang_of(args, &path_opt, &filename);
            if lang == "js" {
                return match crate::js::convert(&src) {
                    Ok(code) => (code, false),
                    Err(e) => (format!("error: {}", e), true),
                };
            }
            if lang == "ts" {
                return match crate::js::convert_ts(&src) {
                    Ok(code) => (code, false),
                    Err(e) => (format!("error: {}", e), true),
                };
            }
            if lang == "go" {
                return match crate::go::convert(&src) {
                    Ok(code) => (code, false),
                    Err(e) => (format!("error: {}", e), true),
                };
            }
            let result = match &path_opt {
                Some(p) => convert_file(&src, Path::new(p)),
                None => convert_file(&src, Path::new(&filename)),
            };
            match result {
                Ok(code) => (code, false),
                Err(e) => (format!("error: {}", e), true),
            }
        }
        "check" => {
            let (src, path_opt, filename) = match resolve_source(args) {
                Ok(v) => v,
                Err(e) => return (e, true),
            };
            let lang = lang_of(args, &path_opt, &filename);
            if lang == "js" {
                return match crate::js::check(&src) {
                    Ok(()) => ("ok".to_string(), false),
                    Err(e) => (format!("error: {}", e), true),
                };
            }
            if lang == "ts" {
                return match crate::js::check_ts(&src) {
                    Ok(()) => ("ok".to_string(), false),
                    Err(e) => (format!("error: {}", e), true),
                };
            }
            if lang == "go" {
                return match crate::go::check(&src) {
                    Ok(()) => ("ok".to_string(), false),
                    Err(e) => (format!("error: {}", e), true),
                };
            }
            match check(&src) {
                Ok(()) => ("ok".to_string(), false),
                Err(e) => (format!("error: {}", e), true),
            }
        }
        "verify" => verify_tool(args),
        "repair_request" => {
            let (src, path_opt, filename) = match resolve_source(args) {
                Ok(v) => v,
                Err(e) => return (e, true),
            };
            let lang = lang_of(args, &path_opt, &filename);
            let file_label = path_opt.clone().unwrap_or_else(|| filename.clone());
            let errors = match repair::convert_source(&src, &lang, path_opt.as_deref(), &filename) {
                Ok(_) => Vec::new(),
                Err(es) => es,
            };
            let payload = repair::build_payload(&src, &file_label, &lang, &errors);
            (payload, false)
        }
        "try_fix" => {
            let (src, path_opt, filename) = match resolve_source(args) {
                Ok(v) => v,
                Err(e) => return (e, true),
            };
            let lang = lang_of(args, &path_opt, &filename);
            let file_label = path_opt.clone().unwrap_or_else(|| filename.clone());
            match repair::convert_source(&src, &lang, path_opt.as_deref(), &filename) {
                Ok(rust) => {
                    let obj = Json::Obj(vec![
                        ("ok".to_string(), Json::Bool(true)),
                        ("rust".to_string(), Json::Str(rust)),
                    ]);
                    (to_json_string(&obj), false)
                }
                Err(errors) => {
                    let errs = Json::Arr(
                        errors
                            .iter()
                            .map(|e| repair::diagnostic_json(e, &src, &file_label))
                            .collect(),
                    );
                    let obj = Json::Obj(vec![
                        ("ok".to_string(), Json::Bool(false)),
                        ("errors".to_string(), errs),
                    ]);
                    (to_json_string(&obj), false)
                }
            }
        }
        "version" => (format!("qantara {}", SERVER_VERSION), false),
        other => (format!("unknown tool: {}", other), true),
    }
}

/// Pick the frontend: explicit `lang` argument, else the path/filename extension.
fn lang_of(args: &Json, path_opt: &Option<String>, filename: &str) -> String {
    if let Some(l) = args.get("lang").and_then(|v| v.as_str()) {
        let l = l.trim().to_ascii_lowercase();
        if l == "js" || l == "javascript" {
            return "js".to_string();
        }
        if l == "ts" || l == "typescript" {
            return "ts".to_string();
        }
        if l == "go" || l == "golang" {
            return "go".to_string();
        }
        if l == "py" || l == "python" {
            return "py".to_string();
        }
    }
    let p = match path_opt {
        Some(p) => p.clone(),
        None => filename.to_string(),
    };
    if crate::go::is_go_path(Path::new(&p)) {
        "go".to_string()
    } else if crate::js::is_ts_path(Path::new(&p)) {
        "ts".to_string()
    } else if crate::js::is_js_path(Path::new(&p)) {
        "js".to_string()
    } else {
        "py".to_string()
    }
}

fn resolve_source(args: &Json) -> Result<(String, Option<String>, String), String> {
    if let Some(p) = args.get("path").and_then(|v| v.as_str()) {
        if !p.is_empty() {
            let src = std::fs::read_to_string(p)
                .map_err(|e| format!("error: cannot read {}: {}", p, e))?;
            return Ok((src, Some(p.to_string()), p.to_string()));
        }
    }
    if let Some(s) = args.get("source").and_then(|v| v.as_str()) {
        let fname = args
            .get("filename")
            .and_then(|v| v.as_str())
            .filter(|v| !v.is_empty())
            .unwrap_or("main.py")
            .to_string();
        return Ok((s.to_string(), None, fname));
    }
    Err("error: provide either \"path\" or \"source\"".to_string())
}

fn verify_js_tool(
    src: &str,
    path_opt: &Option<String>,
    filename: &str,
    args: &Json,
    is_ts: bool,
) -> (String, bool) {
    let expected = args
        .get("expected_stdout")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let converted = if is_ts {
        crate::js::convert_ts_opts(src, filename)
    } else {
        crate::js::convert_opts(src, filename)
    };
    let rust_code = match converted {
        Ok(c) => c,
        Err(es) => return (format!("conversion failed: {}", es.join("\n")), true),
    };
    let node_ok = Command::new("node")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let rustc_ok = Command::new("rustc")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !rustc_ok {
        let summary = Json::Obj(vec![
            ("compiled".to_string(), Json::Bool(false)),
            (
                "error".to_string(),
                Json::Str(
                    "rustc not found in PATH; cannot compile the generated Rust (install Rust: https://rustup.rs)"
                        .to_string(),
                ),
            ),
            ("node".to_string(), Json::Bool(node_ok)),
        ]);
        return (to_json_string(&summary), true);
    }
    let dir = std::env::temp_dir().join(format!(
        "qantara_verify_js_{}_{}",
        std::process::id(),
        unique_suffix()
    ));
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return (
            format!("cannot create temp dir {}: {}", dir.display(), e),
            true,
        );
    }
    if let Err(e) = std::fs::write(dir.join("main.rs"), &rust_code) {
        let _ = std::fs::remove_dir_all(&dir);
        return (format!("cannot write generated Rust: {}", e), true);
    }
    let bin_name = if cfg!(windows) {
        "qantara_verify_bin.exe"
    } else {
        "qantara_verify_bin"
    };
    let mut compile = Command::new("rustc");
    compile
        .arg("--edition")
        .arg("2021")
        .arg("-C")
        .arg("opt-level=0")
        .arg("main.rs")
        .arg("-o")
        .arg(bin_name)
        .current_dir(&dir);
    let (compile_code, _ct, _co, compile_err) = match run_capture(&mut compile, 120, &dir, "compile")
    {
        Ok(v) => v,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            return (format!("cannot run rustc: {}", e), true);
        }
    };
    let bin_path = dir.join(bin_name);
    let compiled = compile_code == Some(0) && bin_path.is_file();
    let mut summary: Vec<(String, Json)> = Vec::new();
    summary.push(("compiled".to_string(), Json::Bool(compiled)));
    summary.push(("node".to_string(), Json::Bool(node_ok)));
    if !compiled {
        summary.push((
            "compile_error".to_string(),
            Json::Str(truncate_chars(compile_err.trim(), 2000)),
        ));
        summary.push(("output_match".to_string(), Json::Null));
        summary.push(("diffs".to_string(), Json::Arr(vec![])));
        let _ = std::fs::remove_dir_all(&dir);
        return (to_json_string(&Json::Obj(summary)), false);
    }
    let mut run = Command::new(&bin_path);
    run.current_dir(&dir);
    let (run_code, run_timed_out, rust_stdout, rust_stderr) =
        match run_capture(&mut run, 30, &dir, "rust_run") {
            Ok(v) => v,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&dir);
                return (format!("cannot run compiled binary: {}", e), true);
            }
        };
    summary.push((
        "rust_exit_code".to_string(),
        match run_code {
            Some(c) => Json::Num(c as f64),
            None => Json::Null,
        },
    ));
    summary.push(("rust_timed_out".to_string(), Json::Bool(run_timed_out)));
    summary.push((
        "rust_stdout".to_string(),
        Json::Str(truncate_chars(&rust_stdout, 4000)),
    ));
    if !rust_stderr.trim().is_empty() {
        summary.push((
            "rust_stderr".to_string(),
            Json::Str(truncate_chars(rust_stderr.trim(), 1000)),
        ));
    }
    let mut node_stdout_opt: Option<String> = None;
    let mut node_note: Option<String> = None;
    if is_ts {
        if !node_ok {
            node_note = Some("node comparison skipped: node not found in PATH".to_string());
        } else {
            match crate::js::strip_types(src) {
                Ok(js_plain) => {
                    let p = dir.join("prog.js");
                    match std::fs::write(&p, js_plain) {
                        Ok(()) => {
                            let mut node = Command::new("node");
                            node.arg(&p);
                            node.current_dir(&dir);
                            match run_capture(&mut node, 30, &dir, "node_run") {
                                Ok((_c, _t, out, _e)) => {
                                    node_stdout_opt = Some(out);
                                }
                                Err(e) => {
                                    node_note = Some(format!(
                                        "node comparison skipped: could not run node: {}",
                                        e
                                    ));
                                }
                            }
                        }
                        Err(e) => {
                            node_note = Some(format!(
                                "node comparison skipped: cannot write stripped JS: {}",
                                e
                            ));
                        }
                    }
                }
                Err(e) => {
                    node_note = Some(format!("node comparison skipped: {}", e));
                }
            }
        }
    } else if node_ok {
        let js_file: Option<PathBuf> = if let Some(p) = path_opt {
            Some(std::fs::canonicalize(p).unwrap_or_else(|_| PathBuf::from(p)))
        } else {
            let p = dir.join("prog.js");
            if std::fs::write(&p, src).is_ok() {
                Some(p)
            } else {
                None
            }
        };
        if let Some(jf) = js_file {
            let mut node = Command::new("node");
            node.arg(&jf);
            if path_opt.is_none() {
                node.current_dir(&dir);
            }
            if let Ok((_c, _t, out, _e)) = run_capture(&mut node, 30, &dir, "node_run") {
                node_stdout_opt = Some(out);
            }
        }
    }
    let rust_norm = normalize_output(&rust_stdout);
    let mut output_match: Option<bool> = None;
    let mut diffs: Vec<Json> = Vec::new();
    let mut node_vs_rust: Option<bool> = None;
    if let Some(exp) = &expected {
        let exp_norm = normalize_output(exp);
        output_match = Some(rust_norm == exp_norm);
        diffs = diff_lines(&rust_norm, &exp_norm, "rust", "expected", 10);
        if let Some(n) = &node_stdout_opt {
            node_vs_rust = Some(normalize_output(n) == rust_norm);
        }
    } else if let Some(n) = &node_stdout_opt {
        let n_norm = normalize_output(n);
        output_match = Some(rust_norm == n_norm);
        diffs = diff_lines(&rust_norm, &n_norm, "rust", "javascript", 10);
    }
    if let Some(exp) = &expected {
        summary.push((
            "expected_stdout".to_string(),
            Json::Str(truncate_chars(exp, 4000)),
        ));
    }
    if let Some(n) = &node_stdout_opt {
        summary.push((
            "node_stdout".to_string(),
            Json::Str(truncate_chars(n, 4000)),
        ));
    }
    summary.push((
        "output_match".to_string(),
        match output_match {
            Some(b) => Json::Bool(b),
            None => Json::Null,
        },
    ));
    if let Some(b) = node_vs_rust {
        summary.push(("node_matches_rust".to_string(), Json::Bool(b)));
    }
    if let Some(note) = &node_note {
        summary.push(("node_compare".to_string(), Json::Str(note.clone())));
    }
    summary.push(("diffs".to_string(), Json::Arr(diffs)));
    let _ = std::fs::remove_dir_all(&dir);
    (to_json_string(&Json::Obj(summary)), false)
}

fn verify_go_tool(
    src: &str,
    path_opt: &Option<String>,
    filename: &str,
    args: &Json,
) -> (String, bool) {
    let expected = args
        .get("expected_stdout")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let rust_code = match crate::go::convert_opts(src, filename) {
        Ok(c) => c,
        Err(es) => return (format!("conversion failed: {}", es.join("\n")), true),
    };
    let go_ok = Command::new("go")
        .arg("version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let rustc_ok = Command::new("rustc")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !rustc_ok {
        let summary = Json::Obj(vec![
            ("compiled".to_string(), Json::Bool(false)),
            (
                "error".to_string(),
                Json::Str(
                    "rustc not found in PATH; cannot compile the generated Rust (install Rust: https://rustup.rs)"
                        .to_string(),
                ),
            ),
            ("go".to_string(), Json::Bool(go_ok)),
        ]);
        return (to_json_string(&summary), true);
    }
    let dir = std::env::temp_dir().join(format!(
        "qantara_verify_go_{}_{}",
        std::process::id(),
        unique_suffix()
    ));
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return (
            format!("cannot create temp dir {}: {}", dir.display(), e),
            true,
        );
    }
    if let Err(e) = std::fs::write(dir.join("main.rs"), &rust_code) {
        let _ = std::fs::remove_dir_all(&dir);
        return (format!("cannot write generated Rust: {}", e), true);
    }
    let bin_name = if cfg!(windows) {
        "qantara_verify_bin.exe"
    } else {
        "qantara_verify_bin"
    };
    let mut compile = Command::new("rustc");
    compile
        .arg("--edition")
        .arg("2021")
        .arg("-C")
        .arg("opt-level=0")
        .arg("main.rs")
        .arg("-o")
        .arg(bin_name)
        .current_dir(&dir);
    let (compile_code, _ct, _co, compile_err) = match run_capture(&mut compile, 120, &dir, "compile")
    {
        Ok(v) => v,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            return (format!("cannot run rustc: {}", e), true);
        }
    };
    let bin_path = dir.join(bin_name);
    let compiled = compile_code == Some(0) && bin_path.is_file();
    let mut summary: Vec<(String, Json)> = Vec::new();
    summary.push(("compiled".to_string(), Json::Bool(compiled)));
    summary.push(("go".to_string(), Json::Bool(go_ok)));
    if !compiled {
        summary.push((
            "compile_error".to_string(),
            Json::Str(truncate_chars(compile_err.trim(), 2000)),
        ));
        summary.push(("output_match".to_string(), Json::Null));
        summary.push(("diffs".to_string(), Json::Arr(vec![])));
        let _ = std::fs::remove_dir_all(&dir);
        return (to_json_string(&Json::Obj(summary)), false);
    }
    let mut run = Command::new(&bin_path);
    run.current_dir(&dir);
    let (run_code, run_timed_out, rust_stdout, rust_stderr) =
        match run_capture(&mut run, 30, &dir, "rust_run") {
            Ok(v) => v,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&dir);
                return (format!("cannot run compiled binary: {}", e), true);
            }
        };
    summary.push((
        "rust_exit_code".to_string(),
        match run_code {
            Some(c) => Json::Num(c as f64),
            None => Json::Null,
        },
    ));
    summary.push(("rust_timed_out".to_string(), Json::Bool(run_timed_out)));
    summary.push((
        "rust_stdout".to_string(),
        Json::Str(truncate_chars(&rust_stdout, 4000)),
    ));
    if !rust_stderr.trim().is_empty() {
        summary.push((
            "rust_stderr".to_string(),
            Json::Str(truncate_chars(rust_stderr.trim(), 1000)),
        ));
    }
    let mut go_stdout_opt: Option<String> = None;
    let mut go_note: Option<String> = None;
    if !go_ok {
        go_note = Some("go comparison skipped: go not found in PATH".to_string());
    } else {
        let go_file: PathBuf = if let Some(p) = path_opt {
            std::fs::canonicalize(p).unwrap_or_else(|_| PathBuf::from(p))
        } else {
            let p = dir.join("prog.go");
            match std::fs::write(&p, src) {
                Ok(()) => p,
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&dir);
                    return (format!("cannot write source for go: {}", e), true);
                }
            }
        };
        let gocache = dir.join("gocache");
        let _ = std::fs::create_dir_all(&gocache);
        let mut go = Command::new("go");
        go.arg("run").arg(&go_file);
        go.env("GOCACHE", &gocache);
        go.env("GO111MODULE", "off");
        go.current_dir(&dir);
        match run_capture(&mut go, 120, &dir, "go_run") {
            Ok((_c, _t, out, _e)) => {
                go_stdout_opt = Some(out);
            }
            Err(e) => {
                go_note = Some(format!("go comparison skipped: could not run go: {}", e));
            }
        }
    }
    let rust_norm = normalize_output(&rust_stdout);
    let mut output_match: Option<bool> = None;
    let mut diffs: Vec<Json> = Vec::new();
    let mut go_vs_rust: Option<bool> = None;
    if let Some(exp) = &expected {
        let exp_norm = normalize_output(exp);
        output_match = Some(rust_norm == exp_norm);
        diffs = diff_lines(&rust_norm, &exp_norm, "rust", "expected", 10);
        if let Some(g) = &go_stdout_opt {
            go_vs_rust = Some(normalize_output(g) == rust_norm);
        }
    } else if let Some(g) = &go_stdout_opt {
        let g_norm = normalize_output(g);
        output_match = Some(rust_norm == g_norm);
        diffs = diff_lines(&rust_norm, &g_norm, "rust", "go", 10);
    }
    if let Some(exp) = &expected {
        summary.push((
            "expected_stdout".to_string(),
            Json::Str(truncate_chars(exp, 4000)),
        ));
    }
    if let Some(g) = &go_stdout_opt {
        summary.push((
            "go_stdout".to_string(),
            Json::Str(truncate_chars(g, 4000)),
        ));
    }
    summary.push((
        "output_match".to_string(),
        match output_match {
            Some(b) => Json::Bool(b),
            None => Json::Null,
        },
    ));
    if let Some(b) = go_vs_rust {
        summary.push(("go_matches_rust".to_string(), Json::Bool(b)));
    }
    if let Some(note) = &go_note {
        summary.push(("go_compare".to_string(), Json::Str(note.clone())));
    }
    summary.push(("diffs".to_string(), Json::Arr(diffs)));
    let _ = std::fs::remove_dir_all(&dir);
    (to_json_string(&Json::Obj(summary)), false)
}

/// Public entry point for the CLI `qantara verify` command.
pub fn verify_request(args: &Json) -> (String, bool) {
    verify_tool(args)
}


const CALL_RUNNER_PY: &str = r#"import ast, contextlib, importlib.util, io, sys, traceback
src_path, fn_name, csv = sys.argv[1], sys.argv[2], sys.argv[3]
spec = importlib.util.spec_from_file_location("qantara_target", src_path)
mod = importlib.util.module_from_spec(spec)
buf = io.StringIO()
code = 0
try:
    with contextlib.redirect_stdout(io.StringIO()):
        spec.loader.exec_module(mod)
    args = ast.literal_eval("[" + csv + "]") if csv.strip() else []
    with contextlib.redirect_stdout(buf):
        res = getattr(mod, fn_name)(*args)
    out = buf.getvalue()
    if res is not None:
        out += str(res) + "\n"
    sys.stdout.write(out)
except Exception:
    traceback.print_exc()
    code = 1
sys.exit(code)
"#;

fn split_top_level(s: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut esc = false;
    let mut cur = String::new();
    for ch in s.chars() {
        if let Some(q) = quote {
            cur.push(ch);
            if esc { esc = false; }
            else if ch == '\\' { esc = true; }
            else if ch == q { quote = None; }
            continue;
        }
        match ch {
            '"' | '\'' => { quote = Some(ch); cur.push(ch); }
            '(' | '[' | '{' => { depth += 1; cur.push(ch); }
            ')' | ']' | '}' => { depth -= 1; cur.push(ch); }
            c if c == sep && depth == 0 => { out.push(cur.trim().to_string()); cur.clear(); }
            c => cur.push(c),
        }
    }
    if !cur.trim().is_empty() { out.push(cur.trim().to_string()); }
    out
}

fn py_unescape_text(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\\' { out.push(c); continue; }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some('\'') => out.push('\''),
            Some('"') => out.push('"'),
            Some('0') => out.push('\0'),
            Some(o) => { out.push('\\'); out.push(o); }
            None => out.push('\\'),
        }
    }
    out
}

fn rust_str_literal(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn py_string_content(lit: &str) -> Option<String> {
    let t = lit.trim();
    if t.len() >= 2 {
        let first = t.chars().next().unwrap();
        let last = t.chars().last().unwrap();
        if (first == '"' || first == '\'') && last == first {
            return Some(py_unescape_text(&t[1..t.len()-1]));
        }
    }
    None
}

fn call_arg_to_rust(ty: &str, lit: &str) -> Result<String, String> {
    let t = lit.trim();
    let ty = ty.trim();
    match ty {
        "i64" => {
            if t.parse::<i64>().is_ok() { Ok(t.to_string()) } else { Err(format!("argument '{}' is not an integer (expected i64)", t)) }
        }
        "f64" => {
            if let Ok(v) = t.parse::<f64>() { let _ = v; Ok(if t.parse::<i64>().is_ok() { format!("{}.0", t) } else { t.to_string() }) }
            else { Err(format!("argument '{}' is not a number (expected f64)", t)) }
        }
        "bool" => match t {
            "True" | "true" => Ok("true".to_string()),
            "False" | "false" => Ok("false".to_string()),
            _ => Err(format!("argument '{}' is not a bool", t)),
        },
        "String" | "&str" => {
            let s = py_string_content(t).ok_or_else(|| format!("argument {} must be a quoted string", t))?;
            let l = rust_str_literal(&s);
            if ty == "String" { Ok(format!("{}.to_string()", l)) } else { Ok(l) }
        }
        "QVal" => {
            if let Ok(i) = t.parse::<i64>() { Ok(format!("qint({})", i)) }
            else if t.parse::<f64>().is_ok() { Ok(format!("qfloat({})", t)) }
            else if t == "True" || t == "true" { Ok("qbool(true)".to_string()) }
            else if t == "False" || t == "false" { Ok("qbool(false)".to_string()) }
            else if let Some(s) = py_string_content(t) { Ok(format!("qstr(&{})", rust_str_literal(&s))) }
            else { Err(format!("argument '{}' cannot be converted to QVal", t)) }
        }
        _ if ty.starts_with("Vec<") && ty.ends_with('>') => {
            if !(t.starts_with('[') && t.ends_with(']')) {
                return Err(format!("argument '{}' must be a list for type {}", t, ty));
            }
            let inner = &ty[4..ty.len()-1];
            let body = &t[1..t.len()-1];
            let parts = split_top_level(body, ',');
            let mut items = Vec::new();
            for p in parts {
                items.push(call_arg_to_rust(inner, &p)?);
            }
            Ok(format!("vec![{}]", items.join(", ")))
        }
        _ => Err(format!("unsupported parameter type '{}' for --call", ty)),
    }
}

fn gen_call_harness(rust_code: &str, fname: &str, args_str: &str) -> Result<String, String> {
    let pat = format!("fn {}(", fname);
    let pos = rust_code.find(&pat)
        .ok_or_else(|| format!("function '{}' not found in the translated Rust", fname))?;
    let after = &rust_code[pos + pat.len()..];
    let mut depth = 1i32;
    let mut end = None;
    for (i, ch) in after.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => { depth -= 1; if depth == 0 { end = Some(i); break; } }
            _ => {}
        }
    }
    let params_str = &after[..end.ok_or_else(|| format!("cannot parse signature of '{}'", fname))?];
    let mut rest = after[end.unwrap()+1..].trim_start();
    let mut ret_ty = "()".to_string();
    if let Some(r) = rest.strip_prefix("->") {
        let r = r.trim_start();
        if let Some(b) = r.find('{') { ret_ty = r[..b].trim().to_string(); }
    }
    rest = "";
    let _ = rest;

    let mut param_tys: Vec<String> = Vec::new();
    if !params_str.trim().is_empty() {
        for part in split_top_level(params_str, ',') {
            let mut p = part.trim().to_string();
            if let Some(stripped) = p.strip_prefix("mut ") { p = stripped.trim().to_string(); }
            let colon = p.find(':').ok_or_else(|| format!("cannot parse parameter '{}' of '{}'", p, fname))?;
            param_tys.push(p[colon+1..].trim().to_string());
        }
    }
    let raw_args: Vec<String> = if args_str.trim().is_empty() { Vec::new() } else { split_top_level(args_str, ',') };
    if raw_args.len() != param_tys.len() {
        return Err(format!("function '{}' takes {} argument{} but {} were given", fname, param_tys.len(), if param_tys.len() == 1 { "" } else { "s" }, raw_args.len()));
    }
    let mut arg_exprs = Vec::new();
    for (ty, lit) in param_tys.iter().zip(raw_args.iter()) {
        arg_exprs.push(call_arg_to_rust(ty, lit)?);
    }
    let call = format!("{}({})", fname, arg_exprs.join(", "));
    let harness = match ret_ty.as_str() {
        "()" => format!("\nfn main() {{ let _ = {}; }}\n", call),
        "i64" => format!("\nfn main() {{ let r = {}; println!(\"{{}}\", r); }}\n", call),
        "f64" => format!("\nfn __qverify_f64(v: f64) -> String {{ if v.fract() == 0.0 && v.is_finite() {{ format!(\"{{:.1}}\", v) }} else {{ format!(\"{{}}\", v) }} }}\nfn main() {{ let r = {}; println!(\"{{}}\", __qverify_f64(r)); }}\n", call),
        "bool" => format!("\nfn main() {{ let r = {}; println!(\"{{}}\", if r {{ \"True\" }} else {{ \"False\" }}); }}\n", call),
        "String" => format!("\nfn main() {{ let r = {}; println!(\"{{}}\", r); }}\n", call),
        "&str" => format!("\nfn main() {{ let r = {}; println!(\"{{}}\", r); }}\n", call),
        _ => format!("\nfn main() {{ let r = {}; println!(\"{{}}\", __qrepr(&r)); }}\n", call),
    };
    let mut code = rust_code.replacen("fn main()", "fn __qantara_orig_main()", 1);
    code.push_str(&harness);
    Ok(code)
}

fn verify_tool(args: &Json) -> (String, bool) {
    let (src, path_opt, filename) = match resolve_source(args) {
        Ok(v) => v,
        Err(e) => return (e, true),
    };
    let lang = lang_of(args, &path_opt, &filename);
    if lang == "js" {
        return verify_js_tool(&src, &path_opt, &filename, args, false);
    }
    if lang == "ts" {
        return verify_js_tool(&src, &path_opt, &filename, args, true);
    }
    if lang == "go" {
        return verify_go_tool(&src, &path_opt, &filename, args);
    }
    let expected = args
        .get("expected_stdout")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let call_name = args.get("call").and_then(|v| v.as_str()).map(|s| s.to_string());
    let call_args = args.get("call_args").and_then(|v| v.as_str()).unwrap_or("").to_string();

    let vpath = path_opt.clone().unwrap_or_else(|| filename.clone());
    let rust_code = match crate::convert_file_opts(&src, Path::new(&vpath), &crate::Options::default()) {
        Ok(c) => Ok(c),
        Err(_) => {
            let opts = crate::Options { lenient: true, ..crate::Options::default() };
            crate::convert_file_opts(&src, Path::new(&vpath), &opts).map_err(|es| es.join("\n"))
        }
    };
    let mut rust_code = match rust_code {
        Ok(c) => c,
        Err(e) => return (format!("conversion failed: {}", e), true),
    };
    if let Some(fname) = &call_name {
        match gen_call_harness(&rust_code, fname, &call_args) {
            Ok(c) => rust_code = c,
            Err(e) => {
                let obj = Json::Obj(vec![
                    ("call".to_string(), Json::Str(fname.clone())),
                    ("call_args".to_string(), Json::Str(call_args.clone())),
                    ("ok".to_string(), Json::Bool(false)),
                    ("error".to_string(), Json::Str(e)),
                    ("output_match".to_string(), Json::Null),
                ]);
                return (to_json_string(&obj), false);
            }
        }
    }
    let stub_count = rust_code.matches("NotImplementedError: qantara could not translate").count();
    let mut stub_names: Vec<Json> = Vec::new();
    {
        let marker = "NotImplementedError: qantara could not translate ";
        let mut rest = rust_code.as_str();
        while let Some(pos) = rest.find(marker) {
            let tail = &rest[pos + marker.len()..];
            let end = tail.find('"').unwrap_or(tail.len().min(80));
            let name = tail[..end].trim().to_string();
            if !name.is_empty() { stub_names.push(Json::Str(name)); }
            rest = &tail[end.min(tail.len())..];
        }
    }

    let rustc_version = match Command::new("rustc").arg("--version").output() {
        Ok(o) if o.status.success() => {
            Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
        }
        _ => None,
    };
    let has_python = match Command::new("python3").arg("--version").output() {
        Ok(o) if o.status.success() => true,
        _ => false,
    };

    let dir = std::env::temp_dir().join(format!(
        "qantara_verify_{}_{}",
        std::process::id(),
        unique_suffix()
    ));
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return (
            format!("cannot create temp dir {}: {}", dir.display(), e),
            true,
        );
    }

    if rustc_version.is_none() {
        let _ = std::fs::remove_dir_all(&dir);
        let summary = Json::Obj(vec![
            ("compiled".to_string(), Json::Bool(false)),
            (
                "error".to_string(),
                Json::Str(
                    "rustc not found in PATH; cannot compile the generated Rust (install Rust: https://rustup.rs)".to_string(),
                ),
            ),
            ("python3".to_string(), Json::Bool(has_python)),
        ]);
        return (to_json_string(&summary), true);
    }

    if let Err(e) = std::fs::write(dir.join("main.rs"), &rust_code) {
        let _ = std::fs::remove_dir_all(&dir);
        return (format!("cannot write generated Rust: {}", e), true);
    }

    let bin_name = if cfg!(windows) {
        "qantara_verify_bin.exe"
    } else {
        "qantara_verify_bin"
    };

    let mut compile = Command::new("rustc");
    compile
        .arg("--edition")
        .arg("2021")
        .arg("-C")
        .arg("opt-level=0")
        .arg("main.rs")
        .arg("-o")
        .arg(bin_name)
        .current_dir(&dir);
    let (compile_code, _compile_timed_out, _compile_out, compile_err) =
        match run_capture(&mut compile, 120, &dir, "compile") {
            Ok(v) => v,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&dir);
                return (format!("cannot run rustc: {}", e), true);
            }
        };
    let bin_path = dir.join(bin_name);
    let compiled = compile_code == Some(0) && bin_path.is_file();

    let mut summary: Vec<(String, Json)> = Vec::new();
    summary.push((
        "rustc".to_string(),
        Json::Str(rustc_version.unwrap_or_default()),
    ));
    summary.push(("python3".to_string(), Json::Bool(has_python)));
    summary.push(("compiled".to_string(), Json::Bool(compiled)));

    if !compiled {
        summary.push((
            "compile_error".to_string(),
            Json::Str(truncate_chars(compile_err.trim(), 2000)),
        ));
        summary.push(("output_match".to_string(), Json::Null));
        summary.push(("diffs".to_string(), Json::Arr(vec![])));
        summary.push(("stubs".to_string(), Json::Num(stub_count as f64)));
        summary.push(("stub".to_string(), Json::Bool(stub_count > 0)));
        summary.push(("ok".to_string(), Json::Bool(false)));
        let _ = std::fs::remove_dir_all(&dir);
        return (to_json_string(&Json::Obj(summary)), false);
    }

    let mut run = Command::new(&bin_path);
    run.current_dir(&dir);
    let (run_code, run_timed_out, rust_stdout, rust_stderr) =
        match run_capture(&mut run, 30, &dir, "rust_run") {
            Ok(v) => v,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&dir);
                return (format!("cannot run compiled binary: {}", e), true);
            }
        };

    let mut py_stdout_opt: Option<String> = None;
    let mut py_code_opt: Option<i32> = None;
    let mut py_stderr = String::new();
    if has_python {
        let py_file: PathBuf = if let Some(p) = &path_opt {
            std::fs::canonicalize(p).unwrap_or_else(|_| PathBuf::from(p))
        } else {
            let p = dir.join("prog.py");
            if let Err(e) = std::fs::write(&p, &src) {
                let _ = std::fs::remove_dir_all(&dir);
                return (format!("cannot write source for python3: {}", e), true);
            }
            p
        };
        let mut py = Command::new("python3");
        if let Some(fname) = &call_name {
            let runner = dir.join("call_runner.py");
            if let Err(e) = std::fs::write(&runner, CALL_RUNNER_PY) {
                let _ = std::fs::remove_dir_all(&dir);
                return (format!("cannot write python runner: {}", e), true);
            }
            py.arg(&runner).arg(&py_file).arg(fname).arg(&call_args);
        } else {
            py.arg(&py_file);
        }
        if path_opt.is_none() {
            py.current_dir(&dir);
        }
        match run_capture(&mut py, 30, &dir, "python_run") {
            Ok((code, _timed_out, out, err)) => {
                py_stdout_opt = Some(out);
                py_code_opt = code;
                py_stderr = err;
            }
            Err(_) => {
                py_stdout_opt = None;
            }
        }
    }

    let needs_input = py_stderr.contains("EOFError")
        || py_stderr.contains("input()")
        || py_stderr.contains("prompt");
    let py_failed = has_python && py_code_opt != Some(0);
    let rust_norm = normalize_output(&rust_stdout);
    let mut output_match: Option<bool> = None;
    let mut diffs: Vec<Json> = Vec::new();
    let mut py_vs_rust: Option<bool> = None;

    if let Some(exp) = &expected {
        let exp_norm = normalize_output(exp);
        output_match = Some(rust_norm == exp_norm);
        diffs = diff_lines(&rust_norm, &exp_norm, "rust", "expected", 10);
        if let Some(py_out) = &py_stdout_opt {
            if !py_failed {
                py_vs_rust = Some(normalize_output(py_out) == rust_norm);
            }
        }
    } else if py_failed {
        output_match = Some(false);
        diffs = Vec::new();
    } else if let Some(py_out) = &py_stdout_opt {
        let py_norm = normalize_output(py_out);
        output_match = Some(rust_norm == py_norm);
        diffs = diff_lines(&rust_norm, &py_norm, "rust", "python", 10);
    }

    summary.push((
        "rust_exit_code".to_string(),
        match run_code {
            Some(c) => Json::Num(c as f64),
            None => Json::Null,
        },
    ));
    summary.push(("rust_timed_out".to_string(), Json::Bool(run_timed_out)));
    summary.push((
        "rust_stdout".to_string(),
        Json::Str(truncate_chars(&rust_stdout, 4000)),
    ));
    if !rust_stderr.trim().is_empty() {
        summary.push((
            "rust_stderr".to_string(),
            Json::Str(truncate_chars(rust_stderr.trim(), 1000)),
        ));
    }
    if let Some(exp) = &expected {
        summary.push((
            "expected_stdout".to_string(),
            Json::Str(truncate_chars(exp, 4000)),
        ));
    }
    if let Some(py_out) = &py_stdout_opt {
        summary.push((
            "python_stdout".to_string(),
            Json::Str(truncate_chars(py_out, 4000)),
        ));
        summary.push((
            "python_exit_code".to_string(),
            match py_code_opt {
                Some(c) => Json::Num(c as f64),
                None => Json::Null,
            },
        ));
        if !py_stderr.trim().is_empty() {
            summary.push((
                "python_stderr".to_string(),
                Json::Str(truncate_chars(py_stderr.trim(), 1000)),
            ));
        }
    }
    if let Some(fname) = &call_name {
        summary.push(("call".to_string(), Json::Str(fname.clone())));
        summary.push(("call_args".to_string(), Json::Str(call_args.clone())));
    }
    summary.push((
        "output_match".to_string(),
        match output_match {
            Some(b) => Json::Bool(b),
            None => Json::Null,
        },
    ));
    if let Some(b) = py_vs_rust {
        summary.push(("python_matches_rust".to_string(), Json::Bool(b)));
    }
    summary.push(("diffs".to_string(), Json::Arr(diffs)));
    summary.push(("stubs".to_string(), Json::Num(stub_count as f64)));
    summary.push(("stub".to_string(), Json::Bool(stub_count > 0)));
    if !stub_names.is_empty() {
        summary.push(("stub_functions".to_string(), Json::Arr(stub_names)));
    }
    summary.push(("python_failed".to_string(), Json::Bool(py_failed)));
    if needs_input {
        summary.push((
            "input_required".to_string(),
            Json::Bool(true),
        ));
    }
    if py_failed {
        let code_str = match py_code_opt {
            Some(c) => format!("python3 exited with code {}", c),
            None => "python3 failed to run".to_string(),
        };
        summary.push((
            "python_error".to_string(),
            Json::Str(format!("{}: {}", code_str, truncate_chars(py_stderr.trim(), 500))),
        ));
    }
    let empty_run = compiled
        && rust_stdout.trim().is_empty()
        && py_stdout_opt
            .as_ref()
            .map(|s| s.trim().is_empty())
            .unwrap_or(false)
        && expected.is_none();
    if empty_run {
        summary.push(("empty_output".to_string(), Json::Bool(true)));
        if output_match == Some(true) {
            output_match = None;
            summary.push((
                "note".to_string(),
                Json::Str(
                    "neither python nor the Rust binary printed anything: this is a vacuous match, not a verified run (use --call with --args to invoke a function directly)"
                        .to_string(),
                ),
            ));
            output_match = None;
        }
    }
    let ok = compiled
        && stub_count == 0
        && !py_failed
        && !empty_run
        && !matches!(output_match, Some(false));
    summary.push(("ok".to_string(), Json::Bool(ok)));

    let _ = std::fs::remove_dir_all(&dir);
    (to_json_string(&Json::Obj(summary)), false)
}

fn unique_suffix() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max).collect();
        out.push_str("...(truncated)");
        out
    }
}

fn normalize_output(s: &str) -> String {
    let normalized = s.replace("\r\n", "\n");
    normalized.trim_end().to_string()
}

fn diff_lines(a: &str, b: &str, a_name: &str, b_name: &str, max: usize) -> Vec<Json> {
    let al: Vec<&str> = a.split('\n').collect();
    let bl: Vec<&str> = b.split('\n').collect();
    let mut diffs = Vec::new();
    let n = al.len().max(bl.len());
    for i in 0..n {
        let x = al.get(i).copied().unwrap_or("<missing>");
        let y = bl.get(i).copied().unwrap_or("<missing>");
        if x != y {
            diffs.push(Json::Str(format!(
                "line {}: {} `{}` != {} `{}`",
                i + 1,
                a_name,
                x,
                b_name,
                y
            )));
            if diffs.len() >= max {
                break;
            }
        }
    }
    diffs
}

/// Run a command with its stdout/stderr redirected to files inside `dir`,
/// killing it if it exceeds `timeout_secs`. Returns (exit code, timed_out, stdout, stderr).
fn run_capture(
    cmd: &mut Command,
    timeout_secs: u64,
    dir: &Path,
    tag: &str,
) -> Result<(Option<i32>, bool, String, String), String> {
    let out_path = dir.join(format!("{}.out", tag));
    let err_path = dir.join(format!("{}.err", tag));
    let out_file = std::fs::File::create(&out_path)
        .map_err(|e| format!("create {}: {}", out_path.display(), e))?;
    let err_file = std::fs::File::create(&err_path)
        .map_err(|e| format!("create {}: {}", err_path.display(), e))?;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::from(out_file))
        .stderr(Stdio::from(err_file));
    let mut child = cmd.spawn().map_err(|e| format!("spawn failed: {}", e))?;
    let start = Instant::now();
    let mut code: Option<i32> = None;
    let mut timed_out = false;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                code = status.code();
                break;
            }
            Ok(None) => {
                if start.elapsed() >= Duration::from_secs(timeout_secs) {
                    let _ = child.kill();
                    let _ = child.wait();
                    timed_out = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(format!("wait failed: {}", e)),
        }
    }
    let stdout = String::from_utf8_lossy(&std::fs::read(&out_path).unwrap_or_default()).to_string();
    let stderr = String::from_utf8_lossy(&std::fs::read(&err_path).unwrap_or_default()).to_string();
    Ok((code, timed_out, stdout, stderr))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialize_reply_shape() {
        let req = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#;
        let reply = handle_message(req).expect("reply");
        let v = parse_json(&reply).expect("json");
        let result = v.get("result").expect("result");
        assert_eq!(
            result.get("serverInfo").and_then(|s| s.get("name")).and_then(|x| x.as_str()),
            Some("qantara-mcp")
        );
        assert_eq!(
            result.get("protocolVersion").and_then(|x| x.as_str()),
            Some("2025-03-26")
        );
    }

    #[test]
    fn notifications_get_no_reply() {
        assert!(handle_message(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
    }

    #[test]
    fn unknown_method_returns_error() {
        let reply = handle_message(r#"{"jsonrpc":"2.0","id":7,"method":"nope"}"#).expect("reply");
        let v = parse_json(&reply).expect("json");
        assert_eq!(
            v.get("error").and_then(|e| e.get("code")).cloned(),
            Some(Json::Num(-32601.0))
        );
    }
}
