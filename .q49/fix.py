import pathlib

p = pathlib.Path('src/project_mode.rs')
s = p.read_text(encoding='utf-8')
s = s.replace('module {} failed', 'module {{}} failed')
p.write_text(s, encoding='utf-8')

p = pathlib.Path('tests/v049.rs')
s = p.read_text(encoding='utf-8')
old = '''    let cargo = cargo_cmd();
    let build = Command::new(&cargo)
        .arg("build")'''
new = '''    let cargo = cargo_cmd();
    let check = Command::new(&cargo)
        .arg("check")
        .arg("--quiet")
        .current_dir(&out)
        .output()
        .unwrap();
    assert!(
        check.status.success(),
        "generated crate failed cargo check:\n{}",
        String::from_utf8_lossy(&check.stderr)
    );
    let build = Command::new(&cargo)
        .arg("build")'''
if old in s:
    s = s.replace(old, new, 1)
p.write_text(s, encoding='utf-8')

# verify docs/version state
for fn in ['Cargo.toml', 'Cargo.lock']:
    p = pathlib.Path(fn)
    p.write_text(p.read_text().replace('version = "0.48.0"', 'version = "0.49.0"'))
print('ok', 'module {{}} failed' in pathlib.Path('src/project_mode.rs').read_text())
