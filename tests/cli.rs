use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn version_flag_prints_version() {
    let out = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains(env!("CARGO_PKG_VERSION")), "got: {}", text);
}

#[test]
fn help_flag_prints_usage() {
    let out = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("USAGE"), "got: {}", text);
}

#[test]
fn reads_stdin_with_dash() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"x = 1\nprint(x + 2)\n").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("fn main()"), "got: {}", text);
    assert!(text.contains("println!"), "got: {}", text);
}

#[test]
fn check_flag_accepts_valid_code() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--check")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"x = 1\nprint(x)\n").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.trim() == "ok", "got: {}", text);
}

#[test]
fn check_flag_reports_error_with_line() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--check")
        .arg("-")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"x = 1\ny = (2 +\n").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("line 2"), "expected a line number, got: {}", text);
}

#[test]
fn emit_dir_writes_cargo_project() {
    let dir = std::env::temp_dir().join(format!("qantara_emit_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--emit-dir")
        .arg(&dir)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"print(1 + 2)\n").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let cargo = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("qantara_app"));
    let main_rs = std::fs::read_to_string(dir.join("src").join("main.rs")).unwrap();
    assert!(main_rs.contains("println!"));
}
