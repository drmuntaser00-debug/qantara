use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_qantara")
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, text).unwrap();
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qantara_v043_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn have(cmd: &str) -> bool {
    Command::new(cmd)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[test]
fn verify_call_compares_python_and_rust() {
    if !have("rustc") || !have("python3") {
        eprintln!("rustc or python3 missing; skipping verify --call test");
        return;
    }
    let dir = temp_dir("call_ok");
    let f = dir.join("calc.py");
    write(
        &f,
        "def add(a: int, b: int) -> int:\n    print(\"sum\", a + b)\n    return a + b\n",
    );
    let out = Command::new(bin())
        .arg("verify")
        .arg(&f)
        .arg("--call")
        .arg("add")
        .arg("--args")
        .arg("1,2")
        .output()
        .unwrap();
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "verify --call failed: {}\n{}", s, String::from_utf8_lossy(&out.stderr));
    assert!(s.contains("\"output_match\":true"), "missing match: {}", s);
    assert!(s.contains("\"ok\":true"), "ok not true: {}", s);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn verify_call_empty_output_fails() {
    if !have("rustc") || !have("python3") {
        return;
    }
    let dir = temp_dir("call_empty");
    let f = dir.join("noop.py");
    write(&f, "def nothing() -> None:\n    pass\n");
    let out = Command::new(bin())
        .arg("verify")
        .arg(&f)
        .arg("--call")
        .arg("nothing")
        .output()
        .unwrap();
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(!out.status.success(), "empty call output should fail: {}", s);
    assert!(s.contains("\"empty_output\":true"), "missing empty_output: {}", s);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn verify_call_rejects_wrong_arity_and_unknown_function() {
    if !have("rustc") || !have("python3") {
        return;
    }
    let dir = temp_dir("call_arity");
    let f = dir.join("calc.py");
    write(&f, "def add(a: int, b: int) -> int:\n    return a + b\n");
    let out = Command::new(bin())
        .arg("verify")
        .arg(&f)
        .arg("--call")
        .arg("add")
        .arg("--args")
        .arg("1")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("takes 2 argument"));
    let out2 = Command::new(bin())
        .arg("verify")
        .arg(&f)
        .arg("--call")
        .arg("missing_fn")
        .output()
        .unwrap();
    assert!(!out2.status.success());
    assert!(String::from_utf8_lossy(&out2.stdout).contains("not found in the translated Rust"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn http_server_is_refused_clearly() {
    let dir = temp_dir("http_refused");
    let f = dir.join("srv.py");
    write(&f, "from http.server import BaseHTTPRequestHandler\nprint(1)\n");
    let out = Command::new(bin()).arg(&f).output().unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("http.server") && err.contains("not supported"), "stderr: {}", err);
    let lenient = Command::new(bin()).arg(&f).arg("--lenient").output().unwrap();
    let lerr = String::from_utf8_lossy(&lenient.stderr);
    assert!(lerr.contains("http.server") && err.contains("not supported"), "lenient stderr: {}", lerr);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sqlite_and_urllib_projects_add_dependencies_and_emit_shim_calls() {
    let dir = temp_dir("deps");
    let src = dir.join("app");
    write(
        &src.join("app.py"),
        "import sqlite3\n\ndef init(path: str) -> None:\n    conn = sqlite3.connect(path)\n    conn.execute(\"CREATE TABLE IF NOT EXISTS t (a INTEGER)\")\n    conn.execute(\"INSERT INTO t VALUES (?)\", [1])\n    conn.commit()\n    cur = conn.execute(\"SELECT a FROM t\")\n    rows = cur.fetchall()\n    print(len(rows))\n",
    );
    write(
        &src.join("fetch.py"),
        "import urllib.request\n\ndef grab(url: str) -> None:\n    resp = urllib.request.urlopen(url, timeout=5)\n    print(resp.status)\n    print(len(resp.read()))\n",
    );
    let out_dir = dir.join("out");
    let out = Command::new(bin())
        .arg("build")
        .arg(&src)
        .arg("-o")
        .arg(&out_dir)
        .arg("--lenient")
        .output()
        .unwrap();
    assert!(out.status.success(), "build failed: {}", String::from_utf8_lossy(&out.stderr));
    let cargo = fs::read_to_string(out_dir.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("rusqlite"), "Cargo.toml missing rusqlite: {}", cargo);
    assert!(cargo.contains("ureq"), "Cargo.toml missing ureq: {}", cargo);
    let rs = fs::read_to_string(out_dir.join("src").join("py").join("app.rs")).unwrap();
    assert!(rs.contains("__qsql_connect"), "missing __qsql_connect");
    assert!(rs.contains("__qsql_execute"), "missing __qsql_execute");
    let rs2 = fs::read_to_string(out_dir.join("src").join("py").join("fetch.rs")).unwrap();
    assert!(rs2.contains("__qurlopen"), "missing __qurlopen");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn project_links_namespace_package_and_unique_stem() {
    let dir = temp_dir("links_v043");
    let src = dir.join("proj");
    write(&src.join("pkg").join("util.py"), "def twice(n: int) -> int:\n    return n * 2\n");
    write(
        &src.join("pkg").join("app.py"),
        "from .util import twice\n\nprint(twice(21))\n",
    );
    write(&src.join("deep").join("stack.py"), "def helper(x: int) -> int:\n    return x + 1\n");
    write(&src.join("root.py"), "from stack import helper\n\nprint(helper(1))\n");
    let out_dir = dir.join("out");
    let out = Command::new(bin())
        .arg("build")
        .arg(&src)
        .arg("-o")
        .arg(&out_dir)
        .arg("--lenient")
        .output()
        .unwrap();
    assert!(out.status.success(), "build failed: {}", String::from_utf8_lossy(&out.stderr));
    let report = fs::read_to_string(out_dir.join("report.json")).unwrap();
    assert!(
        report.contains("\"symbol\": \"twice\"") && report.contains("\"status\": \"linked\""),
        "twice link not linked: {}",
        report
    );
    assert!(report.contains("\"symbol\": \"helper\""), "unique stem helper link missing: {}", report);
    let root_rs = fs::read_to_string(out_dir.join("src").join("py").join("root.rs")).unwrap();
    assert!(root_rs.contains("deep_stack::helper"), "helper not rewritten: {}", root_rs);
    let _ = fs::remove_dir_all(&dir);
}
