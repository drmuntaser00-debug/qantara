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

fn run_qantara(args: &[&str], stdin: &str) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let std_in = child.stdin.as_mut().unwrap();
        std_in.write_all(stdin.as_bytes()).unwrap();
    }
    child.wait_with_output().unwrap()
}

#[test]
fn semantic_errors_are_collected_with_line_column_and_codes() {
    let src = "x = 1\ny = x + missing_name\ncount = [1]\ncount = \"two\"\nz = unknown_fn(1)\n";
    let out = run_qantara(&["--json-diagnostics", "-"], src);
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 3, "expected 3 diagnostics, got: {}", text);
    let diags: Vec<qantara::json::Json> = lines
        .iter()
        .map(|l| qantara::json::parse_json(l).expect("diagnostic JSON parses"))
        .collect();
    assert_eq!(diags[0].get("code").and_then(|x| x.as_str()), Some("E020"));
    assert_eq!(diags[0].get("line").cloned(), Some(qantara::json::Json::Num(2.0)));
    assert_eq!(diags[0].get("column").cloned(), Some(qantara::json::Json::Num(9.0)));
    assert!(diags[0]
        .get("message")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .contains("unknown variable"));
    assert_eq!(diags[1].get("code").and_then(|x| x.as_str()), Some("E020"));
    assert_eq!(diags[1].get("line").cloned(), Some(qantara::json::Json::Num(4.0)));
    assert_eq!(diags[1].get("column").cloned(), Some(qantara::json::Json::Num(1.0)));
    assert!(diags[1]
        .get("message")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .contains("changes type"));
    assert_eq!(diags[2].get("code").and_then(|x| x.as_str()), Some("E020"));
    assert_eq!(diags[2].get("line").cloned(), Some(qantara::json::Json::Num(5.0)));
    assert_eq!(diags[2].get("column").cloned(), Some(qantara::json::Json::Num(5.0)));
    assert!(diags[2]
        .get("message")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .contains("unknown function"));
}

#[test]
fn unknown_variable_has_did_you_mean_help() {
    let src = "total = 10\nprint(totl)\n";
    let out = run_qantara(&["--json-diagnostics", "-"], src);
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    let v = qantara::json::parse_json(text.trim()).expect("diagnostic JSON parses");
    let help = v.get("help").and_then(|x| x.as_str()).unwrap_or("");
    assert!(
        help.contains("did you mean 'total'"),
        "expected did-you-mean help, got: {}",
        text
    );
}

#[test]
fn json_diagnostics_include_caret_and_notes_fields() {
    let src = "x = \"abc\n";
    let out = run_qantara(&["--check", "--json-diagnostics", "-"], src);
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    let v = qantara::json::parse_json(text.trim()).expect("diagnostic JSON parses");
    assert_eq!(v.get("code").and_then(|x| x.as_str()), Some("E001"));
    assert_eq!(v.get("line").cloned(), Some(qantara::json::Json::Num(1.0)));
    assert_eq!(v.get("column").cloned(), Some(qantara::json::Json::Num(5.0)));
    let end_col = match v.get("end_column") {
        Some(qantara::json::Json::Num(n)) => *n,
        other => panic!("missing end_column: {:?}", other),
    };
    assert!(end_col >= 5.0, "end_column should cover the token");
    let caret = v.get("caret").and_then(|x| x.as_str()).unwrap_or("");
    assert!(caret.contains('^'), "caret missing: {}", text);
    assert!(
        matches!(v.get("notes"), Some(qantara::json::Json::Arr(_))),
        "notes should be an array: {}",
        text
    );
}

#[test]
fn max_errors_caps_collected_diagnostics() {
    let src = "print(nope1)\nprint(nope2)\nprint(nope3)\nprint(nope4)\nprint(nope5)\n";
    let out = run_qantara(&["--json-diagnostics", "--max-errors", "2", "-"], src);
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 2, "expected 2 diagnostics capped, got: {}", text);

    let out = run_qantara(&["--max-errors=2", "-"], src);
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("2 errors"), "summary line missing: {}", text);
}

#[test]
fn quiet_mode_is_compact_and_silences_ok() {
    let out = run_qantara(&["--check", "--quiet", "-"], "x = 1\nprint(x)\n");
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.trim().is_empty(), "quiet check should print nothing: {}", text);

    let out = run_qantara(&["--quiet", "-"], "x = \"abc\n");
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("error[E001]"), "got: {}", text);
    assert!(!text.contains("-->"), "quiet mode should skip the snippet: {}", text);
    assert!(!text.contains('\x1b'), "no ANSI codes when piped: {}", text);
}

#[test]
fn parser_errors_have_column_info() {
    let src = "@nope\ndef f():\n    pass\n";
    let out = run_qantara(&["--check", "--json-diagnostics", "-"], src);
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    let v = qantara::json::parse_json(text.trim()).expect("diagnostic JSON parses");
    assert_eq!(v.get("code").and_then(|x| x.as_str()), Some("E010"));
    assert_eq!(v.get("line").cloned(), Some(qantara::json::Json::Num(1.0)));
    assert_eq!(v.get("column").cloned(), Some(qantara::json::Json::Num(1.0)));
    let help = v.get("help").and_then(|x| x.as_str()).unwrap_or("");
    assert!(
        help.contains("@staticmethod") && help.contains("@dataclass"),
        "decorator help missing: {}",
        text
    );
    assert!(!text.contains('\x1b'), "no ANSI codes in piped JSON output: {}", text);
}


#[test]
fn lenient_mode_stubs_unsupported_function_and_warns() {
    let src = "def add(a, b):\n    return a + b\n\ndef broken(x):\n    x = 1\n    x = \"two\"\n    return x\n\nprint(add(2, 3))\n";
    let strict = run_qantara(&["-"], src);
    assert!(!strict.status.success(), "strict mode should refuse the file");
    let out = run_qantara(&["--lenient", "-"], src);
    assert!(
        out.status.success(),
        "lenient mode should succeed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rust = String::from_utf8_lossy(&out.stdout);
    assert!(
        rust.contains("NotImplementedError: qantara could not translate function broken"),
        "panic stub message missing: {}",
        rust
    );
    assert!(rust.contains("fn broken("), "stub signature missing: {}", rust);
    assert!(rust.contains("fn add("), "good function missing: {}", rust);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("warning[E010]"), "warning code missing: {}", err);
    assert!(err.contains("broken"), "warning should name the function: {}", err);
}

#[test]
fn lenient_mode_env_var_enables_stubs() {
    let src = "def broken(x):\n    x = 1\n    x = \"two\"\n    return x\nprint(1)\n";
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("-")
        .env("QANTARA_LENIENT", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(src.as_bytes()).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "QANTARA_LENIENT=1 should succeed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rust = String::from_utf8_lossy(&out.stdout);
    assert!(
        rust.contains("NotImplementedError: qantara could not translate function broken"),
        "stub missing: {}",
        rust
    );
}

#[test]
fn raw_rust_block_is_copied_and_rust_fn_is_skipped() {
    let src = "# qantara: rust-fn\ndef half(x):\n    return x // 2\n\n# qantara: raw-rust begin\nfn half(x: i64) -> i64 {\n    x / 2\n}\n# qantara: raw-rust end\n\nprint(half(10))\n";
    let out = run_qantara(&["-"], src);
    assert!(
        out.status.success(),
        "raw-rust program should convert: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rust = String::from_utf8_lossy(&out.stdout);
    assert!(
        rust.contains("fn half(x: i64) -> i64 {\n    x / 2\n}"),
        "raw rust block not copied verbatim: {}",
        rust
    );
    assert_eq!(
        rust.matches("fn half(").count(),
        1,
        "the Python def marked rust-fn should not be emitted: {}",
        rust
    );
}
