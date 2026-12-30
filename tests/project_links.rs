use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_qantara")
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, text).unwrap();
}

fn cargo_available(cargo: &str) -> bool {
    match Command::new(cargo).arg("--version").output() {
        Ok(o) => o.status.success(),
        Err(_) => false,
    }
}

fn cargo_cmd() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string())
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qantara_links_{}_{}",
        name,
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn build_and_run(out_dir: &Path, crate_name: &str) -> Option<String> {
    let cargo = cargo_cmd();
    if !cargo_available(&cargo) {
        eprintln!("cargo not available; skipping generated crate build");
        return None;
    }
    let target = out_dir.join("target_check");
    let build: Output = Command::new(&cargo)
        .arg("build")
        .arg("--quiet")
        .current_dir(out_dir)
        .env("CARGO_TARGET_DIR", &target)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "cargo build failed:\n{}\n{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    let exe = target
        .join("debug")
        .join(format!("{}{}", crate_name, std::env::consts::EXE_SUFFIX));
    assert!(exe.is_file(), "missing binary {}", exe.display());
    let run = Command::new(&exe).output().unwrap();
    assert!(
        run.status.success(),
        "running the generated crate failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    Some(String::from_utf8_lossy(&run.stdout).to_string())
}

#[test]
fn python_project_links_functions_across_files() {
    let base = temp_dir("py");
    let proj = base.join("pyproj");
    let out = base.join("out");

    write(&proj.join("a.py"), "def add(a, b):\n    return a + b\n");
    write(
        &proj.join("b.py"),
        "from .a import add\nimport a\n\n\ndef use_add():\n    return add(10, 20)\n\n\nif __name__ == \"__main__\":\n    print(add(2, 3))\n    print(a.add(4, 5))\n    print(use_add())\n",
    );

    let res = Command::new(bin())
        .arg("build")
        .arg(&proj)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        res.status.success(),
        "qantara build failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&res.stdout),
        String::from_utf8_lossy(&res.stderr)
    );

    let report = fs::read_to_string(out.join("report.json")).unwrap();
    assert!(report.contains("\"links\": ["), "{}", report);
    assert!(report.contains("\"status\": \"linked\""), "{}", report);
    assert!(report.contains("\"from_file\": \"b.py\""), "{}", report);
    assert!(report.contains("\"to_file\": \"a.py\""), "{}", report);
    assert!(report.contains("\"symbol\": \"add\""), "{}", report);
    assert!(!report.contains("\"status\": \"stub\""), "{}", report);

    let a_rs = fs::read_to_string(out.join("src/py/a.rs")).unwrap();
    assert!(a_rs.contains("pub fn add("), "{}", a_rs);
    let b_rs = fs::read_to_string(out.join("src/py/b.rs")).unwrap();
    assert!(
        b_rs.contains("crate::py::a::add("),
        "missing qualified call:\n{}",
        b_rs
    );
    assert!(
        !b_rs.contains("\nfn add("),
        "synthetic stub was not removed:\n{}",
        b_rs
    );

    if let Some(stdout) = build_and_run(&out, "pyproj") {
        let lines: Vec<&str> = stdout.lines().collect();
        assert!(lines.contains(&"5"), "stdout: {}", stdout);
        assert!(lines.contains(&"9"), "stdout: {}", stdout);
        assert!(lines.contains(&"30"), "stdout: {}", stdout);
    }
}

#[test]
fn python_project_reports_stub_links_for_constants_and_classes() {
    let base = temp_dir("pystub");
    let proj = base.join("stubproj");
    let out = base.join("out");

    write(
        &proj.join("a.py"),
        "PI = 3\n\n\nclass Box:\n    def __init__(self, v):\n        self.v = v\n",
    );
    write(&proj.join("b.py"), "from .a import PI, Box, missing\n");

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
        "qantara build failed: {}",
        String::from_utf8_lossy(&res.stderr)
    );
    let report = fs::read_to_string(out.join("report.json")).unwrap();
    assert!(report.contains("\"symbol\": \"PI\""), "{}", report);
    assert!(
        !report.contains("constant linking is not supported yet"),
        "{}",
        report
    );
    assert!(report.contains("\"symbol\": \"Box\""), "{}", report);
    assert!(
        !report.contains("class linking is not supported yet"),
        "{}",
        report
    );
    assert!(report.contains("\"symbol\": \"missing\""), "{}", report);
    assert!(report.contains("not found in module"), "{}", report);
    assert!(report.contains("\"status\": \"linked\""), "{}", report);
    assert!(report.contains("\"status\": \"stub\""), "{}", report);
}

#[test]
fn go_project_links_functions_in_same_package() {
    let base = temp_dir("go");
    let proj = base.join("goproj");
    let out = base.join("out");

    write(
        &proj.join("a.go"),
        "package main\n\nfunc add(a int, b int) int {\n    return a + b\n}\n",
    );
    write(
        &proj.join("b.go"),
        "package main\n\nimport \"fmt\"\n\nfunc main() {\n    fmt.Println(add(2, 3))\n}\n",
    );

    let res = Command::new(bin())
        .arg("build")
        .arg(&proj)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        res.status.success(),
        "qantara build failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&res.stdout),
        String::from_utf8_lossy(&res.stderr)
    );
    let report = fs::read_to_string(out.join("report.json")).unwrap();
    assert!(report.contains("\"from_file\": \"b.go\""), "{}", report);
    assert!(report.contains("\"to_file\": \"a.go\""), "{}", report);
    assert!(report.contains("\"symbol\": \"add\""), "{}", report);
    assert!(report.contains("\"status\": \"linked\""), "{}", report);
    let a_rs = fs::read_to_string(out.join("src/go/a.rs")).unwrap();
    assert!(a_rs.contains("pub fn add("), "{}", a_rs);
    let b_rs = fs::read_to_string(out.join("src/go/b.rs")).unwrap();
    assert!(b_rs.contains("crate::go::a::add("), "{}", b_rs);
    assert!(!b_rs.contains("\nfn add("), "{}", b_rs);

    if let Some(stdout) = build_and_run(&out, "goproj") {
        assert!(stdout.contains("5"), "stdout: {}", stdout);
    }
}

#[test]
fn js_project_links_imported_function() {
    let base = temp_dir("js");
    let proj = base.join("jsproj");
    let out = base.join("out");

    write(
        &proj.join("a.js"),
        "export function add(a, b) {\n  return a + b;\n}\n",
    );
    write(
        &proj.join("b.js"),
        "import { add } from \"./a.js\";\nconsole.log(add(2, 3));\n",
    );

    let res = Command::new(bin())
        .arg("build")
        .arg(&proj)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        res.status.success(),
        "qantara build failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&res.stdout),
        String::from_utf8_lossy(&res.stderr)
    );
    let report = fs::read_to_string(out.join("report.json")).unwrap();
    assert!(report.contains("\"from_file\": \"b.js\""), "{}", report);
    assert!(report.contains("\"to_file\": \"a.js\""), "{}", report);
    assert!(report.contains("\"symbol\": \"add\""), "{}", report);
    assert!(report.contains("\"status\": \"linked\""), "{}", report);
    let b_rs = fs::read_to_string(out.join("src/js/b.rs")).unwrap();
    assert!(b_rs.contains("crate::js::a::__f_"), "{}", b_rs);
    assert!(b_rs.contains("use super::rt::*;"), "{}", b_rs);

    if let Some(stdout) = build_and_run(&out, "jsproj") {
        assert!(stdout.contains("5"), "stdout: {}", stdout);
    }
}
