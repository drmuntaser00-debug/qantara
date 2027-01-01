use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_qantara")
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, text).unwrap();
}

fn cargo_cmd() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string())
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qantara_v052_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn free_port() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap().port()
}

fn http(port: u16, raw_req: &str) -> (String, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect to server");
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    stream.write_all(raw_req.as_bytes()).unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).unwrap();
    let text = String::from_utf8_lossy(&buf).to_string();
    match text.find("\r\n\r\n") {
        Some(i) => (text[..i].to_string(), text[i + 4..].to_string()),
        None => (text, String::new()),
    }
}

fn wait_port(port: u16, child: &mut std::process::Child, label: &str) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return;
        }
        if let Ok(Some(st)) = child.try_wait() {
            panic!("{} exited early with {:?}", label, st);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    panic!("{} did not start on port {}", label, port);
}

fn copy_dir(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let p = entry.path();
        let t = dst.join(entry.file_name());
        if p.is_dir() {
            copy_dir(&p, &t);
        } else {
            fs::copy(&p, &t).unwrap();
        }
    }
}

fn cargo_name(out_dir: &Path) -> String {
    let toml = fs::read_to_string(out_dir.join("Cargo.toml")).unwrap();
    for line in toml.lines() {
        if let Some(rest) = line.strip_prefix("name = \"") {
            if let Some(name) = rest.strip_suffix('"') {
                return name.to_string();
            }
        }
    }
    panic!("no package name in Cargo.toml:\n{}", toml);
}

/// v0.52.0: project-mode Python modules share one runtime module
/// (`src/__qrt.rs`), so QVal/QFlask/QSqlConn/... keep one type identity.
/// flask_notes now builds with 0 stub modules, 0 translator stubs and all 7
/// cross-module links linked (v0.51.0 had 1 linked / 6 stub).
#[test]
fn flask_notes_project_build_shared_runtime() {
    let app_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/apps/flask_notes");
    let out_dir = temp_dir("flask_notes_shared");
    let out = Command::new(bin())
        .arg("build")
        .arg(&app_dir)
        .arg("-o")
        .arg(&out_dir)
        .arg("--lenient")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "qantara build failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let report = fs::read_to_string(out_dir.join("report.json")).unwrap();
    assert!(report.contains("\"converted\": 7"), "report: {}", report);
    assert!(report.contains("\"skipped\": 5"), "report: {}", report);
    assert!(report.contains("\"error\": 0"), "report: {}", report);
    assert!(report.contains("\"stubs\": 0"), "report: {}", report);
    assert!(report.contains("\"third_party\": 0"), "report: {}", report);
    assert!(
        !report.contains("\"status\": \"stub\""),
        "no link may stay a stub: {}",
        report
    );
    assert_eq!(
        report.matches("\"status\": \"linked\"").count(),
        7,
        "all 7 cross-module links must be linked: {}",
        report
    );
    for sym in [
        "get_connection",
        "create_app",
        "init_tables",
        "init_db",
        "register_routes",
    ] {
        assert!(
            report.contains(&format!("\"symbol\": \"{}\"", sym)),
            "missing link for {}: {}",
            sym,
            report
        );
    }

    // The shared runtime module exists once and exposes its types publicly.
    let rt = fs::read_to_string(out_dir.join("src/__qrt.rs")).unwrap();
    assert!(rt.contains("pub enum QVal"), "shared runtime must pubify QVal");
    assert!(rt.contains("pub struct QFlask"), "shared runtime must pubify QFlask");
    assert!(rt.contains("pub struct QSqlConn"), "shared runtime must pubify QSqlConn");
    assert!(rt.contains("pub fn __qantara_shim"), "shared runtime must pubify shims");

    // Modules import the shared runtime instead of embedding their own copy.
    let routes = fs::read_to_string(out_dir.join("src/py/app_routes.rs")).unwrap();
    assert!(routes.contains("use crate::__qrt::*;"), "routes must import shared runtime");
    assert!(!routes.contains("enum QVal"), "module must not define its own QVal");
    assert!(!routes.contains("struct QSqlConn"), "module must not define its own QSqlConn");
    let db = fs::read_to_string(out_dir.join("src/py/app_db.rs")).unwrap();
    assert!(db.contains("pub fn get_connection() -> Rc<RefCell<QSqlConn>>"), "db: {}", db);
    let main_mod = fs::read_to_string(out_dir.join("src/main.rs")).unwrap();
    assert!(main_mod.contains("mod __qrt;"), "main.rs must declare __qrt");
}

/// v0.52.0: the MULTI-MODULE converted flask_notes app runs end to end:
/// cargo build (rusqlite bundled), server starts, GET/POST + flash validation
/// work across linked modules (db -> tables -> routes <- app factory -> main).
#[test]
fn flask_notes_multi_module_runs_end_to_end() {
    let app_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/apps/flask_notes");
    let dir = temp_dir("flask_notes_multirun");
    let proj = dir.join("proj");
    copy_dir(&app_dir, &proj);
    let port = free_port();
    let main_py = fs::read_to_string(proj.join("main.py")).unwrap();
    let main_py = main_py.replace("port=5000", &format!("port={}", port));
    write(&proj.join("main.py"), &main_py);

    let out_dir = dir.join("out");
    let out = Command::new(bin())
        .arg("build")
        .arg(&proj)
        .arg("-o")
        .arg(&out_dir)
        .arg("--lenient")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "qantara build failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let report = fs::read_to_string(out_dir.join("report.json")).unwrap();
    assert!(report.contains("\"converted\": 7"), "report: {}", report);
    assert!(report.contains("\"stubs\": 0"), "report: {}", report);
    assert!(!report.contains("\"status\": \"stub\""), "report: {}", report);

    let target = dir.join("target");
    let name = cargo_name(&out_dir);
    let build = Command::new(cargo_cmd())
        .arg("build")
        .current_dir(&out_dir)
        .env("CARGO_TARGET_DIR", &target)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "cargo build failed:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let exe = target.join("debug").join(&name);
    let mut child = Command::new(&exe)
        .current_dir(&proj)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    wait_port(port, &mut child, "flask_notes multi-module server");
    let (h, b) = http(port, "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "headers: {}", h);
    assert!(b.contains("<h1>Notes</h1>"), "body: {}", b);
    assert!(b.contains("No notes yet."), "body: {}", b);

    let form = "title=First+note&content=Body+text";
    let req = format!(
        "POST /notes HTTP/1.1\r\nHost: x\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        form.len(),
        form
    );
    let (h2, _) = http(port, &req);
    assert!(h2.starts_with("HTTP/1.1 302"), "headers: {}", h2);
    assert!(h2.to_ascii_lowercase().contains("location: /"), "headers: {}", h2);
    let (_, b2) = http(port, "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert!(b2.contains("<h3>First note</h3>"), "body: {}", b2);
    assert!(b2.contains("<p>Body text</p>"), "body: {}", b2);
    assert!(b2.contains("Note created successfully."), "body: {}", b2);

    let empty = "title=&content=";
    let req3 = format!(
        "POST /notes HTTP/1.1\r\nHost: x\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        empty.len(),
        empty
    );
    let (h3, _) = http(port, &req3);
    assert!(h3.starts_with("HTTP/1.1 302"), "headers: {}", h3);
    let (_, b3) = http(port, "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert!(b3.contains("Title and content are required."), "body: {}", b3);

    let _ = child.kill();
    let _ = child.wait();
}

/// v0.52.0: a function taking/returning Any (QVal) links across two Python
/// modules and runs; in v0.51.0 QVal was not linkable so the call stayed a stub.
#[test]
fn qval_cross_module_link_runs() {
    let dir = temp_dir("qval_link");
    let proj = dir.join("proj");
    write(
        &proj.join("lib_mod.py"),
        "from typing import Any\n\ndef echo(x: Any) -> Any:\n    return x\n",
    );
    write(
        &proj.join("main.py"),
        "from lib_mod import echo\n\nif __name__ == \"__main__\":\n    print(echo(42))\n",
    );
    let out_dir = dir.join("out");
    let out = Command::new(bin())
        .arg("build")
        .arg(&proj)
        .arg("-o")
        .arg(&out_dir)
        .arg("--lenient")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "qantara build failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let report = fs::read_to_string(out_dir.join("report.json")).unwrap();
    assert!(
        report.contains("\"symbol\": \"echo\"") && report.contains("\"status\": \"linked\""),
        "echo must link across modules: {}",
        report
    );
    let rt = fs::read_to_string(out_dir.join("src/__qrt.rs")).unwrap();
    assert!(rt.contains("pub enum QVal"), "shared runtime must have QVal");
    let run = Command::new(cargo_cmd())
        .arg("run")
        .arg("--quiet")
        .current_dir(&out_dir)
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "cargo run failed:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "42");
}
