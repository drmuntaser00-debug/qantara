# قنطرة (Qantara)

قنطرة = «جسر». أداة مكتوبة بـ Rust تحوّل كود Python (وكمان JavaScript وTypeScript وGo بنطاق معلن) إلى كود Rust، لنطاق معلن من كل لغة، ومتحققة باختبارات تقارن ناتج التشغيل مع Python وNode وGo.

## الحالة

نسخة v0.28.0. فيه **ثلاث واجهات أمامية**:

1. **Python → Rust** (من v0.1): يحلل Python إلى AST، يستنتج الأنواع ويبني بيئة الرموز، ثم يولّد كود Rust مستقل مع دوال مساعدة مدمجة تُختار فقط اللي يستخدمها البرنامج فعليًا.
2. **JavaScript وTypeScript (نطاق معلن) → Rust** (من v0.24.0، ونطاق TS من v0.26.0، وموسّعة في v0.25.0 وv0.27.0، في `src/js/`): lexer وparser وAST وcodegen مكتوبين من الصفر، والكود المولّد يستخدم runtime ديناميكي `JsVal` صغير (std فقط) فناتج `console.log` يطابق Node بالظبط. نفس الواجهة بتقبل **TypeScript** (`.ts`/`.mts`، والأنواع بتُقرأ وتُتجاهل).
3. **Go (نطاق معلن) → Rust** (من v0.28.0، في `src/go/`): lexer وparser وAST وcodegen مكتوبين من الصفر، وبما إن Go ذات أنواع ثابتة فالكود المولّد يستخدم **أنواع Rust حقيقية** (`int -> i64`، `string -> String`، `[]T -> Vec<T>`، `map[K]V -> HashMap`، `struct` → struct)، ومساعدات طباعة `GoStr` تطبع الشرائح والمصفوفات بنفس شكل Go (`[1 2 3]`).

الكود المولّد يعتمد على Rust القياسي فقط (`std`)، فيمكن تصريفه بـ `rustc` مباشرة أو تشغيله كمشروع Cargo عبر `--emit-dir`. الاختيار بين الواجهات تلقائي من الامتداد: `.js`/`.mjs` → JavaScript، `.ts`/`.mts` → TypeScript، `.go` → Go، وأي حاجة تانية (`.py`) → Python، ويمكن تجبر اللغة بـ `--lang js|ts|go|py`.

## بنية المشروع

| المسار | المحتوى |
|---|---|
| `src/lib.rs` | نقاط الدخول العامة (`convert`, `check`, `convert_file`, `convert_js`, `check_js`, `convert_ts`, `check_ts`, `convert_go`, `check_go`) |
| `src/lexer.rs`, `src/parser.rs`, `src/ast.rs` | تحليل Python (lexer/parser/AST) |
| `src/types/` | الأنواع الأساسية (`Ty`, `FuncSig`, ...), جمع البرنامج، استنتاج الأنواع، المكتبات القياسية، الأصناف |
| `src/codegen/` | توليد Rust: `mod` (`Gen`), `runtime`, `expr`, `stmt`, `func`, `builtins`, `lib_std`, `qval`, `ir_emit` |
| `src/ir/` | التمثيل الوسيط المكتوب الأنواع: `mod`, `lower`, `opt` (المحسّن) |
| `src/project.rs`, `src/project_v2.rs`, `src/symtab.rs`, `src/multierror.rs`, `src/cache.rs` | المشاريع متعددة الملفات، جدول الرموز، جمع الأخطاء، الكاش |
| `src/hoist.rs`, `src/raw.rs`, `src/stdlib2.rs` | الدوال المحلية على IR، بلوك Rust اليدوي، مكتبات إضافية |
| **`src/js/`** | **واجهة JavaScript/TypeScript**: `ast.rs`, `lexer.rs`, `parser.rs`, `codegen.rs`, `js_emit.rs` (مسح الأنواع لـJavaScript), `runtime.txt`, `mod.rs` |
| **`src/go/`** | **واجهة Go**: `ast.rs`, `lexer.rs` (فاصلة منقوطة تلقائية), `parser.rs`/`parser2.rs`, `codegen.rs`..`codegen4.rs` (Rust بأنواع حقيقية), `mod.rs` |
| `src/diag.rs`, `src/json.rs` | التشخيصات المنظمة (سطر:عمود, كود, اقتراح) وJSON |
| `src/mcp.rs`, `src/http.rs`, `src/bin/qantara_mcp.rs` | خادم MCP (stdio و HTTP) مع أدوات convert/check/verify/version |
| `tests/` | اختبارات Python (fixtures + golden + CLI + MCP) و`tests/js.rs` لـJavaScript و`tests/ts.rs` لـTypeScript و`tests/go.rs` لـGo |
| `fixtures_go/` | fixtures للـGo (11) |
| `fixtures/` و`fixtures_js/` و`fixtures_ts/` | fixtures للـPython (87) وللـJavaScript (22) وللـTypeScript (10) |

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
| الملف والاستيراد | `package main` (غيره مرفوض)، `import "fmt"` و`"strings"` و`"strconv"` و`"math"` (أي استيراد تاني برسالة واضحة)، والصيغة المجمّعة `import ( ... )` |
| الدوال | `func main()` ودوال تانية بعدد معاملات وقيمة رجوع واحدة، المعاملات المتجمعة `a, b int`، والاستدعاء الذاتي؛ تعدد قيم الرجوع `(int, error)` مرفوض برسالة صريحة |
| المتغيرات والثوابت | `var x int = 1`، `var x = 1`، `var x, y int`، `:=`، `const` (بما فيها كتل `const (...)`) |
| الأنواع | `int`, `int64`, `int32`, `float64`, `string`, `bool`, `rune`، `[]T`، `[N]T`، `map[K]V`، `struct` |
| الحرفيّات | أرقام عشرية/hex `0x`/ثنائية/ثمانية، أعداد عائمة، نصوص `"..."` واسترنجات خامة `` `...` ``، `'a'`، `true/false` |
| التحكم | `if/else if/else` مع init، `for` (بثلاثة أجزاء / شرط / لانهائي) و`for range` على الشرائح والمصفوفات والخرائط، `switch` بقيمة أو مختلفة (tagless) مع `case` متعدد و`default` وinit، `break`/`continue`، `return` |
| الشرائح والمصفوفات | `[]int{1, 2}`، `[3]int{7, 8, 9}`، `append` (بما فيه `append(s, other...)`)، `len`، `make([]T, n)`، الفهرسة والإسناد، والتقطيع `x[a:b]`/`x[:b]`/`x[a:]` |
| الخرائط | `map[string]int{...}`، `make(map[K]V)`، `m[k]` (بترجع القيمة الصفرية لو مش موجودة)، `m[k] = v`، `m[k] += v`، `delete(m, k)`، `v, ok := m[k]`، `for k, v := range m` |
| النصوص | `+`، `len`، `s[i]` (بايت)، التقطيع، و`strings.ToUpper/ToLower/Contains/HasPrefix/HasSuffix/Split/Join/TrimSpace/Index/ReplaceAll/Repeat/Count/Fields` |
| strconv وmath | `strconv.Itoa`، `Quote`، `FormatFloat(.., 'f', ..)`؛ و`Atoi`/`ParseFloat` بصيغة القيمتين `n, _ := strconv.Atoi(s)`؛ و`math.Sqrt/Abs/Floor/Ceil/Max/Min/Pow` و`math.Pi/E` |
| الأصناف والطرق | `type Point struct { X int; Y int }`، طرق بـvalue receiver أو pointer receiver (`func (p *Point) Move(...)` تعدّل الحقول)، `Point{X: 1}` مع القيم الصفرية للحقول الناقصة، ومؤشرات `&x`/`*p` بشكل مصغّر |
| الطباعة | `fmt.Println`/`Print`/`Printf`/`Sprintf`: `Println` بيطبع الشرائح والمصفوفات زي Go `[1 2 3]`، و`Printf` يدعم `%d %s %f %.2f %v %t %q %c %%` والعرض `%5d`, `%-5d`, `%05d`, `%10s` |

### الأنواع المولّدة

| Go | Rust |
|---|---|
| `int`, `int64`, `int32` | `i64` |
| `float64` | `f64` |
| `string` | `String` |
| `bool` | `bool` |
| `rune` | `char` |
| `[]T` | `Vec<T>` |
| `[N]T` | `[T; N]` |
| `map[K]V` | `std::collections::HashMap<K, V>` |
| `struct` | `struct` مع `#[derive(Clone, Debug)]` |
| `*T` | `&mut T` |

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

- **بدون goroutines** (`go`)، `defer`، `select`، `goto`، `fallthrough`، القنوات (`chan`)، الدوال المجهولة (`func(...) { ... }`)، `interface`، `nil`، `iota`، والأصناف المembedدة — كلها برسالة خطأ بسطر:عمود.
- **قيمة رجوع واحدة فقط**؛ تعدد القيم `(T, error)` مرفوض (استثناء: `strconv.Atoi`/`ParseFloat` بصيغة القيمتين)، ومفيش `error` كنوع.
- **الاستيرادات المقبولة أربعة فقط** (`fmt`, `strings`, `strconv`, `math`)؛ أي حزمة تانية برسالة واضحة.
- **حرفيات `fmt`**: `Printf`/`Sprintf` بيقبلوا نص صيغة حرفيًا فقط؛ `%x %b %o %e %g` مرفوضة بأخطاء واضحة (لو حابب `%x` اتطلب في إصدار جاي).
- **الطباعة**: طباعة `struct` أو مؤشر مباشرة بـ`Println` مرفوضة (اطبع الحقول)، و`fmt.Print` مايضيفش مسافات تلقائيًا بين المعاملات.
- **الخرائط**: ترتيب التكرار غير محدد (HashMap) زي Go؛ ماينفعش `&m[k]` ولا زيادة `map index` إلا بـ`m[k] += v` (مدعومة).
- **المؤشرات**: `&x`/`*p` مدعومان بشكل مصغّر للـstruct receivers فقط تقريبًا (مفيش مؤشرات دالة ولا `nil` ولا `new(T)`).
- **stdin/argv وI/O** وtime/errors/timeouts خارج النطاق؛ الـ`uint*` و`float32` بيتحولوا لـ`i64`/`f64`.
- **الأعداد الصحيحة**: `int` → `i64` دايمًا حتى لو الكود معوّل على `int` 32-bit على منصات تانية.
- **`const` النصي** لازم يكون نص حرفي (أو مقارنة نصية constant)، و`for range` على النص مش مدعومة.
- **توقيت التشغيل**: `continue` في حلقة بثلاثة أجزاء بيشغّل خطوة الـpost (تصحيح ناتج عن توليده كـ`while`)؛ بحيرات `fmt` الحرفية مع الجداول الكبيرة (`%10.3f`) مدعومة عرضًا لكن مفيش دعم لكل flags.

### اختبارات Go

`fixtures_go/` فيه 11 fixture: `01_hello`، `02_arith`، `03_control`، `04_slices`، `05_maps`، `06_strings`، `07_switch`، `08_struct`، `09_funcs`، `10_fmt_math`، `11_consts`. و`tests/go.rs` بيترجم كل fixture لـRust ويصرّفه بـ`rustc` ويشغّله ويقارن stdout بالبايت مع `go run <file>` (مع `GOCACHE` مؤقت و`GO111MODULE=off`)؛ لو `go` مش موجود في PATH الاختبار بيتخطى برسالة واضحة. على CI (`ubuntu-latest`) الـGo موجود فالـ11 fixture بتتقارن كلها. كمان فيه اختبارات CLI (اكتشاف `.go`، `--lang go`، stdin، JSON diagnostics) وأدوات MCP (convert/check/verify).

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
| `math.*` | دوال وثوابت `f64`/`i64` القياسية |
| `random.*` | مولّد xorshift ببذرة ثابتة (نتائج حتمية، مش نفس تسلسل Python) |
| `datetime` | `QDate`/`QDateTime`/`QTimeDelta` بحساب مدني UTC و`strftime` |
| `collections` | `Counter`/`defaultdict`/`deque`/`OrderedDict` على HashMap/VecDeque |
| `json` | `QJson` مع `dumps(indent=, sort_keys=)` و`loads` وقراءة/كتابة ملفات |
| `re` | محرك مبسط: حروف، `.`, `* + ?`, `[...]`, `\d \w \s`, `^ $`, `|`, مجموعات التقاط |
| `hashlib`/`base64` | SHA-256 وMD5 وbase64 نقيّين بـRust داخل الكود المولّد |
| `argparse` | قراءة `std::env::args` مع `--name`, `store_true`, `default=` |
| `sys`/`os`/`os.path` | `std::env`/`std::fs`/`std::path` (`makedirs(exist_ok=)`, `getenv`, `cpu_count`, ...) |
| `itertools` | chain/product/combinations/accumulate/islice/groupby/count/cycle/zip_longest/takewhile/dropwhile/filterfalse/starmap/permutations... |
| `functools` | `reduce`, `partial`, `@lru_cache` (passthrough)، `@wraps` |
| `pathlib` | `QPath`: `read_text/write_text/exists/mkdir/unlink/glob/iterdir/with_suffix/stat` والدمج بـ`/` |
| `csv` | reader/writer/DictReader/DictWriter مع `delimiter=` |
| `time`/`statistics`/`string` | `sleep`/`SystemTime`، mean/median/stdev/mode/variance، ثوابت string و`capwords` |
| `heapq`/`bisect`/`textwrap`/`operator`/`io` | قائمة مرتّبة عند كل عملية، بحث ثنائي وإدراج، لف كلمات، عمليات ثنائية و`itemgetter`، `QStringIO` |

## القيود

- النطاق معلن: أي كود خارج الجداول يُرفض برسالة واضحة (أو بيتحول stub مع `--lenient` وتحذير `E010`).
- قيم `dict`/قائمة/مجموعة لازم تكون من نوع واحد.
- `random.seed(n)` تسلسل حتمي لكنه مختلف عن Mersenne Twister.
- `@dataclass` بدون قيم افتراضية للحقول حاليًا، و`@lru_cache` بدون تخزين مؤقت حقيقي.
- `argparse` الحد الأدنى: arguments اختيارية بـ`--name` فقط.
- الدوال المساعدة تُضمَّن حسب الاستخدام: برنامج `print(1)` يولّد حوالي 3.1KB بدل ~80KB.
- `str.format` و`%` يحتاجان نص صيغة حرفيًا، والصيغ المدعومة `{}`/`{N}`/`{name}` و`:.Nf` و`:d` و`:s`.
- `json.dumps` يقبل `indent=` و`sort_keys=True` فقط؛ `Path.glob` أنماط بسيطة بدون `**`؛ `itertools.count/cycle` بحد أقصى 10000 عنصر.
- `urllib` وطلبات الشبكة غير مدعومة.

## المشاريع المتعددة والـ CLI

- الملفات المحلية (`import helper`, `from helper import add`, `import pkg.mod`) تُقرأ وتُدمج في نفس ملف Rust الناتج بأسماء مثل `helper__add` أو `pkg__mod__sym`، وكود التهيئة العلوي للموديول قبل كود الملف الرئيسي.
- `if __name__ == "__main__":` يُنفَّذ في الملف الرئيسي فقط، ويُلغى في الموديولات المستوردة.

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

- `qantara-mcp` خادم MCP على stdio (JSON-RPC 2.0) بأدوات: `convert` (Python/JavaScript/TypeScript/Go → Rust)، `check`، `verify` (تصريف الكود المولّد بـ`rustc` ومقارنة الناتج مع `python3` أو `node` أو `go run` أو `expected_stdout`)، و`version`. كل أداة تقبل `path` أو `source`، و`filename`، و`lang` (`py|js|ts|go`، واكتشاف تلقائي من `.js`/`.mjs`/`.ts`/`.mts`/`.go`).
- وضع HTTP بـ`--http [addr:port]` (افتراضي `127.0.0.1:8765`): `POST /mcp`، `GET /health`، فحص `Origin` (localhost فقط إلا بـ`QANTARA_MCP_ALLOW_ORIGIN`)، وتوكن اختياري `QANTARA_MCP_TOKEN` عبر `Authorization: Bearer` أو `?token=`.
- تفاصيل التسجيل في Claude Desktop/Cursor و`docs/MCP.md`.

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
