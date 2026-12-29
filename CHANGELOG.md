# سجل التغييرات — قنطرة (Qantara)

## v0.14.0 — 2026-12-29

- جدول رموز موحّد للمشروع كله (`src/symtab.rs`): يجمع تعريفات كل الموديولات المحلية (دالة/صنف/ثابت مع اسم الموديول والسطر والتوقيع)، ويحلّ الاستيرادات من خلاله (`import pkg.mod` و`from pkg.mod import name` والـ aliases)، ويكشف الاستيراد الدائري والتعريفات المكرّرة برسائل واضحة. `src/project_v2.rs` يستخدمه بدل الدمج المؤقّت لكل موديول، والمخرجات مطابقة بالبايت لكل الـfixtures والـgolden.
- تحويل متوازٍ لكل موديول عبر `std::thread` مع `--jobs N` (أو `-j N`؛ الافتراضي: عدد الأنوية بحد أقصى 8، و`--jobs 1` تسلسلي)، والنتائج تُجمع بترتيب المصدر فتظل المخرجات حتمية ومطابقة لـ`-j1` — مثبت باختبار على `fixtures/multifile` وعلى مشروع صناعي بـ200 موديول.
- كاش اختياري بمفتاح تجزئة المحتوى (FNV-1a 64) لكل موديول عبر `--cache-dir <dir>` أو `QANTARA_CACHE` (مطفأ افتراضيًا)؛ عند التطابق يُعاد استخدام الموديول المحوَّل بدون إعادة تحليله مع بقاء الناتج مطابقًا بالبايت. `--cache-stats` (أو `QANTARA_CACHE_STATS=1`) يطبع عدد الإصابات والغيابات.
- تجميع عدة أخطاء صياغة (`src/multierror.rs`): عند فشل التحليل الكامل يُقسَّم الملف إلى جمله العليا (مع مراعاة الإزاحة والأقواس) وتُحلَّل كل جملة على حدة، فتظهر حتى 20 خطأ في التشغيل الواحد بأكوادها وأرقام أسطرها (CLI يطبعها كلها ويخرج بخطأ)، وأي ملف فيه أخطاء لا يُولَّد له Rust جزئي.
- إصلاح اختبار HTTP غير المستقر في `tests/mcp.rs`: انتظار `/health` فعليًا قبل بدء الاختبار وإعادة محاولة الاتصال عند الرفض، وتشغيل الحالة كاملة مرتين.
- وثائق عربية: قسم «التوسّع والأداء» في README، وقياس زمني للمشروع الصناعي (‎-j1 مقابل التوازي) في `scripts/bench.sh`، وCargo.toml/Cargo.lock إلى 0.14.0.

## v0.13.0 — 2026-12-29

- اختيار الدوال المساعدة الحيّة: `src/codegen/helpers.rs` يقسّم `HELPERS` إلى عناصر ويحسب اعتمادياتها، والكود المولّد يضمّن فقط ما يستخدمه البرنامج مع إغلاق الاعتماديات (والـimpls الخاصة بالـtraits للأنواع المستخدٙمة وبنفس الترآباب).
- برنامج `print(1)` يولّد الآن ~3.1KB بدل ~81KB؛ اختبارات جديدة للصغر وغياب المساعدات غير المستخدٙمة وإدائية وخØªØ¨Ø§Ø±Ø§Øª Ø­ÙÙØ© ÙØ§Ø®ØªØ¨Ø§Ø±Ø§Øª ÙØ­Ø¯Ø©).
- ÙÙØ§Ø³ Ø£Ø¯Ø§Ø¡ ÙÙ CI: `scripts/bench.sh` Ù`bench/*.py` Ù job `bench` ÙÙ `ci.yml`Ø ÙØªØ§Ø¦Ø¬Ù ÙÙ `bench/RESULTS.md` ÙÙØ³Ù§ÙØ£Ø¯Ø§Ø¡Â» ÙÙ README.
- Cargo.toml ÙCargo.lock Ø¥ÙÙ 0.13.0.

## v0.12.0 â 2026-12-29

- Ø§ÙØ®Ø·ÙØ© Ø§ÙØ£ÙÙÙ ÙÙ Ø·Ø¨ÙØ© Ø§ÙØªÙÙÙ Ø§ÙÙØ³ÙØ· (IR) Ø¨ÙØ§ Ø£Ù ØªØºÙÙØ± ÙÙ Ø§ÙØ³ÙÙÙ: `src/ir/mod.rs` ÙÙÙ `IrExpr`/`IrStmt` Ø§ÙÙÙØªÙØ¨Ø© Ø§ÙØ£ÙÙØ§Ø¹ (ÙÙ Ø¹ÙØ¯Ø© ØªØ­Ù `Ty` Ø§ÙÙ­ÙÙÙ)Ø¹ Ø¨Ø¯ÙÙ `Legacy` ØµØ±ÙØ­ ÙØ£Ù Ø¨ÙØ§Ø¡ ÙØ³Ù Ø¹ÙÙ Ø§ÙÙ§Ø± Ø§ÙÙØ¯ÙÙ Ù`src/ir/lower.rs` Ø¨ÙØ­ÙÙÙ AST + ÙØªØ§Ø¦Ø¬ Ø§Ø³ØªÙØªØ§Ø¬ Ø§ÙØ£ÙÙØ§Ø¹ Ø¥ÙÙ IR.
- Ø§ÙØ³Ø§Ø± Ø§ÙØ¬Ø¯ÙØ¯ ÙÙ Ø§ÙØªÙÙÙØ¯ `src/codegen/ir_emit.rs`: Ø§ÙØ¬Ù Ø§ÙÙ¹ÙÙ­Ø§ÙÙÙØ§ (Ø¥Ø³ÙØ§Ø¯Ø ifØ whileØ for rangeØ returnØ break/continue/passØ Ø¬ÙÙØ© ØªØ¹Ø¨ÙØ±) ÙØ§ÙØªØ¹Ø¨ÙØ±Ø§Øª (Ø£Ø¹Ø¯Ø§Ø¯/ÙØµÙØµ/boolØ Ø£Ø³ÙØ Ø¹ÙÙÙØ§Øª Ø­Ø³Ø§Ø¨ÙØ© Ø±ÙÙØ©Ø Ø³Ø§ÙØ¨/notØ ÙÙØ§Ø¦ÙªÙØ¨ÙØ§Øª/ÙÙÙØ¹Ø§Øª/ÙÙØ§ÙØ³) ØªØªÙÙØ¯ Ù IRØ Ø§ÙØ¨Ø§ÙÙ (Ø§Ø³ØªØ¯Ø¹Ø§Ø¡Ø§ØªØ Ø®ØµØ§Ø¦ØµØ Ø´Ø±Ø§Ø¦Ø­Ø f-stringsØ Ø£ØµÙØ§ÙØ Ø§Ø³ØªØ«ÙØ§Ø¡Ø§ØªØ withØ matchØ for-inØ Ø§ÙÙÙØªØ¨Ø§Øª) Ø¨ÙØ±Ø¬Ø¹ ØªÙÙØ§Ø¦ÙÙØ§ ÙÙÙ§Ø± Ø§ÙÙØ¯ÙÙØ®ØªØ¨Ø§Ø±Ø§Øª ÙØ­Ø¯Ø© ÙÙØªØ­ÙÙÙ (Ø´ÙÙ IR Ù Ø§ÙØ£ÙÙØ§Ø¹ + Ø±Ø¬ÙØ¹ ÙØ¸ÙÙ ÙÙÙLegacy) ÙÙØ±Ø¬Ø§ØªØ·Ø§Ø¨ÙØ© Ø¨Ø§ÙØ¨Ø§ÙØª ÙÙÙ Ø§ÙÙfixtures ÙØ§ÙÙgolden.

## v0.11.0 â 2026-12-29

- Ø¥Ø¹Ø§Ø¯Ø© ÙÙÙÙØ© Ø¨ÙØ§ ØªØºÙÙØ± ÙÙ Ø§ÙØ³ÙÙÙ: ØªÙØ³ÙÙ/codegen.rs` Ø¥ÙÙ ÙØ­Ø¯Ø§Øª `src/codegen/{mod,runtime,expr,stmt,func,builtins,lib_std}.rs` (mod: Ø­Ø§ÙØ© `Gen` ÙÙÙØ·Ø© Ø§ÙØ¯Ø®ÙÙØ runtime: Ø§ÙØ¯ÙØ§Ù Ø§ÙÙ§Ø¹Ø¯Ø© Ø§ÙÙÙÙØ©Ø expr: Ø§ÙØªØ¹Ø¨ÙØ±Ø§ØªØ stmt: Ø§ÙØ¬ÙØ func: Ø§ÙØ¯ÙØ§Ù ÙØ§ÙØ£ØµÙØ§ÙØ builtins: Ø§ÙØ¯ÙØ§Ù Ø§ÙÙÙØ©Ø lib_std: Ø§ÙÙÙØªØ¨Ø§Øª Ø§ÙÙÙØ§Ø³ÙØ©).
- ØªÙØ³ÙÙ/types.rs` Ø¥ÙÙ ÙØ­Ø¯Ø§Øª `src/types/{mod,collect,expr,stdlib,classes}.rs` (mod: الأنواع الأساسية؛ collect: جمع البرنامج؛ expr: استنتاج أنواع التعبيرات؛ stdlib: المكتبات القياسية؛ classes: الأصناف والوراثة).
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

## v0.8.0 (2026-12-29) — تشخيصات أفضل وHTTP لـ MCP
- تشخيصات منظمة للأخطاء: ملف + سطر + عمود (1-based) + سطر الكود + مؤشر `^` + كود الخطأ (E001 صياغة، E010 ميزة غير مدعومة، E020 أنواع، E030 عام) + رسالة + سطر `help` مقترح، وتُطبع كبلوك مقروء في CLI.
- علم `--json-diagnostics` (و`--error-format json`) يطبع كل خطأ ككائن JSON واحد فيه `file`, `line`, `column`, `end_column`, `code`, `message`, `source_line`, `help`.
- نقل Streamable HTTP في `qantara-mcp`: علم `--http [addr:port]` (افتراضي `127.0.0.1:8765`) بـ `TcpListener` من std فقط: `POST /mcp` (JSON-RPC مفرد أو batch، رد JSON، 202 للإشعارات)، `GET /mcp` → 405، `OPTIONS` preflight، `GET /health` → ok، حد 2MB → 413.
- أمان HTTP: التحقق من `Origin` (localhost فقط إلا مع `QANTARA_MCP_ALLOW_ORIGIN` → 403)، وتوكن اختياري `QANTARA_MCP_TOKEN` عبر `Authorization: Bearer` أو `?token=` (401 بدونه).
- اختبارات ذهبية: `tests/golden/INDEX.md` فيه بصمة FNV-1a وطول stdout المتوقع لكل fixture، والاختبارات بتقارن ناتج Python وRust بالبصمة عشان أي انحراف في أي طرف يفشل.
- توثيق عربي في README لقسم «وضع HTTP (للربط بـ claude.ai وChatGPT والمتصفح)» وتحديث `docs/MCP.md`.

## v0.7.0 (2026-12-29) — مرحلة الصحة
- and/or ترجعان قيمة أحد الطرفين كما في Python (int/str/float/list/bool) مع تقييم قصير واستنتاج نوع الناتج — fixture 59_logic_values.
- حساب صحيح كله checked: الجمع/الطرح/الضرب/السالب/القيمة المطلقة/الأس/القسمة/القسمة الصحيحة/الباقي؛ التجاوز يرفع OverflowError قابلة للاصطياد وبنفس السلوك في debug وrelease.
- القسمة والباقي على صفر يرفعان ZeroDivisionError قابلة للاصطياد بدل انهيار Rust.
- رفض الأعداد الحرفية الأكبر من i64 برسالة واضحة وقت الترجمة.
- حساب منطقي على bool: True + 1 وTrue / 2 و-True وsum وغيرها — fixture 60_bool_arith.
- تقوية اختبارات المقارنة: رمز الخروج، fixtures/errors (تفشل في Python وRust مع تطابق stdout)، واختبار رفض العدد الحرفي الكبير.
- README: قسم «حدود التوافق» بالعربية.

## v0.6.0 (2026-12-29)
- خادم MCP (qantara-mcp) عبر stdio JSON-RPC 2.0 بأدوات convert/check/verify/version ومحلل JSON يدوي وتوثيق docs/MCP.md.

## v0.5.0 (2026-12-29)
- دوال مدمجة موسّعة (enumerate/zip/any/all/min/max/sorted key/sum/round/isinstance/chr/ord/repr/map/filter/range كقيمة).
- نصوص وحاويات أكثر (splitlines/zfill/format/% formatting، dict/set/tuple methods، defaultdict/deque كامل)، استثناءات مخصصة، csv DictReader/DictWriter، json indent، itertools موسّع، @lru_cache، pathlib glob/iterdir، date strftime.
- 58 fixture فردي وأمثلة إضافية.

## v0.4.0 (2026-12-29)
- حِزم محلية (import pkg.mod)، try/except/finally وraise عارية وexcept أنواع متعددة، super() و@property و__eq__، yield إلى Vec، مكتبات re/json/hashlib/base64/dataclass/argparse، ومخرجات --emit-dir.

## v0.3.0 (2026-12-29)
- مشاريع متعددة الملفات، وراثة أعمق، __str__/__repr__، ثوابت الصنف، @staticmethod، raise/except متعدد، مكتبات pathlib/csv/functools/time/statistics/string/itertools/os، --check مع أرقام الأسطر.

## v0.2.0 (2026-12-28)
- أصناف مع __init__ ووراثة، f-strings، tuples/sets/slicing/comprehensions/lambda، try/except، with open، مكتبات math/random/datetime/collections/json/re/sys/os.path/itertools و38 fixture.

## v0.1.0 (2026-12-28)
- الإصدار الأول: AST → Rust، and/or/not، in، //، **، range بخطوة، break/continue، نصوص وقوائم وقواميس أساسية، CLI و17 fixture.
