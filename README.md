# قنطرة (Qantara)

قنطرة = «جسر». أداة مكتوبة بـ Rust تحوّل كود Python إلى كود Rust، لنطاق معلن من اللغة، ومتحققة باختبارات تقارن ناتج التشغيل مع Python.

## الحالة

نسخة v0.3.0. التحويل يمر بثلاث مراحل:

1. تحليل Python إلى شجرة الكود (AST) — lexer + parser خاص بالأداة (بدون تبعيات خارجية)
2. استنتاج الأنواع وبناء بيئة الرموز (دوال، أصناف، ثوابت الأصناف، وحدات مستوردة)
3. توليد كود Rust مستقل، مع دوال مساعدة مدمجة في الملف الناتج (بدون crates خارجية)

الكود المولّد يعتمد على Rust القياسي فقط (`std`)، لذلك يمكن ترجمته بـ `rustc` مباشرة.

## الميزات المدعومة

| المجال | المدعوم |
|---|---|
| المتغيرات والأنواع | `int`, `float`, `str`, `bool`, tuples, lists, sets, dicts |
| العمليات | `+ - * / // % **`، `== != < <= > >=`، `and/or/not`، `in/not in`، `is None` |
| التحكم | `if/elif/else`، `while` مع `break/continue`، `for range(...)` بخطوة، `for` على القوائم/النصوص/المجموعات/القواميس/الطوابير |
| الدوال | `def` مع `return`، والأنواع تُستنتج من مواضع الاستدعاء |
| f-strings | `{expr}`، `{{ }}`، صيغة `:.Nf` و`:d` و`:s` |
| tuples | إنشاء، فهرسة ثابتة، فك تسلسل `a, b = ...`، `for k, v in ...` |
| lists | فهرسة موجبة/سالبة، إسناد عنصر، slicing `x[a:b:c]`، `append/pop/remove/extend/insert/sort/index/count/clear/copy/reverse`، `sort(key=lambda, reverse=)` |
| sets | `{1, 2}`، `set(xs)`، `add/remove/discard/clear/copy`، `in`، `len`، ترتيب ثابت |
| dicts | مفاتيح نص أو int، `d[k]`، `d[k] = v`، `keys/values/items/get/update/pop/clear/copy`، تكرار بترتيب مفاتيح مرتّب |
| نصوص | `upper/lower/replace/split/join/strip/lstrip/rstrip/startswith/endswith/count/find/isdigit/isalpha/isalnum/isspace/title/capitalize`، الجمع، التكرار `"ab" * 3`، الفهرسة والـ slicing |
| comprehensions | `[x * 2 for x in xs]` و`[x for x in xs if cond]` |
| lambda | مع `sorted(key=...)` و`list(map(...))` و`list(filter(...))` و`list.sort(key=...)` و`functools.reduce` |
| الأصناف | `class` مع `__init__`، خصائص `self.x`، طرق `&self`/`&mut self` تُستنتج تلقائيًا، وراثة بسلسلة بعمق 2+ مع `super().__init__(...)`، ثوابت على مستوى الصنف (`NAME = value` تُقرأ بـ `ClassName.NAME` أو `self.NAME`)، طرق تنادي طرقًا أخرى عبر `self`، `__str__`/`__repr__` تُستخدم في `print` و`str()` وf-strings، و`@staticmethod` (تُنادى بـ `ClassName.method()` أو عبر كائن)، مشاركة المرجع عبر `Rc<RefCell<...>>` |
| try/except | `try` مع عدة `except`، و`except ValueError as e:` / `except Exception as e:` (المتغير `e` نص فيه رسالة الخطأ، و`Exception` يلتقط أي خطأ) |
| raise | `raise ValueError("...")` و`raise Exception("...")` (وأي اسم نوع استثناء آخر يُخزَّن كنص) |
| الملفات | `with open(path, "r"/"w"/"a") as f:` مع `read/readline/readlines/write/close` والتكرار على الأسطر |
| الموديولات | `import X` و`from X import Y` و`import X as Z` للمكتبات في الجدول أدناه، وأي استيراد آخر يرجع خطأ واضح |
| المشاريع المتعددة | `import mymod` و`from mymod import name` لملفات `.py` المحلية في نفس مجلد الملف الرئيسي (مع كشف الاستيراد الداكن)، و`if __name__ == "__main__":` (الكود داخله يُنفَّذ في الملف الرئيسي ويُتجاهل في الموديولات المستوردة) |
| أخطاء واضحة | `input()`, `global`, `nonlocal`, `yield`, `finally`, تعدد الوراثة، وأي decorator غير `@staticmethod`، والقوائم/القواميس الفارغة تُرفض برسالة واضحة (مع رقم السطر حيث توفر) |

## جدول المكتبات القياسية

| Python | Rust المولّد |
|---|---|
| `math.sqrt/pow/floor/ceil/fabs/sin/cos/tan/log/exp` و`pi/e/tau` | دوال وثوابت `f64` القياسية |
| `random.random/randint/choice/shuffle/seed` | مولّد xorshift ببذرة ثابتة داخل الكود (نتائجه حتمية لكنها ليست نفس تسلسل Python) |
| `datetime.date/datetime/timedelta/now/today` + الخصائص و`strftime` والجمع والطرح | `QDate`/`QDateTime`/`QTimeDelta` بحساب تقويمي مدني (UTC) |
| `collections.Counter` | `HashMap<T, i64>` مع عدّاد افتراضي صفر و`most_common` |
| `collections.defaultdict(int/str/list/...)` | `HashMap` بقيمة افتراضية عند الفهرسة/`+=` |
| `collections.deque` | `VecDeque<T>` مع `append/appendleft/pop/popleft/extend` |
| `json.dumps/loads` | `QJson` مع محلّل ومُسلسِل مدمجين (كائنات، مصفوفات، نصوص، أرقام، بوليان، null) |
| `re.findall/search/match` | محرك regex بسيط مدمج: حروف، `.`، `* + ?`، `[...]` و`[^...]`، `\d \w \s`، `^ $`، بدائل `|` ومجموعات تجميع بدون التقاط |
| `sys.argv/exit` | `std::env::args` و`std::process::exit` مع تفريغ stdout |
| `os.getcwd/listdir/makedirs/remove` | دوال على `std::env`/`std::fs` (`makedirs` تدعم `exist_ok=True`) |
| `os.path.join/exists/basename/dirname/sep` | دوال مسارات على `std::path` |
| `itertools.chain/product` | دمج القوائم وحاصل الضرب الديكارتي (عنصرين) |
| `itertools.combinations(xs, r)` | توائم/ثلاثيات مرتّبة كـ tuples (`r = 2` أو `3` فقط) |
| `itertools.accumulate(xs)` | مجاميع تراكمية لعناصر رقمية |
| `functools.reduce(func, xs[, init])` | `func` دالة معرّفة في أعلى الملف بدالتين أو `lambda` بدالتين |
| `functools.partial(func, a)` | لدالة من معاملين: ترجع دالة جاهزة تأخذ المعامل الثاني |
| `pathlib.Path` | `QPath`: `read_text/write_text/exists/is_file/is_dir/mkdir(exist_ok=)/unlink/resolve`، خصائص `name/suffix/stem/parent`، والدمج بـ `p / "file"` و`str(p)` |
| `csv.reader/writer` | قراءة الملف كله كقائمة صفوف (`list[list[str]]`) وكتابة صفوف بعلامات اقتباس قياسية (سطر `\r\n`) |
| `time.sleep/time/monotonic/perf_counter` | `std::thread::sleep` و`SystemTime` كـ `f64` ثوانٍ |
| `statistics.mean/median/stdev` | دوال على قوائم الأرقام تُرجع `f64` (الانحراف المعياري للعيّنة) |
| `string.ascii_letters/digits/ascii_lowercase/ascii_uppercase/punctuation/whitespace/hexdigits` | نصوص ثابتة |

## المشاريع المتعددة والـ CLI

- لو الملف الرئيسي فيه `import helper` أو `from helper import add`، الأداة تقرأ `helper.py` من نفس المجلد وتدمج تعريفاته في نفس ملف Rust الناتج (بأسماء مثل `helper__add` لتجنب التعارض)، وتضع كود التهيئة العلوي للموديول قبل كود الملف الرئيسي.
- `if __name__ == "__main__":` يُنفَّذ في الملف الرئيسي فقط، ويُلغى في الموديولات المستوردة.
- ناتج `-o <file.rs>` دائمًا **ملف Rust واحد مدمج**؛ تمرير مجلد لـ `-o` مرفوض برسالة واضحة.
- `--check` يفحص الصياغة فقط (lexer + parser) ويطبع `ok` أو خطأ مع رقم السطر.
- `--version` و`--help` وقراءة Python من stdin عبر `-` كما هي.

```bash
cargo build --release
./target/release/qantara examples/multifile/main.py -o out.rs
rustc out.rs -o out && ./out
./target/release/qantara --check examples/prices.py
./target/release/qantara - -o out.rs < example.py
./target/release/qantara --version
./target/release/qantara --help
```

## أمثلة

أمثلة واقعية في `examples/` وكلها تُختبر تلقائيًا في CI مقابل Python:

- `examples/word_count.py`: عدّ الكلمات من ملف باستخدام `Counter` وf-strings
- `examples/inventory_report.py`: تقرير مخزون بأصناف `Item`/`Inventory` ووراثة/طرق
- `examples/json_config.py`: قراءة إعدادات JSON وكتابتها
- `examples/csv_pathlib.py`: كتابة وقراءة CSV بالـ `csv`، مسارات بـ `Path`، وإحصاءات بسيطة
- `examples/multifile/`: مشروع من عدة ملفات (`main.py` + `geometry.py` + `report.py`) يستخدم `import` و`from ... import` و`if __name__ == "__main__":`

## الاختبارات

```bash
cargo test
```

- `fixtures_match_python`: يترجم كل ملف في `fixtures/` ثم يشغّل نسخة Python والأصل ويقارن الناتج (لازم يتطابق).
- `multifile_fixtures_match_python`: نفس المقارنة لمشاريع `fixtures/<اسم>/main.py` متعددة الملفات.
- `examples_match_python` و`multifile_examples_match_python`: نفس الشيء مع `examples/`.
- اختبارات CLI: `--version`، `--help`، stdin، `--check` (نجاح وخطأ برقم السطر).
- اختبارات رفض الأكواد خارج النطاق برسائل واضحة.

## القيود (بصراحة)

النطاق مدعوم ومعلن، وما خارجه يُرفض بخطأ واضح بدل توليد كود غير صالح. أبرز القيود الحالية:

- لا برنامج تفاعلي: `input()` مرفوض.
- لا مولّدات (`yield`) ولا `async` ولا `finally` ولا `assert` كعبارة.
- `raise` يتطلب اسم استثناء (لا `raise` عارية لإعادة الرمي)، و`except (A, B)` (أكثر من نوع في جملة) مرفوض؛ استخدم جمل `except` منفصلة.
- لا `enumerate` ولا `zip` ولا `min/max` على tuples ولا `sum` لمولّدات.
- لا قوائم أو قواميس فارغة (`[]`، `{}`) بدون عناصر لتحديد النوع.
- القواميس: المفاتيح نص أو int، والقيم نوع واحد، والطباعة المباشرة للقاموس مرفوضة؛ التكرار عبر `keys/values/items` مرتّب أبجديًا/رقميًا وليس بترتيب الإدراج مثل Python.
- `json.dumps` يرتّب مفاتيح الكائنات، ويحوّل النصوص غير ASCII إلى `\uXXXX` مثل Python.
- `regex` محرك بسيط: لا مجموعات التقاط (مجموعة واحدة فقط كتجميع)، ولا lookaround، ولا `{}` كميات.
- `random` بمولّد ثابت البذرة خاص بـ Rust، فالقيم تختلف عن Python رغم ثباتها.
- `datetime.now()`/`today()` تستخدم UTC وليس التوقيت المحلي.
- الأصناف: لا تعدد وراثة، ولا `@property` ولا decorators غير `@staticmethod`، وكل الحقول تُهيَّأ في `__init__`، و`super().method()` غير مدعوم (فقط `super().__init__()`).
- `@staticmethod` مدعوم للدوال البسيطة فقط، والأسماء تنادى عبر `ClassName.method()` أو عبر كائن.
- `try` لا يحتوي `return/break/continue`، والمتغيرات المُعدّلة داخله لازم تُعرَّف قبله؛ ورسالة `IndexError` العامة هي "index out of range".
- `with` يقبل `open()` فقط، والوضع نص حرفي r/w/a.
- `and/or` تنتج `bool` دائمًا وليست قيمة أحد الطرفين كما في Python.
- `sorted` للمفاتيح int/float/str فقط، و`lambda` تُدعم فقط ككوسيط مباشر لـ `sorted/map/filter/sort(key=)` و`reduce`.
- `functools.reduce/partial` يقبلان دوالًا معرّفة في أعلى الملف (أو `lambda` لـ reduce)، و`partial` لدالة من معاملين فقط.
- `statistics.mean/median` تُرجعان `f64` دائمًا (بينما Python قد تُرجع int للقوائم الصحيحة).
- `csv` بسيط: فاصل `,` واقتباس `"` فقط، بدون dialects أو تعليقات.
- `pathlib`: فقط الدوال والخصائص المذكورة أعلاه؛ لا `glob` ولا `iterdir` ولا فتح الملفات عبر `open(Path)` (استخدم `str(p)`).
- الاستيراد المحلي للملفات `.py` في نفس المجلد فقط؛ لا حِزم بمجلدات ولا مسارات مطلقة.
- طباعة كائن صنف تتطلب `__str__` أو `__repr__` يُرجعان نصًا.
- المتغيرات المعرّفة داخل الحلقة لا تتسرب خارجها (نطاق Rust)، والمتغيرات تُطبع قيمًا ولا تُشارك إلا الأصناف عبر مرجع.

## الترخيص

هذا المشروع مرخّص تحت **GNU Affero General Public License v3.0 (AGPL-3.0)** — النص الكامل في ملف `LICENSE`.

أي تعديل أو توزيع أو استخدام عبر الشبكة يجب أن يبقى تحت نفس الترخيص وأن يتيح الكود المصدري المعدّل. التفاصيل في `CONTRIBUTING.md`.
