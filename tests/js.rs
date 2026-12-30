//! Tests for the JavaScript frontend (v0.27.0).
//!
//! Every `fixtures_js/*.js` file is translated to Rust, compiled with rustc,
//! run, and its stdout compared byte-for-byte with `node <file>`. When node
//! is not installed the comparison test skips gracefully with a clear message.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures_js")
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
        .expect("rustc is required for the JS fixture tests");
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
fn js_fixtures_match_node() {
    let dir = fixture_dir();
    let mut entries: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("fixtures_js folder")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().map(|x| x == "js").unwrap_or(false))
        .collect();
    entries.sort();
    assert!(!entries.is_empty(), "no JS fixtures found");
    if !node_available() {
        eprintln!(
            "SKIP js_fixtures_match_node: node not found in PATH ({} fixtures not compared); install Node.js to run them",
            entries.len()
        );
        return;
    }
    let tmp = std::env::temp_dir().join(format!("qantara_js_test_{}", std::process::id()));
    fs::create_dir_all(&tmp).unwrap();
    for js in entries {
        let name = js.file_stem().unwrap().to_string_lossy().to_string();
        let src = fs::read_to_string(&js).unwrap();
        let rust = qantara::js::convert(&src)
            .unwrap_or_else(|e| panic!("{}: JS convert failed: {}", name, e));
        let bin_path = rustc_build(&format!("js_{}", name), &tmp, &rust);
        let node_out = Command::new("node")
            .arg(&js)
            .current_dir(&tmp)
            .output()
            .expect("node is available");
        assert!(
            node_out.status.success(),
            "{}: node failed: {}",
            name,
            String::from_utf8_lossy(&node_out.stderr)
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
            "{}: output differs from node\n--- generated ---\n{}",
            name,
            rust
        );
    }
}

#[test]
fn js_convert_produces_standalone_rust() {
    let rust = qantara::convert_js("let x = 2;\nconsole.log(x + 3);\n").unwrap();
    assert!(rust.contains("fn main()"), "no main");
    assert!(rust.contains("enum JsVal"), "runtime enum missing");
    assert!(rust.contains("js_log"), "console.log helper missing");
    assert!(rust.contains("js_add"), "addition helper missing");
    assert!(
        rust.starts_with("#![allow("),
        "generated file should open with an allow attribute"
    );
}

#[test]
fn js_check_reports_line_and_column() {
    let err = qantara::js::check("let x = 1;\nlet y = ;\n").unwrap_err();
    assert!(err.contains("line 2:9:"), "got: {}", err);
    let err2 = qantara::js::check("const = 5;\n").unwrap_err();
    assert!(err2.contains("line 1:7:"), "got: {}", err2);
    assert!(qantara::js::check("console.log(1 + 2);\n").is_ok());
}

#[test]
fn js_convert_rejects_unsupported_features() {
    assert!(qantara::js::convert("import x from 'y';\n").is_err());
    assert!(qantara::js::convert("let x = 1;\nvoid x;\n").is_err());
    let err = qantara::js::convert("console.log(Math.random());\n").unwrap_err();
    assert!(err.contains("Math.random"), "got: {}", err);
    assert!(err.contains("deterministic"), "got: {}", err);
    let err = qantara::js::convert("console.log(unknownFn(1));\n").unwrap_err();
    assert!(err.contains("unknown function 'unknownFn'"), "got: {}", err);
    assert!(err.contains("line 1:22:"), "got: {}", err);
    assert!(qantara::js::convert("let x = 1;\nlet y = x +;\n").is_err());
}

#[test]
fn js_v027_supports_new_features() {
    assert!(qantara::js::convert(
        "class A { constructor() { this.x = 1; } get x2() { return this.x * 2; } set x2(v) { this.x = v; } }\n"
    )
    .is_ok());
    assert!(qantara::js::convert(
        "const f = function(a) { return a + 1; };\nconsole.log(f(1));\n"
    )
    .is_ok());
    assert!(qantara::js::convert(
        "let x = 1;\nconsole.log(typeof x, x instanceof Array);\n"
    )
    .is_ok());
    assert!(qantara::js::convert(
        "const o = { a: 1 };\nfor (const k in o) { console.log(k); }\nlet n = 0;\ndo { n++; } while (n < 2);\nconsole.log(delete o.a);\n"
    )
    .is_ok());
    assert!(qantara::js::convert(
        "console.log(5 & 3, 5 | 2, 5 ^ 1, ~5, 1 << 3, 8 >> 1, -1 >>> 0);\n"
    )
    .is_ok());
    assert!(qantara::js::convert(
        "let total = 0;\nconst add = (n) => { total += n; };\nadd(2);\nconsole.log(total);\n"
    )
    .is_ok());
    assert!(qantara::js::convert(
        "const f = ({ a, b } = { a: 1, b: 2 }) => a + b;\nconsole.log(f(), f({ a: 2, b: 3 }));\n"
    )
    .is_ok());
    assert!(qantara::js::convert(
        "const a = [1, 2, 3];\nconsole.log(Object.keys({ a: 1 }), Array.from(a), a.splice(1, 1));\nconsole.log(Number.isInteger(2), (255).toString(16));\n"
    )
    .is_ok());
}

#[test]
fn js_v025_supports_new_features() {
    assert!(qantara::js::convert(
        "class A { constructor(x) { this.x = x; } get() { return this.x; } }\n"
    )
    .is_ok());
    assert!(qantara::js::convert("const f = x => x + 1;\nconsole.log([1, 2].map(f));\n").is_ok());
    assert!(qantara::js::convert("function f(a, ...rest) { return rest.length; }\n").is_ok());
    assert!(
        qantara::js::convert("let a = 1;\nswitch (a) { case 1: break; default: break; }\n").is_ok()
    );
    assert!(qantara::js::convert(
        "try { throw new Error('x'); } catch (e) { console.log(e.message); } finally { console.log('done'); }\n"
    )
    .is_ok());
    assert!(qantara::js::convert(
        "const [a, b] = [1, 2];\nconst { x } = { x: 1 };\nconst c = [...[1], 2];\nconst d = { ...{ a: 1 }, b: 2 };\n"
    )
    .is_ok());
    assert!(qantara::js::convert(
        "console.log(JSON.stringify({ a: 1 }), JSON.parse('{\"a\":1}').a);\n"
    )
    .is_ok());
}

#[test]
fn js_cli_autodetects_extension_and_uses_lang_override() {
    let dir = std::env::temp_dir().join(format!("qantara_js_cli_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let js_path = dir.join("prog.js");
    fs::write(&js_path, "const x = 2;\nconsole.log(x * 21);\n").unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg(&js_path)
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
        .arg(&js_path)
        .output()
        .unwrap();
    assert!(chk.status.success());
    assert_eq!(String::from_utf8_lossy(&chk.stdout).trim(), "ok");

    // --lang py forces the Python frontend, which rejects JS syntax.
    let forced = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--check")
        .arg("--lang")
        .arg("py")
        .arg(&js_path)
        .output()
        .unwrap();
    assert!(!forced.status.success());
}

#[test]
fn js_cli_reads_js_from_stdin_with_lang_flag() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--lang=js")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"console.log(1 + 2);\n").unwrap();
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
fn js_diagnostics_json_has_line_and_column() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--check")
        .arg("--json-diagnostics")
        .arg("--lang")
        .arg("js")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"let x = ;\n").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("\"line\":1"), "got: {}", text);
    assert!(text.contains("\"column\":9"), "got: {}", text);
}

#[test]
fn js_mcp_tools_accept_js_by_filename_or_lang() {
    let convert_src = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"convert","arguments":{"source":"console.log(1 + 2);\n","filename":"prog.js"}}}"#;
    let reply = qantara::mcp::handle_message(convert_src).unwrap();
    assert!(reply.contains("\"isError\":false"), "got: {}", reply);
    assert!(reply.contains("fn main()"), "got: {}", reply);
    assert!(reply.contains("js_log"), "got: {}", reply);

    let check = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"check","arguments":{"source":"console.log(1 + 2);\n","lang":"js"}}}"#;
    let reply2 = qantara::mcp::handle_message(check).unwrap();
    assert!(reply2.contains("\"isError\":false"), "got: {}", reply2);
    assert!(reply2.contains("\"text\":\"ok\""), "got: {}", reply2);

    let bad = r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"check","arguments":{"source":"let x = ;\n","lang":"js"}}}"#;
    let reply3 = qantara::mcp::handle_message(bad).unwrap();
    assert!(reply3.contains("\"isError\":true"), "got: {}", reply3);
    assert!(reply3.contains("line 1:9:"), "got: {}", reply3);

    // Python sources still default to the Python frontend.
    let py = r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"convert","arguments":{"source":"x = 1\nprint(x + 2)\n"}}}"#;
    let reply4 = qantara::mcp::handle_message(py).unwrap();
    assert!(reply4.contains("fn main()"), "got: {}", reply4);
    assert!(!reply4.contains("enum JsVal"), "got: {}", reply4);
}
