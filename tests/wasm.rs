//! Tests for the direct Python -> WebAssembly backend (v0.45.0).

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}
fn harness() -> PathBuf {
    root().join("scripts").join("wasm_run.js")
}
fn fixture(name: &str) -> PathBuf {
    root().join("fixtures_wasm").join(name)
}

fn have_tool(name: &str) -> bool {
    Command::new(name)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn run_node(wasm: &[u8]) -> Result<String, String> {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!(
        "qantara_wasm_{}_{}.wasm",
        std::process::id(),
        n
    ));
    std::fs::write(&path, wasm).map_err(|e| format!("write temp wasm: {}", e))?;
    let out = Command::new("node")
        .arg(harness())
        .arg(&path)
        .output()
        .map_err(|e| format!("node failed to start: {}", e));
    let _ = std::fs::remove_file(&path);
    let out = out?;
    if !out.status.success() {
        return Err(format!(
            "node exited with {:?}: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

#[test]
fn wasm_header_and_basic_output() {
    let bytes = qantara::emit_wasm("print(\"hello wasm\")\n").expect("emit");
    assert_eq!(&bytes[..4], b"\0asm");
    assert_eq!(&bytes[4..8], &[1, 0, 0, 0]);
    assert!(bytes
        .windows(22)
        .any(|w| w == b"wasi_snapshot_preview1"));
    if !have_tool("node") {
        eprintln!("note: node not found, skipping wasm runtime check");
        return;
    }
    let out = run_node(&bytes).expect("run wasm");
    assert_eq!(out, "hello wasm\n");
}

#[test]
fn fixtures_match_python_output() {
    if !have_tool("node") || !have_tool("python3") {
        eprintln!("note: node/python3 not found, skipping fixture comparison");
        return;
    }
    let names = [
        "01_arith.py",
        "02_fib.py",
        "03_loop_sum.py",
        "04_fizzbuzz.py",
        "05_strings.py",
        "06_bool_logic.py",
        "07_print_formatting.py",
        "08_primes.py",
        "09_lists.py",
    ];
    for name in names {
        let path = fixture(name);
        let src = std::fs::read_to_string(&path).expect("read fixture");
        let wasm = qantara::emit_wasm(&src).unwrap_or_else(|e| panic!("emit {}: {}", name, e));
        let got = run_node(&wasm).unwrap_or_else(|e| panic!("run {}: {}", name, e));
        let py = Command::new("python3")
            .arg(&path)
            .output()
            .expect("python3");
        assert!(
            py.status.success(),
            "python3 failed on {}: {}",
            name,
            String::from_utf8_lossy(&py.stderr)
        );
        let want = String::from_utf8_lossy(&py.stdout).to_string();
        assert_eq!(got, want, "output mismatch for {}", name);
    }
}

#[test]
fn function_recursion_and_while() {
    let src = r#"
def gcd(a, b):
    while b != 0:
        t = b
        b = a % b
        a = t
    return a

def power(x, n):
    if n == 0:
        return 1
    return x * power(x, n - 1)

print(gcd(48, 18), power(2, 10))
"#;
    let wasm = qantara::emit_wasm(src).expect("emit");
    if !have_tool("node") {
        return;
    }
    assert_eq!(run_node(&wasm).expect("run"), "6 1024\n");
}

#[test]
fn float_formatting_matches_python_repr() {
    let src = "print(0.1 + 0.2, 1 / 3, 2 / 7, 1e20, 1e-5, -0.0, 10.0)\n";
    let wasm = qantara::emit_wasm(src).expect("emit");
    if !have_tool("node") || !have_tool("python3") {
        return;
    }
    let got = run_node(&wasm).expect("run");
    let py = Command::new("python3")
        .arg("-c")
        .arg("print(0.1 + 0.2, 1 / 3, 2 / 7, 1e20, 1e-5, -0.0, 10.0)")
        .output()
        .expect("python3");
    assert_eq!(got, String::from_utf8_lossy(&py.stdout));
}

#[test]
fn rejects_unsupported_features_with_clear_messages() {
    let cases: &[(&str, &str)] = &[
        ("import os\nprint(1)\n", "import"),
        ("class A:\n    pass\n", "class"),
        ("try:\n    print(1)\nexcept:\n    pass\n", "try"),
        ("x = [i for i in range(3)]\n", "comprehension"),
        ("print(f\"{3.14:.2f}\")\n", "format spec"),
        ("s = \"abc\"\ns.upper()\n", "method"),
        ("x = 1\nx = 2\nprint(x)\n", ""), // valid: no error expected
    ];
    for (src, needle) in cases {
        let res = qantara::emit_wasm(src);
        if needle.is_empty() {
            assert!(res.is_ok(), "expected ok for {:?}", src);
        } else {
            let err = res.expect_err(&format!("expected error for {:?}", src));
            assert!(
                err.to_lowercase().contains(needle),
                "error for {:?} was {:?}, expected to mention {:?}",
                src,
                err,
                needle
            );
        }
    }
    let big = qantara::emit_wasm("print(1152921504606846976)\n");
    assert!(big.is_err());
    let nested = qantara::emit_wasm("def f():\n    def g():\n        return 1\n    return g()\n");
    assert!(nested.is_err());
}

#[test]
fn division_by_zero_traps() {
    let wasm = qantara::emit_wasm("print(1 // 0)\n").expect("emit");
    if !have_tool("node") {
        return;
    }
    let res = run_node(&wasm);
    assert!(res.is_err(), "division by zero should trap, got {:?}", res);
}

#[test]
fn cli_emit_wasm_and_target_alias() {
    let bin = env!("CARGO_BIN_EXE_qantara");
    let dir = std::env::temp_dir();
    let out1 = dir.join(format!("qantara_cli_{}.wasm", std::process::id()));
    let out2 = dir.join(format!("qantara_cli_{}_alias.wasm", std::process::id()));
    let src = fixture("01_arith.py");

    let o1 = Command::new(bin)
        .arg("emit-wasm")
        .arg(&src)
        .arg("-o")
        .arg(&out1)
        .output()
        .expect("run qantara emit-wasm");
    assert!(
        o1.status.success(),
        "emit-wasm failed: {}",
        String::from_utf8_lossy(&o1.stderr)
    );
    let b1 = std::fs::read(&out1).expect("read wasm");
    assert_eq!(&b1[..4], b"\0asm");

    let o2 = Command::new(bin)
        .arg(&src)
        .arg("--target")
        .arg("wasm")
        .arg("-o")
        .arg(&out2)
        .output()
        .expect("run qantara --target wasm");
    assert!(
        o2.status.success(),
        "--target wasm failed: {}",
        String::from_utf8_lossy(&o2.stderr)
    );
    let b2 = std::fs::read(&out2).expect("read wasm alias");
    assert_eq!(b1, b2);

    if have_tool("node") && have_tool("python3") {
        let got = run_node(&b1).expect("run cli wasm");
        let py = Command::new("python3").arg(&src).output().expect("python3");
        assert_eq!(got, String::from_utf8_lossy(&py.stdout));
    }
    let _ = std::fs::remove_file(&out1);
    let _ = std::fs::remove_file(&out2);

    // non-Python inputs are refused with a clear message
    let js = root().join("fixtures_js").join("01_hello.js");
    let oj = Command::new(bin)
        .arg("emit-wasm")
        .arg(&js)
        .arg("-o")
        .arg(dir.join("qantara_cli_js.wasm"))
        .output()
        .expect("run emit-wasm on js");
    assert!(!oj.status.success());
    let msg = String::from_utf8_lossy(&oj.stderr).to_lowercase();
    assert!(msg.contains("python"), "expected python-only message, got {:?}", msg);

    let ob = Command::new(bin)
        .arg("emit-wasm")
        .arg(&src)
        .arg("--lang")
        .arg("go")
        .output()
        .expect("run emit-wasm --lang go");
    assert!(!ob.status.success());
}
