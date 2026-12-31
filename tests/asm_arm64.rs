//! Tests for the direct Python -> ARM64 (AArch64) Linux assembly backend (v0.47.0).
//!
//! The emitted `.s` is cross-assembled with `aarch64-linux-gnu-gcc -nostdlib -static`
//! and executed under `qemu-aarch64`; stdout is compared byte-for-byte with `python3`
//! running the same fixture. Tests skip gracefully when the cross toolchain or qemu
//! is not installed.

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

fn have_cross_cc() -> bool {
    have_tool("aarch64-linux-gnu-gcc")
}

fn have_qemu() -> bool {
    have_tool("qemu-aarch64")
}

fn can_run_arm64() -> bool {
    have_cross_cc() && have_qemu()
}

fn build_binary(asm: &str) -> Result<PathBuf, String> {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let base = std::env::temp_dir().join(format!(
        "qantara_arm64_{}_{}",
        std::process::id(),
        n
    ));
    let sfile = base.with_extension("s");
    let bin = base.with_extension("bin");
    std::fs::write(&sfile, asm).map_err(|e| format!("write asm: {}", e))?;
    let out = Command::new("aarch64-linux-gnu-gcc")
        .args(["-nostdlib", "-static", "-o"])
        .arg(&bin)
        .arg(&sfile)
        .output()
        .map_err(|e| format!("aarch64-linux-gnu-gcc failed to start: {}", e))?;
    let _ = std::fs::remove_file(&sfile);
    if !out.status.success() {
        return Err(format!(
            "aarch64-linux-gnu-gcc exited with {:?}: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(bin)
}

fn run_binary(bin: &PathBuf) -> Result<String, String> {
    let out = Command::new("qemu-aarch64")
        .arg(bin)
        .output()
        .map_err(|e| format!("qemu-aarch64 failed: {}", e))?;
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
    let asm = qantara::emit_asm_arm64(src)?;
    let bin = build_binary(&asm)?;
    run_binary(&bin)
}

fn python_out(src: &str) -> String {
    let py = Command::new("python3")
        .arg("-c")
        .arg(src)
        .output()
        .expect("python3");
    assert!(
        py.status.success(),
        "python3 failed: {}",
        String::from_utf8_lossy(&py.stderr)
    );
    String::from_utf8_lossy(&py.stdout).to_string()
}

#[test]
fn asm_header_and_basic_output() {
    let asm = qantara::emit_asm_arm64("print(\"hello arm64\")\n").expect("emit");
    assert!(asm.contains(".globl _start"), "missing _start symbol");
    assert!(asm.contains("svc #0"), "missing svc #0 for write/exit/mmap");
    assert!(asm.contains("q_data:"), "missing data section");
    assert!(asm.contains("mov x8, #94"), "missing exit_group syscall");
    assert!(
        !asm.contains("%rax") && !asm.contains("syscall"),
        "ARM64 asm must not contain x86 syntax"
    );
    if !can_run_arm64() {
        eprintln!("note: aarch64-linux-gnu-gcc/qemu-aarch64 not found, skipping ARM64 run");
        return;
    }
    let out = run_asm("print(\"hello arm64\")\n").expect("run asm");
    assert_eq!(out, "hello arm64\n");
}

#[test]
fn fixtures_match_python_output() {
    if !can_run_arm64() || !have_tool("python3") {
        eprintln!("note: aarch64-linux-gnu-gcc/qemu-aarch64/python3 not available, skipping fixture comparison");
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
        let asm = qantara::emit_asm_arm64(&src).unwrap_or_else(|e| panic!("emit {}: {}", name, e));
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
    let asm = qantara::emit_asm_arm64(src).expect("emit");
    if !can_run_arm64() {
        eprintln!("note: ARM64 toolchain not available, skipping run");
        return;
    }
    let bin = build_binary(&asm).expect("assemble");
    assert_eq!(run_binary(&bin).expect("run"), "6 1024\n");
}

#[test]
fn python_arithmetic_semantics() {
    let src = "print(7 // 2, -7 // 2, 7 % 3, -7 % 3, 2 ** 10, 5 / 2)\n";
    if !can_run_arm64() || !have_tool("python3") {
        return;
    }
    let got = run_asm(src).expect("run");
    assert_eq!(got, python_out(src));
}

#[test]
fn float_formatting_matches_python_repr() {
    let src = "print(0.1 + 0.2, 1 / 3, 2 / 7, 1e20, 1e-5, -0.0, 10.0)\n";
    if !can_run_arm64() || !have_tool("python3") {
        return;
    }
    let got = run_asm(src).expect("run");
    assert_eq!(got, python_out(src));
}

#[test]
fn strings_and_lists_match_python() {
    let src = r#"
s = "abc"
t = s + "def"
print(t, len(t), t == "abcdef", len(s))
xs = [1, 2, 3]
xs.append(4)
print(xs, len(xs), xs[0], xs[-1])
total = 0
for x in xs:
    total = total + x
print(total, bool(total), str(total), abs(-5), int("42"), float(3))
"#;
    if !can_run_arm64() || !have_tool("python3") {
        return;
    }
    let got = run_asm(src).expect("run");
    assert_eq!(got, python_out(src));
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
        let res = qantara::emit_asm_arm64(src);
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
    let big = qantara::emit_asm_arm64("print(1152921504606846976)\n");
    assert!(big.is_err());
    let nested = qantara::emit_asm_arm64("def f():\n    def g():\n        return 1\n    return g()\n");
    assert!(nested.is_err());
}

#[test]
fn division_by_zero_exits_nonzero() {
    let asm = qantara::emit_asm_arm64("print(1 // 0)\n").expect("emit");
    if !can_run_arm64() {
        eprintln!("note: ARM64 toolchain not available, skipping run");
        return;
    }
    let bin = build_binary(&asm).expect("assemble");
    let out = Command::new("qemu-aarch64").arg(&bin).output().expect("run");
    let _ = std::fs::remove_file(&bin);
    assert!(
        !out.status.success(),
        "division by zero should exit nonzero, got success"
    );
}

#[test]
fn cli_emit_asm_arm64_and_aliases() {
    let bin = env!("CARGO_BIN_EXE_qantara");
    let dir = std::env::temp_dir();
    let pid = std::process::id();
    let out1 = dir.join(format!("qantara_arm64_cli_{}.s", pid));
    let out2 = dir.join(format!("qantara_arm64_cli_{}_alias.s", pid));
    let out3 = dir.join(format!("qantara_arm64_cli_{}_aarch64.s", pid));
    let src = fixture("01_arith.py");

    let o1 = Command::new(bin)
        .arg("emit-asm")
        .arg(&src)
        .arg("--arch")
        .arg("arm64")
        .arg("-o")
        .arg(&out1)
        .output()
        .expect("run qantara emit-asm --arch arm64");
    assert!(
        o1.status.success(),
        "emit-asm --arch arm64 failed: {}",
        String::from_utf8_lossy(&o1.stderr)
    );
    let a1 = std::fs::read_to_string(&out1).expect("read asm");
    assert!(a1.contains(".globl _start"));
    assert!(a1.contains("svc #0"));

    let o2 = Command::new(bin)
        .arg(&src)
        .arg("--target")
        .arg("asm")
        .arg("--arch")
        .arg("arm64")
        .arg("-o")
        .arg(&out2)
        .output()
        .expect("run qantara --target asm --arch arm64");
    assert!(
        o2.status.success(),
        "--target asm --arch arm64 failed: {}",
        String::from_utf8_lossy(&o2.stderr)
    );
    let a2 = std::fs::read_to_string(&out2).expect("read asm alias");
    assert_eq!(a1, a2);

    let o3 = Command::new(bin)
        .arg("emit-asm")
        .arg(&src)
        .arg("--arch")
        .arg("aarch64")
        .arg("-o")
        .arg(&out3)
        .output()
        .expect("run qantara emit-asm --arch aarch64");
    assert!(o3.status.success(), "--arch aarch64 failed");
    let a3 = std::fs::read_to_string(&out3).expect("read asm aarch64");
    assert_eq!(a1, a3);

    if can_run_arm64() && have_tool("python3") {
        let b = build_binary(&a1).expect("assemble cli asm");
        let got = run_binary(&b).expect("run cli asm");
        let py = Command::new("python3").arg(&src).output().expect("python3");
        assert_eq!(got, String::from_utf8_lossy(&py.stdout));
    }
    let _ = std::fs::remove_file(&out1);
    let _ = std::fs::remove_file(&out2);
    let _ = std::fs::remove_file(&out3);

    let bad = Command::new(bin)
        .arg("emit-asm")
        .arg(&src)
        .arg("--arch")
        .arg("riscv64")
        .output()
        .expect("run emit-asm --arch riscv64");
    assert!(!bad.status.success(), "unsupported arch should fail");
    let msg = String::from_utf8_lossy(&bad.stderr).to_lowercase();
    assert!(
        msg.contains("arm64") && msg.contains("x86_64"),
        "expected message naming supported arches, got {:?}",
        msg
    );
}
