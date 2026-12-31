//! Tests for the direct Python -> x86-64 Linux assembly backend (v0.46.0).

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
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

fn x86_native() -> bool {
    std::env::consts::ARCH == "x86_64"
}

fn build_binary(asm: &str) -> Result<PathBuf, String> {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let base = std::env::temp_dir().join(format!(
        "qantara_asm_{}_{}",
        std::process::id(),
        n
    ));
    let sfile = base.with_extension("s");
    let bin = base.with_extension("bin");
    std::fs::write(&sfile, asm).map_err(|e| format!("write asm: {}", e))?;
    let out = Command::new("cc")
        .args(["-nostdlib", "-static", "-o"])
        .arg(&bin)
        .arg(&sfile)
        .output()
        .map_err(|e| format!("cc failed to start: {}", e))?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&sfile);
        return Err(format!(
            "cc exited with {:?}: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let _ = std::fs::remove_file(&sfile);
    Ok(bin)
}

fn run_binary(bin: &PathBuf) -> Result<String, String> {
    let out = Command::new(bin)
        .output()
        .map_err(|e| format!("run failed: {}", e))?;
    let _ = std::fs::remove_file(bin);
    if !out.status.success() {
        return Err(format!(
            "exited with {:?}: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn run_asm(src: &str) -> Result<String, String> {
    let asm = qantara::emit_asm(src)?;
    let bin = build_binary(&asm)?;
    run_binary(&bin)
}

#[test]
fn asm_header_and_basic_output() {
    let asm = qantara::emit_asm("print(\"hello asm\")\n").expect("emit");
    assert!(asm.contains(".globl _start"), "missing _start symbol");
    assert!(asm.contains("syscall"), "missing syscall for write/exit");
    assert!(asm.contains("q_data:"), "missing data section");
    if !x86_native() || !have_tool("cc") {
        eprintln!("note: not x86_64 or cc not found, skipping native run");
        return;
    }
    let out = run_asm("print(\"hello asm\")\n").expect("run asm");
    assert_eq!(out, "hello asm\n");
}

#[test]
fn fixtures_match_python_output() {
    if !x86_native() || !have_tool("cc") || !have_tool("python3") {
        eprintln!("note: x86_64/cc/python3 not available, skipping fixture comparison");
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
        let asm = qantara::emit_asm(&src).unwrap_or_else(|e| panic!("emit {}: {}", name, e));
        let bin = build_binary(&asm).unwrap_or_else(|e| panic!("assemble {}: {}", name, e));
        let got = run_binary(&bin).unwrap_or_else(|e| panic!("run {}: {}", name, e));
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
    let asm = qantara::emit_asm(src).expect("emit");
    if !x86_native() || !have_tool("cc") {
        return;
    }
    let bin = build_binary(&asm).expect("assemble");
    assert_eq!(run_binary(&bin).expect("run"), "6 1024\n");
}

#[test]
fn python_arithmetic_semantics() {
    let src = "print(7 // 2, -7 // 2, 7 % 3, -7 % 3, 2 ** 10, 5 / 2)\n";
    if !x86_native() || !have_tool("cc") || !have_tool("python3") {
        return;
    }
    let got = run_asm(src).expect("run");
    let py = Command::new("python3")
        .arg("-c")
        .arg(src)
        .output()
        .expect("python3");
    assert_eq!(got, String::from_utf8_lossy(&py.stdout));
}

#[test]
fn float_formatting_matches_python_repr() {
    let src = "print(0.1 + 0.2, 1 / 3, 2 / 7, 1e20, 1e-5, -0.0, 10.0)\n";
    let asm = qantara::emit_asm(src).expect("emit");
    if !x86_native() || !have_tool("cc") || !have_tool("python3") {
        return;
    }
    let bin = build_binary(&asm).expect("assemble");
    let got = run_binary(&bin).expect("run");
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
        ("x = 1\nx = 2\nprint(x)\n", ""),
    ];
    for (src, needle) in cases {
        let res = qantara::emit_asm(src);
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
    let big = qantara::emit_asm("print(1152921504606846976)\n");
    assert!(big.is_err());
    let nested = qantara::emit_asm("def f():\n    def g():\n        return 1\n    return g()\n");
    assert!(nested.is_err());
}

#[test]
fn division_by_zero_exits_nonzero() {
    let asm = qantara::emit_asm("print(1 // 0)\n").expect("emit");
    if !x86_native() || !have_tool("cc") {
        return;
    }
    let bin = build_binary(&asm).expect("assemble");
    let out = Command::new(&bin).output().expect("run");
    let _ = std::fs::remove_file(&bin);
    assert!(
        !out.status.success(),
        "division by zero should exit nonzero, got success"
    );
}

#[test]
fn cli_emit_asm_and_target_alias() {
    let bin = env!("CARGO_BIN_EXE_qantara");
    let dir = std::env::temp_dir();
    let out1 = dir.join(format!("qantara_cli_{}.s", std::process::id()));
    let out2 = dir.join(format!("qantara_cli_{}_alias.s", std::process::id()));
    let out3 = dir.join(format!("qantara_cli_{}_arch.s", std::process::id()));
    let src = fixture("01_arith.py");

    let o1 = Command::new(bin)
        .arg("emit-asm")
        .arg(&src)
        .arg("-o")
        .arg(&out1)
        .output()
        .expect("run qantara emit-asm");
    assert!(
        o1.status.success(),
        "emit-asm failed: {}",
        String::from_utf8_lossy(&o1.stderr)
    );
    let a1 = std::fs::read_to_string(&out1).expect("read asm");
    assert!(a1.contains(".globl _start"));

    let o2 = Command::new(bin)
        .arg(&src)
        .arg("--target")
        .arg("asm")
        .arg("-o")
        .arg(&out2)
        .output()
        .expect("run qantara --target asm");
    assert!(
        o2.status.success(),
        "--target asm failed: {}",
        String::from_utf8_lossy(&o2.stderr)
    );
    let a2 = std::fs::read_to_string(&out2).expect("read asm alias");
    assert_eq!(a1, a2);

    let o3 = Command::new(bin)
        .arg("emit-asm")
        .arg(&src)
        .arg("--arch")
        .arg("x86_64")
        .arg("-o")
        .arg(&out3)
        .output()
        .expect("run qantara emit-asm --arch x86_64");
    assert!(o3.status.success(), "--arch x86_64 failed");
    let a3 = std::fs::read_to_string(&out3).expect("read asm arch");
    assert_eq!(a1, a3);

    if x86_native() && have_tool("cc") && have_tool("python3") {
        let b = build_binary(&a1).expect("assemble cli asm");
        let got = run_binary(&b).expect("run cli asm");
        let py = Command::new("python3").arg(&src).output().expect("python3");
        assert_eq!(got, String::from_utf8_lossy(&py.stdout));
    }
    let _ = std::fs::remove_file(&out1);
    let _ = std::fs::remove_file(&out2);
    let _ = std::fs::remove_file(&out3);

    let arm_out = dir.join(format!("qantara_cli_{}_arm64.s", std::process::id()));
    let arm = Command::new(bin)
        .arg("emit-asm")
        .arg(&src)
        .arg("--arch")
        .arg("arm64")
        .arg("-o")
        .arg(&arm_out)
        .output()
        .expect("run emit-asm --arch arm64");
    assert!(
        arm.status.success(),
        "--arch arm64 failed: {}",
        String::from_utf8_lossy(&arm.stderr)
    );
    let a_arm = std::fs::read_to_string(&arm_out).expect("read arm64 asm");
    assert!(a_arm.contains(".globl _start"));
    assert!(a_arm.contains("svc #0"), "arm64 asm should use svc #0");
    assert!(!a_arm.contains("%rax"), "arm64 asm must not contain x86 registers");
    let _ = std::fs::remove_file(&arm_out);

    let bad_arch = Command::new(bin)
        .arg("emit-asm")
        .arg(&src)
        .arg("--arch")
        .arg("mips64")
        .output()
        .expect("run emit-asm --arch mips64");
    assert!(!bad_arch.status.success(), "unsupported arch should fail");

    let js = root().join("fixtures_js").join("01_hello.js");
    let oj = Command::new(bin)
        .arg("emit-asm")
        .arg(&js)
        .arg("-o")
        .arg(dir.join("qantara_cli_js.s"))
        .output()
        .expect("run emit-asm on js");
    assert!(!oj.status.success());
    let msg = String::from_utf8_lossy(&oj.stderr).to_lowercase();
    assert!(msg.contains("python"), "expected python-only message, got {:?}", msg);

    let ob = Command::new(bin)
        .arg("emit-asm")
        .arg(&src)
        .arg("--lang")
        .arg("go")
        .output()
        .expect("run emit-asm --lang go");
    assert!(!ob.status.success());
}
