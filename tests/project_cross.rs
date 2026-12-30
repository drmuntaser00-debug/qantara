use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_qantara")
}

fn write(path: &Path, source: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, source).unwrap();
}

fn project(name: &str) -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!(
        "qantara_cross_{}_{}_{}",
        name,
        std::process::id(),
        std::thread::current().name().unwrap_or("test")
    ));
    let _ = fs::remove_dir_all(&base);
    (base.join("project"), base.join("out"))
}

fn build(project: &Path, out: &Path) {
    let result = Command::new(bin())
        .arg("build")
        .arg(project)
        .arg("-o")
        .arg(out)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "qantara build failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}

fn run(out: &Path, name: &str) -> String {
    let target = out.join("target_cross_test");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let build = Command::new(cargo)
        .args(["build", "--quiet"])
        .current_dir(out)
        .env("CARGO_TARGET_DIR", &target)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "generated crate did not compile:\n{}\n{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    let exe = target
        .join("debug")
        .join(format!("{}{}", name, std::env::consts::EXE_SUFFIX));
    let output = Command::new(exe).output().unwrap();
    assert!(
        output.status.success(),
        "generated program failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).to_string()
}

#[test]
fn js_calls_python_primitive_functions() {
    let (proj, out) = project("js_py");
    write(
        &proj.join("a.py"),
        "def add(a: int, b: int) -> int:\n    return a + b\n\ndef shout(s: str) -> str:\n    return s.upper()\n",
    );
    write(
        &proj.join("b.js"),
        "import { add, shout } from './a.py';\nconsole.log(add(10, 20));\nconsole.log(shout('hello'));\n",
    );
    build(&proj, &out);
    let stdout = run(&out, "project");
    assert_eq!(stdout.lines().collect::<Vec<_>>(), vec!["30", "HELLO"]);
    let report = fs::read_to_string(out.join("report.json")).unwrap();
    assert!(report.contains("\"from_lang\": \"js\""), "{}", report);
    assert!(report.contains("\"to_lang\": \"py\""), "{}", report);
    assert!(report.contains("\"status\": \"linked\""), "{}", report);
}

#[test]
fn python_calls_javascript_primitive_function() {
    let (proj, out) = project("py_js");
    write(
        &proj.join("mod.js"),
        "export function double(x) { return x * 2; }\n",
    );
    write(
        &proj.join("main.py"),
        "from mod import double\nprint(double(21))\n",
    );
    build(&proj, &out);
    assert_eq!(run(&out, "project").trim(), "42");
    let report = fs::read_to_string(out.join("report.json")).unwrap();
    assert!(report.contains("\"from_lang\": \"py\""), "{}", report);
    assert!(report.contains("\"to_lang\": \"js\""), "{}", report);
}

#[test]
fn go_annotation_calls_python_function() {
    let (proj, out) = project("go_py");
    write(
        &proj.join("a.py"),
        "def add(a: int, b: int) -> int:\n    return a + b\n",
    );
    write(
        &proj.join("main.go"),
        "package main\nimport \"fmt\"\n// qantara:python \"./a.py\"\nfunc main() { fmt.Println(add(20, 22)) }\n",
    );
    build(&proj, &out);
    assert_eq!(run(&out, "project").trim(), "42");
    let report = fs::read_to_string(out.join("report.json")).unwrap();
    assert!(report.contains("\"from_lang\": \"go\""), "{}", report);
    assert!(report.contains("\"to_lang\": \"py\""), "{}", report);
}

#[test]
fn non_primitive_cross_language_signature_is_a_reported_stub() {
    let (proj, out) = project("non_primitive");
    write(
        &proj.join("a.py"),
        "def first(items: list) -> int:\n    return items[0]\n",
    );
    write(
        &proj.join("b.js"),
        "import { first } from './a.py';\nconsole.log('stub retained');\n",
    );
    build(&proj, &out);
    let report = fs::read_to_string(out.join("report.json")).unwrap();
    assert!(
        report.contains("cross-language non-primitive signature"),
        "{}",
        report
    );
    assert!(report.contains("\"status\": \"stub\""), "{}", report);
    assert!(report.contains("\"from_lang\": \"js\""), "{}", report);
    assert!(report.contains("\"to_lang\": \"py\""), "{}", report);
    assert_eq!(run(&out, "project").trim(), "stub retained");
}

#[test]
fn wrong_typed_js_argument_panics_with_target_function_name() {
    let (proj, out) = project("wrong_type");
    write(
        &proj.join("a.py"),
        "def add(a: int, b: int) -> int:\n    return a + b\n",
    );
    write(
        &proj.join("b.js"),
        "import { add } from './a.py';\nconsole.log(add('not-an-int', 2));\n",
    );
    build(&proj, &out);
    let target = out.join("target_cross_panic");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let build = Command::new(cargo)
        .args(["build", "--quiet"])
        .current_dir(&out)
        .env("CARGO_TARGET_DIR", &target)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "generated crate did not compile:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let exe = target
        .join("debug")
        .join(format!("project{}", std::env::consts::EXE_SUFFIX));
    let output = Command::new(exe).output().unwrap();
    assert!(!output.status.success(), "wrong type should panic");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("add"), "panic omitted function name: {}", stderr);
}

// The tests above intentionally exercise generated binaries, not only emitted Rust text.
