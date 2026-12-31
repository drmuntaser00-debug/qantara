import io


def rd(p):
    return io.open(p, encoding="utf-8").read()


def wr(p, s):
    io.open(p, "w", encoding="utf-8").write(s)


c = rd("Cargo.toml").replace('version = "0.42.0"', 'version = "0.42.1"', 1)
wr("Cargo.toml", c)

lock = rd("Cargo.lock").replace('version = "0.42.0"', 'version = "0.42.1"', 1)
wr("Cargo.lock", lock)

entry = """## v0.42.1 — إصلاح QStderr وتهريب أسماء الحقول (2026-12-31)

- **QStderr**: `sys.stderr` بقى قيمة حقيقية في الكود المولّد (`struct QStderr` في الـruntime)، فبارامترات زي `print_usage(self, file)` اللي بتاخد `sys.stderr` بقت تتولّد وتصرّف بدل خطأ `cannot find type QStderr` اللي كان بيوقف بناء HTTPie.
- **تهريب أسماء الكلمات المفتاحية**: أسماء الكلاسات والحقول والميثودات المطابقة لكلمات Rust المفتاحية بتتحوّل لـ`r#fn`/`r#match` (واللي ما يقبلش raw زي self/true/false بـ`_q`) في التعريف والقراءة والكتابة والاستدعاء وربط الكلاسات، فحقل `pub fn` اللي كان بيفشل `cargo check` على TheAlgorithms اتصحّح.
- **استدلال نوع الدوال الذاتية**: `factorial_recursive` (دالة بترجّع نفسها في تعبير شرطي) بقت تتحوّل كود حقيقي مش stub.
- **اختبارات**: `tests/v0421.rs` (مشروع فيه كلاس/حقول/ميثودات بأسماء كلمات مفتاحية + `sys.stderr` + دالة ذاتية، بيتبني ويشتغل) و`fixtures/97_v0421_keywords.py` مع سطر golden.

"""

cl = rd("CHANGELOG.md")
if "## v0.42.1" not in cl:
    lines = cl.split("\n")
    cl = "\n".join(lines[:2]) + "\n" + entry + "\n".join(lines[2:])
    wr("CHANGELOG.md", cl)

new_section = """## ما الجديد في v0.42.1

- **QStderr**: `sys.stderr` بقى قيمة من نوع حقيقي في الكود المولّد، فبارامترات زي `print_usage(self, file)` بقت تصرّف — وHTTPie بقى يبني.
- **أسماء الكلمات المفتاحية**: أسماء الكلاسات والحقول والميثودات المطابقة لكلمات Rust المفتاحية بتتحوّل لـ`r#fn`/`r#match` (أو `_q`) في التعريف والاستخدام — حقل `pub fn` اللي كان بيفشل `cargo check` على TheAlgorithms اتصحّح.
- **الدوال الذاتية**: استدلال نوع الرجوع بيجرّب الأنواع البدائية على الاستدعاء الذاتي، فـ`factorial_recursive` بقت كود حقيقي مش stub.

"""

r = rd("README.md")
if "## ما الجديد في v0.42.1" not in r:
    marker = "## ما الجديد في v0.42.0"
    if marker in r:
        r = r.replace(marker, new_section + marker, 1)
    else:
        lines = r.split("\n")
        r = "\n".join(lines[:2]) + "\n" + new_section + "\n".join(lines[2:])
    wr("README.md", r)

print("version bumped")
