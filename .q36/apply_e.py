import os, shutil

def rd(p):
    with open(p, "r", encoding="utf-8") as f:
        return f.read()

def wr(p, s):
    with open(p, "w", encoding="utf-8") as f:
        f.write(s)

tm = rd("Cargo.toml")
if 'version = "0.35.0"' in tm:
    wr("Cargo.toml", tm.replace('version = "0.35.0"', 'version = "0.36.0"', 1))

lk = rd("Cargo.lock")
old_lk = 'name = "qantara"\nversion = "0.35.0"'
if old_lk in lk:
    wr("Cargo.lock", lk.replace(old_lk, 'name = "qantara"\nversion = "0.36.0"', 1))

cl = rd("CHANGELOG.md")
marker = "## v0.35.0 (2026-12-30)"
if "## v0.36.0" not in cl:
    if marker not in cl:
        raise SystemExit("CHANGELOG marker missing")
    entry = '''## v0.36.0 (2026-12-30) — ربط الموديولات في وضع المشروع

- **ربط بايثون في `qantara build`**: `from .a import f` و`import a` بقوا نداء حقيقي على `crate::py::a::f(...)` والدوال في الموديول الهدف بقت `pub fn`؛ جدول رموز على مستوى المشروع (`src/project_links.rs`) بيحل الاستيرادات النسبية والحِزم، والدوال اللي فيها defaults/*args/**kwargs أو أنواع رجوع مركّبة أو مترجمة كـstub بتتسجل `stub` بسبب واضح. كلاسات وثوابت بايثون المستوردة بين الملفات لسه `stub` معلنة. ترتيب `__qantara_entry` للبايثون بقى بترتيب الاعتماد (المستورَد قبل المستورِد) مع رجوع لترتيب المسار عند الحلقات.
- **ربط Go**: ملفات نفس الـpackage في نفس المجلد بتستدعي دوال بعض (`crate::go::a::add(...)`) للأنواع int/float64/string/bool (وبدون رجوع)؛ باقي الأنواع (slices، multiple returns، structs) بتتسجل `stub`.
- **ربط JS/TS**: `export` بيتشال تلقائيًا، و`import { f } من './a.js'` بتربط بـ`__f_N` في الموديول الهدف عبر runtime مشترك `src/js/rt.rs`/`src/ts/rt.rs` مع hook للـdispatch؛ `require`/namespace وdefault export لسه `stub` معلنة، والدوال اللي بتقرأ متغيرات عليا مش بتتربط.
- **`report.json`**: قسم `"links": [{from_file, to_file, symbol, status: "linked"|"stub", reason}]` وتحذيرات واضحة على stderr للمستوردات غير المحلولة.
- **اختبارات**: `tests/project_links.rs` (5 اختبارات: بايثون from/import، stub للثوابت والكلاسات، Go نفس الـpackage، JS import، وبناء+تشغيل كل مشروع) + تحديث `tests/project.rs`.
- **توثيق**: README قسم «ربط الموديولات في وضع المشروع (v0.36.0)» و«ما الجديد في v0.36.0»، Cargo.toml/Cargo.lock 0.36.0.

'''
    cl = cl.replace(marker, entry + marker, 1)
    wr("CHANGELOG.md", cl)

rm = rd("README.md")
if "## ما الجديد في v0.36.0" not in rm:
    if "## ما الجديد في v0.35.0" not in rm:
        raise SystemExit("README whatsnew marker missing")
    whats = '''## ما الجديد في v0.36.0

- **ربط موديولات بايثون**: `from .a import f` و`import a` → نداء حقيقي `crate::py::a::f(...)` مع `pub fn` في الموديول الهدف وترتيب تشغيل بترتيب الاعتماد.
- **ربط Go**: دوال نفس الـpackage في نفس المجلد بقت مربوطة (`crate::go::a::add(...)`) للأنواع البسيطة.
- **ربط JS/TS**: `import { f } from './a.js'` مع runtime مشترك `rt.rs` وتحويل استدعاءات stub لنداء حقيقي.
- **`report.json`**: قسم `links` بحالة كل رمز (`linked`/`stub` + سبب) وتحذيرات واضحة على stderr.
- **اختبارات**: `tests/project_links.rs` (5 اختبارات) + تحديث `tests/project.rs`.

'''
    rm = rm.replace("## ما الجديد في v0.35.0", whats + "## ما الجديد في v0.35.0", 1)
rm = rm.replace("نسخة v0.35.0.", "نسخة v0.36.0.", 1)
if "## ربط الموديولات في وضع المشروع (v0.36.0)" not in rm:
    rm += '''

## ربط الموديولات في وضع المشروع (v0.36.0)

في `qantara build` الملفات بقت بتربط على مستوى نفس اللغة:

- **بايثون**: `from .a import add` و`import a` → نداء مباشر `crate::py::a::add(...)` والدالة في a بقت `pub fn`؛ الاستيراد النسبي والحِزم (`pkg.mod`) مدعوم؛ الدوال ذات القيم الافتراضية أو `*args/**kwargs` أو أنواع رجوع غير بسيطة (غير int/float/bool/str/بدون قيمة رجوع) بتتسجل `stub` بسبب واضح. كلاسات وثوابت بايثون المستوردة بين الملفات لسه مش مربوطة (`stub` معلنة) والسلوك القديم (فشل أو panic stub في الوضع المتسامح) شغال زي ما هو.
- **Go**: الملفات اللي في نفس المجلد ونفس الـpackage بتشوف دوال بعض؛ الأنواع المدعومة في الربط: `int`/`int64`→i64، `float64`، `string`، `bool`؛ الأنواع المركبة/multiple returns بتتسجل `stub`.
- **JS/TS**: `export` بيتشال تلقائيًا في وضع المشروع، و`import { f } from './a.js'` بتربط بـ`__f_N` في الموديول الهدف مع runtime مشترك `src/js/rt.rs` أو `src/ts/rt.rs`؛ `require`/`import * as ns` وdefault export لسه `stub` معلنة. الدوال اللي بتعتمد على متغيرات عليا مش بتترّبط.
- **report.json**: `"links": [{"from_file","to_file","symbol","status":"linked"|"stub","reason"}]`، وأي استيراد غير محلول بيطلع تحذير على stderr.
- **ترتيب التشغيل**: `__qantara_entry` لموديولات بايثون بتتنادى بترتيب الاعتماد (المستورَد الأول)، وغيرها بترتيب المسار.
'''
    wr("README.md", rm)

for p in [
    ".github/workflows/dev36.yml",
    ".v36_patch.py.gz.b64",
    ".inspect2.py",
    ".inspect3.py",
    ".inspect4.py",
    ".inspect5.py",
    ".github/workflows/inspect36.yml",
]:
    if os.path.exists(p):
        os.remove(p)
shutil.rmtree(".q36", ignore_errors=True)
print("APPLIED_E")
