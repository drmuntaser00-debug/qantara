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

#[test]
fn diagnostics_text_block_has_code_column_caret_and_help() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--check")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"x = \"abc\n").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("error[E001]"), "got: {}", text);
    assert!(text.contains("line 1"), "got: {}", text);
    assert!(text.contains("column "), "got: {}", text);
    assert!(text.contains("-->"), "got: {}", text);
    assert!(text.contains("^"), "got: {}", text);
    assert!(text.contains("help:"), "got: {}", text);
    assert!(text.contains("x = \"abc"), "got: {}", text);
}

#[test]
fn json_diagnostics_emit_one_object_per_error() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--check")
        .arg("--json-diagnostics")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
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
    let line = text.trim();
    assert!(line.starts_with('{') && line.ends_with('}'), "got: {}", line);
    let v = qantara::json::parse_json(line).expect("diagnostic JSON parses");
    assert_eq!(v.get("code").and_then(|x| x.as_str()), Some("E001"));
    assert_eq!(
        v.get("line").cloned(),
        Some(qantara::json::Json::Num(2.0))
    );
    assert!(v.get("column").is_some());
    assert!(v.get("message").and_then(|x| x.as_str()).is_some());
    assert!(v.get("source_line").and_then(|x| x.as_str()).is_some());
}

#[test]
fn diagnostics_code_for_unsupported_and_type_errors() {
    // Unsupported feature -> E010 (conversion, not just parsing).
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--json-diagnostics")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"import numpy\n").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    let v = qantara::json::parse_json(text.trim()).expect("diagnostic JSON parses");
    assert_eq!(v.get("code").and_then(|x| x.as_str()), Some("E010"));

    // Unknown variable -> E020, located at the variable in the source.
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--json-diagnostics")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"x = 1\nprint(nope)\n").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    let v = qantara::json::parse_json(text.trim()).expect("diagnostic JSON parses");
    assert_eq!(v.get("code").and_then(|x| x.as_str()), Some("E020"));
    assert_eq!(
        v.get("line").cloned(),
        Some(qantara::json::Json::Num(2.0))
    );
    assert_eq!(
        v.get("column").cloned(),
        Some(qantara::json::Json::Num(7.0))
    );
}

#[test]
fn tiny_program_emits_small_source_without_unused_helpers() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"print(1)\n").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.len() < 5 * 1024,
        "generated source is {} bytes, expected under 5KB",
        text.len()
    );
    assert!(text.contains("fn main()"), "missing main");
    assert!(text.contains("fn __qrepr"), "used helper missing");
    assert!(!text.contains("__qcsv_read"), "unused csv helper leaked");
    assert!(!text.contains("QDate"), "unused date helper leaked");
}

#[test]
fn chained_helpers_are_selected_transitively() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"d = {\"a\": [1]}\nprint(d)\n").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("fn __qrepr"), "missing __qrepr");
    assert!(
        text.contains("fn __qrepr_str"),
        "missing transitive __qrepr_str"
    );
    assert!(text.contains("impl QRepr for String"), "missing String impl");
    assert!(!text.contains("__qcsv_read"), "unused csv helper leaked");
}


#[test]
fn multiple_parse_errors_are_reported_together() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--check")
        .arg("--json-diagnostics")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"x = 1\nif True\nglobal x\n").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 2, "expected two diagnostics, got: {}", text);
    let v1 = qantara::json::parse_json(lines[0]).expect("diag 1 JSON");
    let v2 = qantara::json::parse_json(lines[1]).expect("diag 2 JSON");
    assert_eq!(v1.get("code").and_then(|x| x.as_str()), Some("E001"));
    assert_eq!(v1.get("line").cloned(), Some(qantara::json::Json::Num(2.0)));
    assert_eq!(v2.get("code").and_then(|x| x.as_str()), Some("E010"));
    assert_eq!(v2.get("line").cloned(), Some(qantara::json::Json::Num(3.0)));
}

#[test]
fn conversion_with_errors_emits_no_partial_rust() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"x = 1\nif True\nglobal x\n").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty(), "no partial Rust should be emitted");
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("line 2"), "got: {}", text);
    assert!(text.contains("line 3"), "got: {}", text);
}

#[test]
fn optimizer_folds_constants_and_no_optimize_keeps_expression() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"print(2 + 3)\n").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains('5'), "folded constant missing: {}", text);
    assert!(
        !text.contains("__qadd"),
        "optimizer should fold 2 + 3 completely: {}",
        text
    );

    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--no-optimize")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"print(2 + 3)\n").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("__qadd"),
        "--no-optimize should keep the runtime add: {}",
        text
    );
}

#[test]
fn optimizer_flag_accepts_off_and_basic_values() {
    for (arg, expect_fold) in [("--optimize=off", false), ("--optimize=basic", true)] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
            .arg(arg)
            .arg("-")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        {
            let stdin = child.stdin.as_mut().unwrap();
            stdin.write_all(b"print(2 + 3)\n").unwrap();
        }
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{} failed", arg);
        let text = String::from_utf8_lossy(&out.stdout);
        if expect_fold {
            assert!(!text.contains("__qadd"), "expected folding for {}", arg);
        } else {
            assert!(text.contains("__qadd"), "expected no folding for {}", arg);
        }
    }
    let out = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--optimize=bogus")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
        .wait_with_output()
        .unwrap();
    assert!(!out.status.success());
}
