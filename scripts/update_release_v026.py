import json, os, urllib.request

body = '''الإصدار 0.26.0 من «قنطرة» — مترجم Python وJavaScript وTypeScript إلى Rust (نطاق معلن، بدون تبعيات خارجية).

**أهم ما أضيف في v0.26.0 — واجهة TypeScript:**
- استقبال ملفات .ts و.mts تلقائياً، أو --lang ts (في CLI وMCP).
- تجاهل أنواع المتغيرات (let x: number = 1;) وأنواع معاملات ورجوع الدوال والأسهم (function f(a: number, b: string): boolean).
- معاملات اختيارية a?: number، وinterface وtype تُقرأ وتُتجاهل، وas و! بعد القيمة.
- Generics في مواضع الأنواع <T> (دوال وأسهم مثل const id = <T>(x: T) => x).
- معدّلات الصفوف public/private/protected/readonly/override/abstract وimplements وconstructor(public z: number).
- enum نصي ورقمي (مع الترقيم التلقائي) يترجم إلى كائنات ثابتة.
- export/declare تُقرأ وتُتجاهل، وcatch (e: unknown) وأنواع في حلقات for.
- أداة مسح أنواع داخلية strip_types تولّد JavaScript عادياً، وverify في MCP يقارن الناتج مع node على النسخة الممسوحة متى أمكن، وإلا يتخطى المقارنة برسالة واضحة.
- كل ميزات JavaScript السابقة تعمل كما هي في ملفات TS، والأخطاء تُبلَّغ بسطر وعمود.

**مرفوض بوضوح:** getters/setters، تعبيرات الدوال (function expressions)، المعاملات البتية & و|، وقيم enum غير الثابتة — برسالة خطأ واضحة بدل ترجمة صامتة خاطئة.

**الاختبارات:** 8 ملفات في fixtures_ts + 10 اختبارات في tests/ts.rs (تخطٍّ سلس إن غاب node)، بالإضافة إلى 87 fixture للـPython و16 للـJavaScript — وCI أخضر (build + test + CLI smoke + bench).

**الترخيص:** AGPL-3.0 (ملف LICENSE).

**روابط التحميل:** ثلاثة أصول: Linux (3.22 م.ب)، macOS (2.73 م.ب)، Windows (3.41 م.ب).'''

payload = json.dumps({'name': 'v0.26.0 — TypeScript فوق محرك JavaScript', 'body': body}).encode()
req = urllib.request.Request(
    'https://api.github.com/repos/drmuntaser00-debug/qantara/releases/503297936',
    data=payload,
    headers={
        'Authorization': 'Bearer ' + os.environ['GH_TOKEN'],
        'Accept': 'application/vnd.github+json',
        'Content-Type': 'application/json',
    },
    method='PATCH',
)
with urllib.request.urlopen(req) as r:
    print(r.status)
