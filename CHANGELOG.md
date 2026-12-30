# سجل التغييرات — قنطرة (Qantara)


## v0.23.0 (2026-12-30)

بدل الرفض — الجزء الأول: الوضع الدينامي (QVal):

- **`Ty::QVal` + enum `QVal`** في الـ runtime المولّد (`Int(i64) | Float(f64) | Str(String) | Bool(bool)`) مع مساعدات `qint/qfloat/qstr/qbool` للحساب بقواعد بايثون (ترقية int+float لـfloat، جمع النصوص، `//` و`%` و`**` بقواعد بايثون، رفع `TypeError` لعمليات غلط زي `int + str` و`ZeroDivisionError`)، والمقارنة (`__qval_eq/lt/le/gt/ge`)، و`__qval_truthy`، و`__qval_str/__qval_repr` للطباعة وf-strings، و`__qval_len` و`__qval_index` للنصوص، و`__qval_to_int/__qval_to_float`. الـ helpers بتتولّد وقت الاستخدام بس.
- **ترقية تلقائية**: لو متغير محلي في دالة اتسندله أكتر من نوع أساسي (int/float/str/bool) — اللي كان بيطلّع خطأ «variable changes type» — بيتحوّل لـ`QVal` ويتولّد `let mut x: QVal = qint(1);` وباقي الإسنادات بتحوّل القيم بـ`qstr/qfloat/qbool`، وكل العمليات والمقارنات والشروط والطباعة وf-strings و`len()` والفهرسة على المتغير ده بتمر عبر مساعدات QVal. من غير أي flag (تلقائي).
- **الثابت زي ما هو**: الخلط بين نوع أساسي ونوع تاني (زي list مع int/str) لسه بيطلّع خطأ «changes type» واضح، والبارامترات والقيم الراجعة من الدوال و`for` لسه مش QVal في النسخة الأولى.
- **fixtures جديدة**: `86_qval_basic` (int ثم str ثم float ثم bool مع طباعة وعمليات ومقارنة) و`87_qval_mix` (ترقية int+float و`//` و`%` و`*` للنصوص وشروط if) + تحديث `tests/golden/INDEX.md` (87 fixture فردي)، واختبارات وحدة للماسح في `src/codegen/qval.rs`.
- **توثيق**: قسم «الوضع الدينامي (QVal)» في README، وCargo.toml/Cargo.lock إلى 0.23.0.

## v0.22.0 (2026-12-30)

بدل الرفض — الجزء الأول:

- **الوضع المتسامح `--lenient`** (وكمان `QANTARA_LENIENT=1`): لو جسم دالة أو ميثود فشل في الترجمة (نوع مش واضح أو تركيبة غير مدعومة) قنطرة ما ترفضش الملف كله؛ بتطلع الدالة stub في Rust بيرمي `panic!("NotImplementedError: qantara could not translate function <name>: <reason>")` وتسجّل تحذير `warning[E010]` على stderr باسم الدالة والسبب. الافتراضي لسه صارم (رفض كامل).
- **escape hatch لـ Rust يدوي**: بلوك بين `# qantara: raw-rust begin` و `# qantara: raw-rust end` بيتنسخ حرفيًا للـ Rust المولّد عند مستوى الموديول قبل `fn main`، ودالة عليها `# qantara: rust-fn` قنطرة تفحص توقيعها وتتجاهل توليد جسمها فتقدر تكتب نسختها بـ Rust في البلوك.
- **QVal (الوضع الدينامي)**: مؤجّل — التصميم محتاج تعديل في كل ops/types/codegen وهنعمله في مرحلة جاية.
- اختبارات جديدة: الوضع المتسامح (stub + تحذير + تجميع الكود المولّد وتشغيله)، بلوك raw-rust مع دالة rust-fn، و`QANTARA_LENIENT=1`.

## v0.21.0 — 2026-12-30

- **الدوال المحلية على IR**: `src/hoist.rs` يرفع `def` جوه الدوال والطرق لأعلى الموديول قبل جمع الأنواع، فبقت تمشي على مسار IR بدل `Legacy` — بدون closures (مرفوضة)، أسماء فريدة، وممنوع التعريف جوه بلوكات تحكم؛ fixture `82_local_functions`.
- **@wraps/@functools.wraps** passthrough، ومحلل الـdecorators بيقبل الأسماء النقطية.
- **stdlib جزء 2** (fixtures 76–81 و83–85 + تحديث golden INDEX):
  - itertools: count/cycle (بحد 10000 عنصر)، zip_longest(fillvalue=)، takewhile/dropwhile/filterfalse، starmap، permutations وcombinations_with_replacement (r=1..3).
  - heapq: heappush/heappop/heapify/nlargest/nsmallest؛ bisect: bisect_left/bisect_right/insort.
  - textwrap.wrap/fill؛ pathlib: with_suffix/with_name/relative_to/parts/stat().st_size.
  - csv: delimiter= للكاتب والقارئ؛ io.StringIO: write/getvalue.
  - collections: OrderedDict (كقاموس)، Counter + و- (بيطرح غير الموجب)؛ statistics: mode/variance.
  - operator: add/sub/mul/truediv وitemgetter كـ key= في sorted/sort/min/max.
- `src/stdlib2.rs` و`src/codegen/stdlib2.rs` (توجيه المكتبات الجديدة) و`src/codegen/runtime2.rs` (مساعدات runtime تُضاف فقط عند الاستخدام).
- Cargo.toml/Cargo.lock إلى 0.21.0، README محدّث.

## v0.20.0 — 2026-12-30

- **stdlib breadth (part 1)** مع 7 fixtures جديدة تقارن ناتجها مع Python:
  - math: `log2/log10/trunc/hypot/copysign/comb/perm/prod/isinf/isfinite`
  - strings: `rsplit/partition/rpartition/swapcase/casefold/expandtabs/isupper/islower/istitle/isnumeric/isdecimal/removeprefix/removesuffix` و`string.capwords`
  - builtins: `bin/oct/hex/divmod/pow(a,b,mod)/int(x,base)/reversed/slice()/float("inf")/zip(3)/enumerate(start=)/dict(pairs)`
  - containers: `list.sort(key=...)` بدوال مسمّاة، `sorted(reverse=True)`
  - os/sys: `os.path.split/getsize/getmtime/isabs/normpath` و`os.mkdir/rmdir/rename/getenv/cpu_count` و`sys.version`
  - json: `dumps(sort_keys=True)` وفهرسة متسلسلة
  - datetime: `date.fromisoformat` و`total_seconds()` و`strftime` بـ `%A/%B`
  - formatting: مواصفات مصغّرة `{:<10} {:>10} {:^10} {:05d} {:x} {:b} {:,.2f}`
- README وCargo.toml/Cargo.lock إلى 0.20.0.

## v0.19.0 — 2026-12-30

- **تشخيصات بمواضع كاملة**: الـlexer بقى يرجع (سطر، عمود) 1-based لكل توكن عبر `tokenize_with_spans`، وأخطاء المحلل (parser) بقت بصيغة `line N:C: ...` مع عمود التوكن. الأخطاء الدلالية (أنواع/متغيرات/دوال) بتوصل لنفس السطر والعمود.
- **جمع عدة أخطاء دلالية**: `generate_collect` بيجمع أخطاء الأنواع/السمانتيك على مستوى الجمل والأجسام (لحد `max_errors`، الافتراضي 20) بدل التوقف عند أول خطأ، مع رفض الملف بالكامل لو فيه أي خطأ (مفيش Rust جزئي).
- **رسائل واقتراحات أذكى** في `src/diag.rs`: `did you mean '...'` للمتغيرات والدوال (Levenshtein على أسماء المصدر)، أقرب مكتبة مدعومة للمكتبات غير المدعومة، بدائل واضحة للـdecorators، تحويل أسماء الأنواع لصيغة بايثون (`int`, `str`, `list(...)`)، `notes` بموضع التعبير، و`caret` في JSON.
- **CLI**: `--quiet/-q` (سطر مختصر لكل خطأ وبدون snippet وبدون `ok`)، `--max-errors N`، `--color auto|always|never` (ألوان ANSI مغلقة افتراضيًا لما stderr مش TTY، ومفيش ANSI في JSON)، وسطر ملخص `N errors` على stderr في الوضع النصي.
- **JSON diagnostics**: الحقول بقت `file, line, column, end_column, code, message, source_line, caret, notes, help`.
- **اختبارات**: اختبارات CLI جديدة لثلاثة أخطاء دلالية بمواضعها وأكوادها، `did you mean`، حقول JSON (`caret` و`notes`)، حد `--max-errors`، الوضع الهادئ، وعمود أخطاء المحلل — مع الحفاظ على كل الاختبارات القديمة.
- **وثائق**: قسم «التشخيصات (Diagnostics)» في README بمثال عملي، وتحديث CHANGELOG، وCargo.toml/Cargo.lock إلى 0.19.0.

## v0.18.0 — 2026-12-29

- الشريحة الرابعة من IR: الأصناف والدوال والمولّدات وlambda بقت عقد IR حقيقية:
  - `IrStmt::ClassDef(IrClassDef)` مع عناصر الجسم (`IrClassItem`: حقول dataclass، ثوابت الصنف، طرق `IrMethod` بمعاملات `IrParam` وقيم افتراضية و`*args`/`**kwargs` وkeyword-only وdecorators static/property)، والـdocstring، و`field_inits` بترتيبها، وflag الـ`@dataclass`. `@lru_cache` المحلل يختزله لدالة عادية زي المسار القديم فمفيش أثر للمولّد.
  - `IrStmt::FuncDef(IrFuncDef)` للدوال العلوية، و`IrStmt::Yield` للمولّدات، و`IrExprKind::Lambda` للتعبيرات lambda (مع إعادة بناء AST لمسار sorted(key=)/map/filter المطابق بالبايت).
- `src/ir/lower.rs`: تحويل الأصناف وطرقها بأجسام محوَّلة لـIR بإضافة `self` وبارامترات الطريقة للأنواع، وتهيئات الحقول ببيئة `__init__`، والدوال العلوية بمعاملاتها، وyield وlambda، مع اختبارات وحدة جديدة للصنف/الطريقة/decorators والقيم الافتراضية وlambda وFuncDef المولّد.
- `src/codegen/func.rs` و`src/codegen/ir_emit.rs`: إصدار الأصناف والطرق والدوال والمولّدات وyield وlambda من IR بنفس نص `codegen/func.rs` القديم بالضبط (نفس الأسماء المؤقتة وترتيب الطرق والوراثة و`__super_*`)، مع `gen_class_ir` و`gen_lowered_stmt`؛ المعالجة لكل جملة على حدة مطابقة للمسار القديم.
- `src/ir/opt.rs`: المحسّن بيمشي جوه أجسام الطرق والدوال (طي/إزالة جملة جملة من غير قص بين الجمل)، و`Yield`/`Lambda`/`FuncDef`/`ClassDef` عقد جديدة في `optimize_stmt`/`optimize_expr`.
- لسه على المسار القديم (`Legacy`): الدوال المحلية غير العلوية (جوه دوال)، و`with` بوضع غير حرفي. المولّدات (yield) اتنقلت لـIR بنجاح.
- كل الـfixtures (68) + الأخطاء + multifile + package_demo + 200 موديول صناعي و`tests/golden/INDEX.md` مطابقة بالبايت بدون أي تغيير، واختبارات الوحدة 31 والإجمالي 68 اختبار كلهم ناجحين، وCI أخضر (test + bench)، وCargo.toml/Cargo.lock إلى 0.18.0.

## v0.17.0 — 2026-12-29

- الشريحة الثالثة من طبقة IR: الجمل المتبقية الكبيرة بقت عقد IR حقيقية بدل `Legacy`:
  - الاستثناءات: `Try` (مع `IrExceptHandler`: أنواع `except`، متغير `as`، `else`، `finally`)، و`Raise` (باسم نوع ورسالة أو إعادة رفع عارية)، و`Assert` (مع رسالة اختيارية مفصولة من الـtuple).
  - الملفات: `With` (المسار والوضع النصي واسم `as` والجسم) لـ`with open(...) as f`؛ الوضع غير الحرفي يفضل على المسار القديم عشان رسالته زي ما هي.
  - `match/case`: `Match` بحالات `IrMatchCase` (الأنماط كما هي، الحارس `if` كتعبير IR، والجسم).
- `src/ir/lower.rs`: تحويل كل البنى دي مع أنواعها + اختبارات وحدة جديدة لشكل العقد وأنواعها (Try مع أكثر من نوع استثناء ومتغير خطأ، raise عاري وبقيمة، assert بحرفين، with بوضع صالح وغير حرفي، match بأنماط وحارس).
- `src/codegen/ir_emit.rs`: إصدار `Try`/`With`/`Match`/`Raise`/`Assert` من IR بنفس منطق المسار القديم بالضبط (نفس الأسماء المؤقتة بالترتيب، نفس فحص `check_try_body` على عقد IR، نفس رسائل الأخطاء) عشان المخرجات تفضل مطابقة بالبايت.
- `src/ir/opt.rs`: المحسّن يمشي داخل العقد الجديدة ويحسّن التعبيرات والأجسام (مع إبقاء دلالة try/match في المسار القديم: تحسين كل جملة لوحدها من غير قطع بين الجمل)، و`Raise` بقى منتهي للبلوك زي `Legacy(Raise)`.
- لسه على المسار القديم (`Legacy`): الأصناف (class، حقول، decorators، methods)، مولّدات `yield`، الدوال المحلية، `lambda`، و`with` بوضع غير حرفي. `with` بعدة عناصر غير مدعوم أصلًا في المحلل (الـparser بيقبل `with open(...) as name` بس).
- كل الـfixtures (68) + الأخطاء + multifile + package_demo + 200 موديول صناعي و`tests/golden/INDEX.md` مطابقة بالبايت بدون أي تغيير، وCI أخضر (test + bench)، وCargo.toml/Cargo.lock إلى 0.17.0.

## v0.16.0 — 2026-12-29

- أول نسخة من محسّن IR (`src/ir/opt.rs`): بيشتغل بعد التحويل لـIR وقبل إصدار Rust، وبيطوي الثوابت مع الحفاظ على دلالات Python بالضبط:
  - حساب صحيح `+ - * // % **` (أس غير سالب) بأعداد checked i64؛ أي تجاوز لـi64 يُترك وقت التشغيل، والقسمة/الباقي على صفر لا تُطوى، و`//`/`%` بدلالة Python (تقريب نحو -∞ وإشارة الباقي زي المقسوم عليه).
  - حساب عشري `+ - * /` (والنتيجة غير المنتهية تُترك)، وخلط int/float.
  - سالب/`not` على الحرفيات، و`bool(x)` الحرفي، و`and/or` لما يكون الطرف الأيسر حرفي ونوع الناتج مطابق.
  - دمج النصوص الحرفية وتكرارها بعدد صحيح صغير (بحد أمان للحجم)، و`in`/`not in` على نص أو قائمة حرفيات.
  - مقارنات الحرفيات (int/float/str/bool) بما فيها NaN (ترجع False للترتيب) والتخطي عند اختلاط الأنواع أو عند int/float كبير قد يفقد دقة.
- على مستوى الجمل: `if True/False` (وكذلك الشرط الحرفي) بيتحول للفرع المأخوذ فقط، و`while False` بيتشال، والكود بعد return/raise/break/continue في نفس البلوك بيتحذف، مع تنقية البلوكات القديمة كذلك.
- علم CLI جديد `--no-optimize` و`--optimize=basic|off` (الافتراضي basic) و`Options::optimize` في المكتبة؛ المسار القديم للجمل غير المدعومة لسه زي ما هو.
- اختبارات: 8 اختبارات وحدة في `src/ir/opt_tests.rs` لكل قواعد الطي وحالات عدم الطي (قسمة على صفر، تجاوز، أنواع مختلطة، NaN)، واختبارين CLI: `print(2 + 3)` يطبع 5 بدون `__qadd`، و`--no-optimize`/`--optimize=off` يحتفظ بالتعبير.
- كل الـfixtures والـgolden مطابقة لناتج Python، وCI أخضر (test + bench)، وCargo.toml/Cargo.lock إلى 0.16.0.

## v0.15.0 — 2026-12-29

- الشريحة الثانية من طبقة IR: `src/ir/mod.rs` بقى فيه عقد مكتوبة الأنواع للتعبيرات `Call` (مع تصنيف الهدف: دالة/مدمجة/صنف/موديول)، `MethodCall` (مع نوع المستقبل)، `Attr`، `Index`، `Slice`، `Compare`، `BoolOp`، `FStr` (أجزاء منفصلة)، `ListComp`؛ ونوع `Callee` و`IrFStrPart`، وكل عقدة تحمل `Ty` المحلول.
- جمل جديدة في IR: `AugAssign` و`ForIn` (مع فك التوسل)، وجمل التعبير بالنداءات بقت تنزل لعقد `Call`/`MethodCall` بدل `Legacy`، مع إبقاء الرجوع التلقائي للمسار القديم لأي بناء غير مدعوم (lambda، أصناف، استثناءات، with، match...).
- `src/ir/lower.rs` بيحوّل البنى الجديدة كاملة مع أنواعها، و`src/codegen/ir_emit.rs` بيصدرها من IR مع مسار مطابق بالبايت للمسار القديم (إعادة بناء AST المكافئ للعقد الجديدة) عشان البصمات الذهبية لكل الـfixtures تفضل زي ما هي.
- اختبارات وحدة جديدة في `src/ir/lower.rs` لشكل وأنواع العقد الجديدة (نداء، طريقة، خاصية، فهرسة، شريحة، مقارنة، boolop، f-string، listcomp، `+=`، for-in، جملة نداء).
- 68 fixture + الأخطاء + multifile + package_demo + 200 موديول صناعي كلها مطابقة لـPython ولـ`tests/golden/INDEX.md` بدون أي تغيير، وCI أخضر (test + bench).

## v0.14.0 — 2026-12-29

- جدول رموز موحّد للمشروع كله (`src/symtab.rs`): يجمع تعريفات كل الموديولات المحلية (دالة/صنف/ثابت مع اسم الموديول والسطر والتوقيع)، ويحلّ الاستيرادات من خلاله (`import pkg.mod` و`from pkg.mod import name` والـ aliases)، ويكشف الاستيراد الدائري والتعريفات المكرّرة برسائل واضحة. `src/project.rs` صار يستخدمه بدل الدمج المؤقّت لكل موديول، والمخرجات مطابقة بالبايت لكل الـfixtures والـgolden.
- تحويل متوازٍ لكل موديول عبر `std::thread` مع `--jobs N` (أو `-j N`؛ الافتراضي: عدد الأنوية بحد أقصى 8، و`--jobs 1` تسلسلي)، والنتائج تُجمع بترتيب المصدر فتظل المخرجات حتمية ومطابقة لـ`-j1` — مثبت باختبار على `fixtures/multifile` وعلى مشروع صناعي بـ200 موديول في `tests/scale.rs`. `--cache-stats` (أو `QANTARA_CACHE_STATS=1`) يطبع عدد الإصابات والغيابات.
- كاش اختياري بمفتاح تجزئة المحتوى (FNV-1a 64) لكل موديول عبر `--cache-dir <dir>` أو `QANTARA_CACHE` (مطفأ افتراضيًا)؛ عند التطابق يُعاد استخدام الموديول المحوَّل بدون إعادة تحليله مع بقاء الناتج مطابقًا بالبايت.
- تجميع عدة أخطاء صياغة (`src/multierror.rs`): عند فشل التحليل الكامل يُقسَّم الملف إلى جمله العليا (مع مراعاة الإزاحة والأقواس) وتُحلَّل كل جملة على حدة، فتظهر حتى 20 خطأ في التشغيل الواحد بأكوادها وأرقام أسطرها (CLI يطبعها كلها ويخرج بخطأ)، وأي ملف فيه أخطاء لا يُولَّد له Rust جزئي.
- إصلاح اختبار HTTP غير المستقر في `tests/mcp.rs`: انتظار `/health` فعليًا قبل بدء الاختبار وإعادة محاولة الاتصال عند الرفض، وتشغيل الحالة كاملة مرتين.
- وثائق عربية: قسم «التوسّع والأداء» في README، وقياس زمني للمشروع الصناعي (‎-j1 مقابل التوازي) في `scripts/bench.sh`، وCargo.toml/Cargo.lock إلى 0.14.0.

## v0.13.0 — 2026-12-29

- اختيار الدوال المساعدة الحيّة: `src/codegen/helpers.rs` يقسّم `HELPERS` إلى عناصر ويحسب اعتمادياتها، والكود المولّد يضمّن فقط ما يستخدمه البرنامج مع إغلاق الاعتماديات (والـimpls الخاصة بالـtraits للأنواع المستخدٙمة وبنفس الترآباب).
- برنامج `print(1)` يولّد الآن ~3.1KB بدل ~81KB؛ اختبارات جديدة للصغر وغياب المساعدات غير المستخدٙمة وإدائية وختبارات حلقة واختبارات وحدة).
- قياس أداء في CI: `scripts/bench.sh` و`bench/*.py` و job `bench` في `ci.yml`، نتائجه في `bench/RESULTS.md` وقسم «الأداء» في README.
- Cargo.toml وCargo.lock إلى 0.13.0.

## v0.12.0 — 2026-12-29

- الخطوة الأولى في طبقة التمثيل الوسيط (IR) بلا أي تغيير في السلوك: `src/ir/mod.rs` فيه `IrExpr`/`IrStmt` المكتوبة الأنواع (كل عقدة تحمل `Ty` المحلول) مع بديل `Legacy` صريح لأي بناء لسه على المسار القديم، و`src/ir/lower.rs` بيحوّل AST + نتائج استنتاج الأنواع إلى IR.
- المسار الجديد في التوليد `src/codegen/ir_emit.rs`: الجمل المدعومة حاليًا (إسناد، if، while، for range، return، break/continue/pass، جملة تعبير) والتعبيرات (أعداد/نصوص/bool، أسماء، عمليات حسابية رقمية، سالب/not، قوائم/توبلات/مجموعات/قواميس) تتولد من IR؛ الباقي (استدعاءات، خصائص، شرائح، f-strings، أصناف، استثناءات، with، match، for-in، المكتبات) بيرجع تلقائيًا للمسار القديم.
- اختبارات وحدة للتحويل (شكل IR مع الأنواع + رجوع نظيف للـLegacy) ومخرجات مطابقة بالبايت لكل الـfixtures والـgolden.

## v0.11.0 — 2026-12-29

- إعادة هيكلة بلا تغيير في السلوك: تقسيم `src/codegen.rs` إلى وحدات `src/codegen/{mod,runtime,expr,stmt,func,builtins,lib_std}.rs` (mod: حالة `Gen` ونقطة الدخول؛ runtime: الدوال المساعدة المضمّنة؛ expr: التعبيرات؛ stmt: الجمل؛ func: الدوال والأصناف؛ builtins: الدوال المدمجة؛ lib_std: المكتبات القياسية).
- تقسيم `src/types.rs` إلى وحدات `src/types/{mod,collect,expr,stdlib,classes}.rs` (mod: الأنواع الأساسية؛ collect: جمع البرنامج؛ expr: استنتاج أنواع التعبيرات؛ stdlib: المكتبات القياسية؛ classes: الأصناف والوراثة).
- نفس السلوك والمخرجات: الاختبارات كاملة (fixtures + errors + multifile + package_demo + golden INDEX) تمر كما هي.

## v0.10.0 — 2026-12-29

- وسائط افتراضية و`*args` و`**kwargs` ووسائط keyword-only (`def f(a, *, b=1)`) في دوال الكلاسات (`__init__` والطرق العادية) زي الدوال العادية
- `**kwargs` بيتجمع في `HashMap<String, T>` بنوع موحّد لقيم الكلمات الزائدة (str افتراضيًا، أو النوع الموحّد من مواضع النداء)، ورفض واضح لو القيم أنواعها مختلفة
- `match/case`: نمط `None`، أنماط التتابع `[a, b]` و`(x, y)` بالقوائم والتوبلات مع ربط المتغيرات، وأنماط الكلاسات `Point(x=0, y=0)`
- `assert cond, "msg"` مع AssertionError قابل للاصطياف برسالة، و`raise MyError` بدون رسالة
- 68 fixture فردي + اختبارات رفض جديدة لـv0.10


## v0.9.0 (2026-12-29) — Lexer ودوال أغنى وmatch/case وtry/else
- lexer: نصوص بثلاث علامات اقتباس (`"""..."""` و`'''...'''`) متعددة الأسطر، واستمرار الأسطر بشرطة خلفية، والاستمرار الضمني داخل `()` و`[]` و`{}` مع التعليقات.
- دوال: وسائط افتراضية (int/float/str/bool)، وسائط بالاسم في النداء، `*args` بنوع واحد يُستنتج من مواضع النداء ويُمثَّل `Vec<T>`، تجاهل تعليقات الأنواع `x: int` و`-> str`، `/` موضعية فقط، ورفض `**kwargs` برسالة واضحة.
- match/case: أنماط حرفية (int/float/str/bool)، `_`، التقاط متغير كآخر حالة، `case 1 | 2:`، والحارس `if`؛ رفض أنماط التسلسل/الأصناف بوضوح.
- try/except/else: كتلة `else` تُنفَّذ عند عدم حدوث استثناء (مع `finally` أيضاً).
- decorators: يبقى المدعوم `@staticmethod` و`@property` و`@dataclass` و`@lru_cache`، وأي decorator مخصص مرفوض برسالة واضحة.
- أمثلة واختبارات: fixture 61_lexer_continuation و62_func_defaults و63_match_case و64_try_else و`examples/multiline_config.py`، وتحديث `tests/golden/INDEX.md`.
- تحديث README (الميزات والقيود) وCargo.toml/Cargo.lock إلى 0.9.0.

## v0.8.0 — 2026-12-29 — تشخيصات أفضل وHTTP لـ MCP
- تشخيصات منظمة للأخطاء: ملف + سطر + عمود (1-based) + سطر الكود + مؤشر `^` + كود الخطأ (E001 صياغة، E010 ميزة غير مدعومة، E020 أنواع، E030 عام) + رسالة + سطر `help` مقترح، وتُطبع كبلوك مقروء في CLI.
- علم `--json-diagnostics` (و`--error-format json`) يطبع كل خطأ ككائن JSON واحد فيه `file`, `line`, `column`, `end_column`, `code`, `message`, `source_line`, `help`.
- نقل Streamable HTTP في `qantara-mcp`: علم `--http [addr:port]` (افتراضي `127.0.0.1:8765`) بـ `TcpListener` من std فقط: `POST /mcp` (JSON-RPC مفرد أو batch، رد JSON، 202 للإشعارات)، `GET /mcp` → 405، `OPTIONS` preflight، `GET /health` → ok، حد 2MB → 413.
- أمان HTTP: التحقق من `Origin` (localhost فقط إلا مع `QANTARA_MCP_ALLOW_ORIGIN` → 403)، وتوكن اختياري `QANTARA_MCP_TOKEN` عبر `Authorization: Bearer` أو `?token=` (401 بدونه).
- اختبارات ذهبية: `tests/golden/INDEX.md` فيه بصمة FNV-1a وطول stdout المتوقع لكل fixture، والاختبارات بتقارن ناتج Python وRust بالبصمة عشان أي انحراف في أي طرف يفشل.
- توثيق عربي في README لقسم «وضع HTTP (للربط بـ claude.ai وChatGPT والمتصفح)» وتحديث `docs/MCP.md`.

## v0.7.0 — 2026-12-29 — مرحلة الصحة
- and/or ترجعان قيمة أحد الطرفين كما في Python (int/str/float/list/bool) مع تقييم قصير واستنتاج نوع الناتج — fixture 59_logic_values.
- حساب صحيح كله checked: الجمع/الطرح/الضرب/السالب/القيمة المطلقة/الأس/القسمة/القسمة الصحيحة/الباقي؛ التجاوز يرفع OverflowError قابلة للاصطياف وبنفس السلوك في debug وrelease.
- القسمة والباقي على صفر يرفعان ZeroDivisionError قابلة للاصطياف بدل انهيار Rust خام.
- رفض الأعداد الحرفية الأكبر من i64 برسالة واضحة وقت الترجمة.
- حساب منطقي على bool: True + 1 وTrue / 2 و-True وsum وغيرها — fixture 60_bool_arith.
- تقوية اختبارات المقارنة: رمز الخروج، fixtures/errors (تفشل في Python وRust مع تطابق stdout)، واختبار رفض العدد الحرفي الكبير.
- README: قسم «حدود التوافق» بالعربية.

## v0.6.0 — 2026-12-29
- خادم MCP (qantara-mcp) عبر stdio JSON-RPC 2.0 بأدوات convert/check/verify/version ومحلل JSON يدوي وتوثيق docs/MCP.md.

## v0.5.0 — 2026-12-29
- دوال مدمجة موسّعة (enumerate/zip/any/all/min/max/sorted key/sum/round/isinstance/chr/ord/repr/map/filter/range كقيمة).
- نصوص وحاويات أكثر (splitlines/zfill/format/% formatting، dict/set/tuple methods، defaultdict/deque كامل)، استثناءات مخصصة، csv DictReader/DictWriter، json indent، itertools موسّع، @lru_cache، pathlib glob/iterdir، date strftime.
- 58 fixture فردي وأمثلة إضافية.

## v0.4.0 — 2026-12-29
- حِزم محلية (import pkg.mod)، try/except/finally وraise عارية وexcept أنواع متعددة، super() و@property و__eq__، yield إلى Vec، مكتبات re/json/hashlib/base64/dataclass/argparse، ومخرجات --emit-dir.

## v0.3.0 — 2026-12-29
- مشاريع متعددة الملفات، وراثة أعمق، __str__/__repr__، ثوابت الصنف، @staticmethod، raise/except متعدد، مكتبات pathlib/csv/functools/time/statistics/string/itertools/os، --check مع أرقام الأسطر.

## v0.2.0 — 2026-12-28
- أصناف مع __init__ ووراثة، f-strings، tuples/sets/slicing/comprehensions/lambda، try/except، with open، مكتبات math/random/datetime/collections/json/re/sys/os.path/itertools و38 fixture.

## v0.1.0 — 2026-12-28
- الإصدار الأول: AST → Rust، and/or/not، in، //، **، range بخطوة، break/continue، نصوص وقوائم وقواميس أساسية، CLI و17 fixture.
