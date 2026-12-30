import pathlib


def sub(path, old, new, count=1):
    p = pathlib.Path(path)
    s = p.read_text(encoding='utf-8')
    if old not in s:
        raise SystemExit(f'missing in {path}: {old[:80]!r}')
    s = s.replace(old, new, count)
    p.write_text(s, encoding='utf-8')


sub('Cargo.toml', 'version = "0.29.0"', 'version = "0.30.0"')
sub('Cargo.lock', 'name = "qantara"\nversion = "0.29.0"', 'name = "qantara"\nversion = "0.30.0"')

sub('README.md', 'نسخة v0.29.0.', 'نسخة v0.30.0.')
sub('README.md', 'fixtures للـPython (87)', 'fixtures للـPython (93)')
p = pathlib.Path('README.md')
lines = p.read_text(encoding='utf-8').splitlines()
for i, l in enumerate(lines):
    if l.startswith('| `re` |'):
        lines[i] = '| `re` | محرك مبسّط: حروف، `.`, `* + ?`, `[...]`, `\\d \\w \\s`, `^ $`, `|`, مجموعات التقاط، و`match/search/fullmatch` مع `re.IGNORECASE` (ASCII)، و`re.escape` |'
    elif l.startswith('| `datetime` |'):
        lines[i] = '| `datetime` | `QDate`/`QDateTime`/`QTimeDelta` بحساب مدني UTC و`strftime`، و`datetime.now()`، و`date.replace(year=, month=, day=)` |'
    elif l.startswith('| `collections` |'):
        lines[i] = '| `collections` | `Counter`/`defaultdict`/`deque`/`OrderedDict` على HashMap/VecDeque، و`namedtuple` أساسي (حقول، فهرسة، `_asdict`) |'
    elif l.startswith('| `itertools` |'):
        lines[i] = '| `itertools` | chain/product/combinations/accumulate/islice/groupby/count/cycle/zip_longest/takewhile/dropwhile/filterfalse/starmap/permutations/pairwise، و`product(repeat=)` |'
    elif l.startswith('| `functools` |'):
        lines[i] = '| `functools` | `reduce`, `partial`, `@lru_cache` (تخزين مؤقت حقيقي لمعاملات int/str/bool)، `@wraps` |'
    elif l.startswith('| `heapq`/`bisect`/`textwrap`/`operator`/`io` |'):
        lines[i] = '| `heapq`/`bisect`/`textwrap`/`operator`/`io` | قائمة مرتّبة عند كل عملية، بحث ثنائي وإدراج، لف كلمات و`textwrap.dedent`، عمليات ثنائية و`itemgetter`، `QStringIO` |'
    elif l.startswith('- `@dataclass`'):
        lines[i] = '- `@dataclass` بدون قيم افتراضية للحقول حاليًا.'
    elif l.startswith('| `math.*` |'):
        lines[i] = '| `math.*` | دوال وثوابت `f64`/`i64` القياسية، و`dist` و`radians/degrees` و`log(x, base)` |'
s = '\n'.join(lines) + '\n'
new_sec = '''## ما الجديد في v0.30.0

- **توسيع QVal**: معاملات الدوال بتتحوّل لـ`QVal` لو مواضع الاستدعاء بتمرّر أنواع بدائية مختلفة، والدوال بترجّع `QVal` لو تعبيرات الرجوع مختلطة، والقوائم المختلطة من الأنواع البدائية بقت `Vec<QVal>` مع `for` عليها و`len()` والفهرسة وعمليات القوائم، مع الحفاظ على أخطاء صارمة لاختلاط الأنواع غير البدائية. QVal بيشيل `Int/Float/Str/Bool` بس.
- **stdlib جزء 3**: `re.match/fullmatch/search` مع فلاج `re.IGNORECASE`/`re.I` (ASCII) و`re.escape`، `textwrap.dedent`، `datetime.now()` و`date.replace(year=, month=, day=)`، `collections.namedtuple` أساسي (حقول، فهرسة ثابتة وديناميكية، `_asdict`)، `@lru_cache` بميمو حقيقي عبر HashMap لمعاملات int/str/bool، `itertools.product(repeat=)` و`itertools.pairwise`، و`math.dist` و`math.radians/degrees` و`math.log(x, base)`.
- **اختبارات**: 6 fixtures جديدة (88_qval_params، 89_regex_flags، 90_datetime3، 91_lru_cache، 92_itertools4، 93_namedtuple) — الإجمالي 93 Python + 22 JS + 10 TS + 16 Go — مع تحديث `tests/golden/INDEX.md`، وتحديث README وCHANGELOG وCargo.toml/Cargo.lock إلى 0.30.0.

'''
marker = '## ما الجديد في v0.29.0'
if marker not in s:
    raise SystemExit('missing README marker')
s = s.replace(marker, new_sec + marker, 1)
p.write_text(s, encoding='utf-8')

ch = pathlib.Path('CHANGELOG.md')
cs = ch.read_text(encoding='utf-8')
entry = '''## v0.30.0 (2026-12-30) — Python: توسيع QVal + stdlib جزء 3

- **QVal breadth**: معاملات الدوال بتتحدد `QVal` لو call sites بتمرّر أكتر من نوع بدائي (`int/float/str/bool`)، والدوال بترجّع `QVal` لو الـreturn expressions مختلطة، والقوائم الحرفية المختلطة بقت `Vec<QVal>` مع `for` و`len()` والفهرسة و`append/remove/index/count/insert` و`in`، مع إبقاء أخطاء صريحة لاختلاط الأنواع غير البدائية. QVal بيشيل `Int/Float/Str/Bool` فقط.
- **stdlib جزء 3**: `re.match/fullmatch/search` مع `re.IGNORECASE`/`re.I` (مطابقة ASCII) و`re.escape`، `textwrap.dedent`، `datetime.now()`، `date.replace(year=, month=, day=)`، `collections.namedtuple` (حقول، فهرسة، `_asdict`)، `@lru_cache` بميمو حقيقي (`HashMap` لمعاملات int/str/bool)، `itertools.product(repeat=)` و`pairwise`، و`math.dist/radians/degrees` و`log(x, base)`.
- **اختبارات**: fixtures جديدة `88_qval_params`، `89_regex_flags`، `90_datetime3`، `91_lru_cache`، `92_itertools4`، `93_namedtuple` (الإجمالي 93 Python) مع بصمات `tests/golden/INDEX.md`، وREADME وCargo.toml/Cargo.lock إلى 0.30.0.

'''
marker = '## v0.29.0'
if marker not in cs:
    raise SystemExit('missing CHANGELOG marker')
cs = cs.replace(marker, entry + marker, 1)
ch.write_text(cs, encoding='utf-8')
print('docs updated')
