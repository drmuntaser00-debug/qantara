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

fn cargo_cmd() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string())
}

fn python_cmd() -> &'static str {
    if Command::new("python3").arg("--version").output().is_ok() {
        "python3"
    } else {
        "python"
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qantara_v049_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn rustc_build(rs: &Path, exe: &Path) {
    let out = Command::new("rustc")
        .arg("--edition=2021")
        .arg(rs)
        .arg("-o")
        .arg(exe)
        .output()
        .expect("rustc is required for this test");
    assert!(
        out.status.success(),
        "rustc failed:\n{}\n--- generated ---\n{}",
        String::from_utf8_lossy(&out.stderr),
        fs::read_to_string(rs).unwrap_or_default()
    );
}

/// v0.49.0 runtime fixes: itertools.combinations(r=0) returns `[[]]`,
/// nested list/tuple appends through dynamic QVal work (combination_sum
/// backtrack), pow()/** with a negative literal exponent return float,
/// os.path.realpath works, and an annotated empty dict `{}` is allowed.
#[test]
fn runtime_fixes_match_python() {
    let src = r#"from itertools import combinations
import os


def combination_lists(n: int, k: int) -> list[list[int]]:
    return [list(x) for x in combinations(range(1, n + 1), k)]


def backtrack(candidates: list, path: list, answer: list, target: int, previous_index: int) -> None:
    if target == 0:
        answer.append(path.copy())
    else:
        for index in range(previous_index, len(candidates)):
            if target >= candidates[index]:
                path.append(candidates[index])
                backtrack(candidates, path, answer, target - candidates[index], index)
                path.pop(len(path) - 1)


def combination_sum(candidates: list, target: int) -> list:
    if not candidates:
        raise ValueError("Candidates list should not be empty")
    if any(x < 0 for x in candidates):
        raise ValueError("All elements in candidates must be non-negative")
    path = []
    answer = []
    backtrack(candidates, path, answer, target, 0)
    return answer


print(combination_lists(4, 0))
print(list(combinations([1, 2, 3], 0)))
print(combination_sum([2, 3, 5], 8))
print(combination_sum([2, 3, 6, 7], 7))
print(pow(10, -3))
print(10 ** -2)
d: dict[int, int] = {}
d[2] = 5
print(len(d), d[2])
print(os.path.basename(os.path.realpath(".")))
mixed = []
mixed.append(())
mixed.append((1, 2))
print(mixed)
"#;
    let dir = temp_dir("runtime");
    let py = dir.join("runtime.py");
    write(&py, src);
    let py_out = Command::new(python_cmd()).arg(&py).current_dir(&dir).output().unwrap();
    assert!(
        py_out.status.success(),
        "python failed: {}",
        String::from_utf8_lossy(&py_out.stderr)
    );
    let rust = qantara::convert_file(src, &py).expect("v0.49 runtime fixes must convert");
    assert!(
        !rust.contains("NotImplementedError"),
        "generated code has a stub:\n{}",
        rust
    );
    let rs = dir.join("runtime.rs");
    fs::write(&rs, &rust).unwrap();
    let exe = dir.join("runtime_bin");
    rustc_build(&rs, &exe);
    let run = Command::new(&exe).current_dir(&dir).output().unwrap();
    assert!(
        run.status.success(),
        "generated binary failed:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&py_out.stdout),
        "output differs from python\n--- generated ---\n{}",
        rust
    );
    let _ = fs::remove_dir_all(&dir);
}

/// v0.49.0: project-mode main isolates each module entry with catch_unwind,
/// so one module's expected exception (like combination_sum's invalid-input
/// demo) no longer stops the rest of the generated program.
#[test]
fn project_mode_continues_after_a_panicking_entry() {
    let dir = temp_dir("isolation");
    let proj = dir.join("proj");
    let out = dir.join("out");
    write(
        &proj.join("a_boom.py"),
        "def boom() -> None:\n    raise ValueError(\"expected failure\")\n\nif __name__ == \"__main__\":\n    boom()\n",
    );
    write(
        &proj.join("b_ok.py"),
        "if __name__ == \"__main__\":\n    print(\"second module still runs\")\n",
    );
    let res = Command::new(bin())
        .arg("build")
        .arg(&proj)
        .arg("-o")
        .arg(&out)
        .arg("--lenient")
        .arg("--quiet")
        .output()
        .unwrap();
    assert!(
        res.status.success(),
        "project build failed: {}",
        String::from_utf8_lossy(&res.stderr)
    );
    let main_rs = fs::read_to_string(out.join("src/main.rs")).unwrap();
    assert!(
        main_rs.contains("catch_unwind") && main_rs.contains("py::a_boom::__qantara_entry();"),
        "main should isolate entries:\n{}",
        main_rs
    );
    let cargo = cargo_cmd();
    let check = Command::new(&cargo)
        .arg("check")
        .arg("--quiet")
        .current_dir(&out)
        .output()
        .unwrap();
    assert!(
        check.status.success(),
        "generated crate failed cargo check:
{}",
        String::from_utf8_lossy(&check.stderr)
    );
    let build = Command::new(&cargo)
        .arg("build")
        .arg("--quiet")
        .current_dir(&out)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "generated crate failed to build:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let exe = out.join("target/debug").join(format!(
        "{}",
        fs::read_to_string(out.join("Cargo.toml"))
            .unwrap()
            .lines()
            .find_map(|l| l.strip_prefix("name = \"").and_then(|r| r.strip_suffix('"')))
            .unwrap()
    ));
    let run = Command::new(&exe).output().unwrap();
    assert!(!run.status.success(), "a failed module should make exit status non-zero");
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        stdout.contains("second module still runs"),
        "later module must still run; stdout:\n{}\nstderr:\n{}",
        stdout,
        stderr
    );
    assert!(
        stderr.contains("module py::a_boom failed"),
        "stderr should name the failed module:\n{}",
        stderr
    );
    let _ = fs::remove_dir_all(&dir);
}

/// v0.49.0: scripts/runtime_scan.sh is a reusable scanner: it builds the
/// converted crate, runs every entry in isolation and writes scan-report.json
/// with tried/ok/panic/timeout/skip numbers.
#[test]
fn runtime_scan_script_produces_a_report() {
    let dir = temp_dir("scan");
    let proj = dir.join("proj");
    let out = dir.join("out");
    write(&proj.join("ok_mod.py"), "def add(a: int, b: int) -> int:\n    return a + b\n\nif __name__ == \"__main__\":\n    print(add(2, 3))\n");
    write(&proj.join("bad_mod.py"), "def boom() -> None:\n    raise ValueError(\"boom\")\n\nif __name__ == \"__main__\":\n    boom()\n");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/runtime_scan.sh");
    let res = Command::new("bash")
        .arg(&script)
        .arg("--qantara")
        .arg(bin())
        .arg("--out")
        .arg(&out)
        .arg("--timeout")
        .arg("2")
        .arg("--no-python")
        .arg(&proj)
        .output()
        .unwrap();
    assert!(
        res.status.success(),
        "scan failed:\n{}\n{}",
        String::from_utf8_lossy(&res.stdout),
        String::from_utf8_lossy(&res.stderr)
    );
    let report_text = fs::read_to_string(out.join("scan-report.json")).unwrap();
    assert!(report_text.contains("\"tried\": 2"), "{}", report_text);
    assert!(report_text.contains("\"ok\": 1"), "{}", report_text);
    assert!(report_text.contains("\"panic_runtime\": 1"), "{}", report_text);
    let _ = fs::remove_dir_all(&dir);
}
