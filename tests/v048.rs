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

fn cargo_available(cargo: &str) -> bool {
    match Command::new(cargo).arg("--version").output() {
        Ok(o) => o.status.success(),
        Err(_) => false,
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qantara_v048_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn python_cmd() -> &'static str {
    if Command::new("python3").arg("--version").output().is_ok() {
        "python3"
    } else {
        "python"
    }
}

/// v0.48.0: annotated container types (list[list[int]], dict[str, float], ...)
/// are kept instead of being dropped by the parser, and Python list/dict/set
/// parameters are passed by reference (`&mut`) so in-place mutation is visible
/// to the caller — the `generate_all_combinations` panic came from an empty
/// `result: list[list[int]] = []` losing its annotation.
const COMBINATIONS: &str = r#"from itertools import combinations


def create_all_state(increment: int, total_number: int, level: int, current_list: list[int], total_list: list[list[int]]) -> None:
    if level == 0:
        total_list.append(current_list[:])
        return
    for i in range(increment, total_number - level + 2):
        current_list.append(i)
        create_all_state(i + 1, total_number, level - 1, current_list, total_list)
        current_list.pop()


def generate_all_combinations(n: int, k: int) -> list[list[int]]:
    if k < 0:
        raise ValueError("k must not be negative")
    if n < 0:
        raise ValueError("n must not be negative")
    result: list[list[int]] = []
    create_all_state(1, n, k, [], result)
    return result


def combination_lists(n: int, k: int) -> list[list[int]]:
    return [list(x) for x in combinations(range(1, n + 1), k)]


def push_all(dst: list[int], values: list[int]) -> None:
    for v in values:
        dst.append(v * v)


def fill_dict(d: dict[str, float], key: str, value: float) -> None:
    d[key] = value + 0.5


if __name__ == "__main__":
    print(generate_all_combinations(4, 2))
    print(generate_all_combinations(5, 3))
    print(generate_all_combinations(3, 1))
    for n in range(1, 4):
        for k in range(1, 4):
            print(n, k, generate_all_combinations(n, k) == combination_lists(n, k))
    squares: list[int] = []
    push_all(squares, [1, 2, 3])
    print(squares)
    table: dict[str, float] = {"seed": 1.0, "half": 0.25}
    fill_dict(table, "a", 1)
    print(table["a"], table["seed"], table["half"])
"#;

#[test]
fn all_combinations_and_mutated_containers_match_python() {
    let dir = temp_dir("combo");
    let py = dir.join("combinations.py");
    write(&py, COMBINATIONS);
    let py_out = Command::new(python_cmd()).arg(&py).output().unwrap();
    assert!(
        py_out.status.success(),
        "python failed: {}",
        String::from_utf8_lossy(&py_out.stderr)
    );
    let rust = qantara::convert_file(COMBINATIONS, &py)
        .expect("annotated containers and mutated parameters must convert");
    assert!(
        !rust.contains("NotImplementedError"),
        "generated code has a stub:\n{}",
        rust
    );
    let rs = dir.join("combinations.rs");
    fs::write(&rs, &rust).unwrap();
    let exe = dir.join("combinations_bin");
    let rc = Command::new("rustc")
        .arg("--edition=2021")
        .arg(&rs)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("rustc is required for this test");
    assert!(
        rc.status.success(),
        "rustc failed:\n{}\n--- generated ---\n{}",
        String::from_utf8_lossy(&rc.stderr),
        rust
    );
    let run = Command::new(&exe).output().unwrap();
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

/// v0.48.0: report.json classifies unsupported imports instead of calling all
/// of them "third-party": `__future__` is ignored and never recorded, test
/// helpers (doctest/pytest/unittest/timeit/pprint/hypothesis) are test-only.
#[test]
fn third_party_report_categories() {
    let dir = temp_dir("report");
    let proj = dir.join("proj");
    let out = dir.join("out");
    write(
        &proj.join("a.py"),
        "from __future__ import annotations\nimport doctest\nimport timeit\nimport numpy\n\ndef add(a: int, b: int) -> int:\n    return a + b\n\nif __name__ == \"__main__\":\n    print(add(2, 3))\n",
    );
    write(
        &proj.join("b_test.py"),
        "import pytest\nimport unittest\nimport pprint\nimport hypothesis\n\ndef test_x():\n    assert True\n",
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
    let report = fs::read_to_string(out.join("report.json")).unwrap();
    assert!(
        !report.contains("__future__"),
        "__future__ must not be recorded at all:\n{}",
        report
    );
    assert!(
        report.contains("{\"path\": \"a.py\", \"module\": \"numpy\", \"category\": \"third-party\", \"reason\": \"third-party library not supported\"}"),
        "numpy should be third-party:\n{}",
        report
    );
    assert!(
        report.contains("{\"path\": \"a.py\", \"module\": \"doctest\", \"category\": \"test-only\""),
        "doctest should be test-only:\n{}",
        report
    );
    for m in ["pytest", "unittest", "pprint", "hypothesis"] {
        assert!(
            report.contains(&format!("\"module\": \"{}\", \"category\": \"test-only\"", m)),
            "{} should be test-only:\n{}",
            m,
            report
        );
    }
    assert!(
        report.contains("\"third_party\": 1,"),
        "summary third_party should count only third-party imports:\n{}",
        report
    );
    assert!(
        report.contains("\"third_party_test_only\": 6,"),
        "summary third_party_test_only should count the 6 test-only imports:\n{}",
        report
    );
    let stderr = String::from_utf8_lossy(&res.stderr).to_string();
    assert!(
        stderr.contains("1 third-party import(s) and 6 test-only import(s)"),
        "note line: {}",
        stderr
    );
    // The generated crate must still build and run.
    let cargo = cargo_cmd();
    if cargo_available(&cargo) {
        let target = out.join("target_check");
        let build = Command::new(&cargo)
            .arg("build")
            .arg("--quiet")
            .current_dir(&out)
            .env("CARGO_TARGET_DIR", &target)
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "generated crate failed to build:\n{}",
            String::from_utf8_lossy(&build.stderr)
        );
    }
    let _ = fs::remove_dir_all(&dir);
}
