use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_qantara")
}

fn run(args: &[&str], cwd: Option<&Path>, env: &[(&str, &str)]) -> (bool, String, String) {
    let mut cmd = Command::new(bin());
    cmd.args(args);
    if let Some(d) = cwd {
        cmd.current_dir(d);
    }
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().expect("run qantara");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("qantara_{}_{}", tag, std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn jobs_produce_identical_output_on_multifile_fixture() {
    let main_py = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("multifile")
        .join("main.py");
    let main_str = main_py.to_string_lossy().to_string();
    let (ok1, out1, err1) = run(&["-j", "1", &main_str], None, &[]);
    assert!(ok1, "j1 failed: {}", err1);
    let (ok4, out4, err4) = run(&["--jobs", "4", &main_str], None, &[]);
    assert!(ok4, "j4 failed: {}", err4);
    assert_eq!(out1, out4, "parallel output differs from sequential");
    assert!(out1.contains("fn main()"), "unexpected output");
}

#[test]
fn synthetic_200_module_project_is_deterministic_across_jobs() {
    let dir = temp_dir("scale200");
    let n = 200usize;
    for i in 0..n {
        let name = format!("mod{:03}", i);
        let src = if i + 1 < n {
            format!(
                "from mod{:03} import f{:03}\ndef f{:03}(x):\n    return f{:03}(x) + 1\n",
                i + 1,
                i + 1,
                i,
                i + 1
            )
        } else {
            format!("def f{:03}(x):\n    return x\n", i)
        };
        fs::write(dir.join(format!("{}.py", name)), src).unwrap();
    }
    let main_py = dir.join("main.py");
    fs::write(
        &main_py,
        "from mod000 import f000\nprint(f000(1))\n",
    )
    .unwrap();
    let main_str = main_py.to_string_lossy().to_string();
    let (ok1, out1, err1) = run(&["-j1", &main_str], None, &[]);
    assert!(ok1, "j1 failed: {}", err1);
    let (ok4, out4, err4) = run(&["-j", "4", &main_str], None, &[]);
    assert!(ok4, "j4 failed: {}", err4);
    let (okd, outd, errd) = run(&[&main_str], None, &[]);
    assert!(okd, "default jobs failed: {}", errd);
    assert_eq!(out1, out4, "200-module output differs between -j1 and -j4");
    assert_eq!(out1, outd, "200-module output differs from default jobs");
    assert!(out1.contains("f000"), "output missing module code");
    assert!(out1.contains("mod199__f199"), "output missing deepest module");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cache_hits_misses_and_identical_output() {
    let dir = temp_dir("cache");
    let main_py = dir.join("main.py");
    fs::write(&main_py, "x = 1\nprint(x + 2)\n").unwrap();
    let cache = dir.join("cache");
    let main_str = main_py.to_string_lossy().to_string();
    let cache_str = cache.to_string_lossy().to_string();
    let stats = [("QANTARA_CACHE_STATS", "1")];

    let (ok0, direct, err0) = run(&[&main_str], None, &[]);
    assert!(ok0, "direct run failed: {}", err0);

    let (ok1, out1, err1) = run(
        &[&main_str, "--cache-dir", &cache_str],
        None,
        &stats,
    );
    assert!(ok1, "cache miss run failed: {}", err1);
    assert_eq!(out1, direct, "cached output differs from direct output");
    assert!(
        err1.contains("hits=0 misses=1"),
        "expected first run to miss, got: {}",
        err1
    );

    let (ok2, out2, err2) = run(
        &[&main_str, "--cache-dir", &cache_str],
        None,
        &stats,
    );
    assert!(ok2, "cache hit run failed: {}", err2);
    assert_eq!(out2, direct, "cache hit output differs from direct output");
    assert!(
        err2.contains("hits=1 misses=0"),
        "expected second run to hit, got: {}",
        err2
    );

    fs::write(&main_py, "x = 2\nprint(x + 3)\n").unwrap();
    let (ok3, out3, err3) = run(
        &[&main_str, "--cache-dir", &cache_str],
        None,
        &stats,
    );
    assert!(ok3, "post-edit run failed: {}", err3);
    assert!(
        err3.contains("hits=0 misses=1"),
        "expected edit to miss, got: {}",
        err3
    );
    assert_ne!(out3, direct, "edited source should change output");
    let _ = fs::remove_dir_all(&dir);
}
