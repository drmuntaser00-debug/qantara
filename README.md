# قنطرة (Qantara)

## ما الجديد في v0.52.0

- **runtime مشترك لوضع المشروع (`src/__qrt.rs`)**: كل موديولات Python في `qantara build` بقت تستورد `use crate::__qrt::*;` بدل ما كل module ينسخ نسخته من `QVal`/`QFlask`/`QSqlConn`/`QFlaskConfig`/`QPath`... — الـruntime بيتولّد مرة واحدة (اتحاد الـhelpers اللي أي موديول محتاجها، وكل عناصره `pub`) فبقى للنوع هوية واحدة بين الموديولات وربط الدوال اللي تاخد أو ترجّع أنواع runtime بقى `linked` مش `stub`.
- **ربط أوسع في `project_links`**: `QVal` (يتحوّل لـ`Any`) و`QSqlCursor` و`QFile` و`QJson` و`QDate`/`QDateTime`/`QTimeDelta` و`QMatch` و`QUrlResp`/`QUrlParse` بقت أنواع قابلة للربط، والدوال اللي معاملاتها افتراضية بقيم حرفية (`py_lit_source`) بقت linkable مع نقل الافتراضي في التوقيع.
- **أرقام flask_notes (multi-module)**: قبل (v0.51.0) 1 linked (register_routes) و6 stubs (create_app، get_connection، init_tables، init_db...)؛ بعد (v0.52.0) **7 linked / 0 stub**، `stubs: 0`، 7 متحوّل/5 متخطّى/0 أخطاء/third_party 0، والـcrate المولّد `cargo check` نضيف، والتطبيق متعدّد الموديولات بيشتغل end-to-end (سيرفر + GET / + POST /notes + الفلاش والفاليديشن).
- **`scripts/runtime_scan.sh`**: إصلاح regex الـ`mod` عشان يشمل `mod __qrt;` (كان بيسقّط أي اسم موديول يبدأ بـ`_` فالسكانر يفشل على المشاريع المولّدة الجديدة).
- **اختبارات**: `tests/v052.rs` (3: بناء flask_notes بالـruntime المشترك والتحقق من 7 linked و0 stub و`src/__qrt.rs`؛ تشغيل multi-module end-to-end بـrusqlite وسيرفر وCRUD؛ ربط دالة `Any`/QVal بين موديولين وتشغيلها) و`tests/v051.rs` اتحدّث (توقّع get_connection linked بدل stub وstubs=0). `tests/v052.rs` ملف جديد.

## ما الجديد في v0.51.0

- **سدّ فجوات دورة Flask** — `tests/apps/flask_notes/` يشتغل end-to-end:
  - شيم `dotenv` (`load_dotenv()` و`dotenv_values()` بيقروا `.env`؛ dotenv بقت مدعومة مش third-party).
  - وسائط افتراضية `None` (`def create_app(config_override=None)`) وQVal بقت تشمل `Dict` و`None`.
  - `app.config` شبه dict (`config[...]`، `config.get(k, default)`، `config.update({...})`، و`from_object("mod.Class")` بيتحوّل لـ`update` بثوابت الكلاس)، و`current_app`.
  - `@app.route` على دوال متداخلة جوه `def register_routes(app)` بتتطلّع لمستوى الموديول وتتسجّل على نفس `app`.
  - `with app.app_context():` شغّالة مع الشيم، و`app.cli.add_command(fn)` مش بتفشل.
  - Jinja مصغّر في `render_template`: `{% extends %}`/`{% block %}`/`{% include %}`/`{% for %}`/`{% if %}`/`{% else %}`/`{% with %}`، `{{ var.attr }}` و`{{ x[0] }}`، و`get_flashed_messages()` مع `flash` بيخزّن الرسائل فعلًا.
  - إصلاح `sqlite3` cursor: `cur.execute(...)` بقت تحدّث نفس الـcursor.
  - `qantara build`: ربط متعدد الجولات بين ملفات Python + ربط الدوال اللي ترجّع شيمات عبر `__qantara_shim`.
- **أرقام `flask_notes` (قبل → بعد)**: project build: 7 متحوّل/5 متخطّى/0 أخطاء (زي ما هي)، third_party 1 (`dotenv`) → 0، وروابط الـshim بين الموديولات لسه stubs لأن كل موديول بيعرّف نسخته من QVal/QFlask/QSqlConn؛ أما تحويل الملف الواحد المدمج (`qantara main.py --lenient`) فبقى 0 ستابس وبيشتغل سيرفر فعلًا (GET / 200، POST /notes 302، الصف والفلاش في /، والفاليديشن شغّال).
- **اختبارات `tests/v051.rs` (4)**: dotenv+default None؛ config/current_app/routes متداخلة/app_context/cli/Jinja؛ flask_notes end-to-end (cargo + سيرفر + CRUD)؛ project build يتحقق من الروابط وانعدام الستابس.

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

## ما الجديد في v0.48.0

- **إصلاح جذري للـpanic**: الـannotations الكاملة للحاويات (list[list[int]]، dict[str, int]، set[str]) بتتحفظ بدل ما تتمسح في الـparser، فـ generate_all_combinations وأشباهها بتتحول كود حقيقي بدل stub؛ و list/dict/set بتتمرر &mut للدوال اللي بتعدل فيها فالتعديل يبان للمستدعي زي بايثون.
- itertools.combinations(..., r) يقبل r متغير، و for على tuple متجانس.
- **report.json**: عناصر third_party فيها category (third-party / test-only)، و __future__ متجاهل تمامًا، و summary فيه third_party و third_party_test_only؛ أرقام TheAlgorithms: 483 third-party و 847 test-only بدل 1,622.
- اختبارات: tests/v048.rs و fixtures/99_v048_annotations.py.

## ما الجديد في v0.47.0

- **backend مباشر: ARM64 (AArch64) asm** — `qantara emit-asm file.py -o out.s --arch arm64` و`qantara file.py --target asm --arch arm64 -o out.s`: مولّد تعليمات AArch64 (GNU as) لينكس مباشرة من شجرة Python المحلّلة، مكمّل لـbackend الـx86-64 ومن غير Rust ولا rustc ولا libc؛ الملف الناتج يتجمّع بـ`aarch64-linux-gnu-gcc -nostdlib -static` ويتشغّل على ARM64 (أو بـ`qemu-aarch64`).
- **نفس التمثيل والـruntime**: نفس تمثيل القيم الموسوم (i64: int بعمق 61 بت، bool، None، float كمؤشر f64، str [طول+بايتات]، list [طول/سعة/بيانات]) ونفس مصدر الـruntime (`src/wasm/runtime.rs` + `SHIFT_RT`)؛ `src/asm/arm64.rs` بيولّد تعليمات AArch64 للـintrinsics (تحميل/تخزين 8/32/64، `mmap` بنداء `svc #0` رقم 222، `write` 64، `exit_group` 94، وعمليات الـfloat بـ`fadd/fsub/fmul/fdiv/fcmp/fcvt/frint`)، مع نفس طباعة الأعداد العشرية والعائمة المطابقة لـ`repr` في بايثون ونفس trap القسمة على صفر (خروج بكود 1).
- **الاختبارات**: `tests/asm_arm64.rs` (9 اختبارات) يتجمّع بـ`aarch64-linux-gnu-gcc -nostdlib -static` ويتشغّل تحت `qemu-aarch64` ويقارن stdout بالبايت مع `python3` لنفس الـ9 fixtures في `fixtures_wasm/` + trap القسمة على صفر + رفض الميزات غير المدعومة + CLI (`emit-asm --arch arm64`، `--target asm --arch arm64`، `--arch aarch64`، رفض arch غير مدعوم)؛ CI بينزّل `gcc-aarch64-linux-gnu` و`qemu-user` في خطوة الاختبار، والاختبارات تتخطّى بلطف لو الأدوات مش موجودة.
- **الحدود**: نفس نطاق x86-64/WASM بالظبط (Python فقط، نفس المرفوض: import/classes/try/with/match/comprehensions/dicts/tuples/sets/slices/f-string specs/…، أعداد خارج ±2^60)؛ المخرج لينكس ARM64 (AArch64) فقط.

## ما الجديد في v0.46.0

- **backend مباشر: x86-64 asm** — `qantara emit-asm file.py -o out.s` و`qantara file.py --target asm -o out.s`: مولّد تعليمات x86-64 (GNU as، صيغة AT&T) مباشرة من شجرة Python المحلّلة، من غير Rust ولا rustc؛ الملف الناتج يتجمّع ويتوصّل بـ`cc -nostdlib -static` (من غير libc) ويتشغّل على لينكس x86-64.
- نفس تمثيل القيم الموسوم (i64: int بعمق 61 بت، bool، None، float كمؤشر f64، str [طول+بايتات]، list [طول/سعة/بيانات]) ونفس الـruntime المكتوب بلغة Python الفرعية الدنيا المستخدم في WASM (`src/asm/x64.rs` يولّد تعليمات الذاكرة/الـfloat لكل intrinsic)، وطباعة الأعداد العشرية والعائمة بنفس دقة `repr` في بايثون، والطباعة عبر syscall `write` والخروج عبر `exit_group`، ومنطقة ذاكرة 256 ميجا بـ`mmap`.
- **المدعوم**: نفس نطاق WASM (حساب بدلالات بايثون بما فيها `//` و`%` على الأرضية، مقارنات، and/or/not، if/while/for-range/for-list، break/continue، دوال واستدعاء ذاتي، print/str/int/float/len/abs/bool، f-strings بدون spec، قوائم append/فهرسة/إسناد/len/تكرار).
- **الرفض الواضح**: JS/TS/Go (Python فقط حاليًا)، import، classes، try، with، match، generators/lambda/comprehensions/dicts/tuples/sets، slices، f-string spec، غير list.append، defaults/*args/**kwargs، nested defs، وأعداد خارج ±2^60.
- **اختبارات**: `tests/asm.rs` يتجمّع ويشغّل native على ubuntu runner ويقارن stdout مع `python3` لنفس 9 fixtures في `fixtures_wasm/` + القسمة على صفر (خروج غير صفري) + رفض الميزات غير المدعومة + CLI (`emit-asm`، `--target asm`، `--arch x86_64`).

## ما الجديد في v0.43.0

- **ربط الموديولات**: استيراد نسبي/مطلق عبر المجلدات ومجلدات namespace بدون __init__.py، وfrom pkg import submodule، وfallback للـstem الفريد؛ 76 linked / 55 stub من 131 لينك في TheAlgorithms.
- **شيمات stdlib**: sqlite3 (rusqlite)، urllib.request (ureq)، urllib.parse، threading التتابعي بتحذير، ورفض واضح لـhttp.server.
- **qantara verify --call**: يقارن نتيجة الدالة في Python وRust (stdout + return)، ويفشل لو المخرج فاضي أو الدالة مش موجودة أو عدد الوسائط غلط.

## ما الجديد في v0.42.1

- **QStderr**: `sys.stderr` بقى قيمة من نوع حقيقي في الكود المولّد، فبارامترات زي `print_usage(self, file)` بقت تصرّف — وHTTPie بقى يبني.
- **أسماء الكلمات المفتاحية**: أسماء الكلاسات والحقول والميثودات المطابقة لكلمات Rust المفتاحية بتتحوّل لـ`r#fn`/`r#match` (أو `_q`) في التعريف والاستخدام — حقل `pub fn` اللي كان بيفشل `cargo check` على TheAlgorithms اتصحّح.
- **الدوال الذاتية**: استدلال نوع الرجوع بيجرّب الأنواع البدائية على الاستدعاء الذاتي، فـ`factorial_recursive` بقت كود حقيقي مش stub.

## ما الجديد في v0.42.0

- **TheAlgorithms/Python**: من 140 خطأ Rust إلى **0** في `cargo check` للناتج المولّد (1434 متحوّل، 174 stub).
- **كلاسات متخطّاة**: بتولّد `pub struct` بديل + `new()` + stubs métodos بدل الاختفاء، فالأنواع المرجعية تفضل موجودة.
- **QVal**: `PartialEq`/`PartialOrd` و`QTruth` لـ`Rc<RefCell<T>>`، فالمقارنة والترتيب والـ`if` على القيم الديناميكية بتصرّف.
- **إسناد مركّب آمن**: `d[k] += v`، `nums[i] += v`، و`x.insert(0, x.pop(i))` بدون استلاف مزدوج.
- **أسماء Python المفتاحية** (`mod`, `move`, `fn`) بتتعمّى في الكود المولّد، والـcast قبل المقارنة بقى بين قوسين.
- **verify صادق**: `input()` يفشل بـ`input_required`، والناتج الفاضي مش match (`empty_output`).

## ما الجديد في v0.41.0

- **HTTPie**: 132 من 132 ملف Python متحوّل بلا stubs في بناء المشروع الـlenient.
- **لغة Python**: `~`, `...`, `%=`, أرقام `.5`, `for/else` و`while/else`, تعليقات نوع المعلمات, walrus `:=` في التعبيرات, comprehensions متعددة الـ`for`, الإسناد المتسلسل للسمات والفهارس, أهداف `[...]`, و`with ... as (a, b)`.
- **كلاسات**: مقارنات `__lt__/__le__/__gt__/__ge__/__ne__` و`__post_init__`, ودعم `return None` داخل الـgenerator.
- **التحقق**: `qantara verify` يرجع `ok:false` عند فشل Python أو عند وجود stub، وعمود `stub_functions` يسردها.
- **وضع المشروع**: ربط الثوابت والكلاسات بين الملفات + `tests/traces.rs` لترايس ذهبية تقارن Python وRust.


قنطرة = «جسر». أداة مكتوبة بـ Rust تحوّل كود Python (وكمان JavaScript وTypeScript وGo بنطاق معلن) إلى كود Rust، لنطاق معلن من كل لغة، ومتحققة باختبارات تقارن ناتج التشغيل مع Python وNode وGo.

## الحالة

نسخة v0.42.0. فيه **ثلاث واجهات أمامية**:

1. **Python → Rust** (من v0.1): يحلل Python إلى AST، يستنتج الأنواع ويبني بيئة الرموز، ثم يولّد كود Rust مستقل مع دوال مساعدة مدمجة تُختار فقط اللي يستخدمها البرنامج فعليًا.
2. **JavaScript وTypeScript (نطاق معلن) → Rust** (من v0.24.0، ونطاق TS من v0.26.0، وموسّعة في v0.25.0 وv0.27.0، في `src/js/`): lexer وparser وAST وcodegen مكتوبين من الصفر، والكود المولّد يستخدم runtime ديناميكي `JsVal` صغير (std فقط) فناتج `console.log` يطابق Node بالظبط. نفس الواجهة بتقبل **TypeScript** (`.ts`/`.mts`، والأنواع بتُقرأ وتُتجاهل).
3. **Go (نطاق معلن) → Rust** (من v0.28.0، وموسّعة في v0.29.0، في `src/go/`): lexer وparser وAST وcodegen مكتوبين من الصفر، وبما إن Go ذات أنواع ثابتة فالكود المولّد يستخدم **أنواع Rust حقيقية** (`int -> i64`، `string -> String`، `[]T -> Vec<T>`، `map[K]V -> HashMap`، `struct` → struct)، ومساعدات طباعة `GoStr` تطبع الشرائح والمصفوفات بنفس شكل Go (`[1 2 3]`). ومن v0.29.0 بيدعم قيم الرجوع المتعددة و`error` و`defer` ومكتبات إضافية.

الكود المولّد يعتمد على Rust القياسي فقط (`std`)، فيمكن تصريفه بـ `rustc` مباشرة أو تشغيله كمشروع Cargo عبر `--emit-dir`. الاختيار بين الواجهات تلقائي من الامتداد: `.js`/`.mjs` → JavaScript، `.ts`/`.mts` → TypeScript، `.go` → Go، وأي حاجة تانية (`.py`) → Python، ويمكن تجبر اللغة بـ `--lang js|ts|go|py`.

## المكتبات الخارجية المدعومة (v0.39.0)

| المكتبة | المدعوم |
|---|---|
| `requests` | `get/post/put/delete/request(url, headers=, params=, json=, data=, timeout=)`، `Session` (headers ثابتة بـ`update` و`headers[k]=v`)، و`Response`: `status_code`، `text`، `content`، `headers`، `ok`، `json()`، `raise_for_status()` |
| `rich` | `from rich import print`، `Console.print/rule`، `Table` (`add_column`/`add_row`) برسم جدول نصي، `progress.track` (passthrough)، `Panel` |
| `pygments` | `highlight(code, lexer, formatter)` بيرجع الكود زي ما هو؛ `lexers` و`formatters` no-op |
| `click` | `@click.command()`، `@click.option(...)` (default/type=int|float|str|bool/`click.Choice`/is_flag/required)، `@click.argument(...)`، `click.echo` → `print` |
| `typing` / `typing_extensions` | `import typing` و`from typing import ...` (الأنواع في التعليقات النوعية متجاهلة)، `typing.cast`، `TYPE_CHECKING` |

**ملاحظة HTTPS والاعتماديات**: `requests` بيشتغل على HTTP وHTTPS عبر مكتبة `ureq`، فلما البرنامج المولّد يستخدم `requests` بيتضاف لـ`Cargo.toml` المولّد سطر واحد:

`ureq = { version = "2", default-features = false, features = ["tls"] }`

قنطرة نفسها تفضل std-only بدون أي تبعيات؛ الاعتمادية الوحيدة بتبقى في المشروع المولّد لما يحتاج HTTPS. `response.headers` خريطة `HashMap<String,String>` بأسماء الحروف صغيرة حسب ما رجّعها السيرفر.

## بنية المشروع

| المسار | المحتوى |
|---|---|
| `src/lib.rs` | نقاط الدخول العامة (`convert`, `check`, `convert_file`, `convert_js`, `check_js`, `convert_ts`, `check_ts`, `convert_go`, `check_go`) |
| `src/lexer.rs`, `src/parser.rs`, `src/ast.rs` | تحليل Python (lexer/parser/AST) |
| `src/types/` | الأنواع الأساسية (`Ty`, `FuncSig`, ...), جمع البرنامج، استنتاج الأنواع، المكتبات القياسية، الأصناف |
| `src/codegen/` | توليد Rust: `mod` (`Gen`), `runtime`, `expr`, `stmt`, `func`, `builtins`, `lib_std`, `qval`, `ir_emit` |
| `src/ir/` | التمثيل الوسيط المكتوب الأنواع: `mod`, `lower`, `opt` (المحسّن) |
| `src/project.rs`, `src/project_v2.rs`, `src/symtab.rs`, `src/multierror.rs`, `src/cache.rs` | المشاريع متعددة الملفات، جدول الرموز، جمع الأخطاء، الكاش |
| **`src/project_mode.rs`** | **وضع المشروع (v0.31.0)**: `qantara build <dir> -o <outdir>` — تحويل مجلد بلغات مختلطة لـcrate واحد + `report.json` |
| `src/hoist.rs`, `src/raw.rs`, `src/stdlib2.rs` | الدوال المحلية على IR، بلوك Rust اليدوي، مكتبات إضافية |
| **`src/js/`** | **واجهة JavaScript/TypeScript**: `ast.rs`, `lexer.rs`, `parser.rs`, `codegen.rs`, `js_emit.rs` (مسح الأنواع لـJavaScript), `runtime.txt`, `mod.rs` |
| **`src/go/`** | **واجهة Go**: `ast.rs`, `lexer.rs` (فاصلة منقوطة تلقائية), `parser.rs`/`parser2.rs`, `codegen.rs`..`codegen4.rs` (Rust بأنواع حقيقية), `v29.rs` (قيم رجوع متعددة و`error` و`defer` وتحويلات), `mod.rs` |
| `src/diag.rs`, `src/json.rs` | التشخيصات المنظمة (سطر:عمود, كود, اقتراح) وJSON |
| `src/mcp.rs`, `src/http.rs`, `src/bin/qantara_mcp.rs` | خادم MCP (stdio و HTTP) مع أدوات convert/check/verify/repair_request/try_fix/version |
| **`src/repair.rs`** | **الإصلاح بالـAI (v0.32.0)**: بناء JSON الـrepair hook، تشغيل `--repair-cmd`/`--repair-rounds`، وأدوات MCP |
| **`src/plan/`** | **العقل المنطقي (v0.34.0، ومعاملات وتركيب v0.35.0)**: `knowledge` (كتالوج الوحدات)، `params` (`--set` والقيم الافتراضية)، `planner` (اختيار/ترتيب/`plan.json`/تحقق)، `templates` + `sources` + `webgen` (توليد المشروع وtheme/web_ui)، `cli` (`qantara new`/`qantara plan`) |
| `tests/` | اختبارات Python (fixtures + golden + CLI + MCP) و`tests/js.rs` لـJavaScript و`tests/ts.rs` لـTypeScript و`tests/go.rs` لـGo و`tests/project.rs` لوضع المشروع |
| `fixtures_go/` | fixtures للـGo (16) |
| `fixtures/` و`fixtures_js/` و`fixtures_ts/` | fixtures للـPython (94) وللـJavaScript (22) وللـTypeScript (10) |

## الواجهة الثالثة: Go

من v0.28.0 قنطرة عندها واجهة أمامية ثالثة: **Go (نطاق معلن) → Rust**، مكتوبة من الصفر في `src/go/` (std فقط). الاختيار تلقائي من الامتداد `.go`، ويمكن تجبر اللغة بـ `--lang go` (شغال مع stdin `-` كمان).

### التشغيل

    qantara main.go -o main.rs
    rustc --edition=2021 main.rs -o app && ./app
    qantara --check main.go
    qantara --lang go - < main.go

### المدعوم في النطاق

| المجال | المدعوم |
|---|---|
| الملف والاستيراد | `package main` (غيره مرفوض)، `import "fmt"` و`"strings"` و`"strconv"` و`"math"` و`"sort"` و`"slices"` و`"os"` و`"errors"` (أي استيراد تاني برسالة واضحة)، والصيغة المجمّعة `import ( ... )` |
| الدوال | `func main()` ودوال تانية، المعاملات المتجمعة `a, b int`، والاستدعاء الذاتي؛ **قيم رجوع متعددة** `func f() (int, int)` و`func g() (int, error)`، و`return a, b` و`return 0, nil` و`return 0, errors.New("msg")` و`return f()` |
| `error` و`nil` | `error` بيتحوّل لـ`String` والفاضي معناه `nil`: `errors.New`/`fmt.Errorf`، `err == nil`/`err != nil`، `err.Error()`، `var err error`، و`fmt.Println(err)` بيطبع الرسالة |
| `defer` | `defer f(...)` أو `defer x.Method(...)` بيتنفّذ عند خروج الدالة بترتيب LIFO (مع كل `return` وفي آخر الجسم) |
| المتغيرات والثوابت | `var x int = 1`، `var x = 1`، `var x, y int`، `:=` (بما فيه `a, b := f()` و`v, err := g()` و`_, err := g()`)، `= ` متعدد، `const` (بما فيها كتل `const (...)`) |
| الأنواع | `int`, `int64`, `int32`, `float64`, `string`, `bool`, `rune`, `byte`, `error`، `[]T`، `[N]T`، `map[K]V`، `struct` |
| الحرفيّات | أرقام عشرية/hex `0x`/ثنائية/ثمانية، أعداد عائمة، نصوص `"..."` واسترنجات خامة `` `...` ``، `'a'`، `true/false` |
| التحكم | `if/else if/else` مع init، `for` (بثلاثة أجزاء / شرط / لانهائي) و`for range` على الشرائح والمصفوفات والخرائط، `switch` بقيمة أو مختلفة (tagless) مع `case` متعدد و`default` وinit، `break`/`continue`، `return` (بقيمة أو بقيم متعددة أو بدون) |
| الشرائح والمصفوفات | `[]int{1, 2}`، `[3]int{7, 8, 9}`، `append` (بما فيه `append(s, other...)`)، `copy(dst, src)`، `len`، `make([]T, n)`، الفهرسة والإسناد، والتقطيع `x[a:b]`/`x[:b]`/`x[a:]` |
| الخرائط | `map[string]int{...}`، `make(map[K]V)`، `m[k]` (بترجع القيمة الصفرية لو مش موجودة)، `m[k] = v`، `m[k] += v`، `delete(m, k)`، `v, ok := m[k]`، `for k, v := range m` (ترتيب المفاتيح مرتّب في الـRust المولّد) |
| النصوص | `+`، `len`، `s[i]` (بايت)، التقطيع، و`strings.ToUpper/ToLower/ToTitle/Contains/HasPrefix/HasSuffix/Split/Join/TrimSpace/TrimPrefix/TrimSuffix/Index/LastIndex/ReplaceAll/Repeat/Count/Fields` |
| strconv وmath | `strconv.Itoa`، `Quote`، `FormatFloat(.., 'f', ..)`، `FormatInt(i, base)` (2/8/10/16)؛ و`Atoi`/`ParseInt(s, base, 64)`/`ParseFloat` بصيغة `v, err := ...` (الخطأ `error` زي Go)؛ و`Sqrt/Abs/Floor/Ceil/Max/Min/Pow/Mod/Inf` و`math.Pi/E` |
| sort وslices | `sort.Ints`، `sort.Strings`، `slices.Sort` (ترتيب في المكان)، `slices.Contains`، `slices.Index`؛ و`sort.Slice` مرفوض برسالة واضحة |
| os | `os.Args` (`[]string`)، `os.Exit(code)` |
| التحويلات | `int(x)`، `float64(x)`، `rune(n)`، `string(r)`، `string(bytes)`، `[]byte(s)`، و`b[i] = v` على `[]byte` |
| الأصناف والطرق | `type Point struct { X int; Y int }`، طرق بـvalue receiver أو pointer receiver (`func (p *Point) Move(...)` تعدّل الحقول)، `Point{X: 1}` مع القيم الصفرية للحقول الناقصة، ومؤشرات `&x`/`*p` بشكل مصغّر |
| الطباعة | `fmt.Println`/`Print`/`Printf`/`Sprintf`: `Println` بيطبع الشرائح والمصفوفات زي Go `[1 2 3]`، و`Printf` يدعم `%d %s %f %.2f %v %t %q %c %%` والعرض `%5d`, `%-5d`, `%05d`, `%10s` |

### الأنواع المولّدة

| Go | Rust |
|---|---|
| `int`, `int64`, `int32` | `i64` |
| `float64` | `f64` |
| `string` | `String` |
| `error` | `String` (الفاضي = `nil`) |
| `bool` | `bool` |
| `rune` | `char` |
| `[]T` | `Vec<T>` |
| `[N]T` | `[T; N]` |
| `map[K]V` | `std::collections::HashMap<K, V>` |
| `struct` | `struct` مع `#[derive(Clone, Debug)]` |
| `*T` | `&mut T` |
| `(T1, T2)` (قيم رجوع متعددة) | `(T1, T2)` (tuple) |

### مثال

    package main

    import "fmt"

    type Point struct {
        X int
        Y int
    }

    func (p Point) Sum() int {
        return p.X + p.Y
    }

    func main() {
        p := Point{X: 3, Y: 4}
        nums := []int{1, 2}
        nums = append(nums, 3)
        total := 0
        for i, v := range nums {
            total += i * v
        }
        fmt.Println(p.Sum(), nums, total)
        fmt.Printf("%s=%d (%.2f)\n", "done", 42, 3.14159)
    }

بيتولّد منه `fn main()` وأصناف Rust بطرق `impl Point { fn Sum(&mut self) -> i64 { ... } }`، والمتغيرات بأنواعها الحقيقية (`let mut p: Point = ...`، `let mut nums: Vec<i64> = vec![1, 2]`)، والمقارنات والعمليات كلها متوافقة مع Go في الناتج.

### القيود (خارج النطاق)

- **بدون goroutines** (`go`)، `select`، `goto`، `fallthrough`، القنوات (`chan`)، الدوال المجهولة (`func(...) { ... }`)، `interface`، `iota`، والأصناف المembedدة — كلها برسالة خطأ بسطر:عمود.
- **`defer`**: المعاملات بتتقيّم وقت خروج الدالة مش وقت جملة `defer` (فـ`defer fmt.Println(x)` بعد تغيير `x` بيطبع القيمة الأخيرة)، وبدون panic unwinding؛ و`defer` لازم يكون استدعاء دالة/طريقة مباشر.
- **`error`**: `error` نص فارغ معناه `nil`؛ طباعة خطأ `nil` بـ`Println` بتطبع سطر فاضي مش `<nil>`، و`%s` في `Printf` مش بيقبل `error` (استخدم `%v`)، ومفيش أنواع أخطاء مخصصة (`errors.Is/As`).
- **الخرائط**: `for range` على الخريطة في الـRust المولّد بيزور المفاتيح بترتيب مرتّب (حتمي)، بينما Go عشوائي، فلو الناتج بيعتمد على الترتيب رتّب المفاتيح في كود Go نفسه؛ ماينفعش `&m[k]` ولا زيادة `map index` إلا بـ`m[k] += v` (مدعومة).
- **حرفيات `fmt`**: `Printf`/`Sprintf` بيقبلوا نص صيغة حرفيًا فقط؛ `%x %b %o %e %g` مرفوضة بأخطاء واضحة.
- **الطباعة**: طباعة `struct` أو مؤشر مباشرة بـ`Println` مرفوضة (اطبع الحقول)، و`fmt.Print` مايضيفش مسافات تلقائيًا بين المعاملات.
- **المكتبات**: `sort.Slice`، `bufio`، `time`، `net`، `json`، وقراءة ملفات خارج النطاق؛ `strconv.ParseInt`/`FormatInt` بيدعموا الأساس 0/2/8/10/16 فقط وكان لازم يكون حرفيًا، و`ParseInt` بيتجاهل الـbitSize ويرجع `i64` دايمًا.
- **stdin/argv وI/O**: `os.Args` و`os.Exit` بس المدعومين من `os`؛ مفيش `os.Stdin`/`os.ReadFile` و`fmt.Scan`.
- **المؤشرات**: `&x`/`*p` مدعومان بشكل مصغّر للـstruct receivers فقط تقريبًا (مفيش مؤشرات دالة ولا `nil` للمؤشرات ولا `new(T)`).
- **الأعداد الصحيحة**: `int` → `i64` دايمًا حتى لو الكود معوّل على `int` 32-bit على منصات تانية، والـ`uint*` و`float32` بيتحولوا لـ`i64`/`f64`.
- **`const` النصي** لازم يكون نص حرفي (أو مقارنة نصية constant)، و`for range` على النص مش مدعومة.
- **توقيت التشغيل**: `continue` في حلقة بثلاثة أجزاء بيشغّل خطوة الـpost (تصحيح ناتج عن توليده كـ`while`)؛ بحيرات `fmt` الحرفية مع الجداول الكبيرة (`%10.3f`) مدعومة عرضًا لكن مفيش دعم لكل flags.

### اختبارات Go

`fixtures_go/` فيه 16 fixture: `01_hello`، `02_arith`، `03_control`، `04_slices`، `05_maps`، `06_strings`، `07_switch`، `08_struct`، `09_funcs`، `10_fmt_math`، `11_consts`، `12_multireturn_error`، `13_defer`، `14_sort_strings`، `15_conversions`، `16_os`. و`tests/go.rs` بيترجم كل fixture لـRust ويصرّفه بـ`rustc` ويشغّله ويقارن stdout بالبايت مع `go run <file>` (مع `GOCACHE` مؤقت و`GO111MODULE=off`)؛ لو `go` مش موجود في PATH الاختبار بيتخطى برسالة واضحة. على CI (`ubuntu-latest`) الـGo موجود فالـ16 fixture بتتقارن كلها. كمان فيه اختبارات CLI (اكتشاف `.go`، `--lang go`، stdin، JSON diagnostics) وأدوات MCP (convert/check/verify).

## واجهة Python

### التشغيل والـ CLI

```bash
cargo build --release
./target/release/qantara examples/multifile/main.py -o out.rs
rustc out.rs -o out && ./out
./target/release/qantara examples/package_demo/main.py --emit-dir /tmp/qantara_app
./target/release/qantara --check examples/prices.py
./target/release/qantara - -o out.rs < example.py
./target/release/qantara --jobs 4 examples/multifile/main.py -o out.rs
./target/release/qantara examples/multifile/main.py --cache-dir .qantara-cache --cache-stats
./target/release/qantara --lenient app.py
```

- `-o <file.rs>`: الناتج دائمًا ملف Rust واحد مدمج (المجلدات مرفوضة برسالة واضحة).
- `--emit-dir <dir>`: مشروع Cargo كامل (`Cargo.toml` + `src/main.rs`).
- `--check`: فحص الصياغة فقط ويطبع `ok` أو خطأ مع سطر:عمود. نفس العلم شغال للـJavaScript/TypeScript/Go.
- `--lang js|ts|go|py`: اختيار الواجهة (افتراضيًا من الامتداد).
- `--json-diagnostics` / `--error-format json`: كل خطأ كائن JSON فيه `file, line, column, end_column, code, message, source_line, caret, notes, help`.
- `--quiet/-q`, `--max-errors N`, `--color auto|always|never`, `--no-optimize`, `--optimize basic|off`, `--jobs/-j N`, `--cache-dir`, `--cache-stats`, `--lenient`.
- `--version`, `--help`, و`-` لقراءة المصدر من stdin.
- استيراد الملفات المحلية (`import helper`, `from helper import add`, `import pkg.mod`) يُدمج في نفس الملف الناتج، و`if __name__ == "__main__":` يُنفَّذ في الملف الرئيسي فقط.

### الميزات المدعومة (Python)

| المجال | المدعوم |
|---|---|
| المتغيرات والأنواع | `int`, `float`, `str`, `bool`, tuples, lists, sets, dicts |
| العمليات | `+ - * / // % **`، `== != < <= > >=`، `and/or/not`، `in/not in`، `is None`، عمليات المجموعات `| & ^ -` |
| التحكم | `if/elif/else`، `while` مع `break/continue`، `for range(...)` بخطوة، `for` على القوائم/النصوص/المجموعات/القواميس/الطوابير |
| الدوال | `def` مع `return`، وسائط افتراضية، وسائط بالاسم، `*args` (Vec<T>)، `/` موضعية فقط، تعليقات الأنواع تُقرأ وتُتجاهل، دوال محلية بدون closures |
| الدوال المدمجة | `len/str/int/float/bool/abs/sum/min/max/sorted/map/filter/enumerate/zip/any/all/round/isinstance/chr/ord/repr/range/list/set` مع `key=` و`sum(xs, start)` و`round(x, n)` |
| f-strings | `{expr}`, `{{ }}`, ومواصفات مصغّرة `{:<10}` `{:>10}` `{:^10}` `{:05d}` `{:x}` `{:b}` `{:,.2f}` |
| نصوص متعددة الأسطر | `"""..."""` و`'''...'''`، واستمرار بشرطة خلفية، واستمرار ضمني داخل `()` و`[]` و`{}` |
| match/case | أنماط حرفية، `_`، التقاط متغير كآخر حالة، OR `case 1 \| 2:`، حارس `case _ if cond:` |
| tuples/lists/sets/dicts | فهرسة وسالبة، إسناد، slicing `x[a:b:c]`، `append/pop/remove/extend/insert/sort/index/count/clear/copy/reverse`، `add/remove/union/intersection/difference`، `keys/values/items/get/update/pop/setdefault`، `defaultdict`، `deque` |
| نصوص | `upper/lower/replace/split/join/strip/splitlines/startswith/endswith/count/find/isdigit/isalpha/isalnum/isspace/title/capitalize/zfill/center/ljust/rjust/format/encode/decode`، `%` formatting، والجمع والتكرار والفهرسة والـslicing |
| comprehensions/lambda | `[x*2 for x in xs]` مع `if`، وlambda مع `sorted(key=)`/`map`/`filter`/`reduce` |
| الأصناف | `class` مع `__init__`، `self.x`، وراثة بعمق 2+، `super()`، `@property`، `__eq__`، `__str__/__repr__`، ثوابت الصنف، `@staticmethod`، `Rc<RefCell<...>>` للمشاركة |
| dataclasses | `@dataclass` مع حقول `int/str/float/bool` (يولّد `__init__`) |
| try/except | `try` مع عدة `except`، `except (A, B) as e`، `else`، `finally`، `raise` عاري/برسالة، استثناءات مخصصة |
| generators | `yield` داخل دالة → `Vec<T>` يصلح لـ`for`/`list()`/`sum()` |
| الملفات | `with open(path, "r"/"w"/"a") as f` مع `read/readline/readlines/write/close` |
| المكتبات | `math, random (بذرة ثابتة), datetime, collections, json, re, sys, os, os.path, itertools, functools, pathlib, csv, time, statistics, string, hashlib, heapq, bisect, textwrap, operator, io, base64, dataclasses, argparse` |
| أخطاء واضحة | `input()`, `global`, `nonlocal`, `yield from`, generator expressions, تعدد الوراثة، decorators غير المدعومة — تُرفض برسالة مع سطر:عمود |

### جدول المكتبات القياسية (مختصر)

| Python | Rust المولّد |
|---|---|
| `math.*` | دوال وثوابت `f64`/`i64` القياسية، و`dist` و`radians/degrees` و`log(x, base)` |
| `random.*` | مولّد xorshift ببذرة ثابتة (نتائج حتمية، مش نفس تسلسل Python) |
| `datetime` | `QDate`/`QDateTime`/`QTimeDelta` بحساب مدني UTC و`strftime`، و`datetime.now()`، و`date.replace(year=, month=, day=)` |
| `collections` | `Counter`/`defaultdict`/`deque`/`OrderedDict` على HashMap/VecDeque، و`namedtuple` أساسي (حقول، فهرسة، `_asdict`) |
| `json` | `QJson` مع `dumps(indent=, sort_keys=)` و`loads` وقراءة/كتابة ملفات |
| `re` | محرك مبسّط: حروف، `.`, `* + ?`, `[...]`, `\d \w \s`, `^ $`, `|`, مجموعات التقاط، و`match/search/fullmatch` مع `re.IGNORECASE` (ASCII)، و`re.escape` |
| `hashlib`/`base64` | SHA-256 وMD5 وbase64 نقيّين بـRust داخل الكود المولّد |
| `argparse` | قراءة `std::env::args` مع `--name`, `store_true`, `default=` |
| `sys`/`os`/`os.path` | `std::env`/`std::fs`/`std::path` (`makedirs(exist_ok=)`, `getenv`, `cpu_count`, ...) |
| `itertools` | chain/product/combinations/accumulate/islice/groupby/count/cycle/zip_longest/takewhile/dropwhile/filterfalse/starmap/permutations/pairwise، و`product(repeat=)` |
| `functools` | `reduce`, `partial`, `@lru_cache` (تخزين مؤقت حقيقي لمعاملات int/str/bool)، `@wraps` |
| `pathlib` | `QPath`: `read_text/write_text/exists/mkdir/unlink/glob/iterdir/with_suffix/stat` والدمج بـ`/` |
| `csv` | reader/writer/DictReader/DictWriter مع `delimiter=` |
| `time`/`statistics`/`string` | `sleep`/`SystemTime`، mean/median/stdev/mode/variance، ثوابت string و`capwords` |
| `heapq`/`bisect`/`textwrap`/`operator`/`io` | قائمة مرتّبة عند كل عملية، بحث ثنائي وإدراج، لف كلمات و`textwrap.dedent`، عمليات ثنائية و`itemgetter`، `QStringIO` |

## القيود

- النطاق معلن: أي كود خارج الجداول يُرفض برسالة واضحة (أو بيتحول stub مع `--lenient` وتحذير `E010`).
- قيم `dict`/قائمة/مجموعة لازم تكون من نوع واحد.
- `random.seed(n)` تسلسل حتمي لكنه مختلف عن Mersenne Twister.
- `@dataclass` بدون قيم افتراضية للحقول حاليًا.
- `argparse` الحد الأدنى: arguments اختيارية بـ`--name` فقط.
- الدوال المساعدة تُضمَّن حسب الاستخدام: برنامج `print(1)` يولّد حوالي 3.1KB بدل ~80KB.
- `str.format` و`%` يحتاجان نص صيغة حرفيًا، والصيغ المدعومة `{}`/`{N}`/`{name}` و`:.Nf` و`:d` و`:s`.
- `json.dumps` يقبل `indent=` و`sort_keys=True` فقط؛ `Path.glob` أنماط بسيطة بدون `**`؛ `itertools.count/cycle` بحد أقصى 10000 عنصر.
- `urllib` وطلبات الشبكة غير مدعومة.

## المشاريع المتعددة والـ CLI

- الملفات المحلية (`import helper`, `from helper import add`, `import pkg.mod`) تُقرأ وتُدمج في نفس ملف Rust الناتج بأسماء مثل `helper__add` أو `pkg__mod__sym`، وكود التهيئة العلوي للموديول قبل كود الملف الرئيسي.
- `if __name__ == "__main__":` يُنفَّذ في الملف الرئيسي فقط، ويُلغى في الموديولات المستوردة.

## وضع المشروع (لغات مختلطة)

من v0.31.0 قنطرة تقدر تحوّل مجلد مشروع فيه لغات مختلفة (Python + JavaScript + TypeScript + Go) لـ**crate واحد** بـ Rust:

    qantara build <dir> -o <outdir>
    qantara project <dir> -o <outdir>     # نفس الأمر

- كل ملف `.py` و`.js`/`.mjs` و`.ts`/`.mts` و`.go` بيتحوّل لـ module مستقل بـ Rust تحت `src/<lang>/<module>.rs` بنفس الواجهات الحالية (std فقط، بدون أي تبعيات)، ويتصدّر بـ `cargo build` عادي.
- المجلدات المتجاهلة: `.git`، `node_modules`، `target`، `build`، `dist`، `__pycache__`، `.venv`، `venv`، `vendor`، `testdata`، `fixtures*`، وأي مجلد يبدأ بنقطة، ومجلد المخرجات لو كان جوه المشروع.
- أسماء الـmodules آمنة ومتفرّدة: حروف صغيرة، أي حرف غير alnum بيتحوّل لـ`_`، الاسم اللي يبدأ برقم بياخد `m_`، كلمات Rust المحجوزة بتاخد `_m`، والتكرار بيتفادى بـ`_2`/`_3`.
- `src/main.rs` بيعمل `mod` لكل لغة (مثلًا `mod py; mod js; mod go;`) وبينادي `__qantara_entry()` لكل module عنده نقطة دخول: Python لو فيه `if __name__ == "__main__"` أو نداء `main()` على المستوى الأعلى، Go لو فيه `func main`، وJS/TS دائمًا (الكود اللي على المستوى الأعلى بيتنفّذ بالترتيب) — وترتيب النداءات بترتيب مسار الملف الأصلي.
- الأخطاء: افتراضيًا (strict) الملف اللي بيفشل بيتسجّل `error` في `report.json` والأمر بيخرج بكود 1 وباقي الـcrate بيتكتب؛ مع `--lenient` بيتكتب module بديل فيه `panic!` والـcrate بيتصدّر عادي.
- **runtime مشترك (v0.52.0)**: موديولات Python بتستورد `crate::__qrt` (`src/__qrt.rs` بكل العناصر `pub`) بدل نسخ الـruntime في كل ملف، فـ`QVal`/`QFlask`/`QSqlConn` ليهم هوية واحدة والربط بين الملفات شغّال.
- الأوامر: `-o/--out <outdir>` (افتراضي `<dir>/qantara_out`)، `--lenient`، `--no-optimize`، `--max-errors N`، `-q/--quiet`.

شكل الشجرة الناتجة:

    out/
      Cargo.toml
      report.json
      src/
        main.rs
        py/
          mod.rs
          hello.rs
        js/
          mod.rs
          app.rs
        go/
          mod.rs
          main.rs

مثال `report.json` (مختصر):

    {
      "root": "myproj",
      "files": [
        { "path": "app.js", "lang": "js", "status": "converted", "rust_module": "js::app", "reason": null },
        { "path": "hello.py", "lang": "py", "status": "converted", "rust_module": "py::hello", "reason": null },
        { "path": "main.go", "lang": "go", "status": "converted", "rust_module": "go::main", "reason": null },
        { "path": "web/index.html", "lang": "html", "status": "skipped", "rust_module": null, "reason": "unsupported language (.html)" },
        { "path": "lib/calc.dart", "lang": "dart", "status": "skipped", "rust_module": null, "reason": "unsupported language (.dart)" }
      ],
      "summary": { "total": 5, "converted": 3, "skipped": 2, "error": 0, "by_lang": {"go": 1, "js": 1, "py": 1} }
    }

الحدود (v0.31):

- **مفيش نداءات بين اللغات لسه**: كل module مستقل؛ لو ملف Python بيستورد ملف محلي فهو بيتدمج جواه زي الوضع العادي، لكن كود JS ما يقدرش ينادي دالة من module Python والعكس — ده جاي في الإصدار اللي بعده.
- **ملفات اللغات غير المدعومة بتتخطّى**: `.dart`، `.html`/`.css`، `.java`، `.rb`، `.rs`، `.json`/`.yaml`/`.md` وغيرها بتتسجّل `skipped` بسبب واضح (مش error).
- الملفات المدعومة بتاخد نفس نطاق الواجهة بتاعتها؛ أي حاجة خارج النطاق بترجع خطأ للملف (أو stub مع `--lenient`).

## العقل المنطقي: qantara new

من v0.34.0 قنطرة عندها **مخطّط حتمي (planner)** يبني مشروع Rust كامل من جملة هدف قصيرة، من غير أي تبعيات خارجية:

    qantara new "todo cli app"
    qantara new "rest api with auth and sqlite-ish storage" --out shop_api
    qantara new "تطبيق قائمة مهام بسيط" --out todo_ar
    qantara plan "calculator" --json
    qantara new "calculator" --no-verify

- الأمر بيقرأ الهدف (كلمات إنجليزي أو عربي)، يختار الوحدات (capabilities) المناسبة من كتالوج، يكمّل الوحدات المطلوبة تلقائيًا، يحلّ أي تعارض، يرتّبها طوبولوجيًا (الاعتماديات الأول)، وبعدين يكتب مشروع Cargo كامل: `Cargo.toml` (edition 2021، صفر تبعيات)، `src/main.rs` أو `src/lib.rs`، ملفات الوحدات، `tests/`، `README.md`، و`plan.json` فيه القرارات (الوحدات المختارة وسبب كل واحدة والكلمات المطابقة والمستبعدة بسببها).
- الحتمية: نفس الهدف → نفس المخرجات بالبايت. `--json` بيطبع كائن الخطة على stdout، والملخص على stderr.
- التحقق الذاتي: `cargo build` (و`cargo test` لو وحدة الاختبارات متختارة) بيتشغّلوا تلقائيًا لو cargo متاح؛ `--no-verify` بيتخطاهم و`--verify` بيجبر التحقق (ويفشل لو cargo مش موجود).
- `--out <dir>` يحدد مجلد الخرج (الافتراضي `./<crate_name>`)، و`--name <crate>` بيغيّر اسم الـcrate.

أمثلة:

    $ qantara new "todo cli app"
    $ cd todo_app && cargo run -- add "اشتري لبن" && cargo run -- list
    #1 [ ] اشتري لبن

    $ qantara new "rest api with auth and sqlite-ish storage" --out shop_api
    $ cd shop_api && cargo run
    # POST /api/register {"user":"...","password":"..."}
    # POST /api/login    {"user":"...","password":"..."} -> token
    # GET/POST/PUT/DELETE /api/items  (Authorization: Bearer <token>)

جدول الوحدات (capabilities):

| id | بيعمل إيه | ملفات | كلمات مفتاحية (مختصر) |
|---|---|---|---|
| `cli_app` | قراءة الأرجومنتس من `std::env::args` + help/version | `src/cli.rs` | cli, command line, terminal, أوامر |
| `file_store` | مخزن مفتاح/قيمة على ملف نصي (TSV) مع حفظ/تحميل | `src/store.rs` | storage, store, sqlite, database, تخزين |
| `http_server` | سيرفر HTTP بسيط بـ`TcpListener` مع `/health` و`/items` CRUD | `src/server.rs` | http, server, listen, سيرفر |
| `auth` | هاش كلمة السر بملح + جلسات في الذاكرة + توكنات | `src/auth.rs` | auth, login, password, token, مصادقة |
| `rest_api` | JSON encoder/parser يدوي + endpoints `/api/*` فوق `http_server` (ومع `auth` تسجيل/دخول وBearer) | `src/json.rs`, `src/api.rs` | rest, api, endpoint, ريست |
| `crud` | Repository (create/read/update/delete) فوق `file_store` | `src/repo.rs` | crud, repository, مستودع |
| `todo_cli` | تطبيق مهام: add/list/done/remove/clear (يحتاج `file_store` و`readme`) | `src/todo.rs` | todo, task, مهام |
| `calculator` | مفسّر تعابير (+ - * / % ^ أقواس) مع REPL | `src/calculator.rs` | calculator, math, حاسبة |
| `unit_tests` | اختبارات `tests/generated.rs` تغطي الوحدات المختارة (بتخلي المشروع lib + bin) | `tests/generated.rs` | test, unit tests, اختبار |
| `readme` | `README.md` للمشروع المولّد | `README.md` | readme, docs, توثيق |
| `theme` | ثوابت الثيم (ألوان + حجم خط + dark/light) مع ألوان ANSI 24-bit للطرفية وCSS variables للويب | `src/theme.rs` | theme, color, dark, light, ثيم, ألوان |
| `web_ui` | صفحات HTML/CSS مدمجة فوق `http_server`: هيدر + سايدبار اختياري + `/page/<name>` + `/static/app.css` (يحتاج `http_server` و`theme`) | `src/web.rs` | web ui, dashboard, html, css, موقع, لوحة تحكم |

### المعاملات وقواعد التركيب (v0.35.0)

من v0.35.0 المخطّط بياخد معاملات (`--set key=value` ويتكرر، أو `--set=key=value`) وكمان مواصفات مكتوبة جوه الهدف (`key=value` ككلمة مستقلة):

    qantara new "web ui dashboard" --set primary=#FF6347 --set accent=#1E90FF --set theme=dark \
      --set sidebar=true --set sidebar_items=home,tasks,settings --set font_size=14 \
      --set app_name=shop --set currency=EGP --out shop_web

    qantara new "تطبيق قائمة مهام" --set primary=#FF6347 --set accent=#1E90FF --out todo_ar
    qantara new "لوحة تحكم ثيم داكن sidebar_items=home,tasks,settings primary=#FF6347 font_size=14" --out لوحتي
    qantara plan "web ui" --set theme=dark --json

| المفتاح | القيمة | الافتراضي | بيأثر على |
|---|---|---|---|
| `primary` | لون `#RRGGBB` (أو `#RGB`) | `#2563EB` | `theme` (ANSI + CSS) |
| `accent` | لون `#RRGGBB` | `#F59E0B` | `theme` (CSS) |
| `background` / `surface` / `text` | ألوان `#RRGGBB` | حسب `theme`: لايت `#FFFFFF`/`#F4F6F8`/`#1F2328`، دارك `#12141A`/`#1B2028`/`#E8EAED` | `theme` + `web_ui` |
| `theme` | `dark` أو `light` | `light` | لوحة الألوان الافتراضية |
| `sidebar` | `true` أو `false` | `false` | `web_ui` (سايدبار وصفحات) |
| `sidebar_items` | عناصر مفصولة بفواصل (حد أقصى 10) | `home,settings` لو `sidebar=true` | `web_ui` (كل عنصر → صفحة ومسار `/page/<slug>`) |
| `font_size` | رقم صحيح 8..48 | `16` | `theme` (CSS) |
| `app_name` | نص 1..60 حرف | اسم الـcrate | العنوان والبانر |
| `currency` | كود زي `EGP`/`USD` | `USD` | عرض العملة في صفحات الويب |

- **وحدة `theme`** (تُختار تلقائيًا لو اتحدد أي معامل ثيم، أو بكلمة زي theme/color/dark): `src/theme.rs` فيه `ThemeTokens` وثوابت بألوانك، `ansi_fg`/`ansi_bg`/`paint`/`banner` بألوان ANSI 24-bit (التطبيقات الطرفية المولّدة بتطبع بانر ملوّن)، و`css_variables()`.
- **وحدة `web_ui`** (تحتاج `http_server` و`theme`): `src/web.rs` بصفحات HTML/CSS مدمجة بدون أي أصول خارجية — هيدر، سايدبار اختياري فيه العناصر، صفحة لكل عنصر، ومسارات `/` و`/page/<name>` و`/static/app.css`، وكل الألوان متغيرات CSS من الثيم.
- **قواعد التركيب**: السايدبار (`sidebar=true` أو `sidebar_items`) بيضيف `web_ui` (ومعاه `http_server` و`theme`)؛ ولو الهدف فيه `todo_cli` أو `calculator` بيرفض بخطأ واضح لأن `http_server` بيتعارض معاهم. الثيم بيتطبق على `cli_app` (ANSI) و`web_ui` (CSS vars)، ولو `theme` لوحده بيلتّف كـlib. كل حافة تركيب بتتسجل في `"composition"` في `plan.json`، والمعاملات المحلولة بقيمها و`default` في `"params"`.

الحدود (معلنة):

- **حتمي ومبني على كتالوج**: العقل المنطقي مش AI — بيطابق الكلمات المفتاحية (إنجليزي/عربي) + إغلاق الاعتماديات + التعارضات (مثلًا `todo_cli` مع `rest_api`/`http_server`/`calculator`: الأول في الكتالوج بيكسب والتاني يتسجل مستبعد بسببه). أي هدف خارج الكتالوج بيترفض برسالة واضحة فيها قائمة الوحدات المدعومة.
- **std فقط**: كل الكود المولّد بدون أي crate خارجي، ولا تبعيات في `Cargo.toml`.
- **AI اختياري للحاجات الجديدة**: لسه مفيش توليد حر بالـAI؛ الحاجة الجديدة تمامًا محتاجة تُضاف كوحدة للكتالوج أو عبر repair hook/AI خارجي.
- **مفيش نداءات بين اللغات في وضع المشروع** (لسه)؛ و`qantara new` بيكتب مشروع جديد مستقل.

## التوسّع والأداء

- **جدول الرموز الموحّد (`src/symtab.rs`)**: فهرسة واحدة لكل الموديولات المحلية (الدوال والأصناف والثوابت مع الموديول والسطر والتوقيع)، وحل الاستيرادات منها، وكشف الاستيراد الدائري والتعريف المكرر.
- **تحويل متوازٍ (`--jobs N`)**: خيوط `std` فقط، النتائج تُجمع بترتيب المصدر فالمخرجات مطابقة بالبايت مهما اختلف عدد الخيوط (مثبت على `fixtures/multifile` وعلى مشروع صناعي بـ200 موديول في `tests/scale.rs`).
- **كاش بمفتاح المحتوى (اختياري)**: `--cache-dir <dir>` أو `QANTARA_CACHE`؛ بصمة FNV-1a 64 للإصدار واسم الموديول ومحتواه، إعادة استخدام بدون إعادة تحليل، و`--cache-stats` لطباعة الإصابات والغيابات.
- **جمع عدة أخطاء**: المحلل يستعيد بعد الجملة الفاسدة فيجمع حتى 20 خطأ في المرة (أكواد E001/E010/E020/E030 مع أسطر وأعمدة)، وأي ملف فيه أخطاء لا يولّد Rust جزئيًا.

## التشخيصات (Diagnostics)

`src/diag.rs` يحوّل رسالة الخطأ إلى تشخيص فيه: الملف، السطر، العمود، السطر من المصدر، مؤشر `^`، كود الخطأ (`E001` صياغة، `E010` ميزة غير مدعومة، `E020` أنواع، `E030` عام)، الرسالة، اقتراح `did you mean`، و`help`. يظهر كبلوك مقروء في CLI أو كـJSON مع `--json-diagnostics`. نفس التشخيصات بتشتغل للـJavaScript/TypeScript/Go (`line L:C`).

## التحسينات (Optimizer)

`src/ir/opt.rs` يشتغل بعد التحويل لـIR وقبل إصدار Rust: طي الثوابت الحسابية (مع الحفاظ على دلالات Python: `//`, `%`, أرقام checked، NaN، قسمة على صفر تترك وقت التشغيل)، طي `if`/`while` الحرفية، وحذف الكود الميت بعد `return/raise/break/continue`. المستوى الافتراضي `basic`، ويمكن إطفاؤه بـ`--no-optimize` أو `--optimize off`.

## وضع HTTP وMCP

- `qantara-mcp` خادم MCP على stdio (JSON-RPC 2.0) بأدوات: `convert` (Python/JavaScript/TypeScript/Go → Rust)، `check`، `verify` (تصريف الكود المولّد بـ`rustc` ومقارنة الناتج مع `python3` أو `node` أو `go run` أو `expected_stdout`)، و`repair_request`/`try_fix` (الإصلاح بالـAI)، و`version`. كل أداة تقبل `path` أو `source`، و`filename`، و`lang` (`py|js|ts|go`، واكتشاف تلقائي من `.js`/`.mjs`/`.ts`/`.mts`/`.go`).
- وضع HTTP بـ`--http [addr:port]` (افتراضي `127.0.0.1:8765`): `POST /mcp`، `GET /health`، فحص `Origin` (localhost فقط إلا بـ`QANTARA_MCP_ALLOW_ORIGIN`)، وتوكن اختياري `QANTARA_MCP_TOKEN` عبر `Authorization: Bearer` أو `?token=`.
- تفاصيل التسجيل في Claude Desktop/Cursor و`docs/MCP.md`.

## الإصلاح بالـAI (repair hook)

قنطرة نفسها محرك حتمي وstd فقط — مفيش أي عميل AI أو TLS جوه الـbinary. بدل كده، لما التحويل يفشل تقدر تبعث التشخيصات لأي أمر خارجي (سكريبت، `claude -p`، `codex`، `ollama`...) يصلّح الكود وقنطرة تتحقق منه وتجرّب التحويل تاني:

    qantara app.py --repair-cmd 'python3 ai_repair.py' --repair-rounds 2
    QANTARA_REPAIR_CMD='python3 ai_repair.py' qantara app.py

- الأمر بيشتغل بـ`sh -c <command>` (أو تنفيذ مباشر لو الأمر مفيهوش مسافات)، والـpayload بيتبعت له على stdin كـJSON:

    {
      "file": "app.py",
      "language": "py",
      "source": "x = 1\ny = BROKEN\nprint(y)\n",
      "errors": [
        { "code": "E020", "line": 2, "column": 5, "message": "unknown variable 'BROKEN'", "help": null }
      ],
      "supported": ["Python subset: functions ...", "control flow: ...", "..."]
    }

- الأمر يرجّع على stdout إما JSON بالشكل `{"source": "<الكود المعدّل>"}` أو الكود المعدّل خام (لازم يكون داخل النطاق المدعوم).
- كل جولة تشخيصاتها بتتطبع على stderr؛ ولو التحويل نجح بعد الإصلاح بتظهر ملاحظة `note: source repaired by external command (N round/s)` على stderr والـRust العادي على stdout (أو يتكتب في `-o`/`--emit-dir`). الحد الافتراضي جولتين (`--repair-rounds N`). لو الأمر فشل (exit code ≠ 0) أو خرجه مش صالح، قنطرة توقف وتطبع أخطاء التحويل الأصلية.
- مثال wrapper بموديل AI (أي CLI بيرجّع نص):

    #!/usr/bin/env python3
    # ai_repair.py: يقرا JSON الـrepair من stdin ويرجّع {"source": "..."}
    import json, subprocess, sys
    req = json.load(sys.stdin)
    prompt = (
        "Fix this %s source so it stays inside Qantara's supported subset.\n"
        "Errors: %s\nSupported: %s\nSource:\n%s"
        % (req["language"], json.dumps(req["errors"], ensure_ascii=False),
           "\n".join(req["supported"]), req["source"])
    )
    out = subprocess.run(["claude", "-p", prompt], capture_output=True, text=True, check=True).stdout
    print(json.dumps({"source": out.strip()}))

  (بدّل `claude -p` بأي أمر تاني زي `codex exec` أو `ollama run <model>` أو سكريبت محلي.)

- تدفق MCP: نادِ `repair_request` بـ`{source, filename?, lang?}` ترجع نفس الـJSON payload → الموديل يعيد كتابة الكود → نادِ `try_fix` بـ`{source: "<الكود المعدّل>", filename?, lang?}` ترجع `{"ok": true, "rust": "..."}` أو `{"ok": false, "errors": [...]}`. الأداتان شغالين على stdio والـHTTP.

## حدود التوافق

- الأعداد الصحيحة محدودة بـ i64، والتجاوز وقت التشغيل يرفع `OverflowError` قابلة للاصطياف (بسلوك واحد في debug وrelease لأن العمليات checked).
- القسمة أو الباقي على صفر يرفعان `ZeroDivisionError` بدل انهيار Rust خام.
- `and/or` ترجعان أحد الطرفين بقيمته كما في Python مع تقييم قصير، وعند اختلاط الأنواع ترجعان bool (تفاوت معلن).
- `dict` و`set` يُخزَّنان في `HashMap`/`BTreeSet`، فترتيب التكرار قد يختلف عن Python.
- `try/except` مبني على `catch_unwind` حول كتل `try`.
- غير معالَج بعد: big ints، async/await، decorators مخصصة، closures، أنماط match المتقدمة (التسلسل/الأصناف/القاموس).
- واجهة JavaScript: راجع «القيود (خارج النطاق)» في قسم JavaScript.
- واجهة TypeScript: راجع «القيود» في قسم TypeScript.
- واجهة Go: راجع «القيود (خارج النطاق)» في قسم Go.

## الترخيص

AGPL-3.0 (راجع ملف LICENSE).

## ما الجديد في v0.40.0

- **تحديد entry في وضع المشروع**: الملف يتعامل كـentry بس لو فيه `if __name__ == "__main__"` أو اسمه `main.py`/`__main__.py`/`app.py`/`cli.py`، مع استبعاد أي مسار فيه `extras/` أو `packaging/` أو `tools/` أو `benchmarks/` أو `build/` أو `vendor/` أو `setup.py` أو `conftest.py`؛ الستابس مش بتشتغل في `main`، والتحذير بيسرد الستابس مرة واحدة، و`report.json` فيه `entry`/`entry_reason` لكل ملف.
- **`sys.exit` و`SystemExit`**: `sys.exit(n)` (كود خروج)، `sys.exit()`، `sys.exit("msg")` (رسالة على stderr وخروج 1)، و`raise SystemExit`.
- **definite assignment**: متغيرات `x = None` وبعدين بتتسند، try/except، if/else، ومتغيرات اللوب مش بتطلع أخطاء "possibly uninitialized"؛ وبقت تـhoist مع default مناسب.
- **lenient**: استيرادات جوه البلوكات بتتخطى بتحذير بدل ما توقف، والدوال الفاشلة تبقى stubs.
- **إصلاحات parser/lowering**: `yield from`، f-string بـ`=`، subscript tuple، `nonlocal` في lenient، و`__iter__`/`__next__`/`__bool__`.
- **نتيجة HTTPie (تجربة فعلية)**: 105/192 متحوّل و27 stub، الـcrate المولّد يبني، و`httpie --help` يخرج 0.

## ما الجديد في v0.39.0

- دعم مكتبات خارجية شائعة: `requests` (HTTP/HTTPS + Session)، `rich` (print/Console/Table/progress/Panel)، `pygments` (highlight passthrough)، `click` (command/option/argument/echo/Choice)، و`typing`.
- أمر `qantara verify <file>` يستدعي التحقق (rustc + تشغيل + مقارنة python3/node/go) ويطبع JSON.
- وضع المشروع: `docs/` و`examples/` و`scripts/` مش بتتنادى كـentry، والـstubs مش بتشتغل في `src/main.rs`؛ وتحذير واضح بعدد الملفات اللي بقت stubs في `--lenient` مع تسجيل الاستيرادات الخارجية غير المدعومة في `report.json`.
- `Cargo.toml` المولّد يضيف اعتمادية `ureq` (مع ملاحظة) فقط لما يُستخدم `requests`.

## ما الجديد في v0.38.0

- **بايثون — إغلاق فجوات الاختبار الحقيقي (ehsan-social)**: الأنواع اللي كانت بتوقف التحويل اتصلحت: `__init__` المركّب (جسم كامل بدل `self.x = v` البسيط فقط، بيتحوّل لميثود `__q_init`), `*`/`**` جوه قوائم/مجموعات/توابل/قواميس (`[*xs, 3]`, `{**a, "b": 2}`), `del d[key]` / `del xs[i]`، `raise <expr>`، `x >>= 1` / `x <<= 1`، إسناد الشرائح `xs[1:3] = [...]`، الإسناد المعلَّق على السمات `self.x: int = 5`، أرقام hex الأكبر من i64 (بتلتف modulo 2^64 بتحذير E010)، `**kwargs` بأنواع مختلطة (بتتحول لـ`HashMap<String, QVal>`)، `@dataclass` بحقول لها قيم افتراضية، `__enter__`/`__exit__`/`__getitem__`/`__setitem__`/`__len__`/`__contains__`/`__hash__`، walrus `:=` جوه `if`/`while`، و`return` العريان جوه الـgenerator.
- **وضع lenient**: الـstubs بتستخدم `QVal` لأي نوع كلاس اتخطّى فالكود المولّد يبني، و`def` جوه التحكم بينحذف بتحذير E010، ودوال `__init__` البسيطة اللي فيها `super().__init__` بدون أب متاحة.
- **نتيجة الاختبار الحقيقي على ehsan-social**: الترجمة الـlenient بقت **366/437** (كل ملفات Python الـ366 اتحوّلت، 69 متخطى، خطأين بس هما ملفي JS `static/app.js` و`static/sw.js`)، والكود Rust المولّد يبني بنجاح.
- **اختبارات**: `tests/v038.rs` (اختباران: تحويل 17 حالة + تأكيد العلامات المولّدة)، fixtures جديدة `fixtures/95_v038_syntax.py` مع بصمة golden، وتحديث اختبار `**kwargs` المختلطة في `tests/fixtures.rs`.

## ما الجديد في v0.36.0

- **ربط موديولات بايثون**: `from .a import f` و`import a` → نداء حقيقي `crate::py::a::f(...)` مع `pub fn` في الموديول الهدف وترتيب تشغيل بترتيب الاعتماد.
- **ربط Go**: دوال نفس الـpackage في نفس المجلد بقت مربوطة (`crate::go::a::add(...)`) للأنواع البسيطة.
- **ربط JS/TS**: `import { f } from './a.js'` مع runtime مشترك `rt.rs` وتحويل استدعاءات stub لنداء حقيقي.
- **`report.json`**: قسم `links` بحالة كل رمز (`linked`/`stub` + سبب) وتحذيرات واضحة على stderr.
- **اختبارات**: `tests/project_links.rs` (5 اختبارات) + تحديث `tests/project.rs`.

## ما الجديد في v0.35.0

- **معاملات المخطّط**: `--set key=value` (يتكرر) و`key=value` جوه الهدف (إنجليزي أو عربي): `primary`, `accent`, `background`, `surface`, `text`, `theme=dark|light`, `sidebar=true|false`, `sidebar_items=home,tasks,settings`, `font_size`, `app_name`, `currency`؛ مفتاح مجهول → رفض واضح بقائمة المفاتيح.
- **`theme`**: `src/theme.rs` بثوابت الثيم و`ansi_fg`/`paint`/`banner` (ANSI 24-bit) و`css_variables()`؛ التطبيقات الطرفية المولّدة بتطبع بانر ملوّن.
- **`web_ui`**: `src/web.rs` صفحات HTML/CSS مدمجة فوق `http_server`: هيدر + سايدبار اختياري (عناصر → صفحات) + `/` و`/page/<name>` و`/static/app.css` باستخدام متغيرات CSS من الثيم.
- **قواعد تركيب**: سايدبار يحتاج `web_ui` (وليّس مع `todo_cli`/`calculator`)، الثيم على `cli_app` و`web_ui`، و`dark/light` يغيّر لوحة الألوان.
- **`plan.json`**: قسم `params` (قيمة + `default`) وقسم `composition` (حافة `component` → `attaches_to` + قاعدة).
- **اختبارات**: `tests/plan_v35.rs` (تحليل المعاملات، رفض المجهول، المواصفات داخل الهدف، فرق dark/light، عناصر السايدبار والصفحات والمسارات، الحتمية، `plan.json`، قواعد التركيب، وبناء+اختبار 3 مشاريع مولّدة بـcargo) + README «المعاملات وقواعد التركيب» + CHANGELOG.

## ما الجديد في v0.34.0

- **العقل المنطقي (`qantara new` / `qantara plan`)**: مخطّط حتمي في `src/plan/` يبني مشروع Rust كامل (std فقط) من جملة هدف بالإنجليزي أو العربي: يختار من 10 وحدات (`cli_app`, `file_store`, `http_server`, `auth`, `rest_api`, `crud`, `todo_cli`, `calculator`, `unit_tests`, `readme`)، يكمّل الاعتماديات، يحلّ التعارضات، يرتّب طوبولوجيًا، ويكتب `Cargo.toml` + `src/main.rs` أو `src/lib.rs` + الوحدات + `tests/` + `README.md` + `plan.json` (أسباب الاختيار والاستبعاد والكلمات المطابقة). تحقق ذاتي افتراضي بـ`cargo build` (+`cargo test` لو `unit_tests`)، `--json` للخطة، رفض واضح للهدف الفاضي/غير المعروف بقائمة الوحدات المدعومة.
- **اختبارات**: `tests/plan.rs` (9 اختبارات بما فيها بناء واختبار 5 مشاريع مولّدة بـcargo) + README قسم «العقل المنطقي: qantara new» + CHANGELOG.

## ما الجديد في v0.33.0

- **إصلاحات الواجهة الأمامية لـPython من اختبار حقيقي على `ehsan-social`** (317/437 ملف اتحوّلوا في الوضع المتسامح، بدل 2/366 في v0.32.0):
  - إسناد الـtuple والـchained (`a, b = ...`، `self.x, self.y = ...`، `out["k"] = ...`، `a = b = 0`)، ومتعدد الاستيراد (`import math, sys`).
  - `from .x import y` و`from ..pkg.mod import z` و`from __future__ import ...` (تجاهل) و`from mod import *`.
  - نصوص 3.12 المتداخلة الأقواس في الـf-strings (`f"{d["k"]}"`) و`!r`/`!s`/`!a` ومواصفات التنسيق وتجميع النصوص المتجاورة.
  - التعبير الشرطي (`a if c else b`)، والـcomprehensions للقوائم والقواميس والمجموعات ومولّدات التعبيرات (مع تفكيك tuple في متغيرات الحلقة).
  - `@classmethod` و`@staticmethod`/`@property`، وتجاهل الديكوريتورز غير المعروفة في الوضع المتسامح، و`with` العام بيتحوّل لـ`let x = expr` مع تحذير.
  - `raise ... from ...`، و`yield` من غير قيمة، و`lambda` بافتراضيات و`*`/`**`، و`*args`/`**kwargs` في الاستدعاءات والقوائم والـtuples، وعمليات الإزاحة `<<`/`>>`، والمقارنات المتسلسلة (`a < b < c`).
  - أرقام بـ`_` و`0x`/`0o`/`0b` وأس عشري، و`;` كفاصل جمل، و`global` مقبول في lenient.
  - في الوضع المتسامح: تنظيف الافتراضيات غير البسيطة، وتخطي الدوال المحلية المكررة والـclasses اللي فشلت، ودعم `math.inf`/`math.nan`، وتجنب أسماء Rust المحجوزة في الكود المولّد (بـ`r#...` أو لاحقة `_q`).
  - **إصلاح v0.32.1 مضمّن**: هروب الأقواس `{}` في رسائل stubs عشان `cargo build` للـcrate المولّد ما يفشلش بسبب `invalid format string`.
- **اختبارات**: fixture جديد `94_v033_syntax`، و`tests/v033.rs` (نطاق v0.33 بما فيه استيراد نسبي متعدد الملفات)، وتحديث `tests/golden/INDEX.md` وREADME وCHANGELOG وCargo.toml/Cargo.lock إلى 0.33.0.

## ما الجديد في v0.32.1

- **إصلاح**: الوضع المتسامح (`--lenient` ووضع المشروع) بقى يهرّب أقواس `{}` في رسالة الـstub، فـ`cargo build` للـcrate المولّد ما بيفشلش بسبب `invalid format string` لما سبب الفشل فيه `{` أو `}`.

## ما الجديد في v0.32.0

- **الإصلاح بالـAI (repair hook)**: `--repair-cmd <command>` (أو `QANTARA_REPAIR_CMD`) يبني JSON فيه الملف واللغة والمصدر والأخطاء المنظّمة (`{code,line,column,message,help}`) وملخص النطاق المدعوم، يبعته لـcommand خارجي على stdin، ويجرّب التحويل تاني بالكود المعدّل لحد `--repair-rounds N` (افتراضي 2). تشخيصات كل جولة تُطبع على stderr، وملاحظة الإصلاح على stderr، والـRust على stdout.
- **MCP**: أداتان جديدتان `repair_request` و`try_fix` بنفس الـpayload (stdio وHTTP).
- **اختبارات**: `tests/repair.rs` (سكربت إصلاح وهمي بينده python3، النجاح بعد الإصلاح، حد الجولات، فشل الأمر، خرج غير صالح، وأعلام CLI) واختبار `repair_request_and_try_fix_tools` في `tests/mcp.rs`.

## ما الجديد في v0.31.0

- **وضع المشروع (لغات مختلطة)**: `qantara build <dir> -o <outdir>` (و`qantara project <dir>`) يحوّل مجلد فيه Python وJavaScript/TypeScript وGo لـcrate واحد بـ Rust: `Cargo.toml` (edition 2021، بدون تبعيات) + `src/main.rs` بينادي نقطة دخول كل module بترتيب مسار الملف + `src/<lang>/<module>.rs` بأسماء modules آمنة ومتفرّدة + `report.json` بحالة كل ملف (`converted`/`skipped`/`error`) وأسباب التخطي وملخص بالأعداد.
- **أخطاء الملفات**: strict افتراضيًا (الملف `error` + خروج بكود 1 وباقي الـcrate يتكتب)، و`--lenient` يعمل stub فيه `panic!` للملف الفاشل. الملفات غير المدعومة (`.dart`/`.html`/`.css`/`.json`/`.md`...) بتتسجّل `skipped` بسبب واضح مش error.
- **اختبارات**: `tests/project.rs` (مشروع مختلط Python+JS+Go، التحقق من الشجرة و`report.json`، تصريف الـcrate بـ`cargo build` وتشغيله والتأكد من ترتيب المخرجات، strict/lenient، تنقية وتفريد أسماء الـmodules) + README (قسم «وضع المشروع (لغات مختلطة)») وCHANGELOG وCargo.toml/Cargo.lock إلى 0.31.0.

## ما الجديد في v0.30.0

- **توسيع QVal**: معاملات الدوال بتتحوّل لـ`QVal` لو مواضع الاستدعاء بتمرّر أنواع بدائية مختلفة، والدوال بترجّع `QVal` لو تعبيرات الرجوع مختلطة، والقوائم المختلطة من الأنواع البدائية بقت `Vec<QVal>` مع `for` عليها و`len()` والفهرسة وعمليات القوائم، مع الحفاظ على أخطاء صارمة لاختلاط الأنواع غير البدائية. QVal بيشيل `Int/Float/Str/Bool` بس.
- **stdlib جزء 3**: `re.match/fullmatch/search` مع فلاج `re.IGNORECASE`/`re.I` (ASCII) و`re.escape`، `textwrap.dedent`، `datetime.now()` و`date.replace(year=, month=, day=)`، `collections.namedtuple` أساسي (حقول، فهرسة ثابتة وديناميكية، `_asdict`)، `@lru_cache` بميمو حقيقي عبر HashMap لمعاملات int/str/bool، `itertools.product(repeat=)` و`itertools.pairwise`، و`math.dist` و`math.radians/degrees` و`math.log(x, base)`.
- **اختبارات**: 6 fixtures جديدة (88_qval_params، 89_regex_flags، 90_datetime3، 91_lru_cache، 92_itertools4، 93_namedtuple) — الإجمالي 93 Python + 22 JS + 10 TS + 16 Go — مع تحديث `tests/golden/INDEX.md`، وتحديث README وCHANGELOG وCargo.toml/Cargo.lock إلى 0.30.0.

## ما الجديد في v0.29.0

- **Go: قيم رجوع متعددة و`error`**: `func f() (int, int)` و`func g() (int, error)` بقوا شغالين (`return a, b`، `return 0, nil`، `return 0, errors.New("msg")`، `a, b := f()`، `v, err := g()`، `_, err := g()`، `a, b = f()`، `return f()`)، و`error` بيتحوّل لـ`String` فالفاضي معناه `nil` مع `err == nil`/`err != nil` و`err.Error()` و`fmt.Println(err)`، و`strconv.Atoi`/`ParseInt`/`ParseFloat` رجّعوا `(قيمة, error)` زي Go.
- **`defer`**: بيتنفّذ عند خروج الدالة بترتيب LIFO مع كل `return` وفي آخر الجسم.
- **مكتبات إضافية**: `sort.Ints`/`sort.Strings`/`slices.Sort`/`slices.Contains`/`slices.Index`، `strings.LastIndex`/`TrimPrefix`/`TrimSuffix`/`ToTitle`، `strconv.FormatInt`/`ParseInt(s, base, 64)`، `math.Mod`/`math.Inf`، `copy`، `os.Args`/`os.Exit`، و`errors.New`/`fmt.Errorf`.
- **تحويلات**: `[]byte(s)` و`string(bytes)` و`string(rune)` و`rune(n)`، وإنشاء الأخطاء، وترتيب مفاتيح الخرائط حتمي في الـRust المولّد (`range` بيزور المفاتيح المرتّبة).
- **اختبارات**: 5 fixtures جديدة في `fixtures_go/` (`12_multireturn_error`، `13_defer`، `14_sort_strings`، `15_conversions`، `16_os` — الإجمالي 16) بتتقارن بالبايت مع `go run`، + `tests/go.rs` محدّث، وREADME وCargo.toml/Cargo.lock إلى 0.29.0.

## ما الجديد في v0.28.0

- **الواجهة الثالثة: Go (نطاق معلن) → Rust** — `src/go/` كامل من الصفر (lexer بفاصلة منقوطة تلقائية، parser، AST، codegen بأنواع Rust حقيقية): `package main`، `func`/`var`/`:=`/`const`، `int/int64/float64/string/bool/rune`، `if`/`for`/`range`/`switch` (بالقيمة أو بدونها)، `fmt.Println/Printf/Sprintf` (بـ`%d %s %f %v %t %q %c` والعرض)، الشرائح و`append`/`len`/`make`/التقطيع، الخرائط و`delete`/`v, ok :=`، `strings.*` و`strconv.*` و`math.*`، والأصناف مع طرق value/pointer receiver.
- **CLI**: اكتشاف `.go` تلقائيًا و`--lang go` (مع stdin)، `--check`، تشخيصات `line:col` وJSON diagnostics.
- **MCP**: `convert`/`check`/`verify` بقوا يقبلوا `go`، و`verify` يقارن مع `go run` ويتخطى بملاحظة `go_compare` لو `go` مش موجود.
- **اختبارات**: 11 fixtures في `fixtures_go/` بتتقارن بالبايت مع `go run` + `tests/go.rs`، وREADME (قسم Go) وCargo.toml/Cargo.lock إلى 0.28.0.

## ما الجديد في v0.27.0

- **JavaScript/TypeScript: إغلاق فجوات v0.25/v0.26** — getters/setters في الأصناف والكائنات (minimal)، `instanceof`، `typeof`، `delete obj.k`، `for..in`، `do..while`، bitwise `& | ^ ~ << >> >>>` بقواعد 32-bit بتاعة JS، و`function` expressions (`const f = function(a){...}`).
- **closures بالمرجع**: المتغيرات الملتقطة بقت `Rc<RefCell<JsVal>>`، فالإسناد لمتغير خارجي جوه closure بيظهر برّه (`total += n`، `value++`، counters).
- **معاملات**: تفكيك المعاملات `({a, b}) => ...` والافتراضية `(a = 1) => ...` للدوال والأسهم والـmethods.
- **دوال وأساليب**: `Object.keys/values/entries/assign`، `Array.from`، `arr.splice`، `Number.isInteger`، `String(x)`، و`toString(radix)` للأعمار الصحيحة، ورفض واضح لـ `Math.random` عشان الحتمية.
- **اختبارات**: 6 fixtures جديدة في `fixtures_js/` (`17`..`22` — الإجمالي 22) و2 في `fixtures_ts/` (`09_closures_params`، `10_classes_bitwise` — الإجمالي 10) + تحديث `tests/js.rs` و`tests/ts.rs`، وCargo.toml/Cargo.lock إلى 0.27.0.

## ما الجديد في v0.26.0

- **واجهة TypeScript** — نفس واجهة JavaScript في `src/js/` بقت تقبل `.ts`/`.mts` و`--lang ts`: قراءة الأنواع وتجاهلها (متغيرات، معاملات، أنواع رجوع، interfaces، type aliases، `as`، `!`، generics في الأنواع، `public/private/readonly`، `implements`، `catch (e: unknown)`)، و`enum` نصي/رقمي بيتحوّل لـ`const` object.
- **CLI**: اكتشاف `.ts`/`.mts`، و`--lang ts` (شغال مع stdin)، و`--check` و`--json-diagnostics` للـTypeScript.
- **MCP**: `convert`/`check`/`verify` بقوا يقبلوا ملفات و`lang: "ts"`؛ و`verify` بيقارن مع `node` على نسخة JavaScript بعد مسح الأنواع (`strip_types`) ولو مش ممكن بيتخطى المقارنة بملاحظة `node_compare` واضحة.
- **`src/js/js_emit.rs`**: مُصدّر JavaScript نقي من الـAST (يستخدمه `strip_types` للاختبارات و`verify`).
- **اختبارات**: 8 fixtures جديدة في `fixtures_ts/` + `tests/ts.rs` (مقارنة مع `node` على نسخة مسح الأنواع)، وCargo.toml/Cargo.lock إلى 0.26.0.

## ما الجديد في v0.25.0

- **JavaScript: closures ودوال أعلى-رتبة** — دوال السهم بقت قيم `JsVal::Fn` بجدول دوال وenv ملتقط، و`map/filter/reduce/forEach/find/findIndex/some/every/sort(compareFn)` شغالين، و`const f = x => x + offset` و`makeAdder(7)(3)`.
- **أصناف**: `class` مع `constructor` وmethods وحقول و`new` و`this` و`static` و`extends` بسيط، والكائنات `Rc<RefCell<..>>`.
- **تحكم**: `switch/case/default` بـfallthrough، ternary، `throw`/`try/catch/finally` مع `return` جواها.
- **تفكيك وspread وrest وJSON**: `const [a, b] = arr`، `const { x, y: z } = obj`، `[...arr, x]`، `{...obj, k: v}`، `f(...args)`، `...rest`، `JSON.stringify/parse`.
- **اختبارات**: 6 fixtures جديدة (`11`..`16`) — الإجمالي 16 fixture + تحديث `tests/js.rs`، وCargo.toml/Cargo.lock إلى 0.25.0.

## ما الجديد في v0.24.0

- **الواجهة الثانية: JavaScript (نطاق معلن) → Rust** — قسم كامل فوق: الـlexer/parser/codegen في `src/js/`، runtime `JsVal` ديناميكي يطابق Node في الطباعة والحساب، `--lang js|py` واكتشاف تلقائي من `.js`/`.mjs`، تشخيصات `line:col`، ودعم `.js` في أدوات MCP، و10 fixtures في `fixtures_js/` + `tests/js.rs` يقارن stdout مع `node`.

سجل التغييرات الكامل لكل الإصدارات في `CHANGELOG.md`، وتفاصيل كل إصدار أقدم في وسمه على GitHub (Tags/Releases).


## ربط الموديولات في وضع المشروع (v0.36.0)

في `qantara build` الملفات بقت بتربط على مستوى نفس اللغة:

- **بايثون**: `from .a import add` و`import a` → نداء مباشر `crate::py::a::add(...)` والدالة في a بقت `pub fn`؛ الاستيراد النسبي والحِزم (`pkg.mod`) مدعوم؛ الدوال ذات القيم الافتراضية أو `*args/**kwargs` أو أنواع رجوع غير بسيطة (غير int/float/bool/str/بدون قيمة رجوع) بتتسجل `stub` بسبب واضح. كلاسات وثوابت بايثون المستوردة بين الملفات لسه مش مربوطة (`stub` معلنة) والسلوك القديم (فشل أو panic stub في الوضع المتسامح) شغال زي ما هو.
- **Go**: الملفات اللي في نفس المجلد ونفس الـpackage بتشوف دوال بعض؛ الأنواع المدعومة في الربط: `int`/`int64`→i64، `float64`، `string`، `bool`؛ الأنواع المركبة/multiple returns بتتسجل `stub`.
- **JS/TS**: `export` بيتشال تلقائيًا في وضع المشروع، و`import { f } from './a.js'` بتربط بـ`__f_N` في الموديول الهدف مع runtime مشترك `src/js/rt.rs` أو `src/ts/rt.rs`؛ `require`/`import * as ns` وdefault export لسه `stub` معلنة. الدوال اللي بتعتمد على متغيرات عليا مش بتترّبط.
- **report.json**: `"links": [{"from_file","to_file","symbol","status":"linked"|"stub","reason"}]`، وأي استيراد غير محلول بيطلع تحذير على stderr.
- **ترتيب التشغيل**: `__qantara_entry` لموديولات بايثون بتتنادى بترتيب الاعتماد (المستورَد الأول)، وغيرها بترتيب المسار.

## النداءات بين اللغات (v0.37.0)

وضع المشروع (`qantara build`) بقى بيربط الدوال بين اللغات في نفس الـcrate، مش بس بين ملفات نفس اللغة. الأنواع المسموحة في التوقيع هي البدائيات بس: `int`/`float`/`str`/`bool` في Python، `number`/`string`/`boolean` في JS/TS، و`int`/`float64`/`string`/`bool` في Go. أي توقيع فيه `list` أو `dict` أو كائن أو غيرها بيتسجل `stub` في `report.json` بسبب `cross-language non-primitive signature` من غير ما يوقف الترجمة.

الاتجاهات المدعومة:
- **JS/TS ← Python**: `import { add } from './a.py'` بينده دالة Python اللي في `a.py` من خلال adapter بيحوّل `JsVal` للبدائيات والعكس؛ رقم عشري مش صحيح أو قيمة غلط أو `null`/`undefined` بتعمل panic باسم الدالة.
- **Python ← JS/TS**: `from mod import double` بيدوّر على `mod.py` الأول، وبعدها `mod.js`/`mod.ts`؛ لو الاتنين موجودين بيتسجل `stub` بسبب `ambiguous cross-language import`. النداء بيروح لـdispatch الـJS مع تحويل للبدائيات.
- **Go ← Python**: تعليق `// qantara:python "./a.py"` فوق الملف بيخلي دوال Python العلوية قابلة للنداء من Go كأنها دوال Go عادية بنفس البدائيات.

مثال:
```python
# a.py
def add(a: int, b: int) -> int:
    return a + b
```
```js
// b.js
import { add } from './a.py';
console.log(add(10, 20)); // 30
```
```python
# main.py
from mod import double
print(double(21)) # 42
```
```go
// main.go
package main
import "fmt"
// qantara:python "./a.py"
func main() { fmt.Println(add(20, 22)) } // 42
```

تقرير `report.json` بقى كل عنصر في `links` فيه `from_lang` و`to_lang` جنب `from_file`/`to_file`/`symbol`/`status`/`reason`.

الحدود: البدائيات فقط؛ الدوال اللي فيها defaults أو `*args`/`**kwargs` أو ترجع أكتر من قيمة أو تستخدم متغيرات علوية متغيرة (في JS) بتبقى stubs. النداءات بين اللغات متزامنة (بدون async) وبتشتغل داخل نفس الـcrate الـstd-only.



## ما الجديد في v0.44.0
- تغطية أوسع لجزء Python في TheAlgorithms: 1608 ملف متحوّل بلا أخطاء/ستابس ملفّية، و101 روابط linked من 163، وcargo check بصفر أخطاء.
- إصلاحات parser/lexer لـ`except A, B:` و`async` و`@` والفواصل في الشرائح المتعددة والـmatch المتقدم وf-string ذي الـtuple وأعداد i64 الكبيرة برسالة واضحة.
- إصلاحات أنواع وتوليد: تحويلات int↔float، `**kwargs` كخريطة، ثوابت الموديول، `random.randrange`، `math.asin/...`، `sys.maxsize`، `in` على tuple، وإسناد الفهرس المتداخل.

## backend مباشر: WASM (v0.45.0)

`qantara emit-wasm <file.py> -o out.wasm` يبني ملف WebAssembly (WASI) مستقل مباشرة من شجرة Python المحلّلة — من غير مصدر Rust ولا rustc. ونفس الشيء من الأمر الرئيسي:

```bash
qantara emit-wasm fixtures_wasm/02_fib.py -o fib.wasm
node scripts/wasm_run.js fib.wasm      # أو wasmtime fib.wasm
qantara fixtures_wasm/01_arith.py --target wasm -o arith.wasm
```

الموديول بيصدّر `_start` (نقطة التشغيل) و`memory`، وبيستورد `wasi_snapshot_preview1.fd_write` للطباعة.

**التمثيل**: كل القيم i64 موسومة — int بعمق 61 بت (`n << 3`، المدى ±2^60)، bool، None، float (مؤشر لـ f64)، str (مؤشر لـ [طول + بايتات])، list (مؤشر لـ [طول، سعة، بيانات])؛ مع bump allocator في الذاكرة الخطية ينمو بـ `memory.grow`.

**المدعوم**:
- حرفيات int/float/str/bool/None، المتغيرات والعوامات العلوية، الدوال والاستدعاء الذاتي (recursion).
- الحساب: `+ - * / // % **` بدلالات بايثون (// و% نحو الأرضية، والقسمة على صفر trap)، والمقارنات، و`and/or/not` بقيمة الطرف مع short-circuit.
- الجمل: if/elif/else، while، for range بخطوة، for على القوائم، break/continue، return.
- الدوال المدمجة: `print()` (مسافات بين الوسائط وسطر جديد)، `str()`، `int()`، `float()`، `len()`، `abs()`، `bool()`.
- نصوص: `+` و`==`/`<` ومقارنة و`len` وf-strings (بدون مواصفات تنسيق).
- قوائم: حرفية، `append`، فهرسة (بالسالب)، إسناد عنصر، `len`، `for v in xs`، طباعة.
- طباعة float مطابقة لـ `repr` في بايثون (أقصر تمثيل يعيد نفس الـf64: `0.1 + 0.2` → `0.30000000000000004`).

**الحدود (كلها برسالة رفض واضحة)**:
- Python فقط حاليًا؛ JS/TS/Go مرفوضة (`the WASM backend only supports Python for now`).
- غير مدعوم بعد: import/المكتبات القياسية، الكلاسات، try/except، with، match، yield/generators، lambda، comprehensions، dict/tuple/set، الشرائح، مواصفات f-string (`{x:.2f}`)، الطرق غير `list.append`، الوسائط الافتراضية و`*args`/`**kwargs`، تعريف الدوال المتداخلة.
- الأعداد خارج ±2^60 مرفوضة وقت الترجمة، والحساب يلتف عند التجاوز (مش bigint).
- طباعة قائمة نصوص تحط علامات اقتباس مفردة زي بايثون (بدون هروب للاقتباس الداخلي).
- القسمة على صفر trap (RuntimeError في WASM) مش استثناء قابل للصيد، ومفيش `input()`/ملفات/شبكة.

**الاختبارات**: `tests/wasm.rs` يولّد `.wasm` لكل برنامج في `fixtures_wasm/` (9 fixtures: حساب، فيبوناتشي، حلقات، fizzbuzz، نصوص، منطق بولي، تنسيق طباعة، أعداد أولية، قوائم) ويشغّله بـ node عبر `scripts/wasm_run.js` ويقارن الناتج بسطر مع `python3`.

**ما بعده**: backend لـ x86-64 asm ثم ARM64 asm مباشرة من نفس IR، وتوسيع تغطية WASM (نصوص أكثر، dicts، استثناءات).


## backend مباشر: x86-64 (v0.46.0)

`qantara emit-asm <file.py> -o out.s` يبني ملف تجميع x86-64 (GNU as، صيغة AT&T) لينكس مباشرة من شجرة Python المحلّلة — من غير مصدر Rust ولا rustc ولا libc. ونفس الشيء من الأمر الرئيسي:

```bash
qantara emit-asm fixtures_wasm/02_fib.py -o fib.s
cc -nostdlib -static -o fib fib.s && ./fib
qantara fixtures_wasm/01_arith.py --target asm -o arith.s
qantara emit-asm fixtures_wasm/01_arith.py --arch x86_64 -o arith.s
```

**التمثيل والـruntime**: نفس تمثيل WASM بالظبط — كل قيمة i64 موسومة: int بعمق 61 بت (`n << 3`، المدى ±2^60)، bool، None، float (مؤشر لـ f64)، str (مؤشر لـ [طول u32 + بايتات])، list (مؤشر لـ [طول، سعة، بيانات]). الـruntime هو نفس مصدر `src/wasm/runtime.rs` المكتوب بلغة Python الفرعية الدنيا (raw-int) وبيتجمّع مع البرنامج؛ الـintrinsics (`wasm_load8/store8/load32/store32/load64/store64/memsize/memgrow/fd_write` وعمليات الـfloat) بتتولّد كتعليمات x86-64 أصلية. منطقة ذاكرة 256 ميجا بتتحجز بـ`mmap` (bump allocator)، و`print()` بيستخدم syscall `write` على fd 1 والخروج بـ`exit_group` (trap القسمة على صفر يخرج بكود 1).

**المدعوم**: نفس نطاق backend الـWASM:
- حرفيات int/float/str/bool/None، المتغيرات والعوامات العلوية، الدوال والاستدعاء الذاتي (recursion).
- الحساب: `+ - * / // % **` بدلالات بايثون (// و% نحو الأرضية)، المقارنات، و`and/or/not` بقيمة الطرف مع short-circuit.
- الجمل: if/elif/else، while، for range بخطوة، for على القوائم، break/continue، return.
- الدوال المدمجة: `print()` (مسافات وسطر جديد)، `str()`، `int()`، `float()`، `len()`، `abs()`، `bool()`.
- نصوص: `+` و`==`/`<` ومقارنة و`len` وf-strings (بدون مواصفات تنسيق).
- قوائم: حرفية، `append`، فهرسة (بالسالب)، إسناد عنصر، `len`، `for v in xs`، طباعة.
- طباعة float مطابقة لـ`repr` في بايثون (نفس خوارزمية أقصر تمثيل round-trip: `0.1 + 0.2` ← `0.30000000000000004`).

**الحدود (كلها برسالة رفض واضحة)**:
- Python فقط حاليًا؛ JS/TS/Go مرفوضة، و`--arch` غير `x86_64` مرفوض (`ARM64` جاي).
- غير مدعوم بعد: import/المكتبات القياسية، الكلاسات، try/except، with، match، yield/generators، lambda، comprehensions، dict/tuple/set، الشرائح، مواصفات f-string (`{x:.2f}`)، الطرق غير `list.append`، الوسائط الافتراضية و`*args`/`**kwargs`، تعريف الدوال المتداخلة.
- الأعداد خارج ±2^60 مرفوضة وقت الترجمة، والحساب يلتف عند التجاوز (مش bigint).
- القسمة على صفر trap (خروج بكود غير صفري) مش استثناء قابل للصيد، ومفيش `input()`/ملفات/شبكة.
- المخرج لينكس x86-64 فقط (System V، بدون libc)؛ التجميع بـ`cc -nostdlib -static` أو `as`+`ld`.

**الاختبارات**: `tests/asm.rs` يولّد `.s` لكل برنامج في `fixtures_wasm/` (نفس الـ9 fixtures: حساب، فيبوناتشي، حلقات، fizzbuzz، نصوص، منطق بولي، تنسيق طباعة، أعداد أولية، قوائم) ويتجمّع بـ`cc -nostdlib -static` ويتشغّل native على ubuntu runner ويقارن الناتج بالبايت مع `python3`، زائد اختبار trap القسمة على صفر (خروج غير صفري)، ورفض الميزات غير المدعومة، واختبارات CLI (`emit-asm`، `--target asm`، `--arch x86_64`).

**ما بعده**: ARM64 asm (اختبار بـqemu على CI) وتوسيع تغطية الـbackends (نصوص أكثر، dicts، استثناءات).


## backend مباشر: ARM64 (v0.47.0)

`qantara emit-asm <file.py> -o out.s --arch arm64` يبني ملف تجميع AArch64 (GNU as) لينكس مباشرة من شجرة Python المحلّلة — من غير مصدر Rust ولا rustc ولا libc. ونفس الشيء من الأمر الرئيسي:

```bash
qantara emit-asm fixtures_wasm/02_fib.py --arch arm64 -o fib.s
aarch64-linux-gnu-gcc -nostdlib -static -o fib fib.s && qemu-aarch64 fib
qantara fixtures_wasm/01_arith.py --target asm --arch arm64 -o arith.s
qantara emit-asm fixtures_wasm/01_arith.py --arch aarch64 -o arith.s   # نفس الشيء (alias)
```

**التمثيل والـruntime**: نفس تمثيل WASM/x86-64 بالظبط — كل قيمة i64 موسومة: int بعمق 61 بت (`n << 3`، المدى ±2^60)، bool، None، float (مؤشر لـ f64)، str (مؤشر لـ [طول u32 + بايتات])، list (مؤشر لـ [طول، سعة، بيانات]). الـruntime هو نفس مصدر `src/wasm/runtime.rs` (raw-int) وبيتجمّع مع البرنامج كدوال AArch64؛ الـintrinsics (`wasm_load8/store8/load32/load32s/store32/load64/store64/memsize/memgrow/fd_write` وعمليات الـfloat بما فيها `f_bits_hi/lo`) بتتولّد تعليمات AArch64 أصلية: ذاكرة 256 ميجا بـ`mmap` (رقم syscall 222، القاعدة في `x21`)، `print()` عبر `write` (64) والخروج عبر `exit_group` (94) بـ`svc #0`، وbump allocator، وطباعة float المطابقة لـ`repr` بنفس الخوارزمية.

**اصطلاح الاستدعاء والـregisters**: الوسائط بتتضغط على الـstack بـ16 بايت لكل وسيط (الأول أعمق)، النتيجة في `x0`، إطار الدالة `x29/x30` وخانات المتغيرات من `x19`، وقاعدة الذاكرة `x21` (لا تُكتب خارج `_start`)؛ الأقفاص والـlabels فريدة، وكل الدوال بتحافظ على السجلات المحفوظة.

**المدعوم**: نفس نطاق backend الـx86-64/WASM بالظبط:
- حرفيات int/float/str/bool/None، المتغيرات والعوامات العلوية، الدوال والاستدعاء الذاتي (recursion).
- الحساب: `+ - * / // % **` بدلالات بايثون (// و% نحو الأرضية)، المقارنات، و`and/or/not` بقيمة الطرف مع short-circuit.
- الجمل: if/elif/else، while، for range بخطوة، for على القوائم، break/continue، return.
- الدوال المدمجة: `print()`، `str()`، `int()`، `float()`، `len()`، `abs()`، `bool()`.
- نصوص: `+`، `==`/`<`/مقارنات، `len`، f-strings بدون مواصفات تنسيق.
- قوائم: حرفية، `append`، فهرسة (بالسالب)، إسناد عنصر، `len`، `for v in xs`، طباعة.

**الحدود (كلها برسالة رفض واضحة)**:
- Python فقط حاليًا؛ JS/TS/Go مرفوضة، و`--arch` غير `x86_64`/`arm64` مرفوض.
- غير مدعوم بعد: import/المكتبات القياسية، الكلاسات، try/except، with، match، yield/generators، lambda، comprehensions، dict/tuple/set، الشرائح، مواصفات f-string (`{x:.2f}`)، الطرق غير `list.append`، الوسائط الافتراضية و`*args`/`**kwargs`، تعريف الدوال المتداخلة.
- الأعداد خارج ±2^60 مرفوضة وقت الترجمة، والحساب يلتف عند التجاوز (مش bigint).
- القسمة على صفر trap (خروج بكود غير صفري) مش استثناء قابل للصيد، ومفيش `input()`/ملفات/شبكة.
- المخرج لينكس ARM64 (AArch64) فقط؛ التجميع بـ`aarch64-linux-gnu-gcc -nostdlib -static` أو `as`+`ld` من binutils AArch64، والتشغيل على ARM64 أو `qemu-aarch64`.

**الاختبارات**: `tests/asm_arm64.rs` (9 اختبارات) يولّد `.s` لكل برنامج في `fixtures_wasm/` (نفس الـ9 fixtures: حساب، فيبوناتشي، حلقات، fizzbuzz، نصوص، منطق بولي، تنسيق طباعة، أعداد أولية، قوائم)، يتجمّع بـ`aarch64-linux-gnu-gcc -nostdlib -static`، ويتشغّل تحت `qemu-aarch64`، ويقارن الناتج بالبايت مع `python3`؛ زائد اختبار trap القسمة على صفر (خروج غير صفري)، ورفض الميزات غير المدعومة، ونصوص/قوائم، واختبارات CLI (`emit-asm --arch arm64`، `--target asm --arch arm64`، `--arch aarch64`، رفض arch غير مدعوم). الاختبارات تتخطّى بلطف لو `aarch64-linux-gnu-gcc` أو `qemu-aarch64` مش موجودين، وCI (`.github/workflows/ci.yml`) بينزّل `gcc-aarch64-linux-gnu qemu-user` في خطوة الاختبار.

**ما بعده**: توسيع تغطية الـbackends المباشرة (dicts/tuples/exceptions)، أو أدوات MCP لـWASM/asm.
## دورة تجربة: تطبيق Flask (v0.50.0)

الدورة الجديدة: كل إصدار نجرّب فيه قنطرة على تطبيق بايثون حقيقي جديد غير المختبرين قبل كده (TheAlgorithms، ehsan-social، HTTPie)، نطلّع تقرير الفجوات، نصلّح أهمها، ونكرر. أول تطبيق في الدورة: قالب Flask + SQLite حقيقي تحت MIT (https://github.com/theneurocoder/flask-sqlite-app-factory-template) منسوخ في `tests/apps/flask_notes/` مع ملف ترخيص وملاحظة مصدر.

**أرقام `qantara build tests/apps/flask_notes --lenient`:**

| البند | النتيجة |
|---|---|
| متحوّل | 7 ملفات Python |
| متخطّى | 3 قوالب HTML + ملفَّي الترخيص |
| أخطاء | 0 |
| third_party | 1 (`dotenv`) — flask وclick بقوا مدعومين |
| الروابط | `register_routes` linked، و`create_app`/`get_connection`/`init_tables`/`init_db` stubs |
| `cargo check` للـcrate المولّد | بصفر أخطاء |

**شيم `flask` المدعوم (std فقط):**

```python
from flask import Flask, render_template_string, render_template, request, redirect, url_for

app = Flask(__name__)

@app.route("/")
def index():
    name = request.args.get("name", "world")
    return render_template_string("<h1>Hello {{ name }}</h1>", name=name)

@app.route("/go")
def go():
    return redirect(url_for("index"))

if __name__ == "__main__":
    app.run(host="127.0.0.1", port=5000)
```

- `Flask(__name__)`، و`@app.route("/x", methods=["GET","POST"])` / `@app.get` / `@app.post` على دوال علوية بدون بارامترات (المصدر بيتحوّل لـ`app.route(rule, methods, endpoint, fn)`).
- `render_template_string` و`render_template` باستبدال `{{ var }}` فقط (بدون شروط أو حلقات Jinja)؛ القالب يُدوَّر في المسار الحالي ثم `templates/` ثم `app/templates/`.
- `request.args.get(key, default)` و`request.form.get(key, default)` و`request.method` و`request.path`، و`request.args`/`request.form` كـdict.
- `redirect(url)` (رد 302 مع `Location`)، `url_for(endpoint, ...)` من جدول المسارات المسجّل (و`static` بـ`filename`)، و`flash(...)` بدون أثر.
- `app.run(host=..., port=..., debug=...)`: خادم HTTP بسيط على `std::net::TcpListener` (GET/HEAD/POST، body لـ form-urlencoded، 404، 500 لو الـhandler panic، `Connection: close`).

**مثال كامل:**

```bash
qantara app.py -o app.rs
rustc --edition=2021 app.rs -o app
./app & curl "http://127.0.0.1:5000/?name=qantara"
```

**الحدود والفجوات المتبقية من التطبيق (معلنة):** `app.config`/`current_app`/`from_object`، `@app.route` داخل دالة (مثل `register_routes(app)` — الشيم يغطي الدوال العلوية فقط)، الوسائط الافتراضية `None`، `with app.app_context()`، `app.cli.add_command`، قوالب Jinja بـ`{% extends %}`/`{% for %}`/`get_flashed_messages`، و`python-dotenv` (third-party).
