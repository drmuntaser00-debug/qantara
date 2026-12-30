import pathlib

def sub(path, old, new, count=1):
    p = pathlib.Path(path)
    s = p.read_text(encoding='utf-8')
    n = s.count(old)
    assert n >= count, f'not found in {path}: {old[:80]!r} (found {n})'
    s = s.replace(old, new, count)
    p.write_text(s, encoding='utf-8')

# 1. project_mode stub: pass the message as an argument so braces in it are safe
sub('src/project_mode.rs',
    'pub fn __qantara_entry() {{\\n    panic!({:?});\\n}}\\n',
    'pub fn __qantara_entry() {{\\n    panic!(\\"{{}}\\", {:?});\\n}}\\n')

# 2. function/method stubs in codegen
old = 'self.line(&format!("panic!(\\"{}\\");", escape_str_lit(&msg)));'
new = 'self.line(&format!("panic!(\\"{{}}\\", \\"{}\\");", escape_str_lit(&msg)));'
sub('src/codegen/func.rs', old, new, 2)

# 3. regression test: a file whose error message contains '}'
sub('tests/project.rs',
    '    write(&proj.join("bad.py"), "def broken(:\\n    pass\\n");\n    write(&proj.join("README.md"), "# notes\\n");',
    '    write(&proj.join("bad.py"), "def broken(:\\n    pass\\n");\n    write(&proj.join("brace.py"), "s = f\\"{oops\\"\\n");\n    write(&proj.join("README.md"), "# notes\\n");')
sub('tests/project.rs',
    'assert!(report.contains("\\"error\\": 1"), "{}", report);',
    'assert!(report.contains("\\"error\\": 2"), "{}", report);')
sub('tests/project.rs',
    'assert!(!strict_out.join("src/py/bad.rs").exists());',
    'assert!(!strict_out.join("src/py/bad.rs").exists());\n    assert!(!strict_out.join("src/py/brace.rs").exists());')
sub('tests/project.rs',
    'assert!(report2.contains("\\"error\\": 1"), "{}", report2);',
    'assert!(report2.contains("\\"error\\": 2"), "{}", report2);')
sub('tests/project.rs',
    '    assert!(bad_mod.contains("panic!"), "{}", bad_mod);',
    '    assert!(bad_mod.contains("panic!"), "{}", bad_mod);\n    let brace_mod = fs::read_to_string(lenient_out.join("src/py/brace.rs")).unwrap();\n    assert!(brace_mod.contains("panic!(\\"{}\\","), "{}", brace_mod);')

# 4. version bump
sub('Cargo.toml', 'version = "0.32.0"', 'version = "0.32.1"')
sub('Cargo.lock', 'version = "0.32.0"', 'version = "0.32.1"')

# 5. changelog
ch = pathlib.Path('CHANGELOG.md')
s = ch.read_text(encoding='utf-8')
entry = (
    '## v0.32.1 (2026-12-30) — إصلاح بناء crate في الوضع المتسامح مع رسائل فيها أقواس\n\n'
    '- **إصلاح stub الـlenient**: رسالة الـpanic كانت بتتكتب حرفيًا جوه `panic!("...")`، وأي `{` أو `}` في سبب الفشل '
    '(زي `f-string: missing \'}\'`) كانت تكسر `cargo build` للـcrate كله. دلوقتي الـstub بيستخدم `panic!("{}", "...")` '
    '— للدالة/الميثود (`src/codegen/func.rs`) وللملف في وضع المشروع (`src/project_mode.rs`).\n'
    '- **اختبار**: `tests/project.rs` فيه ملف فاشل رسالته فيها `}` ويتأكد إن lenient crate يتبني.\n'
    '- Cargo.toml/Cargo.lock 0.32.1.\n\n'
)
assert s.startswith('# سجل التغييرات')
idx = s.index('\n## ') + 1
ch.write_text(s[:idx] + entry + s[idx:], encoding='utf-8')

# 6. readme
sub('README.md', 'نسخة v0.32.0.', 'نسخة v0.32.1.')
rd = pathlib.Path('README.md')
s = rd.read_text(encoding='utf-8')
marker = '## ما الجديد في v0.32.0'
add = (
    '## ما الجديد في v0.32.1\n\n'
    '- **إصلاح**: الوضع المتسامح (`--lenient` ووضع المشروع) بقى يهرّب أقواس `{}` في رسالة الـstub، '
    'فـ`cargo build` للـcrate المولّد ما بيفشلش بسبب `invalid format string` لما سبب الفشل فيه `{` أو `}`.\n\n'
)
assert marker in s
rd.write_text(s.replace(marker, add + marker, 1), encoding='utf-8')

# 7. temp real test workflow: use v0.32.1 and upload the generated crate
wt = pathlib.Path('.github/workflows/real-test-tmp.yml')
s = wt.read_text(encoding='utf-8')
s = s.replace('v0.32.0/qantara-linux-x86_64', 'v0.32.1/qantara-linux-x86_64')
if '/tmp/out-lenient.tar.gz' not in s:
    s = s.replace('            /tmp/out-strict/report.json\n',
                  '            /tmp/out-strict/report.json\n            /tmp/out-lenient.tar.gz\n')
wt.write_text(s, encoding='utf-8')
print('patched ok')
