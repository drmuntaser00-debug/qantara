use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

fn compare_one(py: &Path, name: &str, tmp: &Path, rust: &str) {
    let rs_path = tmp.join(format!("{}.rs", name));
    let bin_path = tmp.join(name);
    fs::write(&rs_path, rust).unwrap();

    let py_out = Command::new("python3")
        .arg(py)
        .current_dir(tmp)
        .output()
        .expect("python3 is required for the fixture tests");
    assert!(
        py_out.status.success(),
        "{}: python3 failed: {}",
        name,
        String::from_utf8_lossy(&py_out.stderr)
    );

    let rc = Command::new("rustc")
        .arg("--edition=2021")
        .arg(&rs_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("rustc is required for the fixture tests");
    assert!(
        rc.status.success(),
        "{}: rustc failed:\n{}\n--- generated ---\n{}",
        name,
        String::from_utf8_lossy(&rc.stderr),
        rust
    );

    let rs_out = Command::new(&bin_path).current_dir(tmp).output().unwrap();
    assert!(
        rs_out.status.success(),
        "{}: generated program exited unsuccessfully: {}",
        name,
        String::from_utf8_lossy(&rs_out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&rs_out.stdout),
        String::from_utf8_lossy(&py_out.stdout),
        "{}: output differs from python\n--- generated ---\n{}",
        name,
        rust
    );
}

#[test]
fn fixtures_match_python() {
    let dir = fixture_dir();
    let mut entries: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("fixtures folder")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().map(|x| x == "py").unwrap_or(false))
        .collect();
    entries.sort();
    assert!(!entries.is_empty(), "no fixtures found");

    let tmp = std::env::temp_dir().join(format!("qantara_test_{}", std::process::id()));
    fs::create_dir_all(&tmp).unwrap();

    for py in entries {
        let name = py.file_stem().unwrap().to_string_lossy().to_string();
        let src = fs::read_to_string(&py).unwrap();
        let rust =
            qantara::convert(&src).unwrap_or_else(|e| panic!("{}: convert failed: {}", name, e));
        compare_one(&py, &name, &tmp, &rust);
    }
}

#[test]
fn multifile_fixtures_match_python() {
    let dir = fixture_dir();
    let tmp = std::env::temp_dir().join(format!("qantara_multifile_{}", std::process::id()));
    fs::create_dir_all(&tmp).unwrap();
    let mut found = 0;
    let mut dirs: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("fixtures folder")
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    for d in dirs {
        let main_py = d.join("main.py");
        if !main_py.is_file() {
            continue;
        }
        found += 1;
        let name = d.file_name().unwrap().to_string_lossy().to_string();
        let src = fs::read_to_string(&main_py).unwrap();
        let rust = qantara::convert_file(&src, &main_py)
            .unwrap_or_else(|e| panic!("{}: convert failed: {}", name, e));
        compare_one(&main_py, &format!("mf_{}", name), &tmp, &rust);
    }
    assert!(found > 0, "no multi-file fixtures found");
}

#[test]
fn rejects_out_of_scope_code() {
    assert!(qantara::convert("x = [1, \"a\"]\n").is_err());
    assert!(qantara::convert("x = f(1)\n").is_err());
    assert!(qantara::convert("x = input()\n").is_err());
    assert!(qantara::convert("a = 1\nb = 2\nok = a < b < 3\n").is_err());
    assert!(qantara::convert("x = {}\n").is_err());
    assert!(qantara::convert("for i in range(0, 5, 0):\n    print(i)\n").is_err());
    assert!(qantara::convert("for i, v in [1, 2]:\n    print(i)\n").is_err());
    assert!(qantara::convert("global x\nx = 1\n").is_err());
    assert!(qantara::convert("import numpy\n").is_err());
    assert!(qantara::convert("x = lambda: 1\n").is_err());
    assert!(qantara::convert("x = yield 1\n").is_err());
    assert!(qantara::convert("try:\n    x = 1\nfinally:\n    y = 2\n").is_err());
}

#[test]
fn rejects_new_out_of_scope_code() {
    assert!(qantara::convert("x = 1\n@staticmethod\ndef f():\n    return 1\n").is_err());
    assert!(qantara::convert("class A:\n    pass\nclass B:\n    pass\nclass C(A, B):\n    pass\n").is_err());
    assert!(qantara::convert("@property\ndef f():\n    return 1\n").is_err());
    assert!(qantara::convert("def f():\n    raise\n").is_err());
    assert!(qantara::convert("import functools\nf = functools.partial(len)\n").is_err());
}

#[test]
fn mixed_type_boolops_are_rejected_until_dynamic_values_exist() {
    let err = qantara::convert("value = 0 or \"fallback\"\n").unwrap_err();
    assert!(
        err.contains("mixed-type 'and'/'or'"),
        "unexpected error: {}",
        err
    );
}

#[test]
fn input_error_is_clear() {
    let err = qantara::convert("name = input()\n").unwrap_err();
    assert!(err.contains("input()"), "unexpected error: {}", err);
}

#[test]
fn unsupported_import_is_clear() {
    let err = qantara::convert("import numpy as np\n").unwrap_err();
    assert!(err.contains("unsupported import"), "unexpected error: {}", err);
}
