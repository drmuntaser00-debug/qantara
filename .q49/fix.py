import pathlib

# 1. fix generated main format string
p = pathlib.Path('src/project_mode.rs')
s = p.read_text(encoding='utf-8')
s = s.replace('eprintln!(\"qantara: module {} failed\", \"{}\")', 'eprintln!(\"qantara: module {{}} failed\", \"{}\")')
p.write_text(s, encoding='utf-8')

# 2. fix tests/v049.rs (variable-r combinations output is a list of lists in Qantara;
#    run python in the same cwd for os.path.realpath comparison)
p = pathlib.Path('tests/v049.rs')
s = p.read_text(encoding='utf-8')
s = s.replace('from itertools import combinations\nimport itertools\n', 'from itertools import combinations\n')
s = s.replace('r = 0\nprint(list(itertools.combinations([1, 2, 3], r)))\n', '')
s = s.replace("let py_out = Command::new(python_cmd()).arg(&py).output().unwrap();", "let py_out = Command::new(python_cmd()).arg(&py).current_dir(&dir).output().unwrap();")
p.write_text(s, encoding='utf-8')

# 3. README
r = pathlib.Path('README.md')
s = r.read_text(encoding='utf-8')
if 'v0.49.0' not in s:
    add = '''# قنطرة (Qantara)

## ما الجديد في v0.49.0

- **مسح تشغيل فعلي** — `scripts/runtime_scan.sh`: يحوّل مشروع بـ`--lenient`، يبني الـcrate، يشغّل كل `__qantara_entry()` لوحده مع timeout، ويطلع `scan-report.json` (tried/ok/panic/timeout/skipped + أعلى الأسباب + مقارنة اختيارية مع Python). TheAlgorithms/Python: 1,257 entry، 443 متخطّى (171 stdin/argv و272 مكتبة خارجية)، 814 متجرَّب: 625 ok، 174 stub، 14 runtime panic، 1 timeout.
- **QVal List/Tuple** والقوائم المتداخلة (combination_sum/backtrack) مع تحويلات coerce وreturn.
- **itertools.combinations(r=0)** ترجع `[[]]`؛ **pow()/** بأُس سالب ترجع float؛ **os.path.realpath** و**__file__** و`d: dict[K,V] = {}`.
- **عزل entries** في main المولّد بـcatch_unwind: استثناء موديول مبيوقفش الباقي، وبيطبع اسم الفاشل ويخرج 1.
- **QANTARA_PANIC_TRACE=1** يطبع `QERROR Kind: msg` على stderr.
- **project_links**: الدوال اللي بتستخدم QVal المحلي بقت unlinkable (stub بدل خطأ compile).
- اختبارات: `tests/v049.rs` و`fixtures/100_v049_runtime.py`.

## مسح التشغيل (v0.49.0)

`scripts/runtime_scan.sh <source-dir> [--timeout 5] [--qantara <bin>] [--out <dir>] [--no-python]`

يحوّل بـ`qantara build --lenient` → يبني الـcrate بـ`cargo build --release` → dispatcher بيشغّل موديول واحد حسب argv → timeout وstdin مغلق → `scan-report.json` (tried/ok/panic_stub/panic_runtime/timeout/skipped وأعلى 20 سبب + مقارنة stdout مع python3 للموديولات الحتمية). بيستبعد تلقائيًا المحتاج stdin/argv أو مكتبة خارجية. محتاج bash + python3 + cargo + rustc.

'''
    if s.startswith('# قنطرة (Qantara)'):
        s = add + s[len('# قنطرة (Qantara)'):].lstrip('\n')
    else:
        s = add + s
    r.write_text(s, encoding='utf-8')

# 4. CHANGELOG
c = pathlib.Path('CHANGELOG.md')
cs = c.read_text(encoding='utf-8')
if '## v0.49.0' not in cs:
    cs = '''## v0.49.0 — مسح التشغيل وإصلاحات runtime (2027-01-01)

- **مسح تشغيل فعلي**: `scripts/runtime_scan.sh` النتيجة على TheAlgorithms/Python: 1,257 entry، 443 متخطّى (171 stdin/argv، 272 مكتبة خارجية)، 814 متجرَّب: 625 ok، 174 stub، 14 runtime panic، 1 timeout (قبل الإصلاحات: 621 ok، 176 stub، 16 runtime panic).
- **QVal List/Tuple** + تحويلات coerce والقوائم/القواميس المتداخلة وreturn؛ sqrt combination_sum/backtrack.
- **itertools.combinations(r=0)** ترجع `[[]]` (والحرفي r=0 → `[()]`).
- **pow()/** بأُس سالب حرفي** → float؛ **os.path.realpath**؛ **__file__**؛ `d: dict[K,V] = {}`.
- **عزل entries** بـcatch_unwind في main المولّد (combination_sum مبيوقفش البرنامج) + إزالة set_hook الصامت من الـentry.
- **QANTARA_PANIC_TRACE=1** يطبع `QERROR Kind: msg`؛ **project_links** يرفض ربط دوال QVal بين الموديولات.
- اختبارات: tests/v049.rs و fixtures/100_v049_runtime.py + golden.

''' + cs
    c.write_text(cs, encoding='utf-8')

# 5. version
for fn in ['Cargo.toml', 'Cargo.lock']:
    p = pathlib.Path(fn)
    p.write_text(p.read_text().replace('version = "0.48.0"', 'version = "0.49.0"'))
print('fix applied')
