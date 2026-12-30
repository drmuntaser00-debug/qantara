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
    let dir = std::env::temp_dir().join(format!("qantara_trace_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn trace_fixtures_match_python_and_golden() {
    if !have("rustc") {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("traces");
    let mut entries: Vec<PathBuf> = fs::read_dir(&root)
        .expect("tests/traces exists")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("py"))
        .collect();
    entries.sort();
    assert!(entries.len() >= 5, "expected at least 5 trace fixtures");
    let py = if have("python3") { Some("python3") } else { None };
    for pyfile in entries {
        let name = pyfile.file_stem().and_then(|x| x.to_str()).unwrap().to_string();
        let golden_path = pyfile.with_extension("out");
        let golden = fs::read_to_string(&golden_path)
            .unwrap_or_else(|_| panic!("missing golden trace {}", golden_path.display()));
        let dir = temp_dir(&name);
        let rs = dir.join("main.rs");
        let exe = dir.join("main_bin");
        let conv = Command::new(bin())
            .arg(&pyfile)
            .arg("--lenient")
            .arg("-o")
            .arg(&rs)
            .output()
            .unwrap();
        assert!(
            conv.status.success(),
            "{}: convert failed: {}",
            name,
            String::from_utf8_lossy(&conv.stderr)
        );
        let build = Command::new("rustc")
            .arg("--edition=2021")
            .arg(&rs)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "{}: rustc failed:\n{}",
            name,
            String::from_utf8_lossy(&build.stderr)
        );
        let run = Command::new(&exe).output().unwrap();
        assert!(run.status.success(), "{}: binary failed", name);
        let got = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
        assert_eq!(got, golden, "{}: rust output differs from golden trace", name);
        if let Some(pycmd) = py {
            let prun = Command::new(pycmd).arg(&pyfile).output().unwrap();
            assert!(prun.status.success(), "{}: python failed", name);
            let pout = String::from_utf8_lossy(&prun.stdout).replace("\r\n", "\n");
            assert_eq!(got, pout, "{}: rust output differs from python", name);
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
