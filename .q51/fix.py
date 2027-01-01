import re

# 1) runtime2.rs: QVal helpers required when body uses Flask/SQL shims
p = 'src/codegen/runtime2.rs'
s = open(p, encoding='utf-8').read()
old = '        || body.contains("__qsql_");'
new = '        || body.contains("__qsql_")\n        || body.contains("QSql")\n        || body.contains("QFlask")\n        || body.contains("__qflask_")\n        || body.contains("__qtpl_")\n        || body.contains("__qfc_");'
assert old in s, 'runtime2 anchor missing'
s = s.replace(old, new, 1)
open(p, 'w', encoding='utf-8').write(s)

# 2) project_links.rs: refuse cross-module links whose signature uses a
# module-local runtime type (each generated module defines its own copy).
p = 'src/project_links.rs'
s = open(p, encoding='utf-8').read()
old = '''                                } else if r.contains("QVal") || param_tys.iter().any(|t| t.contains("QVal")) {
                                    why = Some("uses module-local QVal type".to_string());'''
new = '''                                } else if uses_module_local_runtime_type(r, &param_tys) {
                                    why = Some("uses module-local runtime type".to_string());'''
assert old in s, 'project_links anchor missing'
s = s.replace(old, new, 1)
anchor = "fn stub_body_for_ret(ret: &str) -> Option<&'static str> {"
helper = '''fn is_module_local_runtime_type(t: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "QVal", "QFlask", "QSql", "QPath", "QFile", "QJson", "QRich", "QMatch", "QTime",
        "QDate", "QEvent", "QLock", "QThread", "QCur", "QStderr", "QReq", "QSession",
        "QUrl", "QResp", "QStat", "QCsv", "QStringIO",
    ];
    let t = t.trim();
    PREFIXES.iter().any(|p| t.contains(p))
}

fn uses_module_local_runtime_type(ret: &str, params: &[String]) -> bool {
    is_module_local_runtime_type(ret) || params.iter().any(|t| is_module_local_runtime_type(t))
}

''' + anchor
assert anchor in s, 'stub_body anchor missing'
s = s.replace(anchor, helper, 1)
open(p, 'w', encoding='utf-8').write(s)

# 3) tests/v051.rs: project-mode links stay stubs at module-local runtime types
p = 'tests/v051.rs'
s = open(p, encoding='utf-8').read()
idx = s.find('fn vendored_flask_app_project_links()')
assert idx > 0, 'v051 fn missing'
newfn = '''fn vendored_flask_app_project_links() {
    let app_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/apps/flask_notes");
    let out_dir = temp_dir("flask_notes_project");
    let out = Command::new(bin())
        .arg("build")
        .arg(&app_dir)
        .arg("-o")
        .arg(&out_dir)
        .arg("--lenient")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "qantara build failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let report = fs::read_to_string(out_dir.join("report.json")).unwrap();
    assert!(report.contains("\\"converted\\": 7"), "report: {}", report);
    assert!(report.contains("\\"skipped\\": 5"), "report: {}", report);
    assert!(report.contains("\\"error\\": 0"), "report: {}", report);
    assert!(!report.contains("\\"module\\": \\"dotenv\\""), "report: {}", report);
    let db = fs::read_to_string(out_dir.join("src/py/app_db.rs")).unwrap();
    assert!(
        !db.contains("NotImplementedError: qantara could not translate"),
        "get_connection must be translated in app_db"
    );
    let needle = "\\"symbol\\": \\"get_connection\\"";
    let pos = report.find(needle).unwrap_or_else(|| panic!("missing get_connection link: {}", report));
    let after = &report[pos..];
    let end = after.find('}').unwrap_or(after.len());
    assert!(
        after[..end].contains("\\"status\\": \\"stub\\""),
        "cross-module link with a module-local runtime type must stay a stub: {}",
        &after[..end]
    );
}
'''
s = s[:idx] + newfn
open(p, 'w', encoding='utf-8').write(s)

# 4) README + CHANGELOG accurate numbers
p = 'README.md'
lines = open(p, encoding='utf-8').read().split('\n')
for i, l in enumerate(lines):
    if l.startswith('- **أرقام `flask_notes` (قبل → بعد)**'):
        lines[i] = '- **أرقام `flask_notes` (قبل → بعد)**: project build: 7 متحوّل/5 متخطّى/0 أخطاء (زي ما هي)، third_party 1 (`dotenv`) → 0، وروابط الـshim بين الموديولات لسه stubs لأن كل موديول بيعرّف نسخته من QVal/QFlask/QSqlConn؛ أما تحويل الملف الواحد المدمج (`qantara main.py --lenient`) فبقى 0 ستابس وبيشتغل سيرفر فعلًا (GET / 200، POST /notes 302، الصف والفلاش في /، والفاليديشن شغّال).'
    if l.startswith('- `qantara build`: ربط متعدد الجولات'):
        lines[i] = '- `qantara build`: ربط Python متعدد الجولات بين الملفات مع `__qantara_shim` للستابس؛ وحراسة الربط بترفض الدوال اللي توقيعها فيه نوع runtime محلي (QVal/QFlask/QSqlConn) لحد توحيد الـruntime بين الموديولات.'
open(p, 'w', encoding='utf-8').write('\n'.join(lines))

p = 'CHANGELOG.md'
lines = open(p, encoding='utf-8').read().split('\n')
for i, l in enumerate(lines):
    if l.startswith('- **وضع المشروع**: ربط Python متعدد الجولات'):
        lines[i] = '- **وضع المشروع**: ربط Python متعدد الجولات بين الملفات + `__qantara_shim` للستابس؛ الحد المتبقي: الدوال اللي ترجّع/تاخد أنواع runtime محلية (`QVal`/`QFlask`/`QSqlConn`) لسه مش مربوطة بين الموديولات (كل موديول بيعرّف نسخته) فبترجع stub؛ والربط الكامل شغّال في تحويل الملف الواحد المدمج.'
    if l.startswith('- **أرقام flask_notes**:'):
        lines[i] = '- **أرقام flask_notes**: project build: 7 متحوّل/5 متخطّى/0 أخطاء/third_party=0 (كان 1)/v0.51 بقت كل ملفات Python متحوّلة بدون أخطاء مع بقاء ستابس حدود الـruntime بين الموديولات؛ الملف الواحد (`qantara main.py --lenient`): 0 ستابس وبيشتغل سيرفر فعلًا: `GET /` 200، `POST /notes` 302 ثم الصف والرسالة ظاهرين في `/`، والفاليديشن رسالته بتظهر.'
open(p, 'w', encoding='utf-8').write('\n'.join(lines))

print('fixes applied')
