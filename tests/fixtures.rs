use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

fn python_cmd() -> &'static str {
    if Command::new("python3").arg("--version").output().is_ok() {
        "python3"
    } else {
        "python"
    }
}

fn rustc_build(name: &str, tmp: &Path, rust: &str) -> PathBuf {
    let rs_path = tmp.join(format!("{}.rs", name));
    let bin_path = tmp.join(name);
    fs::write(&rs_path, rust).unwrap();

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
    bin_path
}


fn fnv64_hex(data: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in data {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", h)
}

fn load_golden() -> std::collections::HashMap<String, (String, usize)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
        .join("INDEX.md");
    let text = fs::read_to_string(&path).expect("tests/golden/INDEX.md exists");
    let mut map = std::collections::HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        if let (Some(name), Some(hash), Some(bytes)) = (parts.next(), parts.next(), parts.next()) {
            map.insert(
                name.to_string(),
                (hash.to_string(), bytes.parse::<usize>().unwrap_or(0)),
            );
        }
    }
    map
}

fn check_golden(name: &str, stdout: &[u8]) {
    let golden = load_golden();
    let key = name.strip_prefix("mf_").unwrap_or(name);
    let (expected_hash, expected_len) = golden
        .get(key)
        .unwrap_or_else(|| panic!("no golden entry for {} (tests/golden/INDEX.md)", key));
    assert_eq!(
        stdout.len(),
        *expected_len,
        "{}: stdout byte length differs from golden snapshot",
        key
    );
    assert_eq!(
        &fnv64_hex(stdout),
        expected_hash,
        "{}: stdout fingerprint differs from golden snapshot",
        key
    );
}

fn compare_one(py: &Path, name: &str, tmp: &Path, rust: &str) {
    let bin_path = rustc_build(name, tmp, rust);

    let py_out = Command::new(python_cmd())
        .arg(py)
        .current_dir(tmp)
        .output()
        .expect("python is required for the fixture tests");
    assert!(
        py_out.status.success(),
        "{}: python failed: {}",
        name,
        String::from_utf8_lossy(&py_out.stderr)
    );

    let rs_out = Command::new(&bin_path).current_dir(tmp).output().unwrap();
    assert!(
        rs_out.status.success(),
        "{}: rust binary failed:\n{}\n--- generated ---\n{}",
        name,
        String::from_utf8_lossy(&rs_out.stderr),
        rust
    );
    assert_eq!(
        String::from_utf8_lossy(&rs_out.stdout),
        String::from_utf8_lossy(&py_out.stdout),
        "{}: output differs from python\n--- generated ---\n{}",
        name,
        rust
    );
    // Pin the expected stdout so drift in either python3 or the Rust binary fails.
    check_golden(name, &py_out.stdout);
    check_golden(name, &rs_out.stdout);
}

fn compare_error(py: &Path, name: &str, tmp: &Path, rust: &str) {
    let bin_path = rustc_build(name, tmp, rust);

    let py_out = Command::new(python_cmd())
        .arg(py)
        .current_dir(tmp)
        .output()
        .expect("python is required for the fixture tests");
    assert!(!py_out.status.success(), "{}: python unexpectedly succeeded", name);
    assert!(!py_out.stderr.is_empty(), "{}: python produced no error message", name);

    let rs_out = Command::new(&bin_path).current_dir(tmp).output().unwrap();
    assert!(!rs_out.status.success(), "{}: rust binary unexpectedly succeeded", name);
    assert!(
        !rs_out.stderr.is_empty(),
        "{}: rust binary produced no error message",
        name
    );
    assert_eq!(
        String::from_utf8_lossy(&rs_out.stdout),
        String::from_utf8_lossy(&py_out.stdout),
        "{}: partial output differs from python\n--- generated ---\n{}",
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

    let has_bs4 = Command::new(python_cmd())
        .args(["-c", "import bs4"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    for py in entries {
        let name = py.file_stem().unwrap().to_string_lossy().to_string();
        let src = fs::read_to_string(&py).unwrap();
        if name == "102_v053_bs4" && !has_bs4 {
            eprintln!("skipping 102_v053_bs4: python3 has no bs4 installed (covered by tests/v053.rs)");
            continue;
        }
        let rust =
            qantara::convert(&src).unwrap_or_else(|e| panic!("{}: convert failed: {}", name, e));
        compare_one(&py, &name, &tmp, &rust);
    }
}

#[test]
fn error_fixtures_fail_like_python() {
    let dir = fixture_dir().join("errors");
    let mut entries: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("fixtures/errors folder")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().map(|x| x == "py").unwrap_or(false))
        .collect();
    entries.sort();
    assert!(!entries.is_empty(), "no error fixtures found");

    let tmp = std::env::temp_dir().join(format!("qantara_errors_{}", std::process::id()));
    fs::create_dir_all(&tmp).unwrap();

    for py in entries {
        let name = py.file_stem().unwrap().to_string_lossy().to_string();
        let src = fs::read_to_string(&py).unwrap();
        let rust =
            qantara::convert(&src).unwrap_or_else(|e| panic!("{}: convert failed: {}", name, e));
        compare_error(&py, &format!("err_{}", name), &tmp, &rust);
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
        .filter(|p| p.is_dir() && p.file_name().map(|n| n != "errors").unwrap_or(false))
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
    assert!(qantara::convert("x = [[1], 1]\n").is_err());
    assert!(qantara::convert("x = f(1)\n").is_err());
    assert!(qantara::convert("x = input()\n").is_err());
    assert!(qantara::convert("a = 1\nb = 2\nok = a < b < 3\n").is_ok());
    assert!(qantara::convert("x = {}\n").is_ok());
    assert!(qantara::convert("for i in range(0, 5, 0):\n    print(i)\n").is_err());
    assert!(qantara::convert("for i, v in [1, 2]:\n    print(i)\n").is_err());
    assert!(qantara::convert("global x\nx = 1\n").is_err());
    assert!(qantara::convert("import numpy\n").is_err());
    assert!(qantara::convert("x = lambda: 1\n").is_err());
    assert!(qantara::convert("x = yield 1\n").is_err());
    assert!(qantara::convert("try:\n    x = 1\nfinally:\n    y = 2\n").is_ok());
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
fn rejects_overflowing_int_literal() {
    let err = qantara::convert("x = 99999999999999999999\n").unwrap_err();
    assert!(
        err.contains("does not fit in i64"),
        "unexpected error: {}",
        err
    );
    assert!(
        err.contains("big integers are not supported yet"),
        "unexpected error: {}",
        err
    );
    assert!(qantara::convert("x = 9223372036854775807\n").is_ok());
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


#[test]
fn rejects_v09_out_of_scope() {
    assert!(qantara::convert("def f(**kw):\n    return 1\n").is_ok());
    let e2 = qantara::convert("@deco\ndef g():\n    return 1\n").unwrap_err();
    assert!(
        e2.contains("decorator @deco is not supported"),
        "unexpected error: {}",
        e2
    );
    let e3 = qantara::convert("match 1:\n    case [a, *rest]:\n        print(a)\n").unwrap_err();
    assert!(
        e3.contains("star patterns are not supported"),
        "unexpected error: {}",
        e3
    );
    let e4 = qantara::convert("def f(a=1):\n    return a\nprint(f(1, a=2))\n").unwrap_err();
    assert!(
        e4.contains("multiple values for argument 'a'"),
        "unexpected error: {}",
        e4
    );
    let e5 = qantara::convert("def f(a):\n    return a\nprint(f(b=1))\n").unwrap_err();
    assert!(
        e5.contains("unexpected keyword argument 'b'"),
        "unexpected error: {}",
        e5
    );
    let e6 = qantara::convert("def f(a=1, b):\n    return a\n").unwrap_err();
    assert!(
        e6.contains("non-default argument follows default argument"),
        "unexpected error: {}",
        e6
    );
    let e7 = qantara::convert("def f(a):\n    return a\nprint(f())\n").unwrap_err();
    assert!(
        e7.contains("missing required argument 'a'"),
        "unexpected error: {}",
        e7
    );
}


#[test]
fn rejects_v10_out_of_scope() {
    let e1 = qantara::convert("def f(a, *, b):\n    return a\nprint(f(1))\n").unwrap_err();
    assert!(
        e1.contains("missing required keyword-only argument 'b'"),
        "unexpected error: {}",
        e1
    );
    let ok_mixed_kw = qantara::convert("def f(a, **kw):\n    return a\nprint(f(1, x=1, y=\"s\"))\n")
        .expect("mixed **kwargs lower to QVal");
    assert!(
        ok_mixed_kw.contains("HashMap<String, QVal>"),
        "mixed **kwargs codegen: {}",
        ok_mixed_kw
    );
    let e3 = qantara::convert("match 1:\n    case [a, b]:\n        print(a)\n").unwrap_err();
    assert!(
        e3.contains("pattern is a sequence"),
        "unexpected error: {}",
        e3
    );
    let e4 = qantara::convert("assert 1 == 1, 5\n").unwrap_err();
    assert!(
        e4.contains("assert message must be a string"),
        "unexpected error: {}",
        e4
    );
    let e5 = qantara::convert("match 1:\n    case Point(x=0):\n        print(1)\n").unwrap_err();
    assert!(
        e5.contains("pattern is class 'Point'"),
        "unexpected error: {}",
        e5
    );
}


#[test]
fn raw_rust_escape_hatch_compiles_and_runs_like_python() {
    let src = "# qantara: rust-fn\ndef half(x):\n    return x // 2\n\n# qantara: raw-rust begin\nfn half(x: i64) -> i64 {\n    x / 2\n}\n# qantara: raw-rust end\n\ndef triple(x):\n    return x * 3\n\nfor n in [4, 6, 10]:\n    print(half(n) + triple(n))\n";
    let rust = qantara::convert(src).expect("raw-rust source converts");
    assert!(
        rust.contains("fn half(x: i64) -> i64 {\n    x / 2\n}"),
        "raw block missing:\n{}",
        rust
    );
    let tmp = std::env::temp_dir().join(format!("qantara_raw_{}", std::process::id()));
    fs::create_dir_all(&tmp).unwrap();
    let bin = rustc_build("raw_rust_escape", &tmp, &rust);
    let out = Command::new(&bin).output().unwrap();
    assert!(
        out.status.success(),
        "raw-rust binary failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "14\n21\n35\n",
        "raw-rust output differs from python output"
    );
}

#[test]
fn lenient_stub_output_compiles_and_panics_at_runtime() {
    let src = "def add(a, b):\n    return a + b\n\ndef broken(x):\n    x = 1\n    x = \"two\"\n    return x\n\nprint(add(2, 3))\n";
    let mut opts = qantara::Options::new();
    opts.lenient = true;
    let rust = qantara::convert_file_opts(src, Path::new("main.py"), &opts)
        .expect("lenient conversion succeeds");
    let tmp = std::env::temp_dir().join(format!("qantara_lenient_{}", std::process::id()));
    fs::create_dir_all(&tmp).unwrap();
    let bin = rustc_build("lenient_stub", &tmp, &rust);
    let out = Command::new(&bin).output().unwrap();
    assert!(
        out.status.success(),
        "lenient binary failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "5");

    let src2 = "def broken():\n    x = 1\n    x = input()\n    return x\nprint(broken())\n";
    let rust2 = qantara::convert_file_opts(src2, Path::new("main.py"), &opts)
        .expect("lenient conversion succeeds for the panic case");
    let bin2 = rustc_build("lenient_panic", &tmp, &rust2);
    let out2 = Command::new(&bin2).output().unwrap();
    assert!(!out2.status.success(), "stub should panic at runtime");
    let err2 = String::from_utf8_lossy(&out2.stderr);
    assert!(
        err2.contains("NotImplementedError: qantara could not translate function broken"),
        "panic message missing: {}",
        err2
    );
}
