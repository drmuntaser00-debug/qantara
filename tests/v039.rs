use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::thread;

fn bin() -> &'static str { env!("CARGO_BIN_EXE_qantara") }

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() { fs::create_dir_all(parent).unwrap(); }
    fs::write(path, text).unwrap();
}

fn cargo_cmd() -> String { std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string()) }

fn cargo_available(cargo: &str) -> bool {
    match Command::new(cargo).arg("--version").output() { Ok(o) => o.status.success(), Err(_) => false }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qantara_v039_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn build_crate(out: &Path) -> Option<PathBuf> {
    let cargo = cargo_cmd();
    if !cargo_available(&cargo) { eprintln!("cargo not available; skipping generated crate build"); return None; }
    let target = out.join("target_check");
    let build: Output = Command::new(&cargo).arg("build").arg("--quiet").current_dir(out).env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(build.status.success(), "cargo build failed in {}:\n{}\n{}", out.display(), String::from_utf8_lossy(&build.stdout), String::from_utf8_lossy(&build.stderr));
    let debug = target.join("debug");
    if let Ok(rd) = fs::read_dir(&debug) {
        let mut found: Vec<PathBuf> = Vec::new();
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && !p.file_name().and_then(|n| n.to_str()).unwrap_or("").contains('.') { found.push(p); }
        }
        found.sort();
        if let Some(p) = found.into_iter().next() { return Some(p); }
    }
    panic!("missing generated binary in {}", debug.display());
}

fn run_generated(out: &Path, args: &[&str]) -> String {
    let exe = match build_crate(out) { Some(e) => e, None => return String::new() };
    let res = Command::new(&exe).args(args).output().unwrap();
    assert!(res.status.success(), "generated crate failed:\nstdout: {}\nstderr: {}", String::from_utf8_lossy(&res.stdout), String::from_utf8_lossy(&res.stderr));
    String::from_utf8_lossy(&res.stdout).to_string()
}

fn build_project_cmd(proj: &Path, out: &Path, extra: &[&str]) -> Output {
    let mut cmd = Command::new(bin());
    cmd.arg("build").arg(proj).arg("-o").arg(out);
    for a in extra { cmd.arg(a); }
    cmd.output().unwrap()
}

#[test]
fn v039_typing_imports_and_annotations() {
    let src = "import typing\nfrom typing import Optional, List, Dict, Tuple, Any, Union, Callable, Iterator\n\nvalues: List[int] = [1, 2, 3]\nname: Optional[str] = \"ok\"\ncount: int = len(values)\nprint(count, name)\n";
    let code = qantara::convert(src);
    assert!(code.is_ok(), "typing snippet should convert: {:?}", code.err());
    let base = temp_dir("typing");
    let proj = base.join("typing_proj");
    let out = base.join("out");
    write(&proj.join("main.py"), src);
    let res = build_project_cmd(&proj, &out, &[]);
    assert!(res.status.success(), "qantara build failed: {}\n{}", String::from_utf8_lossy(&res.stdout), String::from_utf8_lossy(&res.stderr));
    let stdout = run_generated(&out, &[]);
    if !stdout.is_empty() { assert!(stdout.contains("3 ok"), "typing output: {}", stdout); }
}

#[test]
fn v039_requests_conversion_and_https_dependency() {
    let get_src = "import requests\n\nr = requests.get(\"http://127.0.0.1:9/x\", headers={\"A\": \"b\"}, params={\"q\": \"1\"}, timeout=5)\nprint(r.status_code)\nprint(r.text)\nprint(r.ok)\nprint(r.headers.get(\"x-test\"))\nr.raise_for_status()\nprint(r.json()[\"k\"])\n";
    let code = qantara::convert(get_src).expect("requests.get snippet converts");
    assert!(code.contains("__qreq_request"), "requests codegen: {}", code);
    assert!(code.contains("__qjson_parse"), "response.json codegen: {}", code);
    let sess_src = "from requests import get, post, Session\n\ns = Session()\ns.headers.update({\"X-Token\": \"abc\"})\ns.headers[\"Authorization\"] = \"Bearer t\"\nr = s.get(\"http://127.0.0.1:9/y\")\nprint(r.status_code)\nprint(post(\"http://127.0.0.1:9/z\", json={\"a\": 1}).status_code)\n";
    let scode = qantara::convert(sess_src).expect("Session snippet converts");
    assert!(scode.contains("__qreq_session"), "session codegen: {}", scode);
    assert!(scode.contains("__qreq_session_do"), "session call codegen: {}", scode);
    let base = temp_dir("reqhttps");
    let proj = base.join("https_proj");
    let out = base.join("out");
    write(&proj.join("main.py"), "import requests\nr = requests.get(\"https://example.com/\")\nprint(r.status_code)\n");
    let res = build_project_cmd(&proj, &out, &[]);
    assert!(res.status.success(), "build https project: {}", String::from_utf8_lossy(&res.stderr));
    let cargo = fs::read_to_string(out.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("ureq = { version = \"2\", default-features = false, features = [\"tls\"] }"), "Cargo.toml missing ureq dependency:\n{}", cargo);
    let report = fs::read_to_string(out.join("report.json")).unwrap();
    assert!(report.contains("\"dependencies\""), "report deps: {}", report);
    assert!(report.contains("ureq"), "report deps: {}", report);
}

fn start_http_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        for _ in 0..12 {
            let (mut stream, _) = match listener.accept() { Ok(x) => x, Err(_) => break };
            let mut buf = [0u8; 8192];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let first = req.lines().next().unwrap_or("").to_string();
            let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
            let mut token = String::from("none");
            for l in req.lines() {
                let low = l.to_ascii_lowercase();
                if low.starts_with("x-token:") { token = l.splitn(2, ':').nth(1).unwrap_or("").trim().to_string(); }
            }
            let body = format!("{{\"path\": \"{}\", \"token\": \"{}\"}}", path, token);
            let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nX-Server: qantara-test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });
    format!("http://{}/hello", addr)
}

#[test]
fn v039_requests_http_roundtrip() {
    if !cargo_available(&cargo_cmd()) { return; }
    let url = start_http_server();
    let src = format!(
        "import requests\n\ns = requests.Session()\ns.headers.update({{\"X-Token\": \"abc\"}})\ns.headers[\"X-Extra\"] = \"1\"\nr = s.get(\"{}\", params={{\"q\": \"hi\"}}, headers={{\"X-One\": \"2\"}})\nprint(r.status_code)\nprint(r.ok)\nprint(r.headers.get(\"x-server\"))\nprint(r.json()[\"path\"])\nprint(r.json()[\"token\"])\nr.raise_for_status()\nr2 = requests.post(\"{}\", json={{\"name\": \"z\"}})\nprint(r2.status_code)\n",
        url, url
    );
    let base = temp_dir("reqhttp");
    let proj = base.join("req_proj");
    let out = base.join("out");
    write(&proj.join("main.py"), &src);
    let res = build_project_cmd(&proj, &out, &[]);
    assert!(res.status.success(), "qantara build failed: {}\n{}", String::from_utf8_lossy(&res.stdout), String::from_utf8_lossy(&res.stderr));
    let stdout = run_generated(&out, &[]);
    if stdout.is_empty() { return; }
    assert!(stdout.contains("200"), "requests status: {}", stdout);
    assert!(stdout.contains("True"), "requests ok: {}", stdout);
    assert!(stdout.contains("qantara-test"), "response header: {}", stdout);
    assert!(stdout.contains("/hello?q=hi"), "query string: {}", stdout);
    assert!(stdout.contains("abc"), "session header: {}", stdout);
}

#[test]
fn v039_rich_shims_render_plain_text() {
    let src = "from rich import print\nfrom rich.console import Console\nfrom rich.table import Table\nfrom rich.panel import Panel\nfrom rich.progress import track\n\nprint(\"[bold]Hello[/bold]\", 7)\nc = Console()\nc.rule(\"Title\")\nt = Table(title=\"Scores\")\nt.add_column(\"Name\")\nt.add_column(\"Value\")\nt.add_row(\"alpha\", 1)\nt.add_row(\"beta\", 22)\nc.print(t)\nfor x in track([1, 2, 3]):\n    print(x)\nc.print(Panel(\"body\", title=\"Box\"))\n";
    let code = qantara::convert(src).expect("rich snippet converts");
    assert!(code.contains("__qrich_render_table"), "rich table codegen: {}", code);
    let base = temp_dir("rich");
    let proj = base.join("rich_proj");
    let out = base.join("out");
    write(&proj.join("main.py"), src);
    let res = build_project_cmd(&proj, &out, &[]);
    assert!(res.status.success(), "qantara build failed: {}\n{}", String::from_utf8_lossy(&res.stdout), String::from_utf8_lossy(&res.stderr));
    let stdout = run_generated(&out, &[]);
    if stdout.is_empty() { return; }
    assert!(stdout.contains("Hello 7"), "rich print: {}", stdout);
    assert!(stdout.contains("---- Title ----"), "rich rule: {}", stdout);
    assert!(stdout.contains("Scores"), "rich table title: {}", stdout);
    assert!(stdout.contains("alpha | 1"), "rich table row: {}", stdout);
    assert!(stdout.contains("beta  | 22"), "rich table padded row: {}", stdout);
    assert!(stdout.contains("+ Box +"), "rich panel: {}", stdout);
    assert!(stdout.contains("1\n2\n3"), "rich progress passthrough: {}", stdout);
}

#[test]
fn v039_pygments_highlight_passthrough() {
    let src = "from pygments import highlight\nfrom pygments.lexers import PythonLexer\nfrom pygments.formatters import TerminalFormatter\n\ncode = \"x = 1\"\nlexer = PythonLexer()\nfmt = TerminalFormatter()\nprint(highlight(code, lexer, fmt))\n";
    let code = qantara::convert(src).expect("pygments snippet converts");
    assert!(code.contains("\"x = 1\""), "pygments codegen: {}", code);
    let base = temp_dir("pygm");
    let proj = base.join("pygm_proj");
    let out = base.join("out");
    write(&proj.join("main.py"), src);
    let res = build_project_cmd(&proj, &out, &[]);
    assert!(res.status.success(), "qantara build failed: {}", String::from_utf8_lossy(&res.stderr));
    let stdout = run_generated(&out, &[]);
    if !stdout.is_empty() { assert_eq!(stdout.trim(), "x = 1", "pygments output: {}", stdout); }
}

#[test]
fn v039_click_cli_basic() {
    let src = "import click\n\n\n@click.command()\n@click.option(\"--name\", default=\"world\")\n@click.option(\"--count\", default=1, type=int)\n@click.option(\"--loud\", is_flag=True)\n@click.argument(\"extra\", default=\"none\")\ndef hello(name, count, extra, loud):\n    if loud:\n        click.echo(\"LOUD\")\n    i = 0\n    while i < count:\n        click.echo(f\"{name} {extra} {i}\")\n        i += 1\n";
    let code = qantara::convert(src).expect("click snippet converts");
    assert!(code.contains("__qantara_click_runner_hello"), "click runner codegen: {}", code);
    let base = temp_dir("click");
    let proj = base.join("click_proj");
    let out = base.join("out");
    write(&proj.join("main.py"), src);
    let res = build_project_cmd(&proj, &out, &[]);
    assert!(res.status.success(), "qantara build failed: {}\n{}", String::from_utf8_lossy(&res.stdout), String::from_utf8_lossy(&res.stderr));
    if !cargo_available(&cargo_cmd()) { return; }
    let exe = match build_crate(&out) { Some(e) => e, None => return };
    let run = Command::new(&exe).args(["--name", "Ali", "--count", "2", "--loud", "body"]).output().unwrap();
    assert!(run.status.success(), "click run failed: {}", String::from_utf8_lossy(&run.stderr));
    let stdout = String::from_utf8_lossy(&run.stdout).to_string();
    assert!(stdout.contains("LOUD"), "click flag: {}", stdout);
    assert!(stdout.contains("Ali body 0"), "click option arg: {}", stdout);
    assert!(stdout.contains("Ali body 1"), "click count: {}", stdout);
    let help = Command::new(&exe).args(["--help"]).output().unwrap();
    assert!(help.status.success());
    let hout = String::from_utf8_lossy(&help.stdout).to_string();
    assert!(hout.contains("Usage: hello"), "click help: {}", hout);
}

#[test]
fn v039_project_lenient_stubs_and_docs_excluded_from_entry() {
    let base = temp_dir("lenient");
    let proj = base.join("proj");
    let out = base.join("out");
    write(&proj.join("main.py"), "print(\"main ok\")\n");
    write(&proj.join("docs/contributors/fetch.py"), "import weirdlib\nprint(\"doc ran\")\n");
    write(&proj.join("bad.py"), "def broken(:\n    pass\n");
    let res = build_project_cmd(&proj, &out, &["--lenient"]);
    assert!(res.status.success(), "lenient build failed: {}\n{}", String::from_utf8_lossy(&res.stdout), String::from_utf8_lossy(&res.stderr));
    let stderr = String::from_utf8_lossy(&res.stderr);
    assert!(stderr.contains("stub"), "lenient summary warning: {}", stderr);
    let report = fs::read_to_string(out.join("report.json")).unwrap();
    assert!(report.contains("third-party library not supported"), "report third party reason: {}", report);
    assert!(report.contains("weirdlib"), "report module: {}", report);
    let main_rs = fs::read_to_string(out.join("src/main.rs")).unwrap();
    assert!(!main_rs.contains("bad::__qantara_entry"), "stub module must not run: {}", main_rs);
    assert!(!main_rs.contains("fetch::__qantara_entry"), "docs file must not run: {}", main_rs);
    let stdout = run_generated(&out, &[]);
    if !stdout.is_empty() { assert_eq!(stdout.trim(), "main ok", "lenient run output: {}", stdout); }
}

#[test]
fn v039_verify_cli_runs() {
    let help = Command::new(bin()).arg("--help").output().unwrap();
    let h = String::from_utf8_lossy(&help.stdout).to_string();
    assert!(h.contains("qantara verify"), "verify missing from help: {}", h);
    let base = temp_dir("verify");
    let file = base.join("prog.py");
    write(&file, "print(2 + 2)\n");
    let out = Command::new(bin()).arg("verify").arg(&file).output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(out.status.success(), "verify failed:\nstdout: {}\nstderr: {}", stdout, stderr);
    assert!(stdout.contains("\"compiled\":true"), "verify output: {}", stdout);
}
