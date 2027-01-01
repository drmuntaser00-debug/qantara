## v0.52.0 — runtime مشترك لوضع المشروع: ربط كامل بين موديولات flask_notes (2027-01-02)

- **`src/codegen/shared.rs` + `src/__qrt.rs`**: في وضع المشروع (`qantara build`) بقى فيه runtime مشترك واحد لموديولات Python: `generate_module_only` بيولّد جسم الموديول بس مع `use crate::__qrt::*;`، و`shared_runtime_for_bodies` بيجمع helpers كل الموديولات في `src/__qrt.rs` (اتحاد `select_helpers` + `select_extra_helpers` على كل الأجسام) و`pubify_runtime` بيخلّي كل العناصر `pub` (دوال، structs وحقولها، enums، traits، impls inherit، const/static/type، وmethods inline). `src/main.rs` بقى فيه `mod __qrt;` أول ما يكون فيه Python. النتيجة: `QVal` و`QFlask` و`QFlaskConfig` و`QSqlConn` و`QSqlCursor` و`QPath` وغيرهم بقى لهم هوية نوع واحدة بين الموديولات بدل نسخة محلية في كل module.
- **`project_links` أوسع**: `rust_ty_to_py_annot` بقى يربط `QVal`→`Any` و`QSqlCursor`/`QFile`/`QJson`/`QDate`/`QDateTime`/`QTimeDelta`/`QMatch`/`QUrlResp`/`QUrlParse`، وشال حظر الأنواع المحلية (`uses_module_local_runtime_type` بقت `#[allow(dead_code)]`)، والدوال اللي معاملاتها افتراضية بقيم حرفية بقت linkable (`py_lit_source` + `defaults` في `LinkFunc` و`py_sig` بيضيف `= default`). `types/collect.rs` بقت تفهم `QFile`/`QJson`/`QDate`/`QDateTime`/`QTimeDelta`/`QMatch`/`QStderr`/`QStringIO`/`QResp` كأنواعها.
- **أرقام flask_notes (multi-module)**: قبل: `7 converted / 5 skipped / 0 error` مع روابط 1 linked (`register_routes`) و6 stubs (`create_app`، `get_connection`، `init_tables`، `init_db`...). بعد: **7 linked / 0 stub** (`create_app`، `get_connection`، `init_tables`، `init_db`، `register_routes` كلهم linked)، summary فيه `stubs: 0`، `cargo check` على الكرت المولّد نضيف (17 ثانية على CI)، والتطبيق **متعدّد الموديولات** بيشتغل end-to-end (سيرفر + GET / 200 + POST /notes 302 + الصف والفلاش + رسالة الفاليديشن).
- **إصلاح `scripts/runtime_scan.sh`**: regex الـ`mod` بقى `^mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;` عشان يلتقط `mod __qrt;` (كان `[a-z]` يسقّط الأسماء اللي تبدأ بـ`_` فالـscan يفشل بـunresolved import).
- **اختبارات**: `tests/v052.rs` (3 اختبارات: build flask_notes + التحقق من 7 linked/0 stub و`src/__qrt.rs` والـimports؛ تشغيل multi-module end-to-end بـcargo+rusqlite+سيرفر+CRUD؛ ربط `echo(x: Any) -> Any` بين موديولين وتشغيله)، و`tests/v051.rs` اتحدّث (`get_connection` linked و`stubs: 0` بدل stub). CIdispatch على v0.51.0 كان فاشل في `tests/v049.rs` بسبب `__qrt` واتصلح بالسكانر.

## v0.51.0 — سدّ فجوات دورة Flask: flask_notes يشتغل end-to-end (2027-01-01)

- **شيم `dotenv`**: `load_dotenv(path?, override=)` و`dotenv_values(path?)` بيقروا `.env` (تعليقات `#`، `export`، اقتباسات، key=value) وبيحطّوا القيم في البيئة؛ `dotenv` بقى في قائمة الموديولات المدعومة فمش third-party.
- **وسائط افتراضية `None`**: `def f(x=None)` مدعومة (`DefVal::None` + `BoundArg::DefaultNone`)؛ QVal اتوسّع بـ`QVal::Dict` و`QVal::None` مع التحويلات والطباعة والـtruthiness.
- **`app.config` + `current_app`**: `QFlaskConfig` شبه dict — `config[k]` قراءة/كتابة، `config.get(k, default)`، `config.update(dict)`، و`from_object("mod.Class")` بيتحوّل وقت التحويل لـ`config.update({...})` بثوابت الكلاس (ومعاه `import` اللازم) في وضع المشروع وفي الملف الواحد.
- **`@app.route` على دوال متداخلة**: `def register_routes(app): @app.route(...) def index(): ...` بتتطلّع لمستوى الموديول باسم فريد (`__qflask_N_name`) والتسجيل بيحصل على نفس `app`؛ وتلميح نوع المعامل من الجسم بيخلّي `app: QFlask`.
- **`with app.app_context():`** شغّالة مع الشيم (no-op بيحافظ على المتغير)، و**`app.cli.add_command(fn)`** مش بتفشل.
- **Jinja مصغّر في `render_template`**: `{% extends %}`/`{% block %}`/`{% include %}`/`{% for x in xs %}`/`{% if %}`/`{% else %}`/`{% with %}`، `{{ var.attr }}` و`{{ x[0] }}` و`{{ x }}`، و`get_flashed_messages()` مع `flash` بيخزّن الرسائل فعلًا (والقلب بعد القراءة).
- **`sqlite3` cursor**: `cur.execute(...)` بقت تحدّث نفس الـcursor (فـ`cur.fetchall()`/`fetchone()` بيشوفوا الصفوف).
- **وضع المشروع**: ربط Python متعدد الجولات بين الملفات + `__qantara_shim` للستابس؛ الحد المتبقي: الدوال اللي ترجّع/تاخد أنواع runtime محلية (`QVal`/`QFlask`/`QSqlConn`) لسه مش مربوطة بين الموديولات (كل موديول بيعرّف نسخته) فبترجع stub؛ والربط الكامل شغّال في تحويل الملف الواحد المدمج.
- **أرقام flask_notes**: project build: 7 متحوّل/5 متخطّى/0 أخطاء/third_party=0 (كان 1)/v0.51 بقت كل ملفات Python متحوّلة بدون أخطاء مع بقاء ستابس حدود الـruntime بين الموديولات؛ الملف الواحد (`qantara main.py --lenient`): 0 ستابس وبيشتغل سيرفر فعلًا: `GET /` 200، `POST /notes` 302 ثم الصف والرسالة ظاهرين في `/`، والفاليديشن رسالته بتظهر.
- **اختبارات `tests/v051.rs` (4)**: dotenv + default None؛ config/current_app/current_app.config/routes متداخلة/app_context/cli/Jinja؛ flask_notes end-to-end (cargo + rusqlite + سيرفر + HTTP)؛ project links و0 ستابس. و`tests/v050.rs` اتحدّث (dotenv بقت مدعومة).

## v0.50.0 — دورة تجربة: تطبيق Flask + شيم flask (2027-01-01)

- **التطبيق الحقيقي**: https://github.com/theneurocoder/flask-sqlite-app-factory-template (MIT) منسوخ في `tests/apps/flask_notes/` (7 ملفات Python: app factory + click CLI `init-db` + sqlite3 + routes، و3 قوالب Jinja، مع LICENSE وLICENSE-NOTE). `qantara build --lenient`: 7 متحوّل، 5 متخطّى (3 templates + ملفَّي الترخيص)، 0 أخطاء، third_party واحد (`dotenv`) — flask وclick بقوا مدعومين، روابط: `register_routes` linked و6 stubs (create_app، get_connection، init_tables، init_db…)، والـcrate المولّد `cargo check` بصفر أخطاء.
- **شيم `flask` (std فقط، بدون أي crate)**: `Flask(__name__)`، `@app.route`/`@app.get`/`@app.post` (إعادة كتابة المصدر في `src/flask_support.rs` للدوال العلوية بلا بارامترات إلى `app.route(rule, methods, endpoint, fn)`)، `render_template_string` و`render_template` (استبدال `{{ var }}` فقط؛ ملف القالب يُدوَّر في المسار الحالي ثم `templates/` ثم `app/templates/`)، `request.args.get`/`request.form.get`/`request.method`/`request.path` (و`request.args`/`request.form` كـdict)، `redirect` (رد 302 مع Location)، `url_for` (من جدول المسارات المسجّل + `static?filename=` + قيم إضافية كـquery)، `flash` (بدون أثر)، و`app.run(host=, port=, debug=)` بخادم HTTP على `std::net::TcpListener`: GET/HEAD/POST، قراءة body لـ`application/x-www-form-urlencoded`، 404، و500 لو الـhandler panic، ورد بـ`Connection: close`.
- **`__name__`** بقى متاح كقيمة نصية (`"__main__"`) عشان `app = Flask(__name__)` تشتغل.
- **`Path.mkdir(parents=True, exist_ok=True)`** بقت مدعومة، ودلالات `parents`/`exist_ok` بقت مطابقة لبايثون (كانت `exist_ok=True` بتعمل `create_dir_all` حتى بدون `parents`).
- **اختبارات `tests/v050.rs` (3)**: (1) شيم flask يشتغل فعليًا: تحويل ثم `rustc` ثم تشغيل السيرفر ثم 6 طلبات HTTP (بـ`std::net::TcpStream`) — `/` و`/?name=` و`/about` من ملف قالب و`/go` رد 302 و`POST /echo` و404؛ (2) بناء `tests/apps/flask_notes/` والتأكد من أرقام التقرير و`cargo check`؛ (3) مطابقة `Path.mkdir(parents=True, exist_ok=True)` مع `python3`.
- **الفجوات المعلنة من التطبيق (لم تُصلَح بعد)**: `app.config`/`current_app`/`config.from_object`، `@app.route` على دوال متداخلة جوه `register_routes(app)` (الشيم يغطي الدوال العلوية فقط)، الوسائط الافتراضية `None` (`config_override=None`)، `with app.app_context()`، `app.cli.add_command`، وقوالب Jinja بـ`{% extends %}`/`{% for %}`/`get_flashed_messages`، و`python-dotenv` (third-party).

## v0.49.0 — مسح التشغيل وإصلاحات runtime (2027-01-01)

- **مسح تشغيل فعلي**: `scripts/runtime_scan.sh` النتيجة على TheAlgorithms/Python: 1,257 entry، 443 متخطّى (171 stdin/argv، 272 مكتبة خارجية)، 814 متجرَّب: 625 ok، 174 stub، 14 runtime panic، 1 timeout (قبل الإصلاحات: 621 ok، 176 stub، 16 runtime panic).
- **QVal List/Tuple** + تحويلات coerce والقوائم/القواميس المتداخلة وreturn؛ sqrt combination_sum/backtrack.
- **itertools.combinations(r=0)** ترجع `[[]]` (والحرفي r=0 → `[()]`).
- **pow()/** بأُس سالب حرفي** → float؛ **os.path.realpath**؛ **__file__**؛ `d: dict[K,V] = {}`.
- **عزل entries** بـcatch_unwind في main المولّد (combination_sum مبيوقفش البرنامج) + إزالة set_hook الصامت من الـentry.
- **QANTARA_PANIC_TRACE=1** يطبع `QERROR Kind: msg`؛ **project_links** يرفض ربط دوال QVal بين الموديولات.
- اختبارات: tests/v049.rs و fixtures/100_v049_runtime.py + golden.

## v0.47.0 — backend مباشر: ARM64 (AArch64) asm (Python → ELF بدون Rust ولا libc) (2026-12-31)

- **`qantara emit-asm <file.py> --arch arm64 -o out.s`** وأيضًا `qantara <file.py> --target asm --arch arm64 -o out.s` (و`--arch aarch64` alias): backend جديد يولّد تجميع GNU as AArch64 لينكس مباشرة من شجرة Python المحلّلة — مكمّل لـbackend الـx86-64 ومن غير مصدر Rust ولا rustc ولا libc؛ الملف الناتج يتجمّع ويتوصّل بـ`aarch64-linux-gnu-gcc -nostdlib -static` ويتشغّل على ARM64 أو تحت `qemu-aarch64`.
- **نفس تمثيل القيم والـruntime بتاع WASM/x86-64**: `src/asm/arm64.rs` بيولّد كل التعليمات؛ الـruntime (`src/wasm/runtime.rs` + `SHIFT_RT`) بيتجمّع مع البرنامج كدوال AArch64، والـintrinsics (`wasm_load8/store8/load32/load32s/store32/load64/store64/memsize/memgrow/fd_write` وعمليات float بما فيها `f_bits_hi/lo`) بتتولّد تعليمات AArch64 أصلية (`ldr/str`, `ldrb/strb`, `ldrsw`, `adrp/add`, `fadd/fsub/fmul/fdiv`, `fcmp` بمعالجة NaN صحيحة، `fcvtzs/scvtf`, `frintm/frintz`, `fneg/fabs`). القيم i64 موسومة (int 61 بت `n<<3`، bool، None، float مؤشر f64، str [طول+بايتات]، list [طول/سعة/بيانات])، ذاكرة 256 ميجا بـ`mmap` (syscall 222) وbump allocator، و`print()` عبر syscall `write` (64) والخروج عبر `exit_group` (94) بـ`svc #0`، وقسمة على صفر trap بتخرج بكود 1 (`sdiv` + فحص صفر صريح لأن `sdiv` على ARM بترجّع 0 بدل ما تعمل trap).
- **اصطلاح استدعاء بسيط ومحكم**: الوسائط على الـstack بـ16 بايت لكل وسيط (الأول أعمق)، النتيجة في `x0`، إطار `x29/x30`، خانات المتغيرات من `x19` (محفوظ)، وقاعدة الذاكرة في `x21`؛ إطار كل دالة متوافق مع 16 بايت، والثوابت الكبيرة تُبنى بـ`movz/movk` من غير literal pools.
- **طباعة float مطابقة لبايثون**: نفس خوارزمية bignum base 1e9 + أقصر تمثيل round-trip (`0.1 + 0.2` → `0.30000000000000004`، `1/3`، `2/7`، `1e20`، `1e-5`، `-0.0`).
- **المدعوم**: نفس نطاق x86-64/WASM — int/float/str/bool/None، متغيرات وعوامات علوية، دوال واستدعاء ذاتي، `+ - * / // % **` بدلالات بايثون، مقارنات، and/or/not، if/while/for-range بخطوة/for-list، break/continue، print/str/int/float/len/abs/bool، f-strings بدون spec، قوائم (append/فهرسة سالبة/إسناد/len/تكرار/طباعة).
- **رفض واضح**: JS/TS/Go (Python فقط حاليًا)، `--arch` غير x86_64/arm64، import/المكتبات، classes، try/except، with، match، yield/generators، lambda، comprehensions، dict/tuple/set، slices، f-string specs، غير list.append، defaults/*args/**kwargs، nested defs، أعداد خارج ±2^60.
- **اختبارات**: `tests/asm_arm64.rs` (9 اختبارات) + نفس `fixtures_wasm/` (9 fixtures) تتجمّع بـ`aarch64-linux-gnu-gcc -nostdlib -static` وتشغّل تحت `qemu-aarch64` وتقارن stdout بالبايت مع `python3`، trap القسمة على صفر، رفض الميزات، نصوص/قوائم، وCLI (`emit-asm --arch arm64`، `--target asm --arch arm64`، `--arch aarch64`، رفض arch غير مدعوم)؛ CI بينزّل `gcc-aarch64-linux-gnu qemu-user` في خطوة الاختبار والاختبارات تتخطّى بلطف لو الأدوات ناقصة. README فيه قسم «backend مباشر: ARM64».

## v0.48.0 — 2027-01-01

### إصلاح الـpanic في generate_all_combinations
- الـparser كان بيتخلص من أي annotation فيها حاوية (list[list[int]]، dict[str, int]، set[str]، tuple[...]) في الإسناد المُعلَّم، فـ result: list[list[int]] = [] كان result بيخرج List(QVal) وبعدين النداء create_all_state(..., result) يُرفض (argument 'total_list' ... has type List(QVal), expected List(List(Int))) ويتحول stub يـpanic وقت التشغيل. الـannotation الكاملة بتتحفظ الآن (capture_annotation)، ومع annot_ty_for و merge_decl_ty الـannotation بتاخد الأولوية لو أدق من الاستنتاج.
- تمرير القوائم والقواميس والمجموعات by-reference: src/types/mut_params.rs يحدد لكل معامل بيتعدل في مكانه (مباشرة أو عبر نداء دالة/ميثود أخرى) فيتحول التوقيع لـ &mut T والنداءات بـ &mut (أو متغير مؤقت) — فتعديل total_list.append(...) بقى ظاهر للمستدعي زي بايثون. و Expr::Name للمعاملات دي بيطلع (*name) عشان len و__qtruthy و__qrepr تشتغل، مع impl QRepr/QTruth لـ &mut T ونسخ القيمة عند return.
- itertools.combinations(iterable, r) بقى يقبل r متغير (يرجع List[List[elem]]) بدل ما يشترط 2 أو 3 حرفيًا.
- for ... in على tuple متجانس (tests = ((n, k) for ...)) بقى يُعتبر iterable.
- تحويلات وقت الإسناد المُعلَّم: dict حرفي مختلط int/float لـ dict[str, float].
- محليًا: TheAlgorithms/Python 1,608 متحوّل و cargo check بصفر أخطاء (كانت 47)، و backtracking/all_combinations.py يطابق python3 بالبايت (fixture 99_v048_annotations.py واختبار tests/v048.rs).

### تصنيف الاستيرادات في report.json
- كل عنصر في third_party بقى له category: "third-party" (numpy، matplotlib، scipy، cv2، sklearn…) أو "test-only" (doctest، pytest، _pytest، unittest، timeit، pprint، hypothesis، mock، coverage).
- __future__ بيتجاهل تمامًا ولا يتسجل ولا يتعد.
- summary.third_party = third-party فقط، و summary.third_party_test_only = test-only. ورسالة CLI: N third-party import(s) and M test-only import(s) recorded in report.json (__future__ imports are ignored).
- أرقام TheAlgorithms/Python: من 1,622 كلها third-party ← 483 third-party + 847 test-only (doctest 770، timeit 33، pytest 20، unittest 14، pprint 10) + 0 لـ __future__.

### اختبارات
- tests/v048.rs (اختباران: تشغيل برنامج backtracking ومقارنته ببايثون، وتصنيف report.json) و fixtures/99_v048_annotations.py مع سطر golden.

## v0.46.0 — backend مباشر: x86-64 asm (Python → ELF بدون Rust ولا libc) (2026-12-31)

- **`qantara emit-asm <file.py> -o out.s [--arch x86_64]`** وأيضًا `qantara <file.py> --target asm -o out.s`: backend جديد يولّد تجميع GNU as x86-64 (صيغة AT&T) لينكس مباشرة من شجرة Python المحلّلة — مفيش مصدر Rust ولا rustc ولا libc في الطريق؛ الملف الناتج يتجمّع ويتوصّل بـ`cc -nostdlib -static` (أو `as`+`ld`) ويتشغّل native.
- **نفس تمثيل القيم والـruntime بتاع WASM**: `src/asm/x64.rs` بيولّد كل التعليمات؛ الـruntime (`src/wasm/runtime.rs` + `SHIFT_RT`) بيتجمّع مع البرنامج كدوال أصلية، والـintrinsics (`wasm_load8/store8/load32/load32s/store32/load64/store64/memsize/memgrow/fd_write` وعمليات float بما فيها `f_bits_hi/lo`) بتتولّد كتعليمات x86-64. القيم i64 موسومة (int 61 بت `n<<3`، bool، None، float مؤشر f64، str [طول+بايتات]، list [طول/سعة/بيانات])، مع ذاكرة 256 ميجا محجوزة بـ`mmap` وbump allocator، و`print()` عبر syscall `write` (fd 1) و`exit_group` للخروج، وقسمة على صفر trap بتخرج بكود غير صفري.
- **طباعة float مطابقة لبايثون**: نفس خوارزمية bignum base 1e9 + أقصر تمثيل round-trip، فـ`0.1 + 0.2` → `0.30000000000000004` و`1/3` و`2/7` زي `repr` بالظبط.
- **المدعوم**: نفس نطاق WASM — int/float/str/bool/None، عوامات ومتغيرات علوية، دوال واستدعاء ذاتي، `+ - * / // % **` بدلالات بايثون، مقارنات، and/or/not، if/while/for-range/for-list، break/continue، print/str/int/float/len/abs/bool، f-strings بدون spec، قوائم (append/فهرسة سالبة/إسناد/len/تكرار/طباعة).
- **رفض واضح**: JS/TS/Go (Python فقط حاليًا)، `--arch` غير x86_64، import/المكتبات، classes، try/except، with، match، yield/generators، lambda، comprehensions، dict/tuple/set، slices، f-string specs، غير list.append، defaults/*args/**kwargs، nested defs، أعداد خارج ±2^60.
- **اختبارات**: `tests/asm.rs` (7 اختبارات) + نفس `fixtures_wasm/` (9 fixtures) تتجمّع وتتوصّل بـ`cc -nostdlib -static` وتشغّل native وتقارن stdout مع `python3`، trap القسمة على صفر، رفض الميزات، وCLI (`emit-asm`، `--target asm`، `--arch x86_64`، رفض arch/lang غير مدعومين). README فيه قسم «backend مباشر: x86-64».

## v0.45.0 — backend مباشر: WASM (Python → .wasm بدون Rust) (2026-12-31)

- **`qantara emit-wasm <file.py> -o out.wasm`** وأيضًا `qantara <file.py> --target wasm -o out.wasm`: backend جديد يبني ملف WebAssembly 1.0 مستقل مباشرة من شجرة Python المحلّلة — مفيش مصدر Rust ولا rustc في الطريق؛ الملف الثنائي متولّد بالكامل داخل قنطرة (std فقط): `src/wasm/asm.rs` (مجمّع ثنائي صغير للأقسام والتعليمات)، `src/wasm/compile.rs` (مولّد الشفرة)، `src/wasm/runtime.rs` (runtime مكتوب بلغة Python الفرعية الدنيا وبيتجمّع مع البرنامج في نفس الموديول).
- **تمثيل القيم**: كل قيمة i64 موسوم — int (61 بت؛ `n << 3`)، bool، None، float (مؤشر لـ f64)، str (مؤشر لـ [طول u32 + بايتات])، list (مؤشر لـ [طول، سعة، بيانات]). الذاكرة الخطية فيها bump allocator بينمو بـ `memory.grow`، والحرفيات في data segments.
- **المدعوم**: حرفيات int/float/str/bool/None، المتغيرات والعوامات العلوية، الدوال والاستدعاء الذاتي/المتكرر، `+ - * / // % **` بدلالات بايثون (// و% على الأرضية، والقسمة على صفر trap)، المقارنات، `and/or/not` بقيمة الطرف مع short-circuit، if/elif/else، while، for-range بخطوة، for على القوائم، break/continue، print() بمسافات وسطر جديد، str/int/float/len/abs/bool، f-strings بدون spec، قوائم (append/فهرسة سالبة/إسناد فهرس/len/تكرار/طباعة).
- **طباعة float مطابقة لبايثون**: تحويل عشري دقيق (bignum بأساس 1e9) + اختيار أقصر تمثيل يعيد نفس الـf64 — يطابق `repr` (0.1+0.2 → 0.30000000000000004، 1/3، 2/7، 1e20، 1e-5، -0.0، 10.0).
- **التشغيل**: الموديول بيصدّر `_start` و`memory` وبيستورد `wasi_snapshot_preview1.fd_write` للطباعة (مخزن إخراج 64KB).
- **رفض واضح**: JS/TS/Go (Python فقط حاليًا)، import/المكتبات، الكلاسات، try/except، with، match، yield/generators، lambda، comprehensions، dict/tuple/set، الشرائح، مواصفات f-string، الطرق غير list.append، الوسائط الافتراضية/*args/**kwargs، الدوال المتداخلة، والأعداد خارج ±2^60.
- **اختبارات**: `tests/wasm.rs` + `fixtures_wasm/` (9 برامج: حساب، فيبوناتشي، حلقات، fizzbuzz، نصوص، منطق بولي، تنسيق طباعة، أعداد أولية، قوائم) تتشغّل بـ node عبر `scripts/wasm_run.js` وتُقارن سطرًا بسطر بمخرج python3؛ + trap القسمة على صفر، + اختبارات CLI (`emit-wasm`، `--target wasm`، ورفض غير Python). README فيه قسم «backend مباشر: WASM».

## v0.44.0 — تغطية TheAlgorithms: صفر أخطاء تحويل، 108 روابط، وربط أعمق (2026-12-31)

- **TheAlgorithms/Python**: التحويل `--lenient` بقى **1608 متحوّل، 0 خطأ/ستاب على مستوى الملفات، 105 متخطّى** (كان 1500 متحوّل و108 خطأ/stub)، والروابط **101 linked / 62 stub من 163** (كانت 76/55 من 131). `cargo check` على الكرت المولّد: **صفر أخطاء** (مع تحذيرات فقط).
- **المحلل (lexer/parser)**: أرقام خيالية `1j`؛ أعداد أكبر من i64 كـtoken بدل فشل التحليل؛ `@` كعامل ضرب مصفوفات مع رفض واضح؛ `match` كاسم متغير (`match: list[int] = ...`)؛ subject الـmatch بالفواصل وأنماط متعددة/قيم نقطية/`int(x)`؛ كلاس متداخل يُرفع لمستوى الملف؛ `async`/`await` و`type X = ...`؛ `except A, B:`؛ إسناد الشرائح بخطوة؛ `*` في الـfor والـcomprehensions والنداءات؛ tuples في f-string؛ `yield` كتعبير؛ الشرائح المتعددة `a[i:j, k]`.
- **الأنواع والتوليد**: bitwise على الأعداد؛ `in` على tuple؛ `__neg__`/`__truediv__`/`__delitem__`؛ `@dataclass` مع `__init__` يدوي؛ `__new__` يُتجاهل في lenient؛ تحويل int→float و`List(QVal)`؛ `**kwargs` تُمرَّر كخريطة؛ ثوابت الموديول كـ`__QCONST_`؛ `random.randrange`؛ `math.asin/acos/atan/atan2/sinh/cosh/tanh`؛ `sys.maxsize`؛ إسناد الفهرس المتداخل `d[i][j]`؛ `bool`/`in` للـtuple؛ ربط دوال ترجع أنواعًا مركّبة (Vector/Matrix/tuples).
- **اختبارات**: `tests/v044.rs`؛ `cargo test --release` يمر عدا اختبار `v039_requests_http_roundtrip` الذي يحتاج تنزيل `ureq` من الإنترنت (بيئة بلا شبكة).

## v0.43.0 — ربط الموديولات، شيمات stdlib للسيرفرات، وverify --call (2026-12-31)

- **ربط موديولات Python**: حل الاستيراد النسبي والمطلق عبر مجلدات بدون __init__.py، وfrom pkg import submodule بالـalias، وfallback للـstem الفريد؛ TheAlgorithms بقى 76 linked / 55 stub من 131 لينك (قبلها 16/220 من 236).
- **شيمات stdlib**: sqlite3 (rusqlite bundled في الكرَيت المولّد)، urllib.request (ureq)، urllib.parse، threading تتابعي بتحذير على stderr، وhttp.server مرفوض برسالة واضحة. قنطرة نفسها تفضل std-only.
- **qantara verify --call func --args**: يقارن stdout وقيمة الرجوع بين Python وRust، ويفشل عند مخرج فاضي أو دالة غير موجودة أو عدد وسائط غلط.
- **اختبارات**: tests/v043.rs (6 اختبارات) وfixtures/98_v043_shims.py مع golden، وتشغيل فعلي لـsqlite3 وurllib.request على CI.

# سجل التغييرات — قنطرة (Qantara)

## v0.42.1 — إصلاح QStderr وتهريب أسماء الحقول (2026-12-31)

- **QStderr**: `sys.stderr` بقى قيمة حقيقية في الكود المولّد (`struct QStderr` في الـruntime)، فبارامترات زي `print_usage(self, file)` اللي بتاخد `sys.stderr` بقت تتولّد وتصرّف بدل خطأ `cannot find type QStderr` اللي كان بيوقف بناء HTTPie.
- **تهريب أسماء الكلمات المفتاحية**: أسماء الكلاسات والحقول والميثودات المطابقة لكلمات Rust المفتاحية بتتحوّل لـ`r#fn`/`r#match` (واللي ما يقبلش raw زي self/true/false بـ`_q`) في التعريف والقراءة والكتابة والاستدعاء وربط الكلاسات، فحقل `pub fn` اللي كان بيفشل `cargo check` على TheAlgorithms اتصحّح.
- **استدلال نوع الدوال الذاتية**: `factorial_recursive` (دالة بترجّع نفسها في تعبير شرطي) بقت تتحوّل كود حقيقي مش stub.
- **اختبارات**: `tests/v0421.rs` (مشروع فيه كلاس/حقول/ميثودات بأسماء كلمات مفتاحية + `sys.stderr` + دالة ذاتية، بيتبني ويشتغل) و`fixtures/97_v0421_keywords.py` مع سطر golden.

## v0.42.0 — كود مشروع TheAlgorithms يبني بأصفار أخطاء Rust + verify صادق (2026-12-31)

- **TheAlgorithms/Python**: الناتج اللي كان بيدي **140 خطأ Rust** في `cargo check` بقى **0 أخطاء** (1434 متحوّل، 174 stub، 105 skipped، 1622 استيراد خارجي) — القياس من نفس الكوميت والـ CI.
- **كلاسات متخطّاة**: أي كلاس يفشل تحويله في lenient بقى يولّد `pub struct` بديل + `new()` + stub métodos بدل ما يختفي، فأسماء الأنواع المرجعية تفضل موجودة والملفات المرتبطة بيه تتصرّف.
- **QVal**: `PartialEq` و`PartialOrd` مبنيين على `__qval_eq/lt/le/gt/ge`، و`QTruth` لـ`Rc<RefCell<T>>`، فمقارنة/ترتيب القيم الديناميكية والـ`if` على عقدة الشجرة بيصرّفوا.
- **الإسناد المركّب**: `d[k] += v` و`nums[i] += v` بقوا ياخدوا نسخة `__old` قبل التعديل (إصلاح E0502/E0499)، و`list.insert(0, x.pop(i))` بيقيّم القيمة قبل الإدراج (إصلاح E0499)، و`ans (i64) *= n (QVal)` بيرجع النوع الأصلي (إصلاح E0308).
- **أسماء ومقارنات**: تعمية أسماء Python المطابقة لكلمات Rust المفتاحية (`mod`, `move`, `fn`, ...) في كل الـcodegen (متغيرات، وسائط، سمات، دوال)؛ و`(cast as i64) < x` بقى بين قوسين مع `... as i64`؛ ومتغيرات `for` اللي بتُعاد كتابتها بقت `mut` (و`_` تفضل بدون `mut`).
- **verify**: سكربت بيقرأ `input()` بيفشل بوضوح مع `"input_required":true`، والتشغيل اللي مفيش فيه أي ناتج من Python ولا من Rust بقى `"empty_output":true` و`ok:false` بدل ما يتحسب match فاضي.
- **اختبارات**: `tests/v042.rs` (بناء كرَيت مشروع فيه كلاسات متخطّاة + مقارنة QVal + تحديث قائمة/قاموس + أسماء مفتاحية + shift، وverify للـinput والفاضي).

## v0.41.0 — إغلاق أسباب الـstubs في HTTPie + تحقق بالموجات (2026-12-30)

- **HTTPie**: المشروع بقى **132/132 ملف Python متحوّل بدون stubs** (كان 105 متحوّل و27 stub في v0.40.0) — التقارير النهائية من CI في نهاية الإصدار.
- **frontend/Python**: دعم `~` و`...` و`%=` والأرقام العشرية `.5`؛ رأس `class` بقيم مفتاحية (`metaclass=`) وبقواعد مُفهرسة (`Generic[T]`)؛ `for/while ... else`؛ comprehensions بأكثر من `for` (list/set/dict)؛ إسناد متسلسل على السمات/الفهارس؛ أهداف `[...]` في الإسناد و`with ... as (a, b)`؛ walrus `:=` في التعبيرات مع إعادة تقييمه داخل `while`؛ تعليقات نوع المعلمات (`list[int]`, `dict[str, Any]`, `tuple[...]` ...) واستعمالها في الاستدلال.
- **codegen/IR/types**: دعم `__lt__/__le__/__gt__/__ge__/__ne__` و`__post_init__` واستدعاؤها، و`__del__/__getattr__/__or__`، و`return None`/`return` في الـgenerator (مع قبول `return value` في lenient)، و`list()`/`dict()` فارغة `[]`، وrollback صحيح للمخرجات عند فشل جملة (يمنع أقواس Rust غير متوازنة مثل RC4)؛ نقل الدوال المحلية مع التقاط المتغيرات الخارجية (closures بمعاملات إضافية).
- **robustness/verify**: `qantara verify` يفشل بوضوح لو فشل `python3` (`python_failed`/`python_error`) أو لو فيه دالة stub (`stub`/`stubs`)؛ `multierror` لا يفصل `@dataclass` عن صنفه ولا `try` عن `except/finally`.
- **project mode**: ربط الثوابت بالاستيراد (قيم حرفية) وربط الكلاسات عبر `use crate::py::<mod>::<Class>` مع جعل الكلاسات ودوالها `pub`، وتحسين تصنيف الاستيرادات الخارجية.
- **traces**: `tests/traces.rs` مع 5 ملفات في `tests/traces/` ومخرجات ذهبية `.out` تقارن Python وRust، وتحقق من فشل verify وحالات ربط المشروع و`try` داخل `elif` وreturn في generator.
- **fixture**: `fixtures/96_v041_syntax.py` + سطر golden في `tests/golden/INDEX.md`.

## v0.40.0 — اختيار entry، `sys.exit`، التعيين القاطع، و`yield from` (2026-12-30)

- **تحديد entry**: `src/project_mode.rs` بقى يعتبر الملف entry فقط لو فيه `if __name__ == "__main__"` أو اسمه `main.py`/`__main__.py`/`app.py`/`cli.py`، ويستبعد `extras/` و`packaging/` و`tools/` و`benchmarks/` و`build/` و`vendor/` و`setup.py` و`conftest.py` و`docs/` و`tests/`؛ الستابس لا تُنفّذ من `main.rs`، وتحذير واحد يسردها، و`report.json` يضيف `entry`/`entry_reason`.
- **`sys.exit`/`raise SystemExit`**: يدعم `sys.exit(n)` عبر `std::process::exit`، و`sys.exit()`، و`sys.exit("msg")` يطبع على stderr ويخرج 1، و`raise SystemExit`؛ ويقبل أي نوع للوسيط.
- **definite assignment**: إزالة أخطاء "possibly uninitialized variable" للتعيين في `if/else` و`try/except` و`with` واللوبات و`x = None` ثم قيمة، مع hoisting للـlocals وتعيين default للأنواع البدائية.
- **lenient وnested imports**: الاستيراد داخل البلوكات يُتخطى في lenient، والدوال غير المترجمة تصبح stubs بلا panic عند بدء التشغيل، و`qantara verify` يجرب strict وبعدين lenient.
- **parser/lowering**: `yield from` (عبر `__qantara_yield_from` مع IR lowering)، f-string debug `=`، subscript tuple (`a[1, 2]`)، `nonlocal` في lenient، و`__iter__`/`__next__`/`__bool__`.
- **اختبارات**: `tests/v040.rs` (sys.exit، entry selection مع extras/packaging، definite assignment، parser/IR fixes) وتحديث `tests/project.rs` و`tests/project_links.rs`.
- **HTTPie**: `qantara build --lenient` → total 192، converted 105، skipped 60، error/stubs 27، third_party 201؛ `cargo build` للكود المولّد ينجح؛ `--help` يخرج 0؛ و`qantara verify httpie/__main__.py` يخرج 0 (مع stub معلن لـmain__py).

## v0.39.0 — المكتبات الخارجية: requests وrich وpygments وclick + `qantara verify` (2026-12-30)

- **شيمات مكتبات خارجية في الـruntime المولّد** (`src/codegen/runtime3.rs`، تُختار حيًّا حسب الاستخدام):
  - `requests`: `get/post/put/delete/request(url, headers=, params=, json=, data=, timeout=)` و`Session` (headers ثابتة بـ`headers.update(...)` و`headers[k]=v`) و`Response`: `status_code`، `text`، `content`، `headers`، `ok`، `json()`، `raise_for_status()`. HTTP/HTTPS عبر `ureq`.
  - `rich`: `from rich import print`، `Console.print/rule`، `Table.add_column/add_row` برسم جدول نصي، `progress.track` (passthrough)، `Panel`، وإزالة وسوم markup بسيطة.
  - `pygments`: `highlight(code, lexer, formatter)` بيرجع الكود زي ما هو، و`lexers`/`formatters` أنواع no-op.
  - `click`: `@click.command/@click.option/@click.argument` (default/type=int|float|str|bool/`click.Choice`/is_flag/required) بتتحول لمحلل وسائط بـ`sys.argv`، و`click.echo` → `print`؛ غير المدعوم رفض واضح.
  - `typing`/`typing_extensions`: `import typing` و`from typing import ...` والأنواع في التعليقات النوعية متجاهلة، و`typing.cast` و`TYPE_CHECKING` مدعومان.
- **HTTPS والاعتماديات**: `Cargo.toml` المولّد (وضع المشروع و`--emit-dir`) يضيف سطر واحد `ureq = { version = "2", default-features = false, features = ["tls"] }` مع ملاحظة لما يُستخدم `requests`؛ قنطرة نفسها تبقى std-only بدون تبعيات.
- **وضع lenient**: الاستيرادات الخارجية غير المعروفة بتتسجل في `report.json` تحت `"third_party"` بسبب `"third-party library not supported"` مع تحذير، وملخص على stderr بعدد الملفات اللي بقت stubs والتنبيه إن التشغيل هيفشل لو الكود ده اتنفذ.
- **وضع المشروع**: مجلدات `docs/` و`examples/` و`scripts/` مستبعدة من الـentry، والـstubs مش بتتنادى في `src/main.rs`؛ `report.json` فيه `"dependencies"` و`"stubs"`.
- **CLI**: أمر `qantara verify <file> [--expected <text>]` ظاهر في `--help` يشغّل التحقق (rustc + تشغيل + مقارنة python3/node/go) ويطبع ملخص JSON.
- **اختبارات**: `tests/v039.rs` (8 اختبارات: typing، requests تحويل + Cargo.toml لـhttps + جولة HTTP محلية بسيرفر TcpListener، rich، pygments، click، lenient/project، verify).

## v0.38.0 — بايثون: تقريب الاختبار الحقيقي ehsan-social من 100% (2026-12-30)

- **`__init__` المركّب**: `class` بقى يقبل جسم `__init__` كامل (شروط، نداءات، تحقق، حسابات) ويتحوّل لميثود `__q_init` مع إعادة السمات كما هي؛ `super().__init__()` بدون أب متجاهل في المدى المدعوم.
- **`*`/`**` في كل الـliterals**: `[*xs, 3]`، `{*xs, 9}`، `(*xs, 5)`، `{**a, "b": 2}` في التحليل والأنواع والتوليد، مع `__qantara_args_splat`/`__qantara_dict_splat` كعلامات و`Vec::extend`/`insert`.
- **أوامر جديدة**: `del d[k]`/`del xs[i]`، `raise <expr>`، `x >>=`/`x <<=`، إسناد الشرائح `xs[i:j] = list`، الإسناد المعلَّق على السمات والفهارس (`self.x: int = v`).
- **أنواع**: `**kwargs` بأنواع مختلطة بقت `HashMap<String, QVal>`، `@dataclass` بقى يقبل القيم الافتراضية للحقول، خصائص الكلاس المعلَّقة تُعامل كـconsts، دِندرات `__enter__`/`__exit__`/`__getitem__`/`__setitem__`/`__len__`/`__contains__`/`__hash__` مسموحة.
- **lexer/parser/codegen**: أرقام hex الأكبر من i64 بتلتف modulo 2^64 مع `warning[E010]`، walrus `:=` في `if`/`while`، `return` العريان جوه الـgenerator، `sig_rust` يستخدم `QVal` للأنواع المتخطّاة فالـcrate المولّد يبني، `def` جوه التحكم يُحذف بتحذير في الوضع lenient.
- **الاختبار الحقيقي**: ehsan-social lenient بقى **366/437** (كل Python) مقابل 317/437 قبل كده، وتصفير 51 سبب خطأ لخطأين JS فقط؛ `cargo build` للكود المولّد ناجح.
- **اختبارات**: `tests/v038.rs` (2 اختبارات) + `fixtures/95_v038_syntax.py` + تحديث `tests/fixtures.rs` و`tests/golden/INDEX.md` — الإجمالي 162 اختبار.

## v0.37.0 — نداءات بين اللغات في وضع المشروع (2026-12-30)

- ربط JS/TS بدوال Python: `import { f } from './a.py'` مع adapter يحوّل `JsVal` ↔ البدائيات ويعمل panic باسم الدالة عند نوع غلط أو `null`/`undefined`.
- ربط Python بدوال JS/TS: `from mod import f` يدوّر على `mod.py` ثم `mod.js`/`mod.ts`، والحالة المزدوجة تبقى stub بسبب `ambiguous cross-language import`.
- ربط Go بدوال Python عبر `// qantara:python "./a.py"`.
- `report.json` أضاف `from_lang` و`to_lang` لكل رابط، والتوقيعات غير البدائية أو الدوال غير المدعومة تتسجل stub بسبب `cross-language non-primitive signature` من غير أخطاء ترجمة.
- 5 اختبارات تكامل جديدة في `tests/project_cross.rs` (الإجمالي 161 اختبار) — كلها خضراء.

## v0.36.0 (2026-12-30) — ربط الموديولات في وضع المشروع

- **ربط بايثون في `qantara build`**: `from .a import f` و`import a` بقوا نداء حقيقي على `crate::py::a::f(...)` والدوال في الموديول الهدف بقت `pub fn`؛ جدول رموز على مستوى المشروع (`src/project_links.rs`) بيحل الاستيرادات النسبية والحِزم، والدوال اللي فيها defaults/*args/**kwargs أو أنواع رجوع مركّبة أو مترجمة كـstub بتتسجل `stub` بسبب واضح. كلاسات وثوابت بايثون المستوردة بين الملفات لسه `stub` معلنة. ترتيب `__qantara_entry` للبايثون بقى بترتيب الاعتماد (المستورَد قبل المستورِد) مع رجوع لترتيب المسار عند الحلقات.
- **ربط Go**: ملفات نفس الـpackage في نفس المجلد بتستدعي دوال بعض (`crate::go::a::add(...)`) للأنواع int/float64/string/bool (وبدون رجوع)؛ باقي الأنواع (slices، multiple returns، structs) بتتسجل `stub`.
- **ربط JS/TS**: `export` بيتشال تلقائيًا، و`import { f } من './a.js'` بتربط بـ`__f_N` في الموديول الهدف عبر runtime مشترك `src/js/rt.rs`/`src/ts/rt.rs` مع hook للـdispatch؛ `require`/namespace وdefault export لسه `stub` معلنة، والدوال اللي بتقرأ متغيرات عليا مش بتتربط.
- **`report.json`**: قسم `"links": [{from_file, to_file, symbol, status: "linked"|"stub", reason}]` وتحذيرات واضحة على stderr للمستوردات غير المحلولة.
- **اختبارات**: `tests/project_links.rs` (5 اختبارات: بايثون from/import، stub للثوابت والكلاسات، Go نفس الـpackage، JS import، وبناء+تشغيل كل مشروع) + تحديث `tests/project.rs`.
- **توثيق**: README قسم «ربط الموديولات في وضع المشروع (v0.36.0)» و«ما الجديد في v0.36.0»، Cargo.toml/Cargo.lock 0.36.0.

## v0.35.0 (2026-12-30) — معاملات وتركيب: ثيم وواجهة ويب

- **معاملات المخطّط**: `qantara new "<goal>" --set key=value` (يتكرر) و`--set=key=value`، وأيضًا مواصفات مكتوبة جوه الهدف نفسه مثل `qantara new "web ui dashboard primary=#FF6347 accent=#1E90FF theme=dark sidebar=true sidebar_items=home,tasks,settings font_size=14 app_name=shop currency=EGP"`. المفاتيح الصالحة: `primary`, `accent`, `background`, `surface`, `text`, `theme` (`dark|light`), `sidebar` (`true|false`), `sidebar_items`, `font_size` (8..48), `app_name`, `currency`. مفتاح مجهول → رفض واضح فيه قائمة المفاتيح الصالحة. القيم الافتراضية: `primary=#2563EB`, `accent=#F59E0B`, `theme=light`، ولوحة `dark` (#12141A/#1B2028/#E8EAED) أو `light` (#FFFFFF/#F4F6F8/#1F2328)، `font_size=16`، `sidebar=false`، `currency=USD`.
- **وحدة `theme` جديدة** (`src/theme.rs`): `ThemeTokens` + ثوابت من المعاملات، `ansi_fg`/`ansi_bg`/`paint`/`banner` (ألوان ANSI 24-bit للتطبيقات الطرفية)، و`css_variables()` لمتغيرات CSS؛ التطبيقات الطرفية المولّدة بتطبع بانر ملوّن بالثيم.
- **وحدة `web_ui` جديدة** (`src/web.rs`، تحتاج `http_server` و`theme`): صفحات HTML/CSS مدمجة (بدون أصول خارجية) — لِيّاوت فيه هيدر وسايدبار اختياري فيه عناصر → صفحات، مسارات `/` و`/page/<name>` و`/static/app.css` بمتغيرات CSS من الثيم.
- **قواعد تركيب**: السايدبار (`sidebar=true` أو `sidebar_items`) بيضيف/يحتاج `web_ui` تلقائيًا (وليّس مع `todo_cli`/`calculator` لتعارض `http_server` → رفض واضح)، والثيم بيتطبق على `cli_app` (ANSI) و`web_ui` (CSS vars)، و`dark/light` بيغيّر لوحة الألوان الافتراضية.
- **`plan.json`**: قسم `"params"` (كل قيمة + `default: true/false`) وقسم `"composition"` (حافة `component` → `attaches_to` + القاعدة).
- **اختبارات**: `tests/plan_v35.rs` (تحليل `--set`، رفض المفتاح المجهول، المواصفات داخل الهدف، فرق `theme.rs` بين dark/light، عناصر السايدبار والصفحات والمسارات، الحتمية، `plan.json`، قواعد التركيب، وبناء+اختبار 3 مشاريع مولّدة بـcargo تشمل web_ui/theme).
- **توثيق**: README قسم «العقل المنطقي» اتوسّع بجدول المعاملات ومثالين (إنجليزي وعربي) وقواعد التركيب والحدود، وCargo.toml/Cargo.lock إلى 0.35.0.

## v0.34.0 (2026-12-30) — العقل المنطقي: qantara new

- **مخطط حتمي جديد في `src/plan/`**: `knowledge.rs` (كتالوج 10 وحدات بكلمات إنجليزي/عربي، اعتماديات، تعارضات، ملفات)، `planner.rs` (اختيار + إغلاق الاعتماديات + حل التعارضات + ترتيب طوبولوجي + `plan.json` + توليد الملفات + التحقق بـcargo)، `templates.rs` + `sources.rs`/`sources2.rs` (قوالب كود std-only)، و`cli.rs` (`qantara new` و`qantara plan`).
- **الوحدات**: `cli_app`, `file_store`, `http_server`, `auth`, `rest_api`, `crud`, `todo_cli`, `calculator`, `unit_tests`, `readme` — كلها std-only وبتبني وتشتغل، مع `plan.json` فيه سبب كل وحدة والكلمات المطابقة والمستبعدة.
- **CLI**: `qantara new "<goal>" [--out dir] [--json] [--verify|--no-verify] [--name crate]` و`qantara plan "<goal>" [--json]`؛ ملخص القرارات على stderr، الخطة JSON على stdout مع `--json`، تحقق ذاتي افتراضي بـ`cargo build` (+`cargo test` لو `unit_tests`) لما cargo متاح، ورفض واضح بهدف فاضي/غير معروف مع قائمة الوحدات المدعومة.
- **أمثلة**: "todo cli app" → `cli_app`+`file_store`+`todo_cli`+`readme`؛ "rest api with auth and sqlite-ish storage" → `file_store`+`http_server`+`auth`+`rest_api`؛ "calculator" → `calculator`؛ «تطبيق قائمة مهام بسيط» → `todo_cli`+`file_store`+`readme`.
- **اختبارات**: `tests/plan.rs` (9 اختبارات: اختيار الوحدات للحالات الأربعة، رفض الفراغ/المجهول، حل التعارض، الحتمية بالبايت، تطابق `plan.json` مع القرارات، وبناء+اختبار 5 مشاريع مولّدة بـcargo).
- **توثيق**: قسم README «العقل المنطقي: qantara new» (أمثلة + جدول الوحدات + الحدود) وCargo.toml/Cargo.lock إلى 0.34.0.

## v0.33.0 (2026-12-30) — Python: إصلاحات من الاختبار الحقيقي على ehsan-social

- **نتيجة الاختبار الحقيقي**: 317/437 ملف اتحوّلوا في الوضع المتسامح (كان 2/366 في v0.32.0 و160 بعد أول دفعة إصلاحات) — 69 متخطى و51 خطأ متبقي؛ الأسباب الأولى: `**kwargs`/`*args` في الاستدعاءات، `__enter__`/`__exit__`، `__init__` معقّد، وافتراضيات حقول dataclass.
- **إصلاحات Python**:
  - إسناد tuple/chained وتفكيكه، ومتعدد الاستيراد، والاستيراد النسبي (`from .x import y`، `from ..pkg.mod import z`)، و`from __future__` (تجاهل)، و`from mod import *`.
  - f-strings بنصوص 3.12 (`f"{d["k"]}"`)، `!r/!s/!a`، مواصفات التنسيق، وتجاور النصوص.
  - ternary، comprehensions (list/dict/set/genexp مع tuple vars)، `@classmethod`، ديكوريتورز غير معروفة كـno-op في lenient، `with` عام كـassignment مع تحذير.
  - `raise ... from ...`، `yield` عارية، `lambda` بافتراضيات/`*`/`**`، `*args`/`**kwargs` splats، `<<`/`>>`، مقارنات متسلسلة، أرقام `_`/hex/oct/bin/أس، `;` و`global` (lenient).
  - lenient: تنظيف الافتراضيات غير البسيطة، تخطي الدوال المكررة والـclasses الفاشلة، `math.inf`/`math.nan`، وأسماء Rust المحجوزة آمنة في المخرجات (`loop` → `r#loop`، المعاملات المفتاحية → `_q`)، وclone عناصر الـtuple من نوع `String`.
- **v0.32.1 مضمّن**: هروب `{}` في رسائل stubs للـlenient عشان `cargo build` ينجح.
- **اختبارات**: `fixtures/94_v033_syntax.py` مع golden، و`tests/v033.rs` (يشمل مشروع نسبي في `tests/v033_pkg/`)، وتحديث README وCargo.toml/Cargo.lock إلى 0.33.0.

## v0.32.1 (2026-12-30) — إصلاح بناء crate في الوضع المتسامح مع رسائل فيها أقواس

- **إصلاح stub الـlenient**: رسالة الـpanic كانت بتتكتب حرفيًا جوه `panic!("...")`، وأي `{` أو `}` في سبب الفشل (زي `f-string: missing '}'`) كانت تكسر `cargo build` للـcrate كله. دلوقتي الـstub بيستخدم `panic!("{}", "...")` — للدالة/الميثود (`src/codegen/func.rs`) وللملف في وضع المشروع (`src/project_mode.rs`).
- **اختبار**: `tests/project.rs` فيه ملف فاشل رسالته فيها `}` ويتأكد إن lenient crate يتبني.
- Cargo.toml/Cargo.lock 0.32.1.

## v0.32.0 (2026-12-30) — الإصلاح بالـAI (repair hook) عبر MCP

- **`--repair-cmd <command>`** (أو `QANTARA_REPAIR_CMD`): لما التحويل يفشل، قنطرة بتبني JSON فيه `{file, language, source, errors:[{code, line, column, message, help}], supported}` وتبعته للـcommand على stdin، تشغّله بـ`sh -c` (أو تنفيذ مباشر لو مفيش مسافات)، تقرا من stdout إما `{"source": "..."}` أو كود خام، وتحاول التحويل تاني — لحد `--repair-rounds N` (افتراضي 2). تشخيصات كل جولة بتتطبع على stderr، ولو نجح الإصلاح بتطبع ملاحظة على stderr والـRust العادي على stdout؛ ولو الأمر فشل أو خرجه غلط بتوقف وتطبع أخطاء التحويل الأصلية.
- **أدوات MCP**: `repair_request` (نفس الـJSON payload لموديل AI) و`try_fix` (يحوّل الكود المعدّل ويرجّع `{ok:true, rust}` أو `{ok:false, errors}`) — متاحين على stdio والـHTTP.
- قنطرة نفسها لسه بدون أي عميل AI أو TLS جوه الـbinary (std فقط) — الربط الخارجي اختياري.
- **اختبارات**: `tests/repair.rs` (سكربت إصلاح وهمي في temp dir بينده python3، نجاح بعد الإصلاح، حد الجولات، فشل الأمر، خرج JSON غلط، واختبارات أعلام CLI) + اختبار MCP جديد في `tests/mcp.rs`.
- **توثيق**: README قسم «الإصلاح بالـAI (repair hook)» + `docs/MCP.md` + Cargo.toml/Cargo.lock 0.32.0.

## v0.31.0 (2026-12-30) — وضع المشروع: لغات مختلطة في crate واحد

- **`qantara build <dir> -o <outdir>`** (و`qantara project <dir>`): يمشي على مجلد مشروع ويصنّف الملفات بالامتداد — `.py`، `.js`/`.mjs`، `.ts`/`.mts`، `.go` تتحوّل لوحدات Rust مستقلة تحت `src/<lang>/<module>.rs` بالواجهات الحالية، وأي حاجة تانية (`.dart`، `.html`، `.css`، `.java`، `.rb`، `.rs`، `.json`/`.yaml`/`.md`...) تتسجّل `skipped` بسبب واضح مش خطأ.
- **الشجرة الناتجة**: `Cargo.toml` (edition 2021، بدون تبعيات) + `src/main.rs` (تعريفات `mod` ونداء `__qantara_entry()` لكل module عنده نقطة دخول: Python `if __name__ == "__main__"`/`main()`، Go `func main`، JS/TS دائمًا) + `src/<lang>/mod.rs` + `src/<lang>/<module>.rs`.
- **أسماء آمنة ومتفرّدة**: حروف صغيرة، غير الـalnum → `_`، البداية برقم → `m_`، كلمة Rust محجوزة → `_m`، والتكرار → `_2`/`_3`.
- **`report.json`**: لكل ملف `{path, lang, status, rust_module, reason}` + `summary` (`total`/`converted`/`skipped`/`error`/`by_lang`)، والأمر بيطبع ملخص بشري.
- **الأخطاء**: strict افتراضيًا (الملف `error`، الأمر يخرج 1، وباقي الـcrate يتكتب)؛ `--lenient` يكتب stub فيه `panic!` ويدخله في `main.rs`.
- **الحدود المعلنة**: مفيش نداءات بين اللغات في v0.31 (كل module مستقل)، والمجلدات المتجاهلة: `.git`/`node_modules`/`target`/`build`/`dist`/`__pycache__`/`.venv`/`venv`/`vendor`/`testdata`/`fixtures*`/أي مجلد يبدأ بنقطة/مجلد المخرجات لو جوه المشروع.
- **اختبارات**: `tests/project.rs` (مشروع مختلط Python+JS+Go مع ملفات skipped، فحص الشجرة و`report.json`، `cargo build` وتشغيل الـcrate والتأكد من ترتيب السطور، strict/lenient، تنقية وتفريد الأسماء) + README (قسم «وضع المشروع (لغات مختلطة)») + Cargo.toml/Cargo.lock إلى 0.31.0.

## v0.30.0 (2026-12-30) — Python: توسيع QVal + stdlib جزء 3

- **QVal breadth**: معاملات الدوال بتتحدد `QVal` لو call sites بتمرّر أكتر من نوع بدائي (`int/float/str/bool`)، والدوال بترجّع `QVal` لو الـreturn expressions مختلطة، والقوائم الحرفية المختلطة بقت `Vec<QVal>` مع `for` و`len()` والفهرسة و`append/remove/index/count/insert` و`in`، مع إبقاء أخطاء صريحة لاختلاط الأنواع غير البدائية. QVal بيشيل `Int/Float/Str/Bool` فقط.
- **stdlib جزء 3**: `re.match/fullmatch/search` مع `re.IGNORECASE`/`re.I` (مطابقة ASCII) و`re.escape`، `textwrap.dedent`، `datetime.now()`، `date.replace(year=, month=, day=)`، `collections.namedtuple` (حقول، فهرسة، `_asdict`)، `@lru_cache` بميمو حقيقي (`HashMap` لمعاملات int/str/bool)، `itertools.product(repeat=)` و`pairwise`، و`math.dist/radians/degrees` و`log(x, base)`.
- **اختبارات**: fixtures جديدة `88_qval_params`، `89_regex_flags`، `90_datetime3`، `91_lru_cache`، `92_itertools4`، `93_namedtuple` (الإجمالي 93 Python) مع بصمات `tests/golden/INDEX.md`، وREADME وCargo.toml/Cargo.lock إلى 0.30.0.

## v0.29.0 (2026-12-30) — Go: قيم رجوع متعددة وأخطاء وdefer ومكتبات موسّعة

- **قيم رجوع متعددة**: `func f() (int, int)` و`func g() (int, error)` — الدالة بتتحوّل لدالة Rust بترجّع tuple `(i64, i64)` أو `(i64, String)`، و`return a, b` / `return 0, nil` / `return 0, errors.New("msg")` كلها شغالة، و`a, b := f()` و`v, err := g()` و`_, err := g()` و`a, b = f()` بتفكّك الـtuple، و`return f()` بتمرّر كل النتائج.
- **`error` كنوع**: `error` بيتحوّل لـ`String` والفاضي معناه `nil`: `errors.New` و`fmt.Errorf` بيرجّعوا الرسالة، و`err == nil` / `err != nil` بيبقوا `err.is_empty()` / `!err.is_empty()`، و`err.Error()` بترجّع الرسالة نفسها، وطباعة الخطأ بـ`fmt.Println(err)` بتطبع الرسالة، و`var err error` قيمته الصفرية `nil` (`String::new()`). `strconv.Atoi/ParseInt/ParseFloat` بقت ترجّع `(قيمة, error)` زي Go (بدل bool)، ورسالة الخطأ بنفس صيغة Go (`strconv.Atoi: parsing "x": invalid syntax`).
- **`defer`**: `defer f(...)` (أو method call) بيتسجّل ويتنفّذ عند خروج الدالة بترتيب LIFO (مع كل `return` وفي آخر الجسم)، مع دعم أكتر من defer. ملاحظة معلنة: المعاملات بتتقيّم وقت الخروج مش وقت جملة `defer`.
- **مكتبات قياسية إضافية**: استيراد `sort` و`slices` و`os` و`errors` بقى مسموحًا؛ `sort.Ints`/`sort.Strings`/`slices.Sort` (ترتيب في المكان)، `slices.Contains`/`slices.Index`، `strings.LastIndex`/`TrimPrefix`/`TrimSuffix`/`ToTitle`، `strconv.FormatInt` (أساس 2/8/10/16) و`strconv.ParseInt(s, base, 64)` (أساس 0/2/8/10/16)، `math.Mod`/`math.Inf`، `copy(dst, src)` للشرائح، و`os.Args` (بـ`Vec<String>`) و`os.Exit(code)`. و`sort.Slice` مرفوض برسالة صريحة.
- **تحويلات الأنواع**: `float64(i)`/`int(f)`/`string(r)`/`rune(n)`، و`[]byte(s)` (نص → شريحة بايتات `Vec<i64>`) و`string(bytes)` (شريحة بايتات → نص بـ`from_utf8_lossy`)، مع `b[i] = v` على `[]byte` والمرور `for _, b := range []byte("abc")`.
- **ترتيب الخرائط الحتمي**: `for k, v := range m` في الـRust المولّد بيزور المفاتيح بترتيب مرتّب (المفاتيح بتتجمّع وتترّب قبل التكرار) عشان الناتج يبقى حتمي؛ Go عشوائي في الترتيب فالمقارنة مع `go run` بتحتاج ترتيب المفاتيح في كود Go نفسه (زي fixture 14).
- **مرفوض بوضوح لسه**: goroutines (`go`)، القنوات (`chan`)، `select`/`goto`/`fallthrough`، `interface`، الدوال المجهولة (`func(...)`)، `iota`.
- **اختبارات**: 5 fixtures جديدة في `fixtures_go/` — `12_multireturn_error`، `13_defer`، `14_sort_strings`، `15_conversions`، `16_os` (الإجمالي 16) كلها بتتقارن بالبايت مع `go run`، مع تحديث اختبارات الرفض وإضافة `go_v029_supports_features` في `tests/go.rs`، وتحديث README (قسم Go) وCargo.toml/Cargo.lock إلى 0.29.0.

## v0.28.0 (2026-12-30) — الواجهة الثالثة: Go (نطاق معلن) → Rust

- **واجهة Go أمامية جديدة بالكامل** في `src/go/` (std فقط، مكتوبة من الصفر): `ast.rs`، `lexer.rs` (بإدخال الفاصلة المنقوطة التلقائية)، `parser.rs`/`parser2.rs`، `codegen.rs`..`codegen4.rs` (توليد Rust بأنواع حقيقية)، `mod.rs`.
- **النطاق المدعوم**: `package main`، استيراد `fmt`/`strings`/`strconv`/`math` (غيره مرفوض برسالة)، `func` و`func main`، معاملات متعددة و`a, b int`، قيمة رجوع واحدة (تعدد القيم مرفوض بوضوح)، `var`/`:=`/`const` (بما فيها كتل `const (...)`)، أنواع `int/int64/float64/string/bool/rune`، نصوص عادية وخام backtick وحروف `'a'` وأرقام عشرية/hex/float، `if`/`else if`/`else` مع init، `for` بثلاثة أجزاء/شرط/لانهائي/`range` على الشرائح والمصفوفات والخرائط، `switch` بقيمة أو بدونها مع `case` متعدد و`default` وinit، `break`/`continue`، `return`.
- **الأنواع المولّدة**: `int -> i64`، `float64 -> f64`، `string -> String`، `bool -> bool`، `rune -> char`، `[]T -> Vec<T>`، `[N]T -> [T; N]`، `map[K]V -> HashMap<K,V>`، `struct` → struct مملوك، `*T` → `&mut T`.
- **الشرائح والخرائط**: literals، `append` (بما فيه `...`)، `len`، `make`، فهرسة وسلاسل `[a:b]`، `delete`، `m[k] = v` و`m[k] += v`، `v, ok := m[k]`.
- **النصوص**: `+`، `len`، الفهرسة (بايت)، slicing، و`strings.ToUpper/ToLower/Contains/HasPrefix/HasSuffix/Split/Join/TrimSpace/Index/ReplaceAll/Repeat/Count/Fields`.
- **strconv وmath**: `Itoa`، `Quote`، `FormatFloat` (صيغة 'f')، و`Atoi`/`ParseFloat` بصيغة قيمتين (`n, _ := ...`)، و`Sqrt/Abs/Floor/Ceil/Max/Min/Pow` و`math.Pi`/`E`.
- **الأصناف والطرق**: `type X struct { ... }`، دوال بـvalue أو pointer receiver (تتحوّل لـ`&mut self` مع ربط اسم الـreceiver بـ`self`)، تعديل الحقول عبر pointer receiver، ومؤشرات `&x`/`*p` بشكل مصغّر.
- **الطباعة**: `fmt.Println`/`Print`/`Printf`/`Sprintf` بمساعدات `GoStr` تطبع الشرائح `[1 2 3]` والمصفوفات، و`Printf` يدعم `%d %s %f %.2f %v %t %q %c %%` مع العرض (`%5d`, `%-5d`, `%05d`, `%10s`).
- **CLI**: اكتشاف `.go` تلقائيًا، `--lang go` (ومع stdin)، `--check`، تشخيصات `line:col` وJSON diagnostics.
- **MCP**: `convert`/`check`/`verify` تقبل `go` بالامتداد أو `lang`؛ و`verify` يقارن مع `go run` لو الـtoolchain متاح ويتخطى بملاحظة `go_compare` لو مش موجود.
- **اختبارات**: 11 fixtures في `fixtures_go/` تقارن stdout بالبايت مع `go run` (تتخطى برسالة لو `go` مش متاح)، و`tests/go.rs` (fixtures، CLI، JSON diagnostics، MCP)، وREADME (قسم «الواجهة الثالثة: Go») وCargo.toml/Cargo.lock إلى 0.28.0.

## v0.27.0 (2026-12-30) — إغلاق فجوات JavaScript/TypeScript

- **getters/setters**: في الأصناف (instance) وفي object literals — `get x() {}` و`set x(v) {}` مع تخزين منفصل للـgetter والـsetter على نفس الاسم، واستدعاء تلقائي عند القراءة/الإسناد (`obj.x`، `obj.x = v`).
- **عوامل وأوامر جديدة**: `instanceof` (مع سلسلة الوراثة للأصناف و`Array`)، `typeof`، `delete obj.k`/`delete arr[i]`، `for..in` على مفاتيح الكائنات، `do..while`، وbitwise `& | ^ ~ << >> >>>` بقواعد JS 32-bit (`ToInt32`، shift modulo 32، `>>>` منطقي).
- **function expressions**: `const f = function(a){...}` وقيم `function(...)` كمعاملات (`arr.map(function(x){...})`).
- **closures بالمرجع**: المتغيرات الحرة بتتخزن في `Rc<RefCell<JsVal>>` (`JsCell`) و`JsClosure.env` بقى `EnvEntry::{Val,Cell}`، فالإسناد لمتغير خارجي جوه closure بيظهر برّه والتعدادات المتعددة مستقلة.
- **معاملات**: تفكيك المعاملات `({a, b}) => ...` (وarray patterns) والافتراضية `(a = 1) => ...` للدوال والأسهم والـmethods عبر desugaring لفحص `undefined`، مع دعم الأنواع في TS.
- **مكتبات مساعدة**: `Object.keys/values/entries/assign`، `Array.from` (مع mapper اختياري وarray-like)، `arr.splice(start, deleteCount, ...items)`، `Number.isInteger`، و`toString(radix)` للأعداد الصحيحة (2..36)؛ و`Math.random` بترجع خطأ واضح (determinism).
- **اختبارات**: 6 fixtures جديدة في `fixtures_js/` — `17_getters_instanceof`، `18_forin_do_while`، `19_bitwise`، `20_closure_assign`، `21_object_methods`، `22_func_expr_params` (الإجمالي 22) — و2 في `fixtures_ts/` — `09_closures_params`، `10_classes_bitwise` (الإجمالي 10)، مع تحديث `tests/js.rs` و`tests/ts.rs`، وREADME وCargo.toml/Cargo.lock إلى 0.27.0.

## v0.26.0 (2026-12-30) — واجهة TypeScript فوق محرك JavaScript

- **دعم TypeScript (نطاق معلن)**: `src/js/` بقى يقبل `.ts`/`.mts` و`--lang ts` بنفس الـlexer/parser/codegen بتاع JavaScript — `let x: number = 1;`، أنواع معاملات الدوال والأسهم وقيمة الرجوع، معاملات اختيارية `a?: number`، باقي معاملات `...rest: T[]`، `interface`/`type` aliases بتتقرأ وتُتجاهل، `as` assertions و`!` غير الفارغة بتُتجاهل، generics في الأنواع (`function id<T>(x: T)`، `<T>(x: T) => x`، `Array<T>`) بتُتجاهل، `public/private/protected/readonly/override/abstract` و`implements` و`extends` بأنواع، `catch (e: unknown)`، و`for (let i: number = 0; ...)`.
- **`enum` بسيط**: enums النصوص والأرقام بتتحوّل لـ`const` object (`enum Color { Red = "R" }`، `enum Level { Low, Mid = 5, High }`)؛ القيم غير الحرفية بترجع خطأ واضح، و`namespace`/decorators/overloads/parameter properties خارج النطاق (الـmodifier بيتجاهل والمتغير يتسند صريح).
- **`js_emit.rs` و`strip_types`**: مُصدّر JavaScript من الـAST عشان `verify` واختبارات TS يقارنوا مع `node` على نسخة JavaScript نقي بعد مسح الأنواع، ولو `node` أو المسح مش متاح يتخطى بملاحظة `node_compare` واضحة.
- **CLI**: اكتشاف تلقائي من `.ts`/`.mts`، و`--lang ts` (ومع stdin)، وتشخيصات `line:col` وJSON diagnostics.
- **MCP**: `convert`/`check`/`verify` بيدعموا `ts` بالامتداد أو `lang`، و`verify` بيقارن مع `node` على الملف المؤقت بعد المسح.
- **اختبارات وتوثيق**: 8 fixtures في `fixtures_ts/` (متغيرات/دوال بأنواع، أسهم، interfaces/types، أصناف بـmodifiers، generics، معاملات اختيارية وenums، closures/templates، `as`/`!`) + `tests/ts.rs` (مقارنة مع `node`، CLI، JSON diagnostics، MCP) + قسم TypeScript في README + Cargo.toml/Cargo.lock إلى 0.26.0.

## v0.25.0 (2026-12-30) — واجهة JavaScript: closures وأصناف وتحكم موسّع وJSON

- **closures ودوال أعلى-رتبة**: دوال السهم بقت قيم `JsVal::Fn` (جدول دوال مولّد `__js_dispatch` + `JsClosure { id, env }` بالمتغيرات الحرة الملتقطة)، و`map/filter/reduce/forEach/find/findIndex/some/every/sort(compareFn)` بتاخد arrow أو دالة مسمّاة، و`const f = x => x + offset` و`makeAdder(7)(3)` شغالين.
- **الأصناف**: `class` مع `constructor` وmethods وحقول أصناف `field = expr` و`new` و`this` و`static`، و`extends` (وراثة بسيطة بدمج الحقول والطرق وتنفيذ جسم الأب قبل الابن في الـconstructor)؛ الكائنات بقت `Rc<RefCell<..>>` فـ`this.count += n` جوه method بيعمل على نفس الكائن.
- **تحكم موسّع**: `switch/case/default` مع fallthrough صح و`break` جواه، وternary `a ? b : c`، و`throw` للحروف و`throw new Error("...")`، و`try/catch/finally` بـunwinding وmarker payload — `return` جوه `try`/`catch` شغال و`finally` بتتنفّذ حتى مع `throw`.
- **تفكيك وspread**: `const [a, b] = arr` و`const { x, y: z } = obj` (تسهيل في الـparser)، وspread في المصفوفات والكائنات والاستدعاءات `[...arr, x]`، `{...obj, k: v}`، `f(...args)`، وباقي المعاملات `...rest` في الدوال والأسهم.
- **JSON**: `JSON.stringify` (كائنات/مصفوفات/نصوص/أرقام/bool/null، يتخطى `undefined` في الكائنات ويطلّع `null` في المصفوفات، تهريب نصي صح) و`JSON.parse` (recursive descent مع escapes وsurrogates وthrows `SyntaxError` على الرديء).
- **lexer/parser**: توكنات `...` و`?`، و`new/this/class/extends/switch/case/throw/try/catch/finally` بقت تدعم بدل ما ترفض؛ الدالة/الـmethod بالـ`get`/`set` لسه مرفوضة.
- **اختبارات**: 6 fixtures جديدة في `fixtures_js/` — `11_closures_map`، `12_class_this`، `13_switch_ternary`، `14_destructure_spread`، `15_try_catch`، `16_json` (الإجمالي 16) — كلها بتتقارن بـ`node` بالبايت، مع اختبار `js_v025_supports_new_features` وتحديث اختبار الرفض في `tests/js.rs`.
- **القيود المتبقية**: بدون getters/setters ولا `super`/`instanceof`/`typeof`/`delete`/`do`/`for..in`/bitwise، و`function` كتعبير لسه مرفوض، وclosures بتلتقط القيم بالنسخ (إسناد لمتغير خارجي جوه closure مش بيظهر برّه)، وبدون Date/RegExp/Math.random، وتفكيك المعاملات والوراثة المتعددة خارج النطاق.

## v0.24.0 (2026-12-30) — الواجهة الثانية: JavaScript (نطاق معلن) → Rust

- **واجهة أمامية جديدة بالكامل لـ JavaScript** في `src/js/` (بدون أي crates خارجية): `ast.rs`، `lexer.rs`، `parser.rs`، `codegen.rs` (توليد Rust مستقل).
- **runtime دينامي `JsVal`** مضمّن في الكود المولّد (`src/js/runtime.txt`): `Undef | Null | Bool | Num(f64) | Str | Arr | Obj` — الأرقام كلها f64 وتُطبع زي JavaScript و`console.log` بنفس شكل Node.
- **CLI**: اكتشاف تلقائي من الامتداد `.js`/`.mjs`، و`--lang js|py`، و`--check`، و`--json-diagnostics`.
- **MCP**: `convert` و`check` و`verify` بقت تقبل `.js`/`.mjs`.
- **اختبارات**: `tests/js.rs` مع 10 fixtures أولية و`Cargo.toml/Cargo.lock` إلى 0.24.0.

## v0.23.0 — 2026-12-30 — بدل الرفض: الوضع الدينامي (QVal)

- `Ty::QVal` + enum `QVal` في الـruntime المولّد (`Int | Float | Str | Bool`) مع مساعدات `qint/qfloat/qstr/qbool` والحساب بقواعد بايثون، وترقية تلقائية للمتغيرات المختلطة، وfixtures `86_qval_basic` و`87_qval_mix` و`tests/golden/INDEX.md` (87 fixture).

## v0.22.0 — 2026-12-30 — بدل الرفض: الوضع المتسامح وescape hatch

- `--lenient` (و`QANTARA_LENIENT=1`) مع تحذير `E010`، وبلوك Rust يدوي (`# qantara: raw-rust begin/end` و`rust-fn`) واختبارات.

## v0.21.0 — 2026-12-30
- الدوال المحلية على IR (`src/hoist.rs`) بدون closures، و`@wraps`، وstdlib جزء 2 (itertools/heapq/bisect/textwrap/pathlib/csv/StringIO/collections/statistics/operator) وfixture `82_local_functions`.

## v0.20.0 — 2026-12-30
- stdlib breadth (part 1): math وstrings وbuiltins وcontainers وos/sys وjson وdatetime وتنسيق f-string موسّع، مع 7 fixtures جديدة.

## v0.19.0 — 2026-12-30
- تشخيصات بمواضع كاملة (سطر:عمود)، جمع عدة أخطاء، `did you mean`، `--quiet/--max-errors/--color`، JSON diagnostics بـ`caret` و`notes`.

## v0.18.0 — 2026-12-29
- الشريحة الرابعة من IR: الأصناف والطرق والدوال العلوية والمولّدات وlambda كعقد IR مع مخرجات مطابقة بالبايت.

## v0.17.0 — 2026-12-29
- الشريحة الثالثة من IR: Try/With/Match/Raise/Assert مع نفس منطق المسار القديم.

## v0.16.0 — 2026-12-29
- أول محسّن IR (`src/ir/opt.rs`): طي الثوابت و`if`/`while` الحرفية والكود الميت، وعلم `--optimize`/`--no-optimize`.

## v0.15.0 — 2026-12-29
- الشريحة الثانية من IR: `Call`/`MethodCall`/`Attr`/`Index`/`Slice`/`Compare`/`BoolOp`/`FStr`/`ListComp` و`AugAssign`/`ForIn`.

## v0.14.0 — 2026-12-29
- جدول رموز موحّد (`src/symtab.rs`)، تحويل متوازٍ `--jobs N`، كاش بمفتاح المحتوى `--cache-dir`، جمع عدة أخطاء صياغة (`src/multierror.rs`).

## v0.13.0 — 2026-12-29
- اختيار الدوال المساعدة الحيّة (المولّد يضمّن المستخدم فقط)، قياس أداء في CI (`scripts/bench.sh`).

## v0.12.0 — 2026-12-29
- الخطوة الأولى في طبقة IR: `IrExpr`/`IrStmt` مع `Legacy` و`src/ir/lower.rs` و`src/codegen/ir_emit.rs`.

## v0.11.0 — 2026-12-29
- إعادة هيكلة بلا تغيير سلوك: تقسيم `codegen` و`types` إلى وحدات.

## v0.10.0 — 2026-12-29
- وسائط افتراضية و`*args`/`**kwargs`/keyword-only في كلاسات، وmatch/case بأنماط None/tuple/class، و`assert cond, msg` و`raise MyError`.

## v0.9.0 — 2026-12-29
- نصوص بثلاث علامات اقتباس واستمرار أسطر، وسائط افتراضية وبالاسم، match/case، try/else، وفصل رفض الـdecorators المخصصة.

## v0.8.0 — 2026-12-29
- تشخيصات منظمة (ملف/سطر/عمود/كود/اقتراح) و`--json-diagnostics`، ونقل Streamable HTTP في `qantara-mcp`، وبصمات ذهبية `tests/golden/INDEX.md`.

## v0.7.0 — 2026-12-29
- `and/or` ترجع قيم الأطراف، حساب صحيح checked يرفع `OverflowError`، وZeroDivisionError، ورفض الأعداد الأكبر من i64.

## v0.6.0 — 2026-12-29
- خادم MCP `qantara-mcp` عبر stdio JSON-RPC 2.0 بأدوات convert/check/verify/version و`docs/MCP.md`.

## v0.5.0 — 2026-12-29
- دوال مدمجة موسّعة، ونصوص وحاويات أكثر، واستثناءات مخصصة، csv/json/itertools/pathlib أوسع، و58 fixture.

## v0.4.0 — 2026-12-29
- حِزم محلية (`import pkg.mod`)، try/except/finally، super() و@property، yield إلى Vec، مكتبات re/json/hashlib/base64/dataclass/argparse، و`--emit-dir`.

## v0.3.0 — 2026-12-29
- مشاريع متعددة الملفات، وراثة أعمق، `__str__/__repr__`، ثوابت الصنف، @staticmethod، raise/except متعدد، ومكتبات pathlib/csv/functools/time/statistics/string/itertools/os.

## v0.2.0 — 2026-12-28
- أصناف مع `__init__` ووراثة، f-strings، tuples/sets/slicing/comprehensions/lambda، try/except، `with open`، مكتبات math/random/datetime/collections/json/re/sys/os.path/itertools و38 fixture.

## v0.1.0 — 2026-12-28
- الإصدار الأول: AST → Rust، and/or/not، in، //، **، range بخطوة، break/continue، نصوص وقوائم وقواميس أساسية، CLI و17 fixture.
