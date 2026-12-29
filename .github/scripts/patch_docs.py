import os, sys

def replace_once(path, old, new):
    t = open(path, encoding='utf-8').read()
    if t.count(old) != 1:
        print(f'ERROR: anchor count {t.count(old)} in {path}: {old[:60]!r}')
        sys.exit(1)
    t = t.replace(old, new, 1)
    open(path, 'w', encoding='utf-8').write(t)

replace_once('Cargo.toml', 'version = "0.10.0"', 'version = "0.11.0"')
replace_once('Cargo.lock', 'version = "0.10.0"', 'version = "0.11.0"')

changelog_entry = """## v0.11.0 — 2026-12-29

- إعادة هيكلة بلا تغيير في السلوك: تقسيم `src/codegen.rs` إلى وحدات `src/codegen/{mod,runtime,expr,stmt,func,builtins,lib_std}.rs` (mod: حالة `Gen` ونقطة الدخول؛ runtime: الدوال المساعدة المضمّنة؛ expr: التعبيرات؛ stmt: الجمل؛ func: الدوال والأصناف؛ builtins: الدوال المدمجة؛ lib_std: المكتبات القياسية).
- تقسيم `src/types.rs` إلى وحدات `src/types/{mod,collect,expr,stdlib,classes}.rs` (mod: الأنواع الأساسية؛ collect: جمع البرنامج؛ expr: استنتاج أنواع التعبيرات؛ stdlib: المكتبات القياسية؛ classes: الأصناف والوراثة).
- نفس السلوك والمخرجات: الاختبارات كاملة (fixtures + errors + multifile + package_demo + golden INDEX) تمر كما هي.

"""
replace_once('CHANGELOG.md', '# سجل التغييرات — قنطرة (Qantara)\n\n', '# سجل التغييرات — قنطرة (Qantara)\n\n' + changelog_entry)

replace_once('README.md', 'نسخة v0.9.0.', 'نسخة v0.11.0.')

layout = """## بنية المشروع

الكود مقسّم لوحدات (بدون تبعيات خارجية):

| المسار | المحتوى |
|---|---|
| `src/lib.rs` | نقاط الدخول العامة (`convert`, `check`, `convert_file`) |
| `src/lexer.rs` و`src/parser.rs` و`src/ast.rs` | التحليل المعجمي والنحوي وشجرة الكود |
| `src/types/mod.rs` | الأنواع الأساسية (`Ty`, `FuncSig`, `ClassInfo`, `ModuleEnv`) و`bind_call` |
| `src/types/collect.rs` | جمع البرنامج: الدوال والأصناف والاستيرادات والأنواع الدورية |
| `src/types/expr.rs` | استنتاج أنواع التعبيرات |
| `src/types/stdlib.rs` | أنواع دوال وثوابت المكتبات القياسية |
| `src/types/classes.rs` | تحليل الأصناف والطرق والوراثة |
| `src/codegen/mod.rs` | حالة التوليد `Gen` والدالة العامة `generate` |
| `src/codegen/stmt.rs` | توليد الجمل (`if`, `for`, `while`, `try`, `match`, ...) |
| `src/codegen/expr.rs` | توليد التعبيرات وطرق الأنواع |
| `src/codegen/func.rs` | توليد الدوال والأصناف |
| `src/codegen/builtins.rs` | الدوال المدمجة (`len`, `sorted`, `map`, ...) |
| `src/codegen/lib_std.rs` | استدعاءات وخصائص المكتبات القياسية |
| `src/codegen/runtime.rs` | الدوال المساعدة الثابتة المضمّنة في الكود المولّد |
| `src/project.rs` | دمج المشاريع متعددة الملفات |
| `src/diag.rs` | التشخيصات المنظمة |
| `src/mcp.rs` و`src/http.rs` و`src/json.rs` | خادم MCP وHTTP |
| `src/bin/qantara_mcp.rs` | الملف التنفيذي لخادم MCP |
| `tests/` | اختبارات الـ fixtures والمقارنة مع Python والبصمات الذهبية |

"""
replace_once('README.md', '## الميزات المدعومة\n', layout + '## الميزات المدعومة\n')

old_limits = '- غير معالَج بعد: big ints، `**kwargs`، async/await، decorators مخصصة (المدعوم: @staticmethod/@property/@dataclass/@lru_cache)، أنماط match المتقدمة، طبقة IR منفصلة، تقسيم codegen.rs.'
new_limits = '- غير معالَج بعد: big ints، async/await، decorators مخصصة (المدعوم: @staticmethod/@property/@dataclass/@lru_cache)، أنماط match المتقدمة، طبقة IR منفصلة.'
replace_once('README.md', old_limits, new_limits)

whats_new = """## ما الجديد في v0.11.0

- إعادة تنظيم بلا تغيير في السلوك: تقسيم `src/codegen.rs` إلى `src/codegen/{mod,runtime,expr,stmt,func,builtins,lib_std}.rs` وتقسيم `src/types.rs` إلى `src/types/{mod,collect,expr,stdlib,classes}.rs`
- نفس المخرجات تمامًا: 68 fixture فردي واختبارات الأخطاء والمشاريع متعددة الملفات و`package_demo` وبصمات `tests/golden/INDEX.md` بدون أي تغيير

"""
replace_once('README.md', '## ما الجديد في v0.10.0\n', whats_new + '## ما الجديد في v0.10.0\n')

for tmp in ['.github/scripts/patch_docs.py', '.github/workflows/patch-docs.yml']:
    if os.path.exists(tmp):
        os.remove(tmp)
print('docs patched')
