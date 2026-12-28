use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn example_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples")
}

fn run_example(py: &Path, name: &str, tmp: &Path, rust: &str) {
    let rs_path = tmp.join(format!("{}.rs", name));
    let bin_path = tmp.join(name);
    fs::write(&rs_path, rust).unwrap();

    let py_out = Command::new("python3")
        .arg(py)
        .current_dir(tmp)
        .output()
        .expect("python3 is required");
    assert!(
        py_out.status.success(),
        "examples/{}: python3 failed: {}",
        name,
        String::from_utf8_lossy(&py_out.stderr)
    );

    let rc = Command::new("rustc")
        .arg("--edition=2021")
        .arg(&rs_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("rustc is required");
    assert!(
        rc.status.success(),
        "examples/{}: rustc failed:\n{}\n--- generated ---\n{}",
        name,
        String::from_utf8_lossy(&rc.stderr),
        rust
    );

    let rs_out = Command::new(&bin_path).current_dir(tmp).output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&rs_out.stdout),
        String::from_utf8_lossy(&py_out.stdout),
        "examples/{}: output differs from python\n--- generated ---\n{}",
        name,
        rust
    );
}

#[test]
fn examples_match_python() {
    let dir = example_dir();
    let mut entries: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("examples folder")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().map(|x| x == "py").unwrap_or(false))
        .collect();
    entries.sort();
    assert!(!entries.is_empty(), "no examples found");

    let tmp = std::env::temp_dir().join(format!("qantara_examples_{}", std::process::id()));
    fs::create_dir_all(&tmp).unwrap();

    for py in entries {
        let name = py.file_stem().unwrap().to_string_lossy().to_string();
        let src = fs::read_to_string(&py).unwrap();
        let rust = qantara::convert(&src)
            .unwrap_or_else(|e| panic!("examples/{}: convert failed: {}", name, e));
        run_example(&py, &name, &tmp, &rust);
    }
}

#[test]
fn multifile_examples_match_python() {
    let dir = example_dir();
    let tmp = std::env::temp_dir().join(format!("qantara_mf_examples_{}", std::process::id()));
    fs::create_dir_all(&tmp).unwrap();
    let mut dirs: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("examples folder")
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    for d in dirs {
        let main_py = d.join("main.py");
        if !main_py.is_file() {
            continue;
        }
        let name = d.file_name().unwrap().to_string_lossy().to_string();
        let src = fs::read_to_string(&main_py).unwrap();
        let rust = qantara::convert_file(&src, &main_py)
            .unwrap_or_else(|e| panic!("examples/{}: convert failed: {}", name, e));
        run_example(&main_py, &format!("mf_{}", name), &tmp, &rust);
    }
}
