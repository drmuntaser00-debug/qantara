import pathlib

readme = pathlib.Path('README.md')
s = readme.read_text(encoding='utf-8')

def rep(old, new):
    global s
    assert old in s, 'missing: ' + old[:60]
    s = s.replace(old, new, 1)

rep('نسخة v0.17.0. التحويل يمر بثلاث مراحل:', 'نسخة v0.18.0. التحويل يمر بثلاث مراحل:')
rep('وجمل `Try` (مع `IrExceptHandler`) و`With` و`Match` (مع `IrMatchCase`) و`Raise` و`Assert` |',
    'وجمل `Try` (مع `IrExceptHandler`) و`With` و`Match` (مع `IrMatchCase`) و`Raise` و`Assert`، والأصناف (`IrClassDef` مع `IrClassItem` و`IrMethod` و`IrParam`) والدوال (`IrFuncDef`) و`Yield` و`Lambda` |')
rep('assert، with open، match/case مع حراساتها) |',
    'assert، with open، match/case مع حراساتها، أصناف وطرق بأجسامها وdecorators وقيم افتراضية و*args/**kwargs، دوال علوية ومولّدات وyield، lambda) |')
rep('على أجسامها |', 'على أجسامها وأجسام الطرق والدوال |')
rep('| `src/codegen/func.rs` | توليد الدوال والأصناف |',
    '| `src/codegen/func.rs` | توليد الأصناف من IR: البنية والمُنشئ والطرق والوراثة و`__super_*` بنفس المسار القديم |')
rep('| `src/codegen/ir_emit.rs` | توليد Rust من IR (بما فيه try/with/match/raise/assert) مع رجوع تلقائي للمسار القديم لغير المدعوم (أصناف، مولدات yield، دوال محلية، lambda)، وناتج مطابق بالبايت للمسار القديم |',
    '| `src/codegen/ir_emit.rs` | توليد Rust من IR (بما فيه try/with/match/raise/assert والأصناف والدوال والمولّدات وyield وlambda) مع رجوع تلقائي للمسار القديم لغير المدعوم (دوال محلية، with بوضع غير حرفي)، وناتج مطابق بالبايت للمسار القديم |')
rep('في طبقة IR لسه الأصناف ومولدات yield والدوال المحلية وlambda على المسار القديم (`Legacy`)، وwith بعدة عناصر غير مدعومة في المحلل أصلًا.',
    'في طبقة IR لسه الدوال المحلية جوه الدوال و`with` بوضع غير حرفي على المسار القديم (`Legacy`)، وwith بعدة عناصر غير مدعومة في المحلل أصلًا.')

new_readme_section = '''## ما الجديد في v0.18.0

- الشريحة الرابعة من IR: `IrStmt::ClassDef(IrClassDef)` بعناصر الجسم (حقول dataclass، ثوابت الصنف، طرق `IrMethod` بمعاملات `IrParam` وقيم افتراضية و`*args`/`**kwargs` وdecorators static/property)، والـdocstring، وتهيئات الحقول، و`IrStmt::FuncDef(IrFuncDef)` للدوال العلوية، و`IrStmt::Yield` للمولّدات، و`IrExprKind::Lambda` للتعبيرات lambda.
- `src/ir/lower.rs` بيحوّلها مع أنواعها (`self` والبارامترات للطرق، بارامترات `__init__` لتهيئات الحقول) + اختبارات وحدة جديدة للصنف والطرق والقيم الافتراضية وlambda والدوال المولّدة.
- `src/codegen/func.rs` و`src/codegen/ir_emit.rs` بيصدرونها من IR بنفس نص المسار القديم بالبايت (نفس الأسماء المؤقتة وترتيب الطرق والوراثة و`__super_*`)، والمحسّن بيمشي جوه أجسام الطرق والدوال.
- لسه `Legacy`: الدوال المحلية جوه الدوال و`with` بوضع غير حرفي. كل الـfixtures والـgolden كما هي، و68 اختبار كلهم ناجحين، وCI أخضر، وCargo إلى 0.18.0.

'''
rep('## ما الجديد في v0.17.0', new_readme_section + '## ما الجديد في v0.17.0')
readme.write_text(s, encoding='utf-8')

cl = pathlib.Path('CHANGELOG.md')
t = cl.read_text(encoding='utf-8')
section = '''## v0.18.0 — 2026-12-29

- الشريحة الرابعة من IR: الأصناف والدوال والمولّدات وlambda بقت عقد IR حقيقية:
  - `IrStmt::ClassDef(IrClassDef)` مع عناصر الجسم (`IrClassItem`: حقول dataclass، ثوابت الصنف، طرق `IrMethod` بمعاملات `IrParam` وقيم افتراضية و`*args`/`**kwargs` وkeyword-only وdecorators static/property)، والـdocstring، و`field_inits` بترتيبها، وflag الـ`@dataclass`. `@lru_cache` المحلل يختزله لدالة عادية زي المسار القديم فمفيش أثر للمولّد.
  - `IrStmt::FuncDef(IrFuncDef)` للدوال العلوية، و`IrStmt::Yield` للمولّدات، و`IrExprKind::Lambda` للتعبيرات lambda (مع إعادة بناء AST لمسار sorted(key=)/map/filter المطابق بالبايت).
- `src/ir/lower.rs`: تحويل الأصناف وطرقها بأجسام محوَّلة لـIR بإضافة `self` وبارامترات الطريقة للأنواع، وتهيئات الحقول ببيئة `__init__`، والدوال العلوية بمعاملاتها، وyield وlambda، مع اختبارات وحدة جديدة للصنف/الطريقة/decorators والقيم الافتراضية وlambda وFuncDef المولّد.
- `src/codegen/func.rs` و`src/codegen/ir_emit.rs`: إصدار الأصناف والطرق والدوال والمولّدات وyield وlambda من IR بنفس نص `codegen/func.rs` القديم بالضبط (نفس الأسماء المؤقتة وترتيب الطرق والوراثة و`__super_*`)، مع `gen_class_ir` و`gen_lowered_stmt`؛ المعالجة لكل جملة على حدة مطابقة للمسار القديم.
- `src/ir/opt.rs`: المحسّن بيمشي جوه أجسام الطرق والدوال (طي/إزالة جملة جملة من غير قص بين الجمل)، و`Yield`/`Lambda`/`FuncDef`/`ClassDef` عقد جديدة في `optimize_stmt`/`optimize_expr`.
- لسه على المسار القديم (`Legacy`): الدوال المحلية غير العلوية (جوه دوال)، و`with` بوضع غير حرفي. المولّدات (yield) اتنقلت لـIR بنجاح.
- كل الـfixtures (68) + الأخطاء + multifile + package_demo + 200 موديول صناعي و`tests/golden/INDEX.md` مطابقة بالبايت بدون أي تغيير، واختبارات الوحدة 31 والإجمالي 68 اختبار كلهم ناجحين، وCI أخضر (test + bench)، وCargo.toml/Cargo.lock إلى 0.18.0.

'''
anchor = '## v0.17.0 — 2026-12-29\n'
assert anchor in t
t = t.replace(anchor, section + anchor, 1)
cl.write_text(t, encoding='utf-8')

ct = pathlib.Path('Cargo.toml')
x = ct.read_text(encoding='utf-8')
assert 'version = "0.17.0"' in x
ct.write_text(x.replace('version = "0.17.0"', 'version = "0.18.0"', 1), encoding='utf-8')

lock = pathlib.Path('Cargo.lock')
y = lock.read_text(encoding='utf-8')
assert 'name = "qantara"\nversion = "0.17.0"' in y
lock.write_text(y.replace('name = "qantara"\nversion = "0.17.0"', 'name = "qantara"\nversion = "0.18.0"', 1), encoding='utf-8')
print('docs updated')
