//! Tests for the TypeScript frontend (v0.27.0).
//!
//! Every `fixtures_ts/*.ts` file is translated to Rust, compiled with rustc,
//! run, and its stdout compared byte-for-byte with `node` running the source
//! after types are stripped to plain JavaScript. When node is not installed
//! the comparison test skips gracefully with a clear message.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures_ts")
}

fn node_available() -> bool {
    Command::new("node")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn rustc_build(name: &str, tmp: &Path, rust: &str) -> PathBuf {
    let rs_path = tmp.join(format!("{}.rs", name));
    let bin_path = tmp.join(name);
    fs::write(&rs_path, rust).unwrap();
    let rc = Command::new("rustc")
        .arg("--edition=2021")
        .arg(&rs_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("rustc is required for the TS fixture tests");
    assert!(
        rc.status.success(),
        "{}: rustc failed:\n{}\n--- generated ---\n{}",
        name,
        String::from_utf8_lossy(&rc.stderr),
        rust
    );
    bin_path
}

#[test]
fn ts_fixtures_match_node() {
    let dir = fixture_dir();
    let mut entries: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("fixtures_ts folder")
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.extension()
                .map(|x| x == "ts" || x == "mts")
                .unwrap_or(false)
        })
        .collect();
    entries.sort();
    assert!(!entries.is_empty(), "no TS fixtures found");
    if !node_available() {
        eprintln!(
            "SKIP ts_fixtures_match_node: node not found in PATH ({} fixtures not compared); install Node.js to run them",
            entries.len()
        );
        return;
    }
    let tmp = std::env::temp_dir().join(format!("qantara_ts_test_{}", std::process::id()));
    fs::create_dir_all(&tmp).unwrap();
    for ts in entries {
        let name = ts.file_stem().unwrap().to_string_lossy().to_string();
        let src = fs::read_to_string(&ts).unwrap();
        let rust = qantara::js::convert_ts(&src)
            .unwrap_or_else(|e| panic!("{}: TS convert failed: {}", name, e));
        let stripped = qantara::js::strip_types(&src)
            .unwrap_or_else(|e| panic!("{}: strip_types failed: {}", name, e));
        let js_path = tmp.join(format!("ts_{}.js", name));
        fs::write(&js_path, &stripped).unwrap();
        let bin_path = rustc_build(&format!("ts_{}", name), &tmp, &rust);
        let node_out = Command::new("node")
            .arg(&js_path)
            .current_dir(&tmp)
            .output()
            .expect("node is available");
        assert!(
            node_out.status.success(),
            "{}: node failed: {}\n--- stripped ---\n{}",
            name,
            String::from_utf8_lossy(&node_out.stderr),
            stripped
        );
        let rs_out = Command::new(&bin_path).current_dir(&tmp).output().unwrap();
        assert!(
            rs_out.status.success(),
            "{}: rust binary failed:\n{}\n--- generated ---\n{}",
            name,
            String::from_utf8_lossy(&rs_out.stderr),
            rust
        );
        assert_eq!(
            String::from_utf8_lossy(&rs_out.stdout),
            String::from_utf8_lossy(&node_out.stdout),
            "{}: output differs from node\n--- stripped ---\n{}\n--- generated ---\n{}",
            name,
            stripped,
            rust
        );
    }
}

#[test]
fn ts_convert_produces_standalone_rust() {
    let rust = qantara::js::convert_ts("let x: number = 2;\nconsole.log(x + 3);\n").unwrap();
    assert!(rust.contains("fn main()"), "no main");
    assert!(rust.contains("enum JsVal"), "runtime enum missing");
    assert!(rust.contains("js_log"), "console.log helper missing");
    assert!(
        rust.starts_with("#![allow("),
        "generated file should open with an allow attribute"
    );
}

#[test]
fn ts_strip_types_outputs_plain_js() {
    let src = "interface A { a: string; }\ntype B = number | string;\nlet x: number = 1;\nconst f = (n: number): number => n + x;\nconsole.log(f(2) as number);\n";
    let js = qantara::js::strip_types(src).unwrap();
    assert!(!js.contains("interface"), "got: {}", js);
    assert!(!js.contains("type B"), "got: {}", js);
    assert!(!js.contains(": number"), "got: {}", js);
    assert!(js.contains("let x ="), "got: {}", js);
    assert!(js.contains("console.log("), "got: {}", js);
}

#[test]
fn ts_check_reports_line_and_column() {
    let err = qantara::js::check_ts("let x: number = 1;\nlet y: number = ;\n").unwrap_err();
    assert!(err.contains("line 2:17:"), "got: {}", err);
    let err2 = qantara::js::check_ts("interface A { a: string }\nlet = 5;\n").unwrap_err();
    assert!(err2.contains("line 2:5:"), "got: {}", err2);
    assert!(qantara::js::check_ts("const s: string = \"ok\";\nconsole.log(s);\n").is_ok());
    // Plain JS files still accept the same source too.
    assert!(qantara::js::check_ts("const f = x => x + 1;\nconsole.log(f(2));\n").is_ok());
}

#[test]
fn ts_convert_rejects_unsupported_features() {
    assert!(qantara::js::convert_ts("enum E { A = foo() }\n").is_err());
    assert!(qantara::js::convert_ts("import x from 'y';\n").is_err());
    let err = qantara::js::convert_ts("console.log(Math.random());\n").unwrap_err();
    assert!(err.contains("Math.random"), "got: {}", err);
    let err = qantara::js::convert_ts("console.log(unknownFn(1));\n").unwrap_err();
    assert!(err.contains("unknown function 'unknownFn'"), "got: {}", err);
}

#[test]
fn ts_v027_supports_new_features() {
    assert!(qantara::js::convert_ts(
        "class A { get x(): number { return 1; } set x(v: number) { this.y = v; } }\n"
    )
    .is_ok());
    assert!(qantara::js::convert_ts(
        "let f = function(a: number): number { return a + 1; };\nconsole.log(f(1));\n"
    )
    .is_ok());
    assert!(qantara::js::convert_ts(
        "let a: number = 5;\nlet b: number = (a & 3) | (1 << 2);\nconsole.log(b, ~a);\n"
    )
    .is_ok());
    assert!(qantara::js::convert_ts(
        "const g = ({ a, b }: { a: number; b: number }, k: number = 1): number => (a + b) * k;\nconsole.log(g({ a: 1, b: 2 }));\n"
    )
    .is_ok());
    assert!(qantara::js::convert_ts(
        "const o = { a: 1 };\nconsole.log(o instanceof Array, Object.keys(o));\n"
    )
    .is_ok());
}

#[test]
fn ts_v026_supports_new_features() {
    assert!(qantara::js::convert_ts(
        "let x: number = 1;\nconst s: string = \"a\";\nlet b: boolean = true;\n"
    )
    .is_ok());
    assert!(qantara::js::convert_ts(
        "interface User { name: string; age?: number; }\ntype Id = number | string;\nconst u: User = { name: \"a\" };\nconsole.log(u.name);\n"
    )
    .is_ok());
    assert!(qantara::js::convert_ts(
        "function f(a: number, b: string): boolean { return a > 0; }\nconsole.log(f(1, \"x\"));\n"
    )
    .is_ok());
    assert!(qantara::js::convert_ts(
        "class A { private x: number = 1; readonly y: string = \"a\"; constructor(public z: number) { this.x = z; } get(): number { return this.x; } }\nconsole.log(new A(2).get());\n"
    )
    .is_ok());
    assert!(qantara::js::convert_ts(
        "function id<T>(x: T): T { return x; }\nconst wrap = <T>(x: T): T => x;\nconsole.log(id(1), wrap(\"a\"));\n"
    )
    .is_ok());
    assert!(qantara::js::convert_ts(
        "function greet(name: string, punct?: string): string { return name; }\nconsole.log(greet(\"a\"));\n"
    )
    .is_ok());
    assert!(qantara::js::convert_ts(
        "enum Color { Red = \"R\", Green = \"G\" }\nenum Level { Low, High = 5 }\nconsole.log(Color.Red, Level.Low, Level.High);\n"
    )
    .is_ok());
    assert!(qantara::js::convert_ts(
        "const v = ({ a: 1 } as any).a!;\nconsole.log(v);\n"
    )
    .is_ok());
    assert!(qantara::js::convert_ts(
        "class A { value: number = 1; }\nclass B extends A { show(): number { return this.value; } }\nconsole.log(new B().show());\n"
    )
    .is_ok());
}

#[test]
fn ts_cli_autodetects_extension_and_uses_lang_override() {
    let dir = std::env::temp_dir().join(format!("qantara_ts_cli_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let ts_path = dir.join("prog.ts");
    fs::write(&ts_path, "const x: number = 2;\nconsole.log(x * 21);\n").unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg(&ts_path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("fn main()"), "got: {}", text);
    assert!(text.contains("js_log"), "got: {}", text);

    let chk = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--check")
        .arg(&ts_path)
        .output()
        .unwrap();
    assert!(chk.status.success());
    assert_eq!(String::from_utf8_lossy(&chk.stdout).trim(), "ok");

    // --lang js forces the plain JavaScript parser, which rejects type annotations.
    let forced_js = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--check")
        .arg("--lang")
        .arg("js")
        .arg(&ts_path)
        .output()
        .unwrap();
    assert!(!forced_js.status.success());

    let forced_ts = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--check")
        .arg("--lang")
        .arg("ts")
        .arg(&ts_path)
        .output()
        .unwrap();
    assert!(forced_ts.status.success());
}

#[test]
fn ts_cli_reads_ts_from_stdin_with_lang_flag() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--lang=ts")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"const x: number = 1;\nconsole.log(x + 2);\n").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("fn main()"));
}

#[test]
fn ts_diagnostics_json_has_line_and_column() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--check")
        .arg("--json-diagnostics")
        .arg("--lang")
        .arg("ts")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"let x: number = ;\n").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("\"line\":1"), "got: {}", text);
    assert!(text.contains("\"column\":17"), "got: {}", text);
}

#[test]
fn ts_mcp_tools_accept_ts_by_filename_or_lang() {
    let convert_src = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"convert","arguments":{"source":"const x: number = 1;\nconsole.log(x + 2);\n","filename":"prog.ts"}}}"#;
    let reply = qantara::mcp::handle_message(convert_src).unwrap();
    assert!(reply.contains("\"isError\":false"), "got: {}", reply);
    assert!(reply.contains("fn main()"), "got: {}", reply);
    assert!(reply.contains("js_log"), "got: {}", reply);

    let check = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"check","arguments":{"source":"const x: number = 1;\n","lang":"ts"}}}"#;
    let reply2 = qantara::mcp::handle_message(check).unwrap();
    assert!(reply2.contains("\"isError\":false"), "got: {}", reply2);
    assert!(reply2.contains("\"text\":\"ok\""), "got: {}", reply2);

    let bad = r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"check","arguments":{"source":"let x: number = ;\n","lang":"ts"}}}"#;
    let reply3 = qantara::mcp::handle_message(bad).unwrap();
    assert!(reply3.contains("\"isError\":true"), "got: {}", reply3);
    assert!(reply3.contains("line 1:17:"), "got: {}", reply3);

    let verify = r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"verify","arguments":{"source":"const x: number = 21;\nconsole.log(x * 2);\n","filename":"prog.ts","expected_stdout":"42\n"}}}"#;
    let reply4 = qantara::mcp::handle_message(verify).unwrap();
    assert!(reply4.contains("\"isError\":false"), "got: {}", reply4);
    assert!(reply4.contains("\\\"compiled\\\":true"), "got: {}", reply4);
    assert!(reply4.contains("\\\"output_match\\\":true"), "got: {}", reply4);
}
