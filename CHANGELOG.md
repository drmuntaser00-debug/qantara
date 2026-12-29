# سجل التغييرات — قنطرة (Qantara)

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
