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

/// Build the generated crate with `cargo build` and return the stdout of
/// running it. Skips (returns None) when cargo is not available.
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
fn module_ident_is_safe() {
    assert_eq!(qantara::project_mode::module_ident("a/b.py"), "a_b");
    assert_eq!(qantara::project_mode::module_ident("My File.py"), "my_file");
    assert_eq!(qantara::project_mode::module_ident("2fast.py"), "m_2fast");
    assert_eq!(qantara::project_mode::module_ident("type.py"), "type_m");
    assert_eq!(qantara::project_mode::module_ident("__init__.py"), "init");
}

#[test]
fn project_mode_builds_mixed_language_crate() {
    let base: PathBuf = std::env::temp_dir().join(format!(
        "qantara_project_main_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&base);
    let proj = base.join("mixedproj");
    let out = base.join("out");

    write(
        &proj.join("hello.py"),
        "def greet(name):\n    return \"Hello, \" + name\n\n\ndef main():\n    print(greet(\"from Python\"))\n\n\nif __name__ == \"__main__\":\n    main()\n",
    );
    write(&proj.join("app.js"), "console.log(\"hello from JavaScript\");\n");
    write(
        &proj.join("main.go"),
        "package main\n\nimport \"fmt\"\n\nfunc main() {\n    fmt.Println(\"hello from Go\")\n}\n",
    );
    write(
        &proj.join("web/index.html"),
        "<html><body>hi</body></html>\n",
    );
    write(
        &proj.join("lib/calc.dart"),
        "void main() { print('dart'); }\n",
    );
    write(
        &proj.join("node_modules/pkg/index.js"),
        "console.log('must be ignored');\n",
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

    // Output crate structure.
    assert!(out.join("Cargo.toml").is_file(), "missing Cargo.toml");
    assert!(out.join("report.json").is_file(), "missing report.json");
    assert!(out.join("src/main.rs").is_file(), "missing src/main.rs");
    assert!(out.join("src/py/mod.rs").is_file(), "missing src/py/mod.rs");
    assert!(out.join("src/js/mod.rs").is_file(), "missing src/js/mod.rs");
    assert!(out.join("src/go/mod.rs").is_file(), "missing src/go/mod.rs");
    assert!(out.join("src/py/hello.rs").is_file(), "missing py module");
    assert!(out.join("src/js/app.rs").is_file(), "missing js module");
    assert!(out.join("src/go/main.rs").is_file(), "missing go module");

    let cargo_toml = fs::read_to_string(out.join("Cargo.toml")).unwrap();
    assert!(cargo_toml.contains("name = \"mixedproj\""), "{}", cargo_toml);
    assert!(cargo_toml.contains("edition = \"2021\""), "{}", cargo_toml);
    assert!(!cargo_toml.contains("[dependencies]"), "{}", cargo_toml);

    let main_rs = fs::read_to_string(out.join("src/main.rs")).unwrap();
    assert!(main_rs.contains("mod py;"), "{}", main_rs);
    assert!(main_rs.contains("mod js;"), "{}", main_rs);
    assert!(main_rs.contains("mod go;"), "{}", main_rs);
    let js_pos = main_rs
        .find("js::app::__qantara_entry();")
        .unwrap_or_else(|| panic!("missing js call in:\n{}", main_rs));
    let py_pos = main_rs
        .find("py::hello::__qantara_entry();")
        .unwrap_or_else(|| panic!("missing py call in:\n{}", main_rs));
    let go_pos = main_rs
        .find("go::main::__qantara_entry();")
        .unwrap_or_else(|| panic!("missing go call in:\n{}", main_rs));
    assert!(
        js_pos < py_pos && py_pos < go_pos,
        "calls not in source-path order:\n{}",
        main_rs
    );

    let py_mod = fs::read_to_string(out.join("src/py/hello.rs")).unwrap();
    assert!(
        py_mod.contains("pub fn __qantara_entry()"),
        "python module has no entry"
    );
    assert!(
        !py_mod.contains("fn main() {"),
        "python module still has a top-level main"
    );
    let js_mod = fs::read_to_string(out.join("src/js/app.rs")).unwrap();
    assert!(
        js_mod.contains("pub fn __qantara_entry()"),
        "js module has no entry"
    );
    let go_mod = fs::read_to_string(out.join("src/go/main.rs")).unwrap();
    assert!(
        go_mod.contains("pub fn __qantara_entry()"),
        "go module has no entry"
    );

    // report.json contents.
    let report = fs::read_to_string(out.join("report.json")).unwrap();
    assert!(report.contains("\"converted\": 3"), "{}", report);
    assert!(report.contains("\"skipped\": 2"), "{}", report);
    assert!(report.contains("\"error\": 0"), "{}", report);
    assert!(report.contains("\"status\": \"skipped\""), "{}", report);
    assert!(
        report.contains("unsupported language (.html)"),
        "{}",
        report
    );
    assert!(
        report.contains("unsupported language (.dart)"),
        "{}",
        report
    );
    assert!(report.contains("\"path\": \"app.js\""), "{}", report);
    assert!(report.contains("\"rust_module\": \"py::hello\""), "{}", report);
    assert!(!report.contains("\"status\": \"error\""), "{}", report);
    assert!(
        !report.contains("node_modules"),
        "ignored directory leaked into report:\n{}",
        report
    );

    // Compile the generated crate and run it: the three languages' lines
    // must appear, in deterministic order (source-path order).
    if let Some(stdout) = build_and_run(&out, "mixedproj") {
        let js = stdout
            .find("from JavaScript")
            .unwrap_or_else(|| panic!("missing JavaScript output in:\n{}", stdout));
        let py = stdout
            .find("from Python")
            .unwrap_or_else(|| panic!("missing Python output in:\n{}", stdout));
        let go = stdout
            .find("from Go")
            .unwrap_or_else(|| panic!("missing Go output in:\n{}", stdout));
        assert!(
            js < py && py < go,
            "unexpected output order:\n{}",
            stdout
        );
    }
}

#[test]
fn project_mode_strict_errors_and_lenient_stub() {
    let base: PathBuf = std::env::temp_dir().join(format!(
        "qantara_project_errors_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&base);
    let proj = base.join("errproj");

    write(
        &proj.join("ok.py"),
        "def main():\n    print(\"fine\")\n\n\nif __name__ == \"__main__\":\n    main()\n",
    );
    write(&proj.join("bad.py"), "def broken(:\n    pass\n");
    write(&proj.join("brace.py"), "s = f\"{oops\"\n");
    write(&proj.join("README.md"), "# notes\n");

    // Strict mode: the bad file is an error and the command exits non-zero,
    // but the report and the rest of the crate are still written.
    let strict_out = base.join("strict_out");
    let res = Command::new(bin())
        .arg("build")
        .arg(&proj)
        .arg("-o")
        .arg(&strict_out)
        .output()
        .unwrap();
    assert!(
        !res.status.success(),
        "strict mode should exit non-zero on bad.py"
    );
    let report = fs::read_to_string(strict_out.join("report.json")).unwrap();
    assert!(report.contains("\"converted\": 1"), "{}", report);
    assert!(report.contains("\"skipped\": 1"), "{}", report);
    assert!(report.contains("\"error\": 2"), "{}", report);
    assert!(report.contains("not a source file (.md)"), "{}", report);
    assert!(report.contains("\"path\": \"bad.py\""), "{}", report);
    assert!(strict_out.join("src/py/ok.rs").is_file());
    assert!(!strict_out.join("src/py/bad.rs").exists());
    assert!(!strict_out.join("src/py/brace.rs").exists());
    let main_rs = fs::read_to_string(strict_out.join("src/main.rs")).unwrap();
    assert!(!main_rs.contains("bad"), "{}", main_rs);

    // Lenient mode: the bad file becomes a panicking stub module and the
    // crate still builds.
    let lenient_out = base.join("lenient_out");
    let res2 = Command::new(bin())
        .arg("build")
        .arg(&proj)
        .arg("-o")
        .arg(&lenient_out)
        .arg("--lenient")
        .output()
        .unwrap();
    assert!(
        res2.status.success(),
        "lenient mode should succeed: {}",
        String::from_utf8_lossy(&res2.stderr)
    );
    let report2 = fs::read_to_string(lenient_out.join("report.json")).unwrap();
    assert!(report2.contains("\"converted\": 1"), "{}", report2);
    assert!(report2.contains("\"error\": 2"), "{}", report2);
    assert!(report2.contains("stubbed:"), "{}", report2);
    let bad_mod = fs::read_to_string(lenient_out.join("src/py/bad.rs")).unwrap();
    assert!(bad_mod.contains("pub fn __qantara_entry()"), "{}", bad_mod);
    assert!(bad_mod.contains("panic!"), "{}", bad_mod);
    let brace_mod = fs::read_to_string(lenient_out.join("src/py/brace.rs")).unwrap();
    assert!(brace_mod.contains("panic!(\"{}\","), "{}", brace_mod);
    let main2 = fs::read_to_string(lenient_out.join("src/main.rs")).unwrap();
    assert!(
        !main2.contains("py::bad::__qantara_entry();"),
        "stub module must not be run from main:\n{}",
        main2
    );
    assert!(
        main2.contains("stub module"),
        "main should warn about stub modules:\n{}",
        main2
    );

    // Strict output crate still compiles (the stub file is not referenced;
    // in lenient mode we only compile, the stub would panic if run).
    let cargo = cargo_cmd();
    if cargo_available(&cargo) {
        let build = Command::new(&cargo)
            .arg("build")
            .arg("--quiet")
            .current_dir(&strict_out)
            .env("CARGO_TARGET_DIR", strict_out.join("target_check"))
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "strict crate build failed:\n{}",
            String::from_utf8_lossy(&build.stderr)
        );
        let build2 = Command::new(&cargo)
            .arg("build")
            .arg("--quiet")
            .current_dir(&lenient_out)
            .env("CARGO_TARGET_DIR", lenient_out.join("target_check"))
            .output()
            .unwrap();
        assert!(
            build2.status.success(),
            "lenient crate build failed:\n{}",
            String::from_utf8_lossy(&build2.stderr)
        );
    }
}

#[test]
fn project_mode_sanitizes_and_dedupes_module_names() {
    let base: PathBuf = std::env::temp_dir().join(format!(
        "qantara_project_names_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&base);
    let proj = base.join("nameproj");

    write(&proj.join("Data Tools.py"), "print(1)\n");
    write(&proj.join("data_tools.py"), "print(2)\n");
    write(&proj.join("type.py"), "print(3)\n");
    write(&proj.join("2fast.py"), "print(4)\n");

    let out = base.join("out");
    let res = Command::new(bin())
        .arg("project")
        .arg(&proj)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        res.status.success(),
        "qantara project failed: {}",
        String::from_utf8_lossy(&res.stderr)
    );
    let report = fs::read_to_string(out.join("report.json")).unwrap();
    assert!(report.contains("\"converted\": 4"), "{}", report);
    assert!(report.contains("\"rust_module\": \"py::data_tools\""), "{}", report);
    assert!(
        report.contains("\"rust_module\": \"py::data_tools_2\""),
        "{}",
        report
    );
    assert!(report.contains("\"rust_module\": \"py::type_m\""), "{}", report);
    assert!(report.contains("\"rust_module\": \"py::m_2fast\""), "{}", report);
    assert!(out.join("src/py/data_tools.rs").is_file());
    assert!(out.join("src/py/data_tools_2.rs").is_file());
    assert!(out.join("src/py/type_m.rs").is_file());
    assert!(out.join("src/py/m_2fast.rs").is_file());
    let main_rs = fs::read_to_string(out.join("src/main.rs")).unwrap();
    assert!(
        !main_rs.contains("py::data_tools::__qantara_entry();"),
        "files without __main__ guard are not entry points:\n{}",
        main_rs
    );

    // The generated crate compiles even without any entry call.
    let cargo = cargo_cmd();
    if cargo_available(&cargo) {
        let build = Command::new(&cargo)
            .arg("build")
            .arg("--quiet")
            .current_dir(&out)
            .env("CARGO_TARGET_DIR", out.join("target_check"))
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "names crate build failed:\n{}",
            String::from_utf8_lossy(&build.stderr)
        );
    }
}
