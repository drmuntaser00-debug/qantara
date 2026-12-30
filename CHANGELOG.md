# سجل التغييرات — قنطرة (Qantara)

## v0.24.0 (2026-12-30) — الواجهة الثانية: JavaScript (نطاق معلن) → Rust

- **واجهة أمامية جديدة بالكامل لـ JavaScript** في `src/js/` (بدون أي crates خارجية): `ast.rs` (الجمل والتعبيرات والعوامل)، `lexer.rs` (رموز مع سطر:عمود، نصوص بعلامة مفردة/مزدوجة، أرقام int/float وأسس، template literals مع `${...}` وnested، تعليقات `//` و`/* */`، كل معاملات JS)، `parser.rs` (recursive descent مع أسبقية المعاملات الصحيحة و`**` يمينية، ودوال السهم، وASI اختياري للفاصلة المنقوطة)، `codegen.rs` (توليد Rust مستقل).
- **runtime دينامي `JsVal`** مضمّن في الكود المولّد (`src/js/runtime.txt`): `Undef | Null | Bool | Num(f64) | Str | Arr | Obj` — الأرقام كلها f64 وتُطبع زي JavaScript (`3` مش `3.0`، `0.1+0.2` = `0.30000000000000004`، `NaN`/`Infinity`)، و`+` بيجمع نصوص لو أحد الطرفين نص، و`console.log` بيطبع `true`/`false` و`undefined`/`null` والمصفوفات والكائنات بنفس شكل Node (`[ 1, 2 ]` و`{ a: 1 }` و`[ 'a', 'b' ]`).
- **المدعوم**: `let/const/var` وإعادة الإسناد و`= += -= *= /= %=` و`++/--`؛ `function` مع `return` والاستدعاء الذاتي؛ دوال السهم `(a, b) => ...` و`x => ...` (0–2 بارامتر، جسم تعبير أو بلوك)؛ `if/else if/else`؛ `while` مع `break/continue`؛ `for (init; cond; step)` (بحلقات موسومة عشان `continue` يكمّل الـstep) و`for (const x of arr)`؛ `console.log`؛ `Math.floor/ceil/round/abs/sqrt/pow/min/max/trunc/sign` وثوابت `Math.PI/E/LN2/LN10/SQRT2`؛ `parseInt/parseFloat/Number/String/Boolean/isNaN/isFinite/Array.isArray`؛ النصوص (`length, toUpperCase, toLowerCase, trim, trimStart, trimEnd, slice, substring, indexOf, includes, startsWith, endsWith, split, repeat, charAt, charCodeAt, concat, replace, toString`)؛ المصفوفات (`length, push, pop, shift, unshift, join, indexOf, includes, slice, reverse, sort, concat`)؛ الكائنات كـ maps (`obj.key` و`obj["key"]` قراءة وإسناد، `hasOwnProperty`)؛ template literals؛ الفهرسة `arr[i]` وإسنادها؛ `null`/`undefined`/`NaN`/`Infinity`.
- **CLI**: اكتشاف تلقائي من الامتداد `.js`/`.mjs`، و`--lang js|py` (و`--lang=js`) للتجاوز ويعمل مع stdin `-`، و`--check` للـJS بنفس التشخيصات `line:col` عبر `diag` والـJSON diagnostics.
- **MCP**: `convert` و`check` و`verify` بقت تقبل `.js`/`.mjs` من `path` أو `filename` أو من وسيط `lang: "js"`، والـ`verify` للـJS بيصرّف الـRust ويقارن ناتجه مع `node` (أو `expected_stdout`).
- **اختبارات**: `tests/js.rs` — يترجم كل `fixtures_js/*.js` (10 fixtures: hello/طباعة، حساب وأسبقية، شروط ومتغيرات، حلقات وbreak/continue/FizzBuzz، دوال وسهمية واستدعاء ذاتي، مصفوفات وfor..of، نصوص وطرقها، template literals ونesting، كائنات get/set، Math وتحويلات) لـRust، يصرّفها بـ`rustc`، يشغّلها ويقارن stdout بالبايت مع `node <file>` (وبيتخطّى برسالة واضحة لو node مش موجود)، + اختبارات للـCLI والـJSON diagnostics والـMCP. الإجمالي 8 اختبارات JS جديدة.
- **القيود**: مفيش `class/new/this/switch/try/throw/typeof/instanceof/delete/import/async/await/yield` (خطأ واضح بسطر:عمود)، ولا closures ولا `map/filter/reduce`، ولا ternary ولا bitwise ولا spread/destructuring.
- **الوثائق**: قسم «الواجهة الثانية: JavaScript» في README، وهذا السجل، وCargo.toml/Cargo.lock إلى 0.24.0.

## v0.23.0 (2026-12-30) — بدل الرفض: الوضع الدينامي (QVal)

- `Ty::QVal` + enum `QVal` في الـruntime المولّد (`Int(i64) | Float(f64) | Str(String) | Bool(bool)`)، مع مساعدات `qint/qfloat/qstr/qbool` والحساب بقواعد بايثون (ترقية int+float، جمع النصوص، `//` و`%` و`**`، رفع `TypeError`/`ZeroDivisionError`)، والمقارنة، والـtruthy، والطباعة وf-strings، و`len()` والفهرسة.
- ترقية تلقائية: المتغير المحلي اللي بيتسند له أكتر من نوع أساسي يتحوّل `QVal` (`let mut x: QVal = qint(1);`) بدون أي flag.
- fixtures `86_qval_basic` و`87_qval_mix` + تحديث `tests/golden/INDEX.md` (87 fixture) واختبارات وحدة في `src/codegen/qval.rs`.

## v0.22.0 (2026-12-30) — بدل الرفض: الوضع المتسامح وescape hatch

- `--lenient` (و`QANTARA_LENIENT=1`): الدالة/الطريقة اللي تفشل تتحوّل stub في Rust بيرمي `panic!(...)` مع تحذير `warning[E010]` تحت اسم الدالة والسبب؛ الافتراضي لسه صارم.
- بلوك Rust يدوي بين `# qantara: raw-rust begin/end` يُنسخ حرفياً قبل `fn main`، ودالة `# qantara: rust-fn` يتفحّص توقيعها ويتجاهل توليد جسمها.
- اختبارات للوضع المتسامح وبلوك raw-rust.

## v0.21.0 — 2026-12-30
- الدوال المحلية على IR (`src/hoist.rs`) بدون closures، و@wraps، وstdlib جزء 2 (itertools/heapq/bisect/textwrap/pathlib/csv/StringIO/collections/statistics/operator) وfixture `82_local_functions`.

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

> ملاحظة: بنود الإصدارات القديمة (v0.1.0–v0.23.0) كانت محفوظة بترميز UTF-8 تالف (mojibake)، فتم اختصارها هنا في سطر لكل إصدار بعد إصلاح الترميز؛ النص الكامل لكل إصدار موجود في وسمه على GitHub (Tags/Releases) وفي تاريخ Git.
