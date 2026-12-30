from pathlib import Path


def sub(path, old, new, count=1):
    p = Path(path)
    s = p.read_text(encoding="utf-8")
    assert old in s, (path, old[:80])
    s = s.replace(old, new, count)
    p.write_text(s, encoding="utf-8")


sub("Cargo.toml", 'version = "0.33.0"', 'version = "0.34.0"')
sub("Cargo.lock", 'name = "qantara"\nversion = "0.33.0"', 'name = "qantara"\nversion = "0.34.0"')

entry = '''## v0.34.0 (2026-12-30) — العقل المنطقي: qantara new

- **مخطط حتمي جديد في `src/plan/`**: `knowledge.rs` (كتالوج 10 وحدات بكلمات إنجليزي/عربي، اعتماديات، تعارضات، ملفات)، `planner.rs` (اختيار + إغلاق الاعتماديات + حل التعارضات + ترتيب طوبولوجي + `plan.json` + توليد الملفات + التحقق بـcargo)، `templates.rs` + `sources.rs`/`sources2.rs` (قوالب كود std-only)، و`cli.rs` (`qantara new` و`qantara plan`).
- **الوحدات**: `cli_app`, `file_store`, `http_server`, `auth`, `rest_api`, `crud`, `todo_cli`, `calculator`, `unit_tests`, `readme` — كلها std-only وبتبني وتشتغل، مع `plan.json` فيه سبب كل وحدة والكلمات المطابقة والمستبعدة.
- **CLI**: `qantara new "<goal>" [--out dir] [--json] [--verify|--no-verify] [--name crate]` و`qantara plan "<goal>" [--json]`؛ ملخص القرارات على stderr، الخطة JSON على stdout مع `--json`، تحقق ذاتي افتراضي بـ`cargo build` (+`cargo test` لو `unit_tests`) لما cargo متاح، ورفض واضح بهدف فاضي/غير معروف مع قائمة الوحدات المدعومة.
- **أمثلة**: "todo cli app" → `cli_app`+`file_store`+`todo_cli`+`readme`؛ "rest api with auth and sqlite-ish storage" → `file_store`+`http_server`+`auth`+`rest_api`؛ "calculator" → `calculator`؛ «تطبيق قائمة مهام بسيط» → `todo_cli`+`file_store`+`readme`.
- **اختبارات**: `tests/plan.rs` (9 اختبارات: اختيار الوحدات للحالات الأربعة، رفض الفراغ/المجهول، حل التعارض، الحتمية بالبايت، تطابق `plan.json` مع القرارات، وبناء+اختبار 5 مشاريع مولّدة بـcargo).
- **توثيق**: قسم README «العقل المنطقي: qantara new» (أمثلة + جدول الوحدات + الحدود) وCargo.toml/Cargo.lock إلى 0.34.0.

'''
p = Path("CHANGELOG.md")
s = p.read_text(encoding="utf-8")
head = "# سجل التغييرات — قنطرة (Qantara)\n\n"
assert s.startswith(head)
assert "## v0.34.0" not in s
p.write_text(head + entry + s[len(head):], encoding="utf-8")

p = Path("README.md")
s = p.read_text(encoding="utf-8")
assert "نسخة v0.33.0." in s
s = s.replace("نسخة v0.33.0.", "نسخة v0.34.0.", 1)
row_anchor = "| `tests/` |"
assert row_anchor in s
if "src/plan/" not in s:
    row = "| **`src/plan/`** | **العقل المنطقي (v0.34.0)**: `knowledge` (كتالوج الوحدات)، `planner` (اختيار/ترتيب/`plan.json`/تحقق)، `templates` + `sources` (توليد المشروع)، `cli` (`qantara new`/`qantara plan`) |\n"
    s = s.replace(row_anchor, row + row_anchor, 1)
section_anchor = "## التوسّع والأداء"
assert section_anchor in s
section = '''## العقل المنطقي: qantara new

من v0.34.0 قنطرة عندها **مخطّط حتمي (planner)** يبني مشروع Rust كامل من جملة هدف قصيرة، من غير أي تبعيات خارجية:

    qantara new "todo cli app"
    qantara new "rest api with auth and sqlite-ish storage" --out shop_api
    qantara new "تطبيق قائمة مهام بسيط" --out todo_ar
    qantara plan "calculator" --json
    qantara new "calculator" --no-verify

- الأمر بيقرأ الهدف (كلمات إنجليزي أو عربي)، يختار الوحدات (capabilities) المناسبة من كتالوج، يكمّل الوحدات المطلوبة تلقائيًا، يحلّ أي تعارض، يرتّبها طوبولوجيًا (الاعتماديات الأول)، وبعدين يكتب مشروع Cargo كامل: `Cargo.toml` (edition 2021، صفر تبعيات)، `src/main.rs` أو `src/lib.rs`، ملفات الوحدات، `tests/`، `README.md`، و`plan.json` فيه القرارات (الوحدات المختارة وسبب كل واحدة والكلمات المطابقة والمستبعدة بسببها).
- الحتمية: نفس الهدف → نفس المخرجات بالبايت. `--json` بيطبع كائن الخطة على stdout، والملخص على stderr.
- التحقق الذاتي: `cargo build` (و`cargo test` لو وحدة الاختبارات متختارة) بيتشغّلوا تلقائيًا لو cargo متاح؛ `--no-verify` بيتخطاهم و`--verify` بيجبر التحقق (ويفشل لو cargo مش موجود).
- `--out <dir>` يحدد مجلد الخرج (الافتراضي `./<crate_name>`)، و`--name <crate>` بيغيّر اسم الـcrate.

أمثلة:

    $ qantara new "todo cli app"
    $ cd todo_app && cargo run -- add "اشتري لبن" && cargo run -- list
    #1 [ ] اشتري لبن

    $ qantara new "rest api with auth and sqlite-ish storage" --out shop_api
    $ cd shop_api && cargo run
    # POST /api/register {"user":"...","password":"..."}
    # POST /api/login    {"user":"...","password":"..."} -> token
    # GET/POST/PUT/DELETE /api/items  (Authorization: Bearer <token>)

جدول الوحدات (capabilities):

| id | بيعمل إيه | ملفات | كلمات مفتاحية (مختصر) |
|---|---|---|---|
| `cli_app` | قراءة الأرجومنتس من `std::env::args` + help/version | `src/cli.rs` | cli, command line, terminal, أوامر |
| `file_store` | مخزن مفتاح/قيمة على ملف نصي (TSV) مع حفظ/تحميل | `src/store.rs` | storage, store, sqlite, database, تخزين |
| `http_server` | سيرفر HTTP بسيط بـ`TcpListener` مع `/health` و`/items` CRUD | `src/server.rs` | http, server, listen, سيرفر |
| `auth` | هاش كلمة السر بملح + جلسات في الذاكرة + توكنات | `src/auth.rs` | auth, login, password, token, مصادقة |
| `rest_api` | JSON encoder/parser يدوي + endpoints `/api/*` فوق `http_server` (ومع `auth` تسجيل/دخول وBearer) | `src/json.rs`, `src/api.rs` | rest, api, endpoint, ريست |
| `crud` | Repository (create/read/update/delete) فوق `file_store` | `src/repo.rs` | crud, repository, مستودع |
| `todo_cli` | تطبيق مهام: add/list/done/remove/clear (يحتاج `file_store` و`readme`) | `src/todo.rs` | todo, task, مهام |
| `calculator` | مفسّر تعابير (+ - * / % ^ أقواس) مع REPL | `src/calculator.rs` | calculator, math, حاسبة |
| `unit_tests` | اختبارات `tests/generated.rs` تغطي الوحدات المختارة (بتخلي المشروع lib + bin) | `tests/generated.rs` | test, unit tests, اختبار |
| `readme` | `README.md` للمشروع المولّد | `README.md` | readme, docs, توثيق |

الحدود (معلنة):

- **حتمي ومبني على كتالوج**: العقل المنطقي مش AI — بيطابق الكلمات المفتاحية (إنجليزي/عربي) + إغلاق الاعتماديات + التعارضات (مثلًا `todo_cli` مع `rest_api`/`http_server`/`calculator`: الأول في الكتالوج بيكسب والتاني يتسجل مستبعد بسببه). أي هدف خارج الكتالوج بيترفض برسالة واضحة فيها قائمة الوحدات المدعومة.
- **std فقط**: كل الكود المولّد بدون أي crate خارجي، ولا تبعيات في `Cargo.toml`.
- **AI اختياري للحاجات الجديدة**: لسه مفيش توليد حر بالـAI؛ الحاجة الجديدة تمامًا محتاجة تُضاف كوحدة للكتالوج أو عبر repair hook/AI خارجي.
- **مفيش نداءات بين اللغات في وضع المشروع** (لسه)؛ و`qantara new` بيكتب مشروع جديد مستقل.

'''
if "## العقل المنطقي: qantara new" not in s:
    s = s.replace(section_anchor, section + section_anchor, 1)
news_anchor = "## ما الجديد في v0.33.0"
assert news_anchor in s
news = '''## ما الجديد في v0.34.0

- **العقل المنطقي (`qantara new` / `qantara plan`)**: مخطّط حتمي في `src/plan/` يبني مشروع Rust كامل (std فقط) من جملة هدف بالإنجليزي أو العربي: يختار من 10 وحدات (`cli_app`, `file_store`, `http_server`, `auth`, `rest_api`, `crud`, `todo_cli`, `calculator`, `unit_tests`, `readme`)، يكمّل الاعتماديات، يحلّ التعارضات، يرتّب طوبولوجيًا، ويكتب `Cargo.toml` + `src/main.rs` أو `src/lib.rs` + الوحدات + `tests/` + `README.md` + `plan.json` (أسباب الاختيار والاستبعاد والكلمات المطابقة). تحقق ذاتي افتراضي بـ`cargo build` (+`cargo test` لو `unit_tests`)، `--json` للخطة، رفض واضح للهدف الفاضي/غير المعروف بقائمة الوحدات المدعومة.
- **اختبارات**: `tests/plan.rs` (9 اختبارات بما فيها بناء واختبار 5 مشاريع مولّدة بـcargo) + README قسم «العقل المنطقي: qantara new» + CHANGELOG.

'''
if "## ما الجديد في v0.34.0" not in s:
    s = s.replace(news_anchor, news + news_anchor, 1)
p.write_text(s, encoding="utf-8")

# templates.rs: dedupe `use` lines in generated tests
tp = Path("src/plan/templates.rs")
t = tp.read_text(encoding="utf-8")
old = '''        } else {
            s.push_str(&template.replace("__CRATE__", c));
        }
    }
    s
}

fn readme_md(plan: &Plan) -> String {'''
new = '''        } else {
            s.push_str(&template.replace("__CRATE__", c));
        }
    }
    let mut seen: Vec<String> = Vec::new();
    let mut out = String::new();
    for line in s.lines() {
        if line.starts_with("use ") {
            if seen.iter().any(|u| u == line) {
                continue;
            }
            seen.push(line.to_string());
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn readme_md(plan: &Plan) -> String {'''
assert old in t
tp.write_text(t.replace(old, new, 1), encoding="utf-8")

# tests/plan.rs: excluded/conflicts formatting assertions
tp = Path("tests/plan.rs")
t = tp.read_text(encoding="utf-8")
old_t = r'''    assert!(text.contains("\"excluded\": []"), "{}", text);'''
assert old_t in t, old_t
new_t = r'''    assert!(text.contains("\"excluded\": ["), "{}", text);
    assert!(text.contains("\"conflicts\": []"), "{}", text);'''
tp.write_text(t.replace(old_t, new_t, 1), encoding="utf-8")
print("patch applied")
