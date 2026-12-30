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
    let dir = std::env::temp_dir().join(format!("qantara_v042_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn build_crate(out: &Path) {
    let cargo = cargo_cmd();
    if !cargo_available(&cargo) {
        return;
    }
    let target = out.join("target_check");
    let build = Command::new(&cargo)
        .arg("build")
        .arg("--quiet")
        .current_dir(out)
        .env("CARGO_TARGET_DIR", &target)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "cargo build failed in {}:\n{}",
        out.display(),
        String::from_utf8_lossy(&build.stderr)
    );
}

/// v0.42.0: project mode must produce a crate that compiles even when classes
/// are skipped (placeholder structs), QVal values are compared and ordered,
/// dict and list items are updated in place, Python keyword names are used as
/// identifiers, `x.insert(0, x.pop(i))` does not double-borrow, and shift
/// operands are typed.
#[test]
fn project_mode_generated_crate_compiles() {
    let dir = temp_dir("algo_patterns");
    let proj = dir.join("proj");
    let out = dir.join("out");
    write(
        &proj.join("nodes.py"),
        "class Node:\n    def __init__(self, value: int = 0) -> None:\n        self.value = value\n        self.left: Node | None = None\n        self.right: Node | None = None\n\n\ndef merge(a: Node | None, b: Node | None) -> Node | None:\n    return a\n\n\nt = Node(1)\nt.left = Node(2)\nprint(t.value)\n",
    );
    write(
        &proj.join("updates.py"),
        "counts = {'a': 1}\ncounts['a'] += 2\nnums = [1, 2, 3]\nnums[0] += 5\nsymbols = ['a', 'b', 'c']\nidx = 2\nsymbols.insert(0, symbols.pop(idx))\nprint(counts['a'], nums[0], len(symbols))\n",
    );
    write(
        &proj.join("keywords.py"),
        "mod = 7\nmove = mod + 1\nfor move in range(2):\n    mod = mod + move\nprint(mod, move)\n",
    );
    write(
        &proj.join("shifts.py"),
        "def half(n: int) -> int:\n    return n // (1 << 2)\n\n\nprint(half(16))\n",
    );
    write(
        &proj.join("compare.py"),
        "def pick(values: list) -> int:\n    best = values[0]\n    for v in values:\n        if v > best:\n            best = v\n    return best\n\n\nprint(pick([3, 9, 2]))\n",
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
    build_crate(&out);
    let _ = fs::remove_dir_all(&dir);
}

/// v0.42.0: `verify` refuses to call an interactive script a match, reports
/// `input_required`, and marks a run where nothing printed as a vacuous match.
#[test]
fn verify_flags_input_and_empty_output() {
    let dir = temp_dir("verify_io");
    fs::create_dir_all(&dir).unwrap();
    let interactive = dir.join("needs_input.py");
    write(&interactive, "name = input(\"name: \")\nprint(name)\n");
    let r = Command::new(bin())
        .arg("verify")
        .arg(&interactive)
        .output()
        .unwrap();
    let json = String::from_utf8_lossy(&r.stdout).to_string();
    assert!(!r.status.success(), "verify must fail for input(): {}", json);
    assert!(json.contains("\"input_required\":true"), "{}", json);
    assert!(!json.contains("\"ok\":true"), "{}", json);

    let quiet = dir.join("only_defs.py");
    write(&quiet, "def add(a: int, b: int) -> int:\n    return a + b\n");
    let r = Command::new(bin())
        .arg("verify")
        .arg(&quiet)
        .output()
        .unwrap();
    let json = String::from_utf8_lossy(&r.stdout).to_string();
    assert!(
        !r.status.success(),
        "an empty run is not a verified run: {}",
        json
    );
    assert!(json.contains("\"empty_output\":true"), "{}", json);
    let _ = fs::remove_dir_all(&dir);
}
