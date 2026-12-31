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
    let dir = std::env::temp_dir().join(format!("qantara_v0421_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

/// Build the generated crate and return its stdout. Returns None when cargo
/// is not available (the conversion checks still ran).
fn build_and_run(out: &Path, crate_name: &str) -> Option<String> {
    let cargo = cargo_cmd();
    if !cargo_available(&cargo) {
        eprintln!("cargo not available; skipping generated crate build");
        return None;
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
    let exe = target
        .join("debug")
        .join(format!("{}{}", crate_name, std::env::consts::EXE_SUFFIX));
    assert!(exe.is_file(), "missing binary {}", exe.display());
    let run = Command::new(&exe).output().unwrap();
    assert!(
        run.status.success(),
        "running generated crate failed:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    Some(String::from_utf8_lossy(&run.stdout).to_string())
}

/// v0.42.1: class names, struct fields and method names that are Rust keywords
/// are escaped, `sys.stderr` is a real value whose type is QStderr, and a
/// self-recursive return expression is typed instead of becoming a stub.
#[test]
fn keyword_members_stderr_and_recursion_compile_and_run() {
    let dir = temp_dir("members");
    let proj = dir.join("proj");
    let out = dir.join("out");
    write(
        &proj.join("nodes.py"),
        "class match:\n    def __init__(self, fn, pub):\n        self.fn = fn\n        self.pub = pub\n        self.type = fn + pub\n        self.mod = 1\n        self.move = 2\n        self.ref = 4\n        self.where = 5\n\n    def loop(self, mov):\n        return self.fn + self.pub + self.type + mov\n\n\ndef main():\n    m = match(2, 3)\n    print(m.loop(4))\n\n\nif __name__ == \"__main__\":\n    main()\n",
    );
    write(
        &proj.join("rec.py"),
        "def fact(n: int) -> int:\n    return 1 if n in {0, 1} else n * fact(n - 1)\n\n\ndef main():\n    print(fact(5))\n\n\nif __name__ == \"__main__\":\n    main()\n",
    );
    write(
        &proj.join("err.py"),
        "import sys\n\n\nclass Parser:\n    def print_usage(self, file):\n        pass\n\n    def error(self, message):\n        self.print_usage(sys.stderr)\n\n\ndef main():\n    p = Parser()\n    p.error(\"bad\")\n    print(\"ok\")\n\n\nif __name__ == \"__main__\":\n    main()\n",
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
    let read = |rel: &str| fs::read_to_string(out.join(rel)).unwrap_or_default();
    let main_rs = read("src/main.rs");
    let report = read("report.json");
    let py_nodes = read("src/py/nodes.rs");
    let py_rec = read("src/py/rec.rs");
    let py_err = read("src/py/err.rs");
    let ctx = format!("\n--- main.rs ---\n{}\n--- report.json ---\n{}", main_rs, report);
    assert!(
        !main_rs.contains("NotImplementedError"),
        "main has stubs{}",
        ctx
    );
    for (name, text) in [("nodes", &py_nodes), ("rec", &py_rec), ("err", &py_err)] {
        assert!(
            !text.contains("NotImplementedError"),
            "{} has a stub:\n{}{}",
            name,
            text,
            ctx
        );
    }
    assert!(
        py_nodes.contains("r#fn"),
        "struct field not escaped:\n{}",
        py_nodes
    );
    assert!(py_err.contains("QStderr"), "missing QStderr value/type");
    if let Some(stdout) = build_and_run(&out, "proj") {
        assert!(stdout.contains("14"), "unexpected stdout: {:?}{}", stdout, ctx);
        assert!(
            stdout.contains("120"),
            "unexpected stdout: {:?}{}",
            stdout,
            ctx
        );
        assert!(
            stdout.contains("ok"),
            "unexpected stdout: {:?}{}",
            stdout,
            ctx
        );
    }
    let _ = fs::remove_dir_all(&dir);
}
