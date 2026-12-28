# قنطرة (Qantara)

قنطرة = «جسر». أداة مكتوبة بـ Rust تحوّل كود Python إلى كود Rust، لنطاق معلن من اللغة، ومتحققة باختبارات تقارن ناتج التشغيل مع Python.

## الحالة

نسخة v0.2.0. التحويل يمر بثلاث مراحل:

1. تحليل Python إلى شجرة الكود (AST) — lexer + parser خاص بالأداة (بدون تبعيات خارجية)
2. استنتاج الأنواع وبناء بيئة الرموز (دوال، أصناف، وحدات مستوردة)
3. توليد كود Rust مستقل، مع دوال مساعدة مدمجة في الملف الناتج (بدون crates خارجية)

الكود المولّد يعتمد على Rust القياسي فقط (`std`)، لذلك يمكن ترجمته بـ `rustc` مباشرة.

## الميزات المدعومة

| المجال | المدعوم |
|---|---|
| المتغيرات والأنواع | `int`, `float`, `str`, `bool`, tuples, lists, sets, dicts |
| العمليات | `+ - * / // % **`، `== != < <= > >=`، `and/or/not`، `in/not in`، `is None` |
| التحكم | `if/elif/else`، `while` مع `break/continue`، `for range(...)` بخطوة، `for` على القوائم/النصوص/المجموعات/القواميس/الطوابير |
| الدوال | `def` مع `return`، والأنواع تُستنتج من مواضع الاستدعاء |
| f-strings | `{expr}`، `{{ }}`، `{{`/`}}` للهروب، صيغة `:.Nf` و`:d` و`:s` |
| tuples | إنشاء، فهرسة ثابتة، فك تسلسل `a, b = ...` و`x, y = y, x`، `for k, v in ...` |
| lists | فهرسة موجبة/سالبة، إسناد عنصر، slicing `x[a:b:c]`، `append/pop/remove/extend/insert/sort/index/count/clear/copy/reverse`، `sort(key=lambda, reverse=)` |
| sets | `{1, 2}`، `set(xs)`، `add/remove/discard/clear/copy`، `in`، `len`، ترتيب ثابت عند التكرار |
| dicts | مفاتيح نص أو int، `d[k]`، `d[k] = v`، `keys/values/items/get/update/pop/clear/copy`، التكرار بترتيب مفاتيح مرتّب |
| نصوص | `upper/lower/replace/split/join/strip/lstrip/rstrip/startswith/endswith/count/find/isdigit/isalpha/isalnum/isspace/title/capitalize`، الجمع، التكرار `"ab" * 3`، الفهرسة والـ slicing |
| comprehensions | `[x * 2 for x in xs]` و`[x for x in xs if cond]` (قوائم/نصوص/مجموعات/range) |
| lambda | مع `sorted(key=...)` و`list(map(...))` و`list(filter(...))` و`list.sort(key=...)` |
| الأصناف | `class` مع `__init__`، خصائص `self.x`، طرق `&self`/`&mut self` تُستنتج تلقائيًا، وراثة واحدة مع `super().__init__(...)`، مشاركة المرجع عبر `Rc<RefCell<...>>` |
| try/except | `try: ... except Exception: ...` (يلتقط أي panic) مع قيد أن المتغيرات المُعدّلة داخل try يجب تعريفها قبله |
| الملفات | `with open(path, "r"/"w"/"a") as f:` مع `read/readline/readlines/write/close` والتكرار على الأسطر |
| الموديولات | `import X` و`from X import Y` و`import X as Z` للمكتبات في الجدول أدناه، وأي استيراد آخر يرجع خطأ واضح |
| أخطاء واضحة | `input()`, `global`, `nonlocal`, `yield`, `raise`, `finally`, تعدد الوراثة، `enumerate`, `zip`, القوائم/القواميس الفارغة تُرفض برسالة واضحة |

## جدول المكتبات القياسية

| Python | Rust المولّد |
|---|---|
| `math.sqrt/pow/floor/ceil/fabs/sin/cos/tan/log/exp` و`pi/e/tau` | دوال وثوابت `f64` القياسية |
| `random.random/randint/choice/shuffle/seed` | مولّد xorshift ببذرة ثابتة داخل الكود (نتائجه حتمية لكنها ليست نفس تسلسل Python) |
| `datetime.date/datetime/timedelta/now/today` + الخصائص و`strftime` | `QDate`/`QDateTime`/`QTimeDelta` بحساب تقويمي مدني (UTC) |
| `collections.Counter` | `HashMap<T, i64>` مع عدّاد افتراضي صفر و`most_common` |
| `collections.defaultdict(int/str/list/...)` | `HashMap` بقيمة افتراضية عند الفهرسة/`+=` |
| `collections.deque` | `VecDeque<T>` مع `append/appendleft/pop/popleft/extend` |
| `json.dumps/loads` | `QJson` مع محلّل ومُسلسِل مدمجين (يدعم الكائنات والمصفوفات والنصوص والأرقام والبوليان وnull) |
| `re.findall/search/match` | محرك regex بسيط مدمج: حروف، `.`، `* + ?`، `[...]` و`[^...]`، `\d \w \s`، `^ $`، بدائل `|` ومجموعات تجميع بدون التقاط |
| `sys.argv/exit` | `std::env::args` و`std::process::exit` مع تفريغ stdout |
| `os.path.join/exists/basename/dirname` | دوال مسارات على `std::path` |
| `itertools.chain/product` | دمج القوائم وحاصل الضرب الديكارتي (عنصرين) |

## أمثلة

ثلاثة أمثلة واقعية في `examples/` وكلها تُختبر تلقائيًا في CI مقابل Python:

- `examples/word_count.py`: عدّ الكلمات من ملف باستخدام `Counter` وf-strings
- `examples/inventory_report.py`: تقرير مخزون بأصناف `Item`/`Inventory`
- `examples/json_config.py`: قراءة إعدادات JSON وكتابتها

```bash
cargo build --release
./target/release/qantara examples/prices.py            # اطبع كود Rust
./target/release/qantara examples/prices.py -o out.rs  # اكتب كود Rust في ملف
./target/release/qantara - -o out.rs < example.py      # اقرأ Python من stdin
./target/release/qantara --version
./target/release/qantara --help
rustc out.rs -o out && ./out
```

## الاختبارات

```bash
cargo test
```

اختبار `fixtures_match_python` يترجم كل ملف في `fixtures/` ثم:

1. يشغّل نسخة Python الأصلية
2. يجمع كود Rust الناتج بـ rustc ويشغّله
3. يقارن الناتجين — لازم يكونا متطابقين

واختبار `examples_match_python` يفعل نفس الشيء مع `examples/`. وهناك اختبارات للـ CLI ولرفض الأكواد خارج النطاق برسالة واضحة.

## القيود (بصراحة)

النطاق مدعوم ومعلن، وما خارجه يُرفض بخطأ واضح بدل توليد كود غير صالح. أبرز القيود الحالية:

- لا برنامج تفاعلي: `input()` مرفوض.
- لا مولّدات (`yield`) ولا `async` ولا `raise` ولا `finally`.
- لا `enumerate`, `zip`, ولا `min/max` على tuples.
- لا قوائم أو قواميس فارغة (`[]`, `{}`) بدون عناصر لتحديد النوع؛ استخدم `set()` بوسيط أو قائمة بعنصر واحد أو comprehension.
- القواميس: المفاتيح نص أو int، والقيم نوع واحد فقط، والطباعة المباشرة للقاموس مرفوضة (لأن ترتيب HashMap غير محدد)؛ التكرار عبر `keys/values/items` مرتّب أبجديًا/رقميًا وليس ترتيب الإدراج مثل Python.
- `json.dumps` يرتّب مفاتيح الكائنات (بينما Python يحافظ على ترتيب الإدراج)، ويحوّل النصوص غير ASCII إلى `\uXXXX` مثل Python.
- `regex` محرك بسيط: لا مجموعات التقاط (المجموعة تُستخدم للتجميع فقط)، ولا lookaround، ولا `{}` كميات، ولا أعلام.
- `random` يستخدم مولّدًا ثابت البذرة خاصًا بـ Rust، فالقيم تختلف عن Python رغم ثباتها.
- `datetime.now()`/`today()` تستخدم UTC وليس التوقيت المحلي.
- الأصناف: `__init__` يقبل فقط إسنادات `self.field = ...` و`super().__init__(...)`؛ لا إعدادات داخل if/loop، وكل الحقول يجب أن تُهيأ في `__init__`. لا `@property` ولا سمات ثابتة ولا طرق سحرية غير `__init__`.
- `try` يلتقط أي panic ولا يميز نوع الاستثناء، ولا يحتوي `return/break/continue`، والمتغيرات المعدلة داخله لازم تكون معرفة قبله.
- `with` يقبل `open()` فقط، والوضع نص حرفي r/w/a.
- `and/or` تنتج `bool` دائمًا وليست قيمة أحد الطرفين كما في Python.
- `sorted` للمفاتيح int/float/str فقط، و`lambda` تُدعم فقط كوسيط مباشر لـ `sorted/map/filter/sort(key=)`.
- فهرسة string ترجع نصًا من حرف واحد؛ slicing للنصوص يعمل على محارف Unicode.
- المتغيرات المعرّفة داخل الحلقة لا تتسرب خارجها مثل Python (نطاق Rust).
- لا استيراد لملفات محلية ولا حزم خارجية.

## الترخيص

هذا المشروع مرخّص تحت **GNU Affero General Public License v3.0 (AGPL-3.0)** — النص الكامل في ملف `LICENSE`.

أي تعديل أو توزيع أو استخدام عبر الشبكة يجب أن يبقى تحت نفس الترخيص وأن يتيح الكود المصدري المعدّل. التفاصيل في `CONTRIBUTING.md`.
