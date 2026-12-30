# قنطرة (Qantara)

قنطرة = «جسر». أداة مكتوبة بـ Rust تحوّل كود Python إلى كود Rust، لنطاق معلن من اللغة، ومتحققة باختبارات تقارن ناتج التشغيل مع Python.

## الحالة

نسخة v0.23.0. التحويل يمر بثلاث مراحل:

1. تحليل Python إلى شجرة الكود (AST) عبر lexer و parser خاصين بالأداة (بدون تبعيات خارجية)
2. استنتاج الأنواع وبناء بيئة الرموز (دوال، أصناف، ثوابت الأصناف، وحدات مستوردة، حزم محلية)
3. توليد كود Rust مستقل، مع دوال مساعدة مدمجة في الملف الناتج تُختار فقط الدوال التي يستخدمها البرنامج فعليًا (بدون crates خارجية)

الكود المولّد يعتمد على Rust القياسي فقط (`std`)، فيمكن ترجمته بـ `rustc` مباشرة أو تشغيله كمشروع Cargo عبر `--emit-dir`.

## بنية المشروع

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
| `src/codegen/func.rs` | توليد الأصناف من IR: البنية والمُنشئ والطرق والوراثة و`__super_*` بنفس المسار القديم |
| `src/codegen/builtins.rs` | الدوال المدمجة (`len`, `sorted`, `map`, ...) |
| `src/codegen/lib_std.rs` | استدعاءات وخصائص المكتبات القياسية |
| `src/codegen/runtime.rs` | الدوال المساعدة الثابتة المضمّنة في الكود المولّد |
| `src/codegen/helpers.rs` | اختيار الدوال المساعدة الحيّة: تحليل نص المكتبة المساعدة إلى عناصر وحساب إغلاق الاعتماديات وإخراج المستخدم فقط |
| `src/ir/mod.rs` | طبقة التمثيل الوسيط: عقد `IrExpr` و`IrStmt` المكتوبة الأنواع مع بديل `Legacy`؛ تغطي الآن النداءات والطرق والخصائص والفهرسة والشرائح والمقارنات وboolop وf-strings وlist comprehensions و`+=` و`for-in`، وجمل `Try` (مع `IrExceptHandler`) و`With` و`Match` (مع `IrMatchCase`) و`Raise` و`Assert`، والأصناف (`IrClassDef` مع `IrClassItem` و`IrMethod` و`IrParam`) والدوال (`IrFuncDef`) و`Yield` و`Lambda` |
| `src/ir/lower.rs` | تحويل AST → IR مع الأنواع المحلولة لكل عقدة (تعبيرات، إسناد، `+=`، شروط، حلقات range وfor-in، return، جمل نداء، try/except/else/finally، raise، assert، with open، match/case مع حراساتها، أصناف وطرق بأجسامها وdecorators وقيم افتراضية و*args/**kwargs، دوال علوية ومولّدات وyield، lambda) |
| `src/ir/opt.rs` | محسّن IR: طيّ الثوابت الحرفية وإزالة `if` الحرفي و`while False` والكود الميت (مستوى `basic`)، ويمشي داخل try/with/match/work على أجسامها وأجسام الطرق والدوال |
| `src/codegen/ir_emit.rs` | توليد Rust من IR (بما فيه try/with/match/raise/assert والأصناف والدوال والمولّدات وyield وlambda) مع رجوع تلقائي للمسار القديم لغير المدعوم (دوال محلية، with بوضع غير حرفي)، وناتج مطابق بالبايت للمسار القديم |
| `src/project.rs` | دمج المشاريع متعددة الملفات |
| `src/diag.rs` | التشخيصات المنظمة |
| `src/mcp.rs` و`src/http.rs` و`src/json.rs` | خادم MCP وHTTP |
| `src/bin/qantara_mcp.rs` | الملف التنفيذي لخادم MCP |
| `tests/` | اختبارات الـ fixtures والمقارنة مع Python والبصمات الذهبية |

## الميزات المدعومة

| المجال | المدعوم |
|---|---|
| المتغيرات والأنواع | `int`, `float`, `str`, `bool`, tuples, lists, sets, dicts |
| العمليات | `+ - * / // % **`، `== != < <= > >=`، `and/or/not`، `in/not in`، `is None`، وعمليات المجموعات `| & ^ -` |
| التحكم | `if/elif/else`، `while` مع `break/continue`، `for range(...)` بخطوة، `for` على القوائم/النصوص/المجموعات/القواميس/الطوابير |
| الدوال | `def` مع `return`، والأنواع تُستنتج من مواضع الاستدعاء؛ وسائط افتراضية `def f(a, b=2)`، ووسائط بالاسم `f(1, b=3)`، و`*args` (نوع واحد يُستنتج من مواضع النداء ويمثَّل `Vec<T>`)، و`/` للمعلمات الموضعية فقط، وتعليقات الأنواع `x: int` و`-> str` تُقرأ وتُتجاهل |
| الدوال المدمجة | `len/str/int/float/bool/abs/sum/min/max/sorted/map/filter/enumerate/zip/any/all/round/isinstance/chr/ord/repr/range/list/set`؛ `enumerate` و`zip` ترجع قوائم tuples وتصلح لـ `for`، و`min/max/sorted` تدعم `key=` (lambda أو دالة أو `len`/`abs`/`ord`)، و`sum(xs, start)`، و`round(x, n)` |
| f-strings | `{expr}`، `{{ }}`، ومواصفات التنسيق المصغّرة `{:<10}` `{:>10}` `{:^10}` `{:05d}` `{:x}` `{:b}` `{:,.2f}` |
| نصوص متعددة الأسطر واستمرار | نصوص بثلاث علامات اقتباس `"""..."""` و`'''...'''` بمحتوى متعدد الأسطر، واستمرار السطر بشرطة خلفية، والاستمرار الضمني داخل `()` و`[]` و`{}` مع تعليقات |
| match/case | `match` مع أنماط حرفية (int/float/str/bool)، `_`، التقاط متغير `case n:` كآخر حالة، أنماط OR `case 1 | 2:`، وحارس `case _ if cond:` |
| tuples | إنشاء، فهرسة ثابتة، فك تسلسل `a, b = ...`، `for k, v in ...` |
| lists | فهرسة موجبة/سالبة، إسناد عنصر، slicing `x[a:b:c]`، `append/pop/remove/extend/insert/sort/index/count/clear/copy/reverse`، `sort(key=..., reverse=)` |
| sets | `{1, 2}`، `set(xs)`، `add/remove/discard/clear/copy/union/intersection/difference`، `|= &= -= ^=`، `in`، `len`، ترتيب ثابت |
| dicts | مفاتيح نص أو int، `d[k]`، `d[k] = v`، `keys/values/items/get/update/pop(k, default)/setdefault/clear/copy`، تكرار بترتيب مفاتيح مرتّب |
| tuples | `count/index` زي القوائم |
| قواميس ومجموعات | `defaultdict` بطرق كاملة (`get/update/pop/setdefault/keys/values/items/clear/copy`)، و`deque` مع `appendleft/popleft/rotate/extend/clear` |
| نصوص | `upper/lower/replace/split/join/strip/lstrip/rstrip/splitlines/startswith/endswith/count/find/isdigit/isalpha/isalnum/isspace/title/capitalize/zfill/center/ljust/rjust/format/encode/decode`، الصيغة `%s/%d/%.2f`، الجمع، التكرار `"ab" * 3`، الفهرسة والـ slicing |
| تنسيق | `str.format` بـ `{}` و`{0}` و`{name}` و`{:.Nf}`، و`%` للنصوص الحرفية |
| comprehensions | `[x * 2 for x in xs]` و`[x for x in xs if cond]` |
| lambda | مع `sorted(key=...)` و`list(map(...))` و`list(filter(...))` و`list.sort(key=...)` و`functools.reduce` |
| الأصناف | `class` مع `__init__`، خصائص `self.x`، طرق `&self`/`&mut self` تُستنتج تلقائياً، وراثة بسلسلة بعمق 2+، `super().__init__(...)` و`super().method(...)` لأي طريقة، `@property` للـ getters (تُقرأ بدون أقواس)، `__eq__` اختياري، `__str__`/`__repr__`، ثوابت الصنف، `@staticmethod`، مشاركة المرجع عبر `Rc<RefCell<...>>` |
| dataclasses | `@dataclass` مع حقول `name: int/str/float/bool` (يولّد `__init__` تلقائياً) |
| try/except | `try` مع عدة `except`، `except (ValueError, KeyError) as e`، `else` (يعمل عند عدم حدوث خطأ)، `finally`، و`raise` عاري داخل except لإعادة رفع نفس الخطأ |
| استثناءات مخصصة | `class MyError(Exception): pass` (وأي اسم من أسماء استثناءات بايثون القياسية كأب)، تُرفع بالرسالة وتُصطاد بالاسم عبر `except MyError as e` |
| raise | `raise ValueError("...")` وأي اسم نوع استثناء آخر يُخزَّن كنص |
| generators | `yield` داخل دالة (مع `if/while/for` بسيطة) يتحوّل لدالة ترجع `Vec<T>` تصلح لـ `for` و`list()` و`sum()` |
| الملفات | `with open(path, "r"/"w"/"a") as f:` مع `read/readline/readlines/write/close` والتكرار على الأسطر |
| الموديولات | `import X` و`from X import Y` و`import X as Z` للمكتبات القياسية في الجدول أدناه، وأي استيراد غير معروف يرجع خطأ واضح |
| الحزم المحلية | `import pkg.mod` و`from pkg.mod import name` لملفات `.py` داخل مجلدات فرعية من مجلد الملف الرئيسي (`__init__.py` اختياري)، وتُدمج بنفس أسلوب الموديولات المفردة وبأسماء مثل `pkg__mod__sym` |
| المشاريع المتعددة | `import mymod` / `from mymod import name` لملفات `.py` المحلية مع كشف الاستيراد الداكن، و`if __name__ == "__main__":` يُنفَّذ في الملف الرئيسي فقط |
| أخطاء واضحة | `input()`، `global`، `nonlocal`، `yield from`، generator expressions، تعدد الوراثة، وأي decorator غير `@staticmethod`/`@property`/`@dataclass`، وباقي الدوال الخاصة (dunder) تُرفض برسالة واضحة مع رقم السطر حيث توفر |

## جدول المكتبات القياسية

| Python | Rust المولّد |
|---|---|
| `math.sqrt/pow/floor/ceil/fabs/sin/cos/tan/log/log2/log10/exp/trunc/hypot/copysign/comb/perm/prod` و`gcd/lcm/factorial/isnan` و`isinf/isfinite` و`pi/e/tau` | دوال وثوابت `f64`/`i64` القياسية |
| `random.random/randint/choice/shuffle/seed` | مولّد xorshift ببذرة ثابتة داخل الكود (نتائجه حتمية وتتكرر مع نفس البذرة، لكنها ليست نفس تسلسل Python) |
| `datetime.date/datetime/timedelta/now/today` و`date.fromisoformat/date.today` + الخصائص و`total_seconds` و`strftime` (`%A/%B/%j`) والجمع والطرح | `QDate`/`QDateTime`/`QTimeDelta` بحساب تقويمي مدني (UTC) |
| `collections.Counter` | `HashMap<T, i64>` مع عدّاد افتراضي صفر و`most_common` |
| `collections.defaultdict(int/str/list/...)` | `HashMap` بقيمة افتراضية عند الفهرسة/`+=` |
| `collections.deque` | `VecDeque<T>` مع `append/appendleft/pop/popleft/extend/clear/rotate` |
| `json.dumps/loads/load/dump` | `QJson` مع محلّل ومُسلسِل مدمجين، و`json.dumps(..., indent=N)` لطباعة منسّقة و`sort_keys=True`، وفهرسة متسلسلة، وقراءة/كتابة على ملفات `QFile` |
| `re.findall/search/match/finditer/sub/split` | محرك regex مبسط مدمج: حروف، `.`، `* + ?`، `[...]` و`[^...]`، `\d \w \s`، `^ $`، بدائل `\|`، ومجموعات التقاط مع `group(0/1/2...)` |
| `hashlib.sha256/md5` + `.hexdigest()` | تنفيذ نقي بـ Rust لـ SHA-256 و MD5 داخل الكود المولّد (على النصوص) |
| `base64.b64encode/b64decode` | تنفيذ base64 قياسي داخل الكود المولّد (على النصوص) |
| `argparse.ArgumentParser` + `add_argument` + `parse_args` | قراءة `std::env::args` مع `--name`، `--flag` (`action="store_true"`)، `type=int/float/str/bool`، و`default=` |
| `sys.argv/exit/stderr/version` | `std::env::args` و`std::process::exit` وكتابة على stderr (`sys.stderr.write` و`print(file=sys.stderr)`) وسلسلة إصدار `3.12.0` |
| `os.getcwd/listdir/makedirs/remove/mkdir/rmdir/rename/getenv/cpu_count` و`os.environ.get` | دوال على `std::env`/`std::fs` (`makedirs` تدعم `exist_ok=True`) |
| `os.path.join/split/exists/getsize/getmtime/basename/dirname/isabs/normpath/isfile/isdir/splitext/abspath/sep` | دوال مسارات على `std::path` |
| `itertools.chain/product/combinations/accumulate/repeat/islice/groupby/count/cycle/zip_longest/takewhile/dropwhile/filterfalse/starmap/permutations/combinations_with_replacement` | دمج، حاصل ضرب (عنصرين)، توائم/ثلاثيات مرتّبة، مجاميع تراكمية، تكرار، تقطيع، تجميع متتاليات متساوية؛ وcount/cycle (بحد 10000 عنصر)، zip_longest(fillvalue=)، takewhile/dropwhile/filterfalse(ك)، starmap، وpermutations/combinations_with_replacement (r=1..3) |
| `functools.reduce/partial/lru_cache/wraps` | تقليل بدالتين (lambda أو دالة)، ودالة من معاملين مثبّتة الأول، و`@lru_cache` (يعمل كاستدعاء عادي بدون تخزين مؤقت فعلي)، و`@wraps` بيتجاهل كـ passthrough |
| `pathlib.Path` | `QPath`: `read_text/write_text/exists/is_file/is_dir/mkdir(exist_ok=)/unlink/resolve/glob/iterdir/with_suffix/with_name/relative_to/stat`، خصائص `name/suffix/stem/parent/parts` و`stat().st_size`، والدمج بـ `p / "file"` و`str(p)` |
| `csv.reader/writer/DictReader/DictWriter` | قراءة الملف كله كقائمة صفوف (`list[list[str]]`) أو قواميس (`DictReader`) وكتابة صفوف أو قواميس بعلامات اقتباس قياسية، مع خيار `delimiter=";"` للقارئ والكاتب |
| `time.sleep/time/monotonic/perf_counter` | `std::thread::sleep` و`SystemTime` كـ `f64` ثوانٍ |
| `statistics.mean/median/stdev/mode/variance` | دوال على قوائم الأرقام تُرجع `f64` (وmode للـ int/str/bool) |
| `string.ascii_letters/digits/ascii_lowercase/ascii_uppercase/punctuation/whitespace/hexdigits/capwords` | نصوص ثابتة + `capwords` |
| `dataclasses.dataclass` | decorator يتحول لصنف عادي مع `__init__` مولّد |
| `heapq.heappush/heappop/heapify/nlargest/nsmallest` | قائمة عادية تُرتَّب عند كل عملية (heappop يحذف الأصغر) |
| `bisect.bisect_left/bisect_right/insort` | بحث ثنائي وإدراج على قائمة مرتّبة |
| `textwrap.wrap/fill` | لفّ الكلمات بعرض محدد (حتمي، مسافات مفردة) |
| `operator.add/sub/mul/truediv` و`operator.itemgetter` | عمليات ثنائية، و`itemgetter` كـ `key=` لـ sorted/sort/min/max على التوبلات أو القوائم |
| `io.StringIO` | `QStringIO` بـ `write/getvalue` (يتتبّع موضع الكتابة زي Python) |
| `collections.Counter` + `+`/`-` و`collections.OrderedDict` | Counter arithmetic بيطرح القيم غير الموجبة زي Python، وOrderedDict يعمل كقاموس عادي من قائمة أزواج |

## القيود

- النطاق معلن: أي كود خارج الجداول أعلى (مثل `input()`, `global`, `nonlocal`, `yield from`, generator expressions, الوراثة المتعددة, `**kwargs`, auto-properties/dunders غير المدعومة) يُرفض برسالة خطأ واضحة.
- القيم داخل `dict` لازم تكون من نوع واحد (نفس قيد قائمة/مجموعة العناصر).
- `random.seed(n)` يعطي تسلسلاً حتمياً داخل الكود المولّد، لكنه مختلف عن Mersenne Twister في Python.
- `argparse` الحد الأدنى فقط: arguments اختيارية بـ `--name`، `store_true`، و`default=`، بدون subcommands أو positional required.
- `@dataclass` لا يدعم قيم افتراضية للحقول حالياً.
- الكود المولّد ملف Rust واحد مدمج؛ `--emit-dir` يغلّفه في مشروع Cargo بسيط (`qantara_app`). الدوال المساعدة تُضمَّن حسب الاستخدام فقط: برنامج `print(1)` يولّد ملفًا بحوالي 3.1 كيلوبايت بدل ~80 كيلوبايت سابقًا.
- `urllib` وطلبات الشبكة غير مدعومة (تُرفض برسالة واضحة).
- `str.format` و`%` يحتاجان نص صيغة حرفيًا، والصيغ المدعومة `{}`/`{N}`/`{name}` و`:.Nf` و`:d` و`:s` فقط.
- `csv.DictWriter` يتعامل مع قواميس `str -> str` فقط، و`csv.DictReader` يرجع قواميس `str -> str`.
- `itertools.groupby` يجمع المتتاليات المتساوية المتجاورة فقط وبدون `key=`، و`repeat` يحتاج عددًا، و`islice` يأخذ حدودًا بسيطة.
- `@lru_cache` مقبول كاستدعاء عادي (بدون تخزين مؤقت حقيقي).
- `Path.glob` يدعم أنماطًا بسيطة (`*.txt`، `prefix*`، أو اسمًا حرفيًا) بدون `**`، والنتائج مرتّبة.
- `json.dumps` يقبل `indent=` و`sort_keys=True` فقط ولا يقبل خيارات أخرى مثل `ensure_ascii`.
- `itertools.count` و`cycle` بيتحولوا لقوائم بحد أقصى 10000 عنصر (بديل عن اللانهاية)، و`zip_longest` لازم ياخد `fillvalue=`، و`operator.itemgetter` مدعوم جوه `key=` مباشرةً فقط.
- `statistics.variance` و`statistics.median` بيرجعوا `f64` دايمًا (Python ممكن ترجع `int` لما النتيجة صحيحة)، و`textwrap` لفّ كلمات بسيط بمسافات مفردة.
- المكتبات الجديدة (`heapq`, `bisect`, `textwrap`, `operator`, `io`) مسجّلة داخليًا على نفس مسار argparse في جدول الرموز، فلو ظهر خطأ غير مدعوم فيها هيسمّي argparse.

## المشاريع المتعددة والـ CLI

- لو الملف الرئيسي فيه `import helper` أو `from helper import add` أو `import pkg.mod`، الأداة تقرأ الملفات المحلية وتدمج تعريفاتها في نفس ملف Rust الناتج (بأسماء مثل `helper__add` أو `pkg__mod__sym`)، وتضع كود التهيئة العلوي للموديول قبل كود الملف الرئيسي.
- `if __name__ == "__main__":` يُنفَّذ في الملف الرئيسي فقط، ويُلغى في الموديولات المستوردة.
- ناتج `-o <file.rs>` دائمًا **ملف Rust واحد مدمج**؛ تمرير مجلد لـ `-o` مرفوض برسالة واضحة.
- `--emit-dir <dir>` يكتب مشروع Cargo كامل: `Cargo.toml` و`src/main.rs` جاهز لـ `cargo run`.
- `--check` يفحص الصياغة فقط (lexer + parser) ويطبع `ok` أو خطأ مع رقم السطر.
- `--version` و`--help` وقراءة Python من stdin عبر `-` كما هي.

```bash
cargo build --release
./target/release/qantara examples/multifile/main.py -o out.rs
rustc out.rs -o out && ./out
./target/release/qantara examples/package_demo/main.py --emit-dir /tmp/qantara_app
cd /tmp/qantara_app && cargo run
./target/release/qantara --check examples/prices.py
./target/release/qantara - -o out.rs < example.py
./target/release/qantara --version
./target/release/qantara --help
./target/release/qantara --jobs 4 examples/multifile/main.py -o out.rs
./target/release/qantara examples/multifile/main.py --cache-dir .qantara-cache --cache-stats
```

## التوسّع والأداء

- **جدول الرموز الموحّد (`src/symtab.rs`)**: عند ترجمة مشروع متعدد الملفات تُبنى فهرسة واحدة لكل الموديولات المحلية (الدوال والأصناف والثوابت مع الموديول والسطر والتوقيع)، وتُحلّ الاستيرادات من خلالها (`import pkg.mod`، `from pkg.mod import name`، والـ aliases). الاستيراد الدائري والتعريف المكرّر داخل نفس الموديول يُبلَّغ عنهما برسالة واضحة، والملفات المحلية تُحلّ بنفس قواعد بايثون (`module.py` أو `package/__init__.py`).
- **تحويل متوازٍ (`--jobs N` أو `-j N`)**: الموديولات المستقلة تُحلَّل وتُحوَّل بالتوازي عبر خيوط `std` (بدون مكتبات خارجية). الافتراضي عدد أنوية الجهاز بحد أقصى 8، و`--jobs 1` للتشغيل التسلسلي. النتائج تُجمع بترتيب المصدر، فالمخرجات مطابقة بالبايت مهما اختلف عدد الخيوط (مثبت على `fixtures/multifile` وعلى مشروع صناعي بـ200 موديول في `tests/scale.rs`).
- **كاش بمفتاح المحتوى (اختياري، مطفأ افتراضيًا)**: `--cache-dir <dir>` أو متغير البيئة `QANTARA_CACHE` يخزّن ناتج تحويل كل موديول تحت بصمة FNV-1a 64 للإصدار واسم الموديول ومحتواه. عند تطابق البصمة يُعاد استخدام الموديول المحوَّل بدون إعادة تحليله، ويبقى ضمن الناتج بنفس الشكل. عدّل أي ملف فيتغيّر مفتاحه فقط ويعيد ترجمته؛ أضف `--cache-stats` لطباعة عدد الإصابات والغيابات على stderr.
- **تشخيص عدة أخطاء في تشغيل واحد**: المحلل يستعيد بعد الجملة الفاسدة ويتخطى إلى أول جملة عليا تالية، فيجمع حتى 20 خطأ في المرة (أكواد E001/E010 مع أرقام الأسطر والأعمدة)، والـCLI يطبعها كلها ويخرج بخطأ. أي ملف به أخطاء لا يُنتج له Rust جزئي إطلاقًا.

```bash
# تسلسلي مقابل متوازٍ (الناتج نفسه بالبايت)
./target/release/qantara examples/multifile/main.py -j 1 -o out-j1.rs
./target/release/qantara examples/multifile/main.py -j 4 -o out-j4.rs
cmp out-j1.rs out-j4.rs && echo identical

# الكاش الاختياري: أول تشغيل غياب ثم إصابة
QANTARA_CACHE_STATS=1 ./target/release/qantara examples/multifile/main.py --cache-dir .qantara-cache
QANTARA_CACHE_STATS=1 ./target/release/qantara examples/multifile/main.py --cache-dir .qantara-cache
```

## التشخيصات (Diagnostics)

- **مواضع دقيقة**: كل توكن من الـlexer بيحمل رقم السطر والعمود (1-based)، وأخطاء المحلل (parser) بتطلع بصيغة `line N:C: ...`، والأخطاء الدلالية (أنواع/متغيرات/دوال) بتوصل لنفس السطر والعمود. رسالة الخطأ فيها كود (`E001` صياغة، `E010` خارج النطاق، `E020` أنواع/أسماء، `E030` عام) + سطر المصدر + مؤشر `^` + `help` + `notes`.
- **جمع عدة أخطاء**: بعد نجاح التحليل، أخطاء الأنواع/الدلالة كمان بتُجمع على مستوى الجمل (حتى `--max-errors`، الافتراضي 20) بدل التوقف عند أول خطأ، وكل خطأ مربوط بسطره وعموده. أي خطأ واحد معناه رفض الملف بالكامل ومفيش Rust جزئي.
- **اقتراحات ذكية**: متغير غير معروف ← `did you mean '...'` بأقرب اسم موجود في المصدر (Levenshtein)؛ مكتبة غير مدعومة ← أقرب مكتبة مدعومة + قائمة المكتبات؛ decorator غير مدعوم ← البدائل المدعومة (`@staticmethod, @property, @dataclass, @lru_cache`)؛ عدم توافق أنواع ← النوعان بصيغة بايثون (`int`, `str`, `list(...)`) مع موضع التعبير.
- **CLI**: `--json-diagnostics` (حقول: `file, line, column, end_column, code, message, source_line, caret, notes, help`)، `--quiet/-q` (سطر مختصر لكل خطأ وبدون snippet)، `--max-errors N`، `--color auto|always|never` (ألوان ANSI مغلقة افتراضيًا لما يكون stderr مش TTY)، وسطر ملخص `N errors` على stderr في الوضع النصي. الخروج 1 عند وجود أخطاء و0 غير كده.

```bash
$ ./target/release/qantara bad.py
error[E020]: unknown variable 'totl'
   --> bad.py:2:7 (line 2, column 7)
  |
 2 | print(totl)
  |       ^^^^
  |
   = help: did you mean 'total'? define variables before using them
   = note: closest name in scope: 'total'
1 error

$ ./target/release/qantara --json-diagnostics bad.py
{"file":"bad.py","line":2,"column":7,"end_column":11,"code":"E020","message":"unknown variable 'totl'","source_line":"print(totl)","caret":"      ^^^^","notes":["closest name in scope: 'total'"],"help":"did you mean 'total'? define variables before using them"}
```

## التحسينات (Optimizer)

محسّن IR (`src/ir/opt.rs`) بيشتغل تلقائيًا بعد تحويل الكود لـIR وقبل توليد Rust، والمستوى الافتراضي `basic`:

- **بيطوي**: الحساب الصحيح الحرفي `+ - * // % **` (بأعداد checked، و`//` و`%` بدلالة Python: تقريب نحو -∞ وإشارة الباقي زي المقسوم عليه)، الحساب العشري `+ - * /`، السالب و`not` و`bool()` على الحرفيات، و`and/or` لما الطرف الأيسر حرفي ونوع الناتج مطابق، ودمج النصوص الحرفية وتكرارها بعدد صحيح صغير، و`in/not in` على نص أو قائمة حرفيات، ومقارنات الحرفيات (int/float/str/bool).
- **مش بيطوي**: أي عملية ممكن تتجاوز i64 (تترك وقت التشغيل عشان ترفع OverflowError)، القسمة أو الباقي على صفر (تترك عشان ZeroDivisionError)، `**` بأس سالب أو على float، اختلاط الأنواع غير المؤكد، والمقارنات بين int كبير وfloat ممكن تفقد دقة، وأي تعبير فيه متغير أو نداء.
- **على مستوى الجمل**: `if` بشرط حرفي بيتحول للفرع المأخوذ فقط، `while False` بيتشال، والكود بعد `return/raise/break/continue` في نفس البلوك بيتحذف (وكذلك في البلوكات القديمة)، والتحسين بيمشي داخل أجسام try/with/match.
- **الإيقاف**: علم `--no-optimize` أو `--optimize=off`، و`--optimize=basic` للتشغيل الافتراضي، وفي المكتبة `Options::optimize = false`. المسار القديم للبنى غير المدعومة لسه ما بيتغيرش.

```bash
./target/release/qantara ex.py                 # basic افتراضي: print(2 + 3) يبقى 5
./target/release/qantara --no-optimize ex.py   # يسيب 2 + 3 كتعبير وقت التشغيل
```

## استخدام قنطرة مع مساعدات الذكاء الاصطناعي (MCP)

قنطرة فيها خادم MCP (`qantara-mcp`) يخلّي مساعدات الذكاء الاصطناعي مثل Claude Desktop وCursor يستخدموا الأداة كأداة مباشرة: يحوّلوا كود Python إلى Rust، يفحصوا الصياغة، ويتحققوا من تطابق الناتج.

### البناء

```bash
cargo build --release --bin qantara-mcp
```

الناتج: `target/release/qantara-mcp` (على ويندوز `qantara-mcp.exe`).

### الأدوات

| الأداة | الوظيفة |
|---|---|
| `convert` | يحوّل Python إلى Rust (نفس قواعد دمج المشاريع بتاعة الـ CLI). المدخلات: `path` أو `source` (+ `filename` اختياري) |
| `check` | يتحقق من الصياغة فقط، ويرجع `ok` أو خطأ مع رقم السطر |
| `verify` | يحوّل، ويترجم الناتج بـ `rustc`، ويشغّله، ويقارن الناتج مع `python3` (أو مع `expected_stdout`) ويرجع ملخص JSON فيه `compiled` و`output_match` و`diffs` |
| `version` | يرجع إصدار قنطرة |

### التسجيل في Claude Desktop

في ملف الإعدادات (على ماك: `~/Library/Application Support/Claude/claude_desktop_config.json`، وعلى ويندوز: `%APPDATA%\Claude\claude_desktop_config.json`) أضف:

```json
{
  "mcpServers": {
    "qantara": {
      "command": "/absolute/path/to/qantara/target/release/qantara-mcp"
    }
  }
}
```

### التسجيل في Cursor

في ملف `.cursor/mcp.json` (في المشروع) أو `~/.cursor/mcp.json` (عام):

```json
{
  "mcpServers": {
    "qantara": {
      "command": "/absolute/path/to/qantara/target/release/qantara-mcp"
    }
  }
}
```

بعد التسجيل وإعادة تشغيل البرنامج، اسأل المساعد مثلًا: «حوّل ملف `examples/prices.py` إلى Rust وتأكد إن الناتج مطابق».

الخادم يتكلم JSON-RPC 2.0 على stdin/stdout (رسالة JSON واحدة في كل سطر)، بدون أي مكتبات خارجية، وكل السجلات على stderr. `qantara-mcp --help` و`qantara-mcp --version` متاحين، وتفاصيل أكثر في `docs/MCP.md`.

### وضع HTTP (للربط بـ claude.ai وChatGPT والمتصفح)

الخادم يقدر يشتغل كخادم HTTP/1.1 بدل stdio عشان المساعدات السحابية (claude.ai وChatGPT connectors) والمتصفح يوصلوه:

```bash
# يشتغل على 127.0.0.1:8765 افتراضيًا
./target/release/qantara-mcp --http

# أو على عنوان/بورت مخصص
./target/release/qantara-mcp --http 127.0.0.1:8765
```

المسارات:

- `POST /mcp`: يستقبل رسالة JSON-RPC 2.0 (أو مصفوفة رسائل batch) ويرد بـ `application/json` (الرد الفارغ 202 للإشعارات)
- `GET /mcp`: يرجع 405 (استخدم POST)
- `OPTIONS /mcp`: preflight للـ CORS
- `GET /health`: يرجع `ok`

claude.ai وChatGPT لازم يوصلوا للمخدم عبر HTTPS، فالخادم يفضل محلي والبورت يخرج عبر نفق/reverse proxy بتشغله بنفسك، مثل `cloudflared` أو `ngrok`:

```bash
cloudflared tunnel --url http://127.0.0.1:8765
# أو
ngrok http 8765
```

وفي إعداد الـ MCP connector البعيد (Remote MCP server) حط العنوان:

```json
{
  "mcpServers": {
    "qantara": {
      "url": "https://your-tunnel-host.example/mcp"
    }
  }
}
```

الأمان:

- الخادم يسمع على `127.0.0.1` فقط افتراضيًا؛ لو حطيته على عنوان عام استخدم توكن.
- عيّن `QANTARA_MCP_TOKEN` ليجبر كل طلب على `Authorization: Bearer <token>` (أو `?token=<token>`)، وأي طلب من غيره يرجع 401.
- التحقق من `Origin`: مسموح فقط لـ `localhost`/`127.0.0.1`/`[::1]`، وأي أصل تاني يرجع 403 إلا لو عيّنت `QANTARA_MCP_ALLOW_ORIGIN` (قيمة واحدة أو `*`).
- حد جسم الطلب 2 ميجابايت (أكبر من كده يرجع 413).

مثال سريع بـ curl:

```bash
QANTARA_MCP_TOKEN=secret ./target/release/qantara-mcp --http 127.0.0.1:8765 &
curl -s http://127.0.0.1:8765/health
curl -s -X POST http://127.0.0.1:8765/mcp \
  -H 'Content-Type: application/json' \
  -H 'Authorization: Bearer secret' \
  -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}'
```

## الأداء

منذ v0.13.0 الكود المولّد يحتوي فقط الدوال المساعدة (والـimpls للأنواع) التي يحتاجها البرنامج، مع الحفاظ على نص الدوال نفسه حرفيًا وبنفس ترتيبها في المكتبة المساعدة. برنامج بسيط مثل `print(1)` صار ملفه ~3.1KB (تحته 5KB في اختبار `tests/cli.rs`) بدل ~81KB قبل ذلك، والمشاريع الأكبر تحمّل فقط إغلاق الاعتماديات الخاص بها.

قياسات آخر تشغيل لـ`scripts/bench.sh` (وسيط 3 تشغيلات على GitHub Actions ubuntu-latest، **أرقام استرشادية** لأن مؤقت الـCI فيه ضجيج):

| البرنامج | Python (مللي ثانية) | ترجمة rustc -O (مللي ثانية) | Rust (مللي ثانية) | حجم المصدر (بايت) | سرعة Rust مقابل Python |
|---|---:|---:|---:|---:|---:|
| loop_sum | 32.0 | 77.6 | 0.6 | 3625 | 49.6x |
| string_ops | 12.9 | 138.1 | 5.0 | 3594 | 2.6x |
| list_ops | 21.8 | 205.0 | 4.0 | 5186 | 5.5x |
| dict_ops | 14.1 | 194.1 | 3.1 | 4156 | 4.6x |

التاريخ (UTC): 2026-12-29، الكوميت: d3a170874cb348f8a298e0545dae998ea128bcf2. توقيت Python وRust هو زمن تشغيل العملية كاملة (بدء التشغيل + التنفيذ). التفاصيل والجدول الكامل في `bench/RESULTS.md`، والبرامج في `bench/*.py`. خط الـCI `bench` يشغّل نفس القياسات مع كل push بدون أي اختبار على الأزمنة (فقط أن البرامج تُترجم وتعمل وناتج Rust يطابق Python).

## حدود التوافق

- الأعداد الصحيحة محدودة بـ i64 (من -9223372036854775808 إلى 9223372036854775807)؛ ما يتجاوزها غير مدعوم بعد، وأي عدد حرفي أكبر من i64 يُرفض وقت الترجمة برسالة واضحة.
- تجاوز الحساب الصحيح وقت التشغيل (جمع/طرح/ضرب/سالب/قيمة مطلقة/أس/قسمة/باقي) يرفع OverflowError قابلة للاصطياف، وليس لفّاً صامتاً؛ السلوك واحد في debug وrelease لأن العمليات كلها checked.
- القسمة أو الباقي على صفر يرفعان ZeroDivisionError قابلة للاصطياف بدل انهيار Rust خام.
- and/or ترجعان أحد الطرفين بقيمته كما في Python مع تقييم قصير عندما يتطابق النوعان (int/str/float/list/bool)؛ عند اختلاط الأنواع ترجعان bool (تفاوت معلن).
- الأعداد العشرية f64 (IEEE 754).
- dict وset يُخزَّنان في HashMap/BTreeSet، فترتيب التكرار قد يختلف عن Python ولا يعتمد على ترتيب الإدراج.
- re محرك مبسط وليس PCRE كاملًا؛ random مولّد xorshift حتمي وليس Mersenne Twister؛ datetime حساب مدني UTC بلا مناطق زمنية.
- try/except مبني على catch_unwind حول كتل try، فيلتقط ما يُرفع داخل الكتلة فقط ولا يلتقط abort.
- match/case يدعم الأنماط الحرفية و`_` والتقاط متغير (لازم يكون آخر حالة) و`1 | 2` والحارس `if`؛ أنماط التسلسل/الأصناف/القاموس وأنماط `None` مرفوضة برسالة واضحة، ونوع النمط لازم يطابق نوع الموضوع.
- الوسائط الافتراضية والـ `*args` في الدوال العلوية فقط (لا في طرق الأصناف)، وقيم الافتراضي حروف بسيطة (int/float/str/bool)، ونوع `*args` واحد يُستنتج من مواضع النداء.
- غير معالَج بعد: big ints، async/await، decorators مخصصة (المدعوم: @staticmethod/@property/@dataclass/@lru_cache/@wraps)، أنماط match المتقدمة. الدوال المحلية جوه الدوال بقت مدعومة وبتطلع لدوال علوية على مسار IR، لكن بدون closures (ما تقدّرش تقرأ متغيرات الدالة الخارجية)، والأسماء لازم تكون فريدة، وممنوع تعريفها جوه if/for/while/try. `with` بوضع غير حرفي لسه على المسار القديم (`Legacy`)، وwith بعدة عناصر غير مدعومة في المحلل أصلًا.

## الترخيص

AGPL-3.0 (راجع ملف LICENSE).

## ما الجديد في v0.21.0

- **الدوال المحلية على IR**: `src/hoist.rs` بيطلّع `def` جوه الدوال والطرق لدوال علوية قبل جمع الأنواع، فبقت تمشي على مسار IR المكتوب الأنواع بدل `Legacy`. بدون closures (مرفوضة برسالة unknown variable)، أسماء فريدة، وممنوع تعريفها جوه بلوكات تحكم. fixture جديد `82_local_functions`.
- **@wraps / @functools.wraps** passthrough في المحلل.
- **stdlib جزء 2**: itertools (count/cycle بحد 10000، zip_longest(fillvalue=)، takewhile/dropwhile/filterfalse، starmap، permutations، combinations_with_replacement)، heapq (push/pop/heapify/nlargest/nsmallest)، bisect (left/right/insort)، textwrap (wrap/fill)، pathlib (with_suffix/with_name/relative_to/parts/stat().st_size)، csv (delimiter=)، io.StringIO (write/getvalue)، collections (OrderedDict، Counter + و-)، statistics (mode/variance)، operator (add/sub/mul/truediv وitemgetter في key=).
- 9 fixtures جديدة (76–81 و83–85) بنفس بصمات Python، و`Cargo.toml` إلى 0.21.0.

## ما الجديد في v0.20.0

- **مكتبة math أوسع**: `log2/log10/trunc/hypot/copysign/comb/perm/prod/isinf/isfinite` بالإضافة للموجود.
- **نصوص**: `lstrip/rstrip` بحروف، `rsplit`، `partition/rpartition`، `swapcase`، `casefold`، `expandtabs`، `isupper/islower/istitle/isnumeric/isdecimal`، `removeprefix/removesuffix`، و`string.capwords`، وتنسيق مصغّر `{:<10}` `{:>10}` `{:^10}` `{:05d}` `{:x}` `{:b}` `{:,.2f}`.
- **دوال مدمجة**: `bin/oct/hex`، `divmod`، `pow(a,b,mod)`، `int(x, base)`، `reversed`، `slice()` للفهرسة، `float("inf"/"nan")`، `zip` بثلاثة، `enumerate(start=)`، و`dict` من قائمة أزواج.
- **حاويات**: `list.sort(key=...)` بدوال مسمّاة أو lambda، `sorted(..., reverse=True)`.
- **نظام**: `os.path.split/getsize/getmtime/isabs/normpath`، `os.mkdir/rmdir/rename/getenv/cpu_count`، `sys.version`.
- **json**: `dumps(sort_keys=True)` وفهرسة متسلسلة للـ JSON المتداخل.
- **datetime**: `date.fromisoformat`، `date.today`، `timedelta.total_seconds()`، و`strftime` بـ `%A/%B/%j`.
- 7 fixtures جديدة (69–75) بنفس بصمات Python، واختبارات كاملة، وCI أخضر، وCargo إلى 0.20.0.

## ما الجديد في v0.19.0

- تشخيصات بمواضع كاملة: الـlexer بيرجع (سطر، عمود) لكل توكن، وأخطاء المحلل بقت `line N:C:`، والأخطاء الدلالية بتتشخص بسطر وعمود.
- جمع عدة أخطاء دلالية/أنواع مع بعض (لحد 20 افتراضيًا أو `--max-errors N`) مع رفض الملف كله لو فيه أي خطأ.
- `help` أذكى: `did you mean` للمتغيرات والدوال، أقرب مكتبة مدعومة، بدائل الـdecorators، وأنواع بصيغة بايثون مع موضع التعبير. JSON بقى فيه `caret` و`notes`.
- CLI: `--quiet`، `--max-errors N`، `--color auto|always|never` (بدون ANSI لما الإخراج مش TTY)، ملخص `N errors` على stderr.
- اختبارات CLI جديدة للتشخيصات المتعددة والاقتراحات وحدود `--max-errors` والوضع الهادئ.

## ما الجديد في v0.18.0

- الشريحة الرابعة من IR: `IrStmt::ClassDef(IrClassDef)` بعناصر الجسم (حقول dataclass، ثوابت الصنف، طرق `IrMethod` بمعاملات `IrParam` وقيم افتراضية و`*args`/`**kwargs` وdecorators static/property)، والـdocstring، وتهيئات الحقول، و`IrStmt::FuncDef(IrFuncDef)` للدوال العلوية، و`IrStmt::Yield` للمولّدات، و`IrExprKind::Lambda` للتعبيرات lambda.
- `src/ir/lower.rs` بيحوّلها مع أنواعها (`self` والبارامترات للطرق، بارامترات `__init__` لتهيئات الحقول) + اختبارات وحدة جديدة للصنف والطرق والقيم الافتراضية وlambda والدوال المولّدة.
- `src/codegen/func.rs` و`src/codegen/ir_emit.rs` بيصدرونها من IR بنفس نص المسار القديم بالبايت (نفس الأسماء المؤقتة وترتيب الطرق والوراثة و`__super_*`)، والمحسّن بيمشي جوه أجسام الطرق والدوال.
- لسه `Legacy`: الدوال المحلية جوه الدوال و`with` بوضع غير حرفي. كل الـfixtures والـgolden كما هي، و68 اختبار كلهم ناجحين، وCI أخضر، وCargo إلى 0.18.0.

## ما الجديد في v0.17.0

- الشريحة الثالثة من IR: عقد جمل جديدة `Try` (مع `IrExceptHandler`)، `With`، `Match` (مع `IrMatchCase`)، `Raise`، `Assert` في `src/ir/mod.rs`، وتحويلها في `src/ir/lower.rs` مع اختبارات وحدة لشكلها وأنواعها.
- `src/codegen/ir_emit.rs` بيصدرها من IR بنفس ناتج المسار القديم بالبايت (نفس الأسماء المؤقتة، فحص try على عقد IR، نفس رسائل الأخطاء)، و`src/ir/opt.rs` بيمشي داخل أجسامها.
- لسه `Legacy`: الأصناف، yield، الدوال المحلية، lambda، وwith بوضع غير حرفي. كل الـfixtures والـgolden كما هي، وCI أخضر، وCargo إلى 0.17.0.

## ما الجديد في v0.16.0

- محسّن IR (`src/ir/opt.rs` واختباراته في `src/ir/opt_tests.rs`): طيّ الثوابت الحرفية (حساب صحيح checked و`//`/`%` بدلالة Python، حساب عشري، سالب/not/bool، نصوص، `in`، مقارنات) وإزالة `if` الحرفي و`while False` والكود الميت.
- علم `--no-optimize` و`--optimize=basic|off` و`Options::optimize` (الافتراضي مفعّل)، مع اختبارات وحدة واختبارات CLI؛ كل الـfixtures والـgolden كما هي.
- Cargo.toml/Cargo.lock إلى 0.16.0.

## ما الجديد في v0.15.0

- الشريحة الثانية من طبقة IR: `src/ir/mod.rs` فيه عقدtyped للتعبيرات `Call` (مع تصنيف الهدف: دالة/مدمجة/صنف/موديول)، `MethodCall`، `Attr`، `Index`، `Slice`، `Compare`، `BoolOp`، `FStr` (أجزاء منفصلة)، و`ListComp`، وكل عقدة تحمل نوعها المحلول.
- جمل جديدة في IR: `AugAssign` و`ForIn` (مع فك التوسل)، وجمل التعبير بالنداءات بقت تنزل لعقد `Call`/`MethodCall` بدل `Legacy`، مع إبقاء الرجوع التلقائي للمسار القديم لأي بناء غير مدعوم (lambda، أصناف، استثناءات، with، match...).
- `src/codegen/ir_emit.rs` بيصدر البنى الجديدة من IR بنفس ناتج المسار القديم بالبايت (إعادة بناء AST المكافئ للعقد الجديدة)، فبصمات `tests/golden/INDEX.md` وكل الـfixtures ما تغيرتش.
- اختبارات وحدة جديدة في `src/ir/lower.rs` لشكل وأنواع العقد الجديدة، وCI أخضر (test + bench).

## ما الجديد في v0.14.0

- جدول رموز موحّد للمشروع كله (`src/symtab.rs`) يحلّ الاستيرادات ويكشف الدورات والتعريفات المكرّرة.
- تحويل متوازٍ لكل موديول مع `--jobs N` (افتراضي: الأنوية بحد 8) ومخرجات حتمية مطابقة لـ`-j1`.
- كاش اختياري بمفتاح تجزئة المحتوى (`--cache-dir` / `QANTARA_CACHE`) مع `--cache-stats`.
- استرجاع من أخطاء المحلل: حتى 20 خطأ في التشغيل الواحد مع بقاء الملف الفاسد بلا ناتج جزئي.
- إصلاح اختبار MCP HTTP غير المستقر (انتظار `/health` + إعادة محاولة الاتصال).
- 68 fixture + multifile + package_demo + أخطاء + 200 موديول صناعي كلها مطابقة، وCargo إلى 0.14.0.

## ما الجديد في v0.13.0

- اختيار الدوال المساعدة الحيّة (`src/codegen/helpers.rs`): نص المكتبة المساعدة يُقسَّم إلى عناصر (دوال، أنواع مع impls الخاصة بها، traits، وimpls الـtraits منفصلة)، وتُحسب الاعتماديات بين العناصر (الرموز المُشار إليها واستدعاءات الطرق)، ثم تُضمَّن فقط العناصر التي يحتاجها جسم البرنامج المولّد مع إغلاق الاعتماديات كاملًا (مثل `__qrepr` ← `QRepr` ← `impl QRepr for i64/String` ← `__qrepr_str`/`__qf`/`__qb`). النص المضمَّن مأخوذ حرفيًا من `runtime.rs` وبنفس ترتيبه، واختيار كل الرموز يعيد نص المكتبة كاملًا بايت ببايت.
- اختبارات جديدة: برنامج `print(1)` أقل من 5KB وبدون مساعدات غير مستخدمة، إغلاق الاعتماديات، وimpls الـtraits للأنواع المستخدمة فقط (`tests/cli.rs` + اختبارات وحدة في `helpers.rs`).
- قياس أداء في CI (`scripts/bench.sh` + job `bench` في `ci.yml`) على 4 برامج (حلقات، نصوص، قوائم، قواميس) يقيس زمن Python وترجمة `rustc -O` وتشغيل Rust وحجم المصدر، ويكتب `bench/RESULTS.md`؛ القسم «الأداء» في README فيه آخر الأرقام.
- 68 fixture فردي + اختبارات الأخطاء + multifile + package_demo كلها ما زالت مطابقة لـPython وبصمات `tests/golden/INDEX.md` بدون تغيير.

## ما الجديد في v0.12.0

- الخطوة الأولى في طبقة IR: `src/ir/mod.rs` (`IrExpr`/`IrStmt` typed مع بديل `Legacy`) و`src/ir/lower.rs` (AST + الأنواع → IR) و`src/codegen/ir_emit.rs` (توليد Rust من IR للمسار الأساسي مع رجوع للمسار القديم للباقي)
- نفس المخرجات تمامًا: كل الـfixtures والـgolden بدون تغيير

## ما الجديد في v0.11.0

- إعادة تنظيم بلا تغيير في السلوك: تقسيم `src/codegen.rs` إلى وحدات `src/codegen/{mod,runtime,expr,stmt,func,builtins,lib_std}.rs` وتقسيم `src/types.rs` إلى وحدات `src/types/{mod,collect,expr,stdlib,classes}.rs`
- نفس المخرجات تمامًا: 68 fixture فردي واختبارات الأخطاء والمشاريع متعددة الملفات و`package_demo` وبصمات `tests/golden/INDEX.md` بدون أي تغيير

## ما الجديد في v0.10.0

- وسائط افتراضية و`*args` و`**kwargs` في طرق الكلاسات و`__init__`، ووسائط keyword-only (`def f(a, *, b=1)`)، والنداء بكلمات مفتاحية للدوال والطرق والمُنشئات
- `**kwargs` بيتحول لـ`HashMap<String, T>` بنوع موحّد (نص افتراضيًا أو النوع الموحّد من مواضع النداء) ورفض واضح للأنواع المختلطة
- أنماط `match/case`: `None`، `[a, b]` و`(x, y)`، وأنماط الكلاسات `Point(x=0, y=0)`
- `assert cond, "رسالة"` (AssertionError قابل للاصطياف برسالة) و`raise MyError` بدون رسالة

## بدل الرفض: الوضع المتسامح والـescape hatch

قنطرة لسه صارمة افتراضيًا: أي حاجة مش مدعومة بتوقف الملف برسالة واضحة. من v0.22 فيه بديلين لما تكون عايز تكمل رغم كده:

### 1) الوضع المتسامح `--lenient`

شغّل `qantara --lenient file.py` أو صدّر `QANTARA_LENIENT=1`. لو جسم دالة أو ميثود فشل (نوع متغير بيتغير، عملية غير مدعومة، ...) قنطرة:

- تكمل باقي الملف؛
- تطلع للدالة stub بـ Rust يرمي خطأ واضح وقت التشغيل: `panic!("NotImplementedError: qantara could not translate function <name>: <reason>")`؛
- تطبع تحذير على stderr بصيغة `<file>: warning[E010]: ...` وتخرج بكود 0 لو الباقي اترجم صح.

مثال:

    def add(a, b):
        return a + b

    def broken(x):
        x = 1
        x = "two"
        return x

    print(add(2, 3))

`qantara --lenient example.py` بيطلع `add` عادي و`broken` كـ stub، والبرنامج يطبع 5.

### 2) حقن Rust يدوي (escape hatch)

- بلوك بين `# qantara: raw-rust begin` و `# qantara: raw-rust end` بيتنسخ حرفيًا في الـ Rust المولّد عند مستوى الموديول (بعد الـ helpers وقبل `fn main`).
- حط `# qantara: rust-fn` على السطر اللي قبل `def` فأي دالة كده قنطرة تفحص توقيعها للنداءات بس ما تولّدش جسمها؛ اكتب نسختها بـ Rust في البلوك وبنفس الاسم.

مثال:

    # qantara: rust-fn
    def half(x):
        return x // 2

    # qantara: raw-rust begin
    fn half(x: i64) -> i64 {
        x / 2
    }
    # qantara: raw-rust end

    print(half(10))

الـ Rust المولّد فيه `fn half(...)` اللي كتبتها وتحتها دوال بايثون التانية، والاتنين بيطبعوا 5.

## الوضع الدينامي (QVal)

فيه متغير محلي في دالة بياخد قيم من أكتر من نوع أساسي (int / float / str / bool) — زي `x = 1` وبعدها `x = "text"` وبعدها `x = 2.5` — قنطرة ما ترفضش الدالة، بتحوّل المتغير لـ`QVal`:

    #[derive(Clone)]
    enum QVal {
        Int(i64),
        Float(f64),
        Str(String),
        Bool(bool),
    }

- الترقية تلقائية من غير أي flag: أول ما المتغير المحلي يتسندله نوعين مختلفين من الأربعة، قنطرة تعتبره `QVal` من أول إسناد (`let mut x: QVal = qint(1);`) وباقي الإسنادات تتحوّل بـ`qstr` / `qfloat` / `qbool`.
- العمليات بتمر عبر مساعدات: `__qval_add/sub/mul/div/floordiv/mod/pow` بقواعد بايثون (ترقية int+float لـfloat، جمع النصوص، `int + str` بيرفع `TypeError`، القسمة على صفر `ZeroDivisionError`)، و`__qval_eq/lt/le/gt/ge` للمقارنة، و`__qval_truthy` للشروط في if/while، و`__qval_str` و`__qval_repr` للطباعة وf-strings، و`__qval_len` و`__qval_index` للنصوص، و`__qval_to_int/__qval_to_float` للتحويل.
- الحدود في النسخة الأولى: المتغيرات المحلية جوه الدوال بس (مش البارامترات ولا القيم الراجعة ولا متغيّر الحلقة في `for`)، والأنواع المدعومة int/float/str/bool بس (لو حطيت list أو dict في متغير QVal بيطلع خطأ واضح)، و`and/or` بيرجع QVal، والفهرسة على QVal للنصوص بعدد صحيح بس.
- التكلفة: كل عملية على QVal فيها فحص نوع وقت التشغيل (branch) — أبطأ شوية من الكود الثابت اللي نوعه معروف، ومقابلها بتقبل كود بايثون اللي نوعه بيتغير.

مثال:

    def f():
        x = 1
        print(x + 2)
        x = "text"
        print(x + "!")
        x = 2.5
        print(x * 2)

يتولّد فيه `let mut x: QVal = qint(1);` وبعدها `x = qstr(...)` وبعدها `x = qfloat(...)`، والبرنامج يطبع 3 وtext! و5.0 زي بايثون بالظبط.
