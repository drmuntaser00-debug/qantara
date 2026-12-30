use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_qantara")
}

fn have(cmd: &str) -> bool {
    Command::new(cmd)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qantara_v041_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, text: &str) {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).unwrap();
    }
    fs::write(path, text).unwrap();
}

fn run_verify(path: &Path) -> (bool, String) {
    let out = Command::new(bin())
        .arg("verify")
        .arg(path)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
    )
}

#[test]
fn verify_fails_on_python_error_and_stub_functions() {
    if !have("rustc") || !have("python3") {
        return;
    }
    let dir = temp_dir("verify");
    let bad = dir.join("bad_import.py");
    write(&bad, "import pytest\nprint(1)\n");
    let (ok, json) = run_verify(&bad);
    assert!(!ok, "verify must fail when python fails: {}", json);
    assert!(json.contains("\"python_failed\":true"), "{}", json);
    assert!(json.contains("\"output_match\":false"), "{}", json);

    let good = dir.join("good.py");
    write(&good, "print(6 * 7)\n");
    let (ok, json) = run_verify(&good);
    assert!(ok, "verify should pass for a good script: {}", json);
    assert!(json.contains("\"output_match\":true"), "{}", json);
    assert!(json.contains("\"ok\":true"), "{}", json);

    let stubbed = dir.join("stub.py");
    write(&stubbed, "def f():\n    return bytes([1])\nprint(1)\n");
    let (ok, json) = run_verify(&stubbed);
    assert!(!ok, "verify must fail when a function is stubbed: {}", json);
    assert!(json.contains("\"stub\":true"), "{}", json);
    assert!(json.contains("\"ok\":false"), "{}", json);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn project_links_constants_and_classes() {
    if !have("cargo") {
        return;
    }
    let dir = temp_dir("plink");
    let proj = dir.join("proj");
    let out = dir.join("out");
    write(
        &proj.join("mod_a.py"),
        "SCALE = 10\n\nclass Point:\n    def __init__(self, x):\n        self.x = x\n    def double(self):\n        return self.x * 2\n",
    );
    write(
        &proj.join("main.py"),
        "from .mod_a import Point, SCALE\nif __name__ == \"__main__\":\n    p = Point(4)\n    print(p.double() + SCALE)\n    print(p.x)\n",
    );
    let res = Command::new(bin())
        .arg("build")
        .arg(&proj)
        .arg("-o")
        .arg(&out)
        .arg("--lenient")
        .output()
        .unwrap();
    assert!(
        res.status.success(),
        "project build failed: {}",
        String::from_utf8_lossy(&res.stderr)
    );
    let report = fs::read_to_string(out.join("report.json")).unwrap();
    assert!(report.contains("\"symbol\": \"Point\""), "{}", report);
    assert!(report.contains("\"symbol\": \"SCALE\""), "{}", report);
    let target = out.join("target_check");
    let build = Command::new("cargo")
        .arg("build")
        .arg("--quiet")
        .current_dir(&out)
        .env("CARGO_TARGET_DIR", &target)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "generated linked crate failed to build:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let debug = target.join("debug");
    let mut found: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = fs::read_dir(&debug) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file()
                && !p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .contains('.')
            {
                found.push(p);
            }
        }
    }
    found.sort();
    let app = found.into_iter().next().expect("built binary");
    let run = Command::new(&app).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "18\n4\n");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn lenient_try_inside_elif_stays_balanced_rust() {
    if !have("cargo") {
        return;
    }
    let dir = temp_dir("try_balance");
    let proj = dir.join("proj");
    let out = dir.join("out");
    write(
        &proj.join("main.py"),
        "import sys\nif len(sys.argv) > 1 and sys.argv[1] == \"--x\":\n    print(\"x\")\nelif len(sys.argv) > 2:\n    try:\n        data = bytes.fromhex(sys.argv[2])\n        print(data)\n    except ValueError as e:\n        print(e)\nelse:\n    print(\"none\")\n",
    );
    let res = Command::new(bin())
        .arg("build")
        .arg(&proj)
        .arg("-o")
        .arg(&out)
        .arg("--lenient")
        .output()
        .unwrap();
    assert!(res.status.success(), "{}", String::from_utf8_lossy(&res.stderr));
    let target = out.join("target_check");
    let build = Command::new("cargo")
        .arg("build")
        .arg("--quiet")
        .current_dir(&out)
        .env("CARGO_TARGET_DIR", &target)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "generated crate unbalanced/unbuildable:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn generator_return_none_is_allowed_in_lenient() {
    if !have("rustc") {
        return;
    }
    let dir = temp_dir("gen_ret");
    let py = dir.join("gen.py");
    let rs = dir.join("gen.rs");
    let exe = dir.join("gen_bin");
    write(
        &py,
        "def labels(xs):\n    for x in xs:\n        if x < 0:\n            return None\n        yield x\nprint(list(labels([1, 2, -1, 3])))\n",
    );
    let conv = Command::new(bin())
        .arg(&py)
        .arg("--lenient")
        .arg("-o")
        .arg(&rs)
        .output()
        .unwrap();
    assert!(conv.status.success(), "{}", String::from_utf8_lossy(&conv.stderr));
    let build = Command::new("rustc")
        .arg("--edition=2021")
        .arg(&rs)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let run = Command::new(&exe).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "[1, 2]");
    let _ = fs::remove_dir_all(&dir);
}
