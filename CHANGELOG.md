# سجل التغييرات — قنطرة (Qantara)

## v0.25.0 (2026-12-30) — واجهة JavaScript: closures وأصناف وتحكم موسّع وJSON

- **closures ودوال أعلى-رتبة**: دوال السهم بقت قيم `JsVal::Fn` (جدول دوال مولّد `__js_dispatch` + `JsClosure { id, env }` بالمتغيرات الحرة الملتقطة)، و`map/filter/reduce/forEach/find/findIndex/some/every/sort(compareFn)` بتاخد arrow أو دالة مسمّاة، و`const f = x => x + offset` و`makeAdder(7)(3)` شغالين.
- **الأصناف**: `class` مع `constructor` وmethods وحقول أصناف `field = expr` و`new` و`this` و`static`، و`extends` (وراثة بسيطة بدمج الحقول والطرق وتنفيذ جسم الأب قبل الابن في الـconstructor)؛ الكائنات بقت `Rc<RefCell<..>>` فـ`this.count += n` جوه method بيعمل على نفس الكائن.
- **تحكم موسّع**: `switch/case/default` مع fallthrough صح و`break` جواه، وternary `a ? b : c`، و`throw` للحروف و`throw new Error(