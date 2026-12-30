# قنطرة (Qantara)

قنطرة = «جسر». أداة مكتوبة بـ Rust تحوّل كود Python (وكمان JavaScript وTypeScript بنطاق معلن) إلى كود Rust، لنطاق معلن من كل لغة، ومتحققة باختبارات تقارن ناتج التشغيل مع Python وNode.

## الحالة

نسخة v0.27.0. فيه **واجهتان أماميتان** (JavaScript + TypeScript وPython):

1. **Python → Rust** (من v0.1): يحلل Python إلى AST، يستنتج الأنواع ويبني بيئة الرموز، ثم يولّد كود Rust مستقل مع دوال مساعدة مدمجة تُختار فقط اللي يستخدمها البرنامج فعليًا.
2. **JavaScript (نطاق معلن) → Rust** (من v0.24.0، وموسّعة في v0.25.0 وv0.27.0، في `src/js/`): lexer وparser وAST وcodegen مكتوبين من الصفر، والكود المولّد يستخدم runtime ديناميكي `JsVal` صغير (std فقط) فناتج `console.log` يطابق Node بالظبط. ومن v0.26.0 نفس الواجهة بتقبل **TypeScript** كمان (`.ts`/`.mts`، والأنواع بتُقرأ وتُتجاهل).

الكود المولّد يعتمد على Rust القياسي فقط (`std`)، فيمكن تصريفه بـ `rustc` مباشرة أو تشغيله كمشروع Cargo عبر `--emit-dir`. الاختيار بين الواجهتين تلقائي من الامتداد: `.js`/`.mjs` → JavaScript، `.ts`/`.mts` → TypeScript، وأي حاجة تانية (`.py`) → Python، ويمكن تجبر اللغة بـ `--lang js|ts|py`.

## بنية المشروع

| المسار | المحتوى |
|---|---|
| `src/lib.rs` | نقاط الدخول العامة (`convert`, `check`, `convert_file`, `convert_js`, `check_js`, `convert_ts`, `check_ts`) |
| `src/lexer.rs`, `src/parser.rs`, `src/ast.rs` | تحليل Python (lexer/parser/AST) |
| `src/types/` | الأنواع الأساسية (`Ty`, `FuncSig`, ...), جمع البرنامج، استنتاج الأنواع، المكتبات القياسية، الأصناف |
| `src/codegen/` | توليد Rust: `mod` (`Gen`), `runtime`, `expr`, `stmt`, `func`, `builtins`, `lib_std`, `qval`, `ir_emit` |
| `src/ir/` | التمثيل الوسيط المكتوب الأنواع: `mod`, `lower`, `opt` (المحسّن) |
| `src/project.rs`, `src/project_v2.rs`, `src/symtab.rs`, `src/multierror.rs`, `src/cache.rs` | المشاريع متعددة الملفات، جدول الرموز، جمع الأخطاء، الكاش |
| `src/hoist.rs`, `src/raw.rs`, `src/stdlib2.rs` | الدوال المحلية على IR، بلوك Rust اليدوي، مكتبات إضافية |
| **`src/js/`** | **واجهة JavaScript/TypeScript**: `ast.rs`, `lexer.rs`, `parser.rs`, `codegen.rs`, `js_emit.rs` (مسح الأنواع لـJavaScript), `runtime.txt`, `mod.rs` |
| `src/diag.rs`, `src/json.rs` | التشخيصات المنظمة (سطر:عمود, كود, اقتراح) وJSON |
| `src/mcp.rs`, `src/http.rs`, `src/bin/qantara_mcp.rs` | خادم MCP (stdio و HTTP) مع أدوات convert/check/verify/version |
| `tests/` | اختبارات Python (fixtures + golden + CLI + MCP) و`tests/js.rs` لـJavaScript و`tests/ts.rs` لـTypeScript |
| `fixtures/` و`fixtures_js/` و`fixtures_ts/` | fixtures للـPython (87) وللـJavaScript (22) وللـTypeScript (10) |

## الواجهة الثانية: JavaScript

من v0.24.0 قنطرة عندها واجهة أمامية تانية: **JavaScript (نطاق معلن) → Rust**، منفصلة تمامًا عن مسار Python (`src/js/`). الاختيار تلقائي من الامتداد: `.js` أو `.mjs` بتمشي على واجهة JavaScript. ويمكن تجبر اللغة بـ `--lang js` أو `--lang py` (شغال مع stdin `-` كمان).

### التشغيل

    qantara app.js -o app.rs
    rustc --edition=2021 app.rs -o app && ./app
    qantara --check app.js
    qantara --lang js - < app.js

الكود المولّد ملف Rust واحد مستقل (std فقط) بيشيل معاه runtime صغير اسمه `JsVal`:

    #[derive(Clone, Debug)]
    enum JsVal {
        Undef,
        Null,
        Bool(bool),
        Num(f64),
        Str(String),
        Arr(Vec<JsVal>),
        Obj(Rc<RefCell<Vec<(String, JsVal)>>>),
        Fn(Rc<JsClosure>),
    }

الدوال والأسهم بقت قيم `JsVal::Fn` (جدول دوال مولّد `__js_dispatch` + `JsClosure { id, env }` بالمتغيرات الحرة الملتقطة)، والكائنات `Rc<RefCell<..>>` فـ`this` والإسناد على نفس الكائن شغالين.

### المدعوم في النطاق

| المجال | المدعوم |
|---|---|
| المتغيرات | `let` / `const` / `var` (كلهم متغيرات Rust قابلة للإسناد)، إعادة الإسناد، `= += -= *= /= %=`، `++` و`--` (قبل وبعد)، فك التسلسل الهدّام `const [a, b] = arr` و`const { x, y: z } = obj` |
| القيم | أرقام (`f64` زي JavaScript بالظبط)، نصوص بعلامة `'` أو `"` أو backtick، `true/false`، `null`، `undefined`، `NaN`، `Infinity`، مصفوفات `[...]`، كائنات `{ key: value }` (maps بمفاتيح نصية) |
| العمليات | `+ - * / % **`، المقارنات `== != === !== < <= > >=`، المنطقية `&& \|\| !` (بقصر الدائرة)، السالب الأحادي `-x`، ternary `a ? b : c` |
| التحكم | `if / else if / else`، `while`، `for (init; cond; step)`، `for (const x of arr)`، `break` و`continue`، `switch/case/default` مع fallthrough صح |
| الدوال وclosures | `function name(a, b) { ... }` مع `return` والاستدعاء الذاتي وباقي المعاملات `...rest`؛ دوال السهم `const f = (a, b) => ...` أو `x => ...`؛ الـclosure بيلتقط المتغيرات الخارجية وقت الإنشاء (`const f = x => x + offset`، `makeAdder(7)(3)`)؛ استدعاء قيمة دالة محفوظة في متغير |
| دوال أعلى-رتبة | `arr.map/filter/reduce/forEach/find/findIndex/some/every/sort(compareFn)` بـarrow أو دالة مسمّاة |
| الأصناف | `class` مع `constructor` وmethods وحقول `field = expr` و`new` و`this` و`static`، و`extends` (وراثة بسيطة بدمج الحقول والطرق والـconstructor) |
| الأخطاء | `throw "msg"` و`throw new Error("msg")` (كمان `TypeError`/`RangeError`)، و`try/catch/finally` بـ`return` جوه `try`/`catch` شغال |
| تفكيك/spread | `[...arr, x]`، `{...obj, k: v}`، `f(...args)`، `...rest` في الدوال والأسهم |
| JSON | `JSON.stringify` (كائنات/مصفوفات/نصوص/أرقام/bool/null) و`JSON.parse` (recursive descent) |
| الطباعة | `console.log(...)` بعدة وسائط — نفس شكل Node: `true/false`، `undefined`، `[ 1, 2 ]`، `{ a: 1 }`، `[ 'a', 'b' ]` |
| النصوص | `length`، الفهرسة `s[i]`، `toUpperCase`، `toLowerCase`، `trim`، `trimStart`، `trimEnd`، `slice`، `substring`، `indexOf`، `includes`، `startsWith`، `endsWith`، `split`، `repeat`، `charAt`، `charCodeAt`، `concat`، `replace` |
| المصفوفات | `length`، الفهرسة والإسناد `a[i] = v`، `push`، `pop`، `shift`، `unshift`، `join`، `indexOf`، `includes`، `slice`، `reverse`، `sort`، `concat`، `for..of` |
| الكائنات | `obj.key` و`obj["key"]` قراءة وإسناد، `hasOwnProperty` |
| الدوال المدمجة | `Math.floor/ceil/round/abs/sqrt/pow/min/max/trunc/sign` و`Math.PI/E/LN2/LN10/SQRT2`، `parseInt`، `parseFloat`، `Number`، `String`، `Boolean`، `isNaN`، `isFinite`، `Array.isArray` |

### مثال

    const nums = [3, 1, 4, 1, 5];
    let sum = 0;
    for (const n of nums) {
        sum += n;
    }
    const user = { name: "Mona", score: sum };
    console.log(`hello ${user.name}, total = ${sum * 2}`);
    console.log(user);
    if (sum > 10) {
        console.log("big");
    }

يطبع:

    hello Mona, total = 28
    { name: 'Mona', score: 14 }
    big

يتولّد منه `fn main` فيه `let mut __v_nums: JsVal = JsVal::Arr(vec![...]);`، وحلقات `for` بتتحول لـ`loop` بليبلات عشان `continue` يكمّل الـstep، والدوال بتتحول لـ`fn __f_<id>(__env, __args) -> JsVal` مربوطة بجدول، والـclosures بـ`__make_fn(id, env)` — فالاستدعاء قبل التعريف (hoisting) شغال، والاستدعاء بعدد وسائط أقل أو أكتر شغال (`undefined` للناقص).

### القيود (خارج النطاق)

- مفيهوش `super` ولا `import/export`/`async/await`/`yield` ولا RegExp ولا Date ولا I/O — بترجع خطأ واضح بسطر:عمود.
- `Math.random` مرفوضة عن قصد (المخرجات حتمية) ورسالة الخطأ بتوضح كده.
- الـgetters/setters مدعومة للأصناف والكائنات بشكل بسيط (instance accessors)، ومفيش static accessors ولا خصائص على الـprototype.
- الـclosures بتلتقط المتغيرات بالمرجع (`Rc<RefCell<JsVal>>`) فالإسناد لمتغير خارجي جوه closure بيظهر برّه، لكن مفيش `var` hoisting ولا scoping على مستوى البلوك زي JS الكامل.
- تفكيك المعاملات بسيط (`({a, b}) => ...`) والافتراضية `(a = 1)` بتتحوّل لفحص `undefined` أول الدالة.
- `for..in` على مفاتيح الكائنات (المخفيّة مستبعدة)، و`delete` بيشيل الخاصية أو يخلّي عنصر المصفوفة `undefined`.
- الوراثة المتعددة بكود مستقل، والـconstructor الابن لازم ياخد نفس أسماء بارامترات الأب لو بيستخدمها، ومفيش تفكيك بارامترات غير المدعوم أعلاه.
- الكائنات والـprototypes مش مدعومين (كائنات = maps بمفاتيح نصية بترتيب الإدخال)، و`===` على المصفوفات بيقارن بالقيمة مش بالمرجع؛ والكائنات بتتقارن بالمرجع.
- الأنواع كلها ديناميكية (`JsVal`) فالأداء أبطأ من Python→Rust اللي بيطلع أنواع ثابتة (i64/String/Vec) — الأولوية هنا للتطابق مع ناتج Node مش للسرعة.
- `console.log` بيطبع المصفوفات بأكثر من 6 عناصر في سطر واحد بينما Node بيكسرها أسطر (الفروقات دي في اختباراتنا بتتجنب).

### اختبارات JavaScript

`tests/js.rs` بيترجم كل ملفات `fixtures_js/*.js` (22 fixture) لـRust ويصرّفها بـ`rustc` ويشغّلها ويقارن stdout بالبايت مع `node <file>`. لو `node` مش موجود في PATH الاختبار بيتخطى برسالة واضحة بدل ما يفشل. على CI (`ubuntu-latest`) الـNode موجود، فالمقارنة بتشتغل كاملة.

## TypeScript (نطاق معلن) → Rust

من v0.26.0 قنطرة بتقبل ملفات TypeScript (`.ts`/`.mts`، أو `--lang ts`) وبتعيد استخدام نفس واجهة JavaScript بالكامل: الأنواع بتتقرأ وتُتجاهل (type erasure) والكود المولّد Rust مستقل بنفس runtime `JsVal`، فكل ميزات JavaScript الشغالة شغالة في ملفات TS بنفس الشكل. الاختيار تلقائي من الامتداد: `.ts`/`.mts` → TypeScript، و`.js`/`.mjs` → JavaScript، وأي حاجة تانية → Python.

### التشغيل

    qantara app.ts -o app.rs
    rustc --edition=2021 app.rs -o app && ./app
    qantara --check app.ts
    qantara --lang ts - < app.ts

### المدعوم في TypeScript

- **متغيرات بأنواع**: `let x: number = 1;`، `const s: string = "a";`، `let b: boolean;`، و`let x!: number;` (الـ`!` بعد الاسم بتُتجاهل).
- **دوال وأسهم بأنواع**: أنواع المعاملات وقيمة الرجوع `function f(a: number, b: string): boolean { ... }`، `const g = (n: number): number => n * 2`، ومعاملات اختيارية `b?: string` وباقي معاملات `...rest: number[]`.
- **interfaces وtype aliases**: `interface X { ... }` (مع `extends`) و`type Y = ...;` بيتقروا ويتجاهلوا بالكامل (مفيش أي كود مولّد منهم).
- **Generics في الأنواع**: معلمات عامة للدوال والأصناف والأسهم بتُتجاهل: `function id<T>(x: T): T`، `const wrap = <T>(x: T): T => x`، و`Array<number>`/`Map<K, V>` جوه الأنواع.
- **`as` و`!`**: `x as string` و`obj!.name` بيتجاهلوا (بدون فحص أنواع وقت التشغيل).
- **أصناف TypeScript**: حقول بأنواع `x: number = 1;` أو بدون قيمة `y: string;`، و`public`/`private`/`protected`/`readonly`/`override`/`abstract` على الحقول والـconstructor والمعاملات بتُتجاهل، و`implements` و`extends` بأنواع عامة، وأنواع رجوع الدوال.
- **`enum` بسيط**: enums النصوص والأرقام (`enum Color { Red = "R" }`، `enum Level { Low, Mid = 5, High }`) بتتحوّل لـ`const` object (الأرقام بتتسلسل تلقائيًا). القيم لازم تكون نص أو رقم حرفي.
- **`catch (e: unknown)`** و`for (let i: number = 0; ...)` بأنواع.
- **`export`**: كلمة `export` (و`export default`) و`export { ... }` بتُتجاهل؛ `import` لسه خارج النطاق.
- كل حاجة في قسم JavaScript (closures، أصناف، `switch`، `try/catch`، تفكيك، spread، JSON، template literals، إلخ) شغالة في TS زي ما هي.

### القيود

- **بدون فحص أنواع**: الأنواع بتتقرأ وتُتجاهل؛ مفيش type checker ومفيش تشغيل لـ`interface`/`type`.
- **بدون تحويل غير قابل للمسح**: `namespace`/`module`، decorators، overloads، `abstract` methods المتقدمة، وparameter properties (`constructor(private x: number)`) — الـmodifier بيتجاهل والمتغير لازم يتسند صراحة `this.x = x` جوه الـconstructor.
- **`enum`**: نصوص وأرقام حرفية فقط؛ مفيش حسابات ولا مراجع لأعضاء تانية، ومفيش reverse mapping للأرقام.
- **Generics في النداءات** (`foo<number>(x)`) مش مدعومة في التعبيرات، و`for (const x: T of arr)` بأنواع مش مدعومة (اكتبها من غير نوع).
- **`as const`** بيتجاهل كـ`as` عادي (مش بيغيّر السلوك)، و`import`/`export` من ملفات تانية خارج النطاق.
- `verify` في MCP: بيصرّف الـRust المولّد ويقارن الناتج مع `node` على نسخة JavaScript بعد مسح الأنواع (ملف مؤقت `prog.js`)؛ لو المسح أو `node` مش متاح بيتخطى المقارنة برسالة واضحة (`node_compare`) بدل ما يفشل.

### اختبارات TypeScript

`fixtures_ts/` فيه 10 fixtures: متغيرات ودوال بأنواع، أسهم بأنواع رجوع، interfaces/types، أصناف بـmodifiers، generics، معاملات اختيارية وenums، closures مع template literals، و`as`/`!`. و`tests/ts.rs` بيترجم كل fixture لـRust ويصرّفه ويشغّله ويقارن stdout بالبايت مع `node` وهو شغال على نسخة `strip_types` (JavaScript نقي)، ولو `node` مش موجود بيتخطى برسالة واضحة. كمان فيه اختبارات CLI (`--check`/stdin/`--lang js|ts`)، تشخيصات JSON، وأدوات MCP.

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
- `--check`: فحص الصياغة فقط ويطبع `ok` أو خطأ مع سطر:عمود. نفس العلم شغال للـJavaScript.
- `--lang js|py`: اختيار الواجهة (افتراضيًا من الامتداد).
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

`src/diag.rs` يحوّل رسالة الخطأ إلى تشخيص فيه: الملف، السطر، العمود، السطر من المصدر، مؤشر `^`، كود الخطأ (`E001` صياغة، `E010` ميزة غير مدعومة، `E020` أنواع، `E030` عام)، الرسالة، اقتراح `did you mean`، و`help`. يظهر كبلوك مقروء في CLI أو كـJSON مع `--json-diagnostics`. نفس التشخيصات بتشتغل للـJavaScript (`line L:C`).

## التحسينات (Optimizer)

`src/ir/opt.rs` يشتغل بعد التحويل لـIR وقبل إصدار Rust: طي الثوابت الحسابية (مع الحفاظ على دلالات Python: `//`, `%`, أرقام checked، NaN، قسمة على صفر تترك وقت التشغيل)، طي `if`/`while` الحرفية، وحذف الكود الميت بعد `return/raise/break/continue`. المستوى الافتراضي `basic`، ويمكن إطفاؤه بـ`--no-optimize` أو `--optimize off`.

## وضع HTTP وMCP

- `qantara-mcp` خادم MCP على stdio (JSON-RPC 2.0) بأدوات: `convert` (Python أو JavaScript → Rust)، `check`، `verify` (تصريف الكود المولّد بـ`rustc` ومقارنة الناتج مع `python3` أو `node` أو `expected_stdout`)، و`version`. كل أداة تقبل `path` أو `source`، و`filename`، و`lang` (`py|js`، واكتشاف تلقائي من `.js`/`.mjs`).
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

## الترخيص

AGPL-3.0 (راجع ملف LICENSE).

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
