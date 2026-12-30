use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "qantara_repair_{}_{}_{}",
        tag,
        std::process::id(),
        nanos
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    p
}

fn run_qantara(args: &[&str], stdin_text: &str, envs: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_qantara"));
    cmd.args(args)
        .env_remove("QANTARA_REPAIR_CMD")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        let _ = stdin.write_all(stdin_text.as_bytes());
    }
    child.wait_with_output().unwrap()
}

#[cfg(unix)]
#[test]
fn repair_command_fixes_unknown_variable() {
    let dir = temp_dir("ok");
    let script = write_script(
        &dir,
        "fix.sh",
        r#"#!/bin/sh
python3 -c '
import json, sys
d = json.load(sys.stdin)
for k in ("file", "language", "source", "errors", "supported"):
    assert k in d, "missing " + k
assert d["language"] == "py", d["language"]
assert isinstance(d["errors"], list) and d["errors"], d["errors"]
for e in d["errors"]:
    for k in ("code", "line", "column", "message", "help"):
        assert k in e, "missing error field " + k
assert isinstance(d["supported"], list) and d["supported"]
src = d["source"].replace("BROKEN_MARKER", "x + 1")
print(json.dumps({"source": src}))
'
"#,
    );
    let broken = "x = 1\ny = BROKEN_MARKER\nprint(y)\n";
    let out = run_qantara(&["--repair-cmd", script.to_str().unwrap(), "-"], broken, &[]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "qantara failed: stdout={} stderr={}",
        stdout,
        stderr
    );
    assert!(stdout.contains("fn main()"), "stdout: {}", stdout);
    assert!(stdout.contains("println!"), "stdout: {}", stdout);
    assert!(stderr.contains("repaired"), "stderr: {}", stderr);
    assert!(
        stderr.contains("BROKEN_MARKER") || stderr.contains("unknown variable"),
        "original diagnostics missing: {}",
        stderr
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn repair_env_var_and_raw_source_output() {
    let dir = temp_dir("raw");
    let script = write_script(
        &dir,
        "raw.sh",
        r#"#!/bin/sh
python3 -c '
import json, sys
d = json.load(sys.stdin)
sys.stdout.write(d["source"].replace("BROKEN_MARKER", "x + 1"))
'
"#,
    );
    let broken = "x = 1\ny = BROKEN_MARKER\nprint(y)\n";
    let cmd = format!("sh {}", script.display());
    let out = run_qantara(&["-"], broken, &[("QANTARA_REPAIR_CMD", cmd.as_str())]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "qantara failed with QANTARA_REPAIR_CMD: stdout={} stderr={}",
        stdout,
        stderr
    );
    assert!(stdout.contains("fn main()"), "stdout: {}", stdout);
    assert!(stderr.contains("repaired"), "stderr: {}", stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn repair_respects_rounds_limit() {
    let dir = temp_dir("rounds");
    let counter = dir.join("count.txt");
    let body = r#"#!/bin/sh
python3 -c '
import json, sys
d = json.load(sys.stdin)
src = d["source"]
if "BROKEN1" in src:
    src = src.replace("BROKEN1", "BROKEN2")
else:
    src = src.replace("BROKEN2", "x + 1")
with open(sys.argv[1], "a") as f:
    f.write("x\n")
print(json.dumps({"source": src}))
' __COUNTER__
"#
    .replace("__COUNTER__", counter.to_str().unwrap());
    let script = write_script(&dir, "rounds.sh", &body);
    let broken = "x = 1\ny = BROKEN1\nprint(y)\n";

    // One round is not enough: the revised source still has an unknown name.
    let out1 = run_qantara(
        &[
            "--repair-cmd",
            script.to_str().unwrap(),
            "--repair-rounds",
            "1",
            "-",
        ],
        broken,
        &[],
    );
    let stderr1 = String::from_utf8_lossy(&out1.stderr);
    assert!(!out1.status.success(), "expected failure, stderr: {}", stderr1);
    assert!(
        stderr1.contains("BROKEN2") || stderr1.contains("unknown variable"),
        "stderr: {}",
        stderr1
    );
    let count1 = std::fs::read_to_string(&counter).unwrap().lines().count();
    assert_eq!(count1, 1, "repair command should run exactly once");

    // Two rounds succeed.
    let _ = std::fs::remove_file(&counter);
    let out2 = run_qantara(
        &[
            "--repair-cmd",
            script.to_str().unwrap(),
            "--repair-rounds=2",
            "-",
        ],
        broken,
        &[],
    );
    let stdout2 = String::from_utf8_lossy(&out2.stdout);
    let stderr2 = String::from_utf8_lossy(&out2.stderr);
    assert!(
        out2.status.success(),
        "expected success after 2 rounds: stdout={} stderr={}",
        stdout2,
        stderr2
    );
    assert!(stdout2.contains("fn main()"), "stdout: {}", stdout2);
    assert!(
        stderr2.contains("repaired") && stderr2.contains("2 rounds"),
        "stderr: {}",
        stderr2
    );
    let count2 = std::fs::read_to_string(&counter).unwrap().lines().count();
    assert_eq!(count2, 2, "repair command should run twice");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn repair_command_failure_reports_original_errors() {
    let dir = temp_dir("fail");
    let script = write_script(
        &dir,
        "fail.sh",
        "#!/bin/sh\necho 'model offline' >&2\nexit 3\n",
    );
    let broken = "x = 1\ny = BROKEN_MARKER\nprint(y)\n";
    let out = run_qantara(&["--repair-cmd", script.to_str().unwrap(), "-"], broken, &[]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "expected failure, stdout: {}", stdout);
    assert!(
        !stdout.contains("fn main()"),
        "no Rust should be printed: {}",
        stdout
    );
    assert!(
        stderr.contains("BROKEN_MARKER") || stderr.contains("unknown variable"),
        "original conversion errors missing: {}",
        stderr
    );
    assert!(
        stderr.contains("repair failed") && stderr.contains("status 3"),
        "repair failure note missing: {}",
        stderr
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn repair_invalid_output_reports_original_errors() {
    let dir = temp_dir("invalid");
    let script = write_script(&dir, "bad.sh", "#!/bin/sh\necho '{\"nope\": 1}'\n");
    let broken = "x = 1\ny = BROKEN_MARKER\nprint(y)\n";
    let out = run_qantara(&["--repair-cmd", script.to_str().unwrap(), "-"], broken, &[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "expected failure");
    assert!(
        stderr.contains("BROKEN_MARKER") || stderr.contains("unknown variable"),
        "original errors missing: {}",
        stderr
    );
    assert!(
        stderr.contains("repair failed") && stderr.contains("source"),
        "invalid output note missing: {}",
        stderr
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn repair_cli_flag_parsing() {
    let help = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--help")
        .output()
        .unwrap();
    let help_text = String::from_utf8_lossy(&help.stdout);
    assert!(help_text.contains("--repair-cmd"), "help: {}", help_text);
    assert!(help_text.contains("--repair-rounds"), "help: {}", help_text);

    let missing = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--repair-cmd")
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&missing.stderr).contains("--repair-cmd"),
        "stderr: {}",
        String::from_utf8_lossy(&missing.stderr)
    );

    let bad = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .args(["--repair-rounds", "nope", "-"])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&bad.stderr).contains("--repair-rounds"),
        "stderr: {}",
        String::from_utf8_lossy(&bad.stderr)
    );

    let zero = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .args(["--repair-rounds=0", "-"])
        .output()
        .unwrap();
    assert_eq!(zero.status.code(), Some(2));

    // Flags are accepted on a valid source and repair is never invoked.
    let ok = run_qantara(
        &["--repair-cmd", "true", "--repair-rounds", "1", "-"],
        "x = 1\nprint(x)\n",
        &[],
    );
    assert!(
        ok.status.success(),
        "valid source should convert: {}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert!(
        !String::from_utf8_lossy(&ok.stderr).contains("repaired"),
        "no repair note expected"
    );
    assert!(String::from_utf8_lossy(&ok.stdout).contains("fn main()"));
}
