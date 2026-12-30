use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn bin() -> &'static str { env!("CARGO_BIN_EXE_qantara") }

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() { fs::create_dir_all(parent).unwrap(); }
    fs::write(path, text).unwrap();
}

fn cargo_cmd() -> String { std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string()) }

fn cargo_available(cargo: &str) -> bool {
    match Command::new(cargo).arg("--version").output() { Ok(o) => o.status.success(), Err(_) => false }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qantara_v040_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn build_project(proj: &Path, out: &Path, extra: &[&str]) -> std::process::Output {
    let mut cmd = Command::new(bin());
    cmd.arg("build").arg(proj).arg("-o").arg(out);
    for a in extra { cmd.arg(a); }
    cmd.output().unwrap()
}

fn build_crate(out: &Path) -> Option<PathBuf> {
    let cargo = cargo_cmd();
    if !cargo_available(&cargo) { return None; }
    let target = out.join("target_check");
    let build = Command::new(&cargo).arg("build").arg("--quiet").current_dir(out)
        .env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(build.status.success(), "cargo build failed in {}:\n{}", out.display(), String::from_utf8_lossy(&build.stderr));
    let debug = target.join("debug");
    let mut found: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = fs::read_dir(&debug) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && !p.file_name().and_then(|n| n.to_str()).unwrap_or("").contains('.') { found.push(p); }
        }
    }
    found.sort();
    found.into_iter().next()
}

fn run_with(src: &str, name: &str) -> Option<std::process::Output> {
    let base = temp_dir(name);
    let proj = base.join("proj");
    let out = base.join("out");
    write(&proj.join("main.py"), src);
    let res = build_project(&proj, &out, &[]);
    assert!(res.status.success(), "qantara build failed: {}\n{}", String::from_utf8_lossy(&res.stdout), String::from_utf8_lossy(&res.stderr));
    let exe = build_crate(&out)?;
    Some(Command::new(exe).output().unwrap())
}

#[test]
fn v040_sys_exit_codes_and_message() {
    if !cargo_available(&cargo_cmd()) { return; }
    let o = run_with("import sys\nprint(\"before\")\nsys.exit(7)\n", "exit7").unwrap();
    assert_eq!(o.status.code(), Some(7));
    assert_eq!(String::from_utf8_lossy(&o.stdout), "before\n");

    let o = run_with("import sys\nsys.exit(\"boom\")\n", "exitmsg").unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("boom"));

    let o = run_with("raise SystemExit(3)\n", "sysexit3").unwrap();
    assert_eq!(o.status.code(), Some(3));

    let o = run_with("import sys\nsys.exit()\n", "exit0").unwrap();
    assert_eq!(o.status.code(), Some(0));
}

#[test]
fn v040_entry_selection_and_stub_warning() {
    let base = temp_dir("entry");
    let proj = base.join("proj");
    let out = base.join("out");
    write(&proj.join("__main__.py"), "print(\"root ran\")\n");
    write(&proj.join("helper.py"), "print(\"helper ran\")\n");
    write(&proj.join("extras/packaging/linux/build.py"), "if __name__ == \"__main__\":\n    print(\"extras ran\")\n");
    write(&proj.join("bad.py"), "def broken(:\n    pass\n");
    let res = build_project(&proj, &out, &["--lenient"]);
    assert!(res.status.success(), "lenient build failed: {}", String::from_utf8_lossy(&res.stderr));
    let report = fs::read_to_string(out.join("report.json")).unwrap();
    assert!(report.contains("\"entry\": true"), "{}", report);
    assert!(report.contains("\"entry\": false"), "{}", report);
    assert!(report.contains("excluded path segment"), "{}", report);
    let main_rs = fs::read_to_string(out.join("src/main.rs")).unwrap();
    assert!(main_rs.contains("__main__::__qantara_entry"), "{}", main_rs);
    assert!(!main_rs.contains("build::__qantara_entry"), "{}", main_rs);
    assert!(!main_rs.contains("helper::__qantara_entry"), "{}", main_rs);
    assert!(!main_rs.contains("bad::__qantara_entry"), "{}", main_rs);
    assert!(main_rs.contains("stub module"), "{}", main_rs);
    if let Some(exe) = build_crate(&out) {
        let o = Command::new(exe).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&o.stdout), "root ran\n");
        assert!(String::from_utf8_lossy(&o.stderr).contains("stub module"));
    }
}

#[test]
fn v040_definite_assignment_patterns() {
    if !cargo_available(&cargo_cmd()) { return; }
    let src = "def choose(n):\n    if n > 0:\n        v = 1\n    else:\n        v = 2\n    return v\n\n\ndef parse(s):\n    try:\n        x = int(s)\n    except ValueError:\n        x = 0\n    return x\n\n\ndef maybe():\n    y = None\n    y = 5\n    return y\n\n\ndef loop():\n    total = 0\n    for i in range(3):\n        last = i\n        total += i\n    return total\n\n\nprint(choose(1), choose(-1), parse(\"3\"), parse(\"z\"), maybe(), loop())\n";
    let o = run_with(src, "defassign").unwrap();
    assert!(o.status.success(), "run failed: {}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "1 2 3 0 5 3");
}

#[test]
fn v040_parser_fixes_yield_from_fstring_and_subscript() {
    if !cargo_available(&cargo_cmd()) { return; }
    let src = "from typing import Tuple, List\nItem = Tuple[str, int]\nxs = [1, 2, 3]\n\n\ndef gen(items):\n    yield from items\n\n\nprint(f\"{len(xs)=}\")\nprint(list(gen(xs)))\n";
    let base = temp_dir("parsefix");
    let proj = base.join("proj");
    let out = base.join("out");
    write(&proj.join("main.py"), src);
    let res = build_project(&proj, &out, &["--lenient"]);
    assert!(res.status.success(), "build failed: {}", String::from_utf8_lossy(&res.stderr));
    let report = fs::read_to_string(out.join("report.json")).unwrap();
    assert!(!report.contains("stubbed:"), "file became stub: {}", report);
    if let Some(exe) = build_crate(&out) {
        let o = Command::new(exe).output().unwrap();
        assert!(o.status.success(), "run failed: {}", String::from_utf8_lossy(&o.stderr));
        let s = String::from_utf8_lossy(&o.stdout);
        assert!(s.contains("len(xs)=3"), "stdout: {}", s);
        assert!(s.contains("[1, 2, 3]"), "stdout: {}", s);
    }
}
