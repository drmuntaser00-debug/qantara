#!/usr/bin/env python3
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent

def rep_once(text, old, new, name):
    if new in text and old not in text:
        return text
    n = text.count(old)
    if n != 1:
        print("PATCH FAIL %s: anchor count %d" % (name, n))
        sys.exit(1)
    return text.replace(old, new, 1)

def patch_file(rel, fn):
    p = ROOT / rel
    src = p.read_text(encoding="utf-8")
    out = fn(src)
    if out != src:
        p.write_text(out, encoding="utf-8")
        print("patched", rel)
    else:
        print("unchanged", rel)

def lib_patch(s):
    if "pub mod asm;" not in s:
        s = rep_once(s, "pub mod ast;\n", "pub mod asm;\npub mod ast;\n", "lib mod")
    if "pub fn emit_asm" not in s:
        anchor = """pub fn emit_wasm(source: &str) -> Result<Vec<u8>, String> {
    wasm::emit_wasm(source)
}"""
        add = anchor + """

/// Emit standalone GNU as (AT&T) x86-64 Linux assembly for the supported Python subset.
pub fn emit_asm(source: &str) -> Result<String, String> {
    asm::emit_asm(source)
}"""
        s = rep_once(s, anchor, add, "lib emit_asm")
    return s

def wasm_mod_patch(s):
    if "pub(crate) const SHIFT_RT" in s:
        return s
    return rep_once(s, "const SHIFT_RT: &str", "pub(crate) const SHIFT_RT: &str", "wasm SHIFT_RT")

ASM_CLI = """
fn default_asm_out(path: &str) -> String {
    if path == "-" {
        "out.s".to_string()
    } else {
        Path::new(path).with_extension("s").display().to_string()
    }
}

fn print_asm_help() {
    println!("qantara emit-asm <file.py> [-o out.s] [--arch x86_64]");
    println!("Compile a Python subset directly into GNU as x86-64 Linux assembly (AT&T syntax).");
    println!();
    println!("USAGE:");
    println!("    qantara emit-asm <file.py> [-o out.s]   emit x86-64 assembly (Python only for now)");
    println!("    qantara <file.py> --target asm [-o out.s]   same thing from the main command");
    println!("    cc -nostdlib -static -o app out.s && ./app    assemble and run natively on x86-64 Linux");
    println!();
    println!("The emitted program is standalone (no libc): values are tagged i64, print() uses");
    println!("the write syscall and exit uses exit_group. Supported subset:");
    println!("  int/float/str/bool/None literals, variables, functions (recursion),");
    println!("  + - * / // % **, comparisons, and/or/not, if/elif/else, while,");
    println!("  for-range, break/continue, print(), str()/int()/float()/len()/abs()/bool(),");
    println!("  f-strings without format specs, lists (append/index/iteration/len).");
    println!("Not supported yet (clear error): imports/stdlib, classes, try/except, with,");
    println!("match, generators/lambda/comprehensions/dicts/tuples/sets, ints outside ±2^60.");
    println!();
    println!("OPTIONS:");
    println!("    -o, --out <file>   output .s path (default: <input>.s)");
    println!("    --arch <x86_64>    target architecture (x86_64 only for now)");
    println!("    --lang <py>        source language (Python only for the asm backend)");
    println!("    -h, --help         show this help");
}

fn run_asm_cli(args: &[String]) -> i32 {
    let mut input: Option<String> = None;
    let mut out: Option<String> = None;
    let mut lang: Option<String> = None;
    let mut arch = String::from("x86_64");
    let mut i = 0usize;
    while i < args.len() {
        let a = &args[i];
        if a == "-h" || a == "--help" {
            print_asm_help();
            return 0;
        } else if a == "-o" || a == "--out" {
            match args.get(i + 1) {
                Some(v) => {
                    out = Some(v.clone());
                    i += 2;
                }
                None => {
                    eprintln!("error: -o needs an output file");
                    return 2;
                }
            }
        } else if let Some(v) = a.strip_prefix("--out=") {
            out = Some(v.to_string());
            i += 1;
        } else if a == "--lang" {
            match args.get(i + 1) {
                Some(v) => {
                    lang = Some(v.clone());
                    i += 2;
                }
                None => {
                    eprintln!("error: --lang needs a language");
                    return 2;
                }
            }
        } else if let Some(v) = a.strip_prefix("--lang=") {
            lang = Some(v.to_string());
            i += 1;
        } else if a == "--arch" {
            match args.get(i + 1) {
                Some(v) => {
                    arch = v.clone();
                    i += 2;
                }
                None => {
                    eprintln!("error: --arch needs an architecture");
                    return 2;
                }
            }
        } else if let Some(v) = a.strip_prefix("--arch=") {
            arch = v.to_string();
            i += 1;
        } else if a == "--target" {
            match args.get(i + 1) {
                Some(v) if v == "asm" => {
                    i += 2;
                }
                Some(v) => {
                    eprintln!("error: emit-asm only supports --target asm (got '{}')", v);
                    return 2;
                }
                None => {
                    eprintln!("error: --target needs a value");
                    return 2;
                }
            }
        } else if a == "--target=asm" {
            i += 1;
        } else if a.starts_with('-') && a != "-" {
            eprintln!("error: unknown option '{}' for emit-asm", a);
            return 2;
        } else if input.is_none() {
            input = Some(a.clone());
            i += 1;
        } else {
            eprintln!("error: unexpected argument '{}'", a);
            return 2;
        }
    }
    if arch != "x86_64" && arch != "x86-64" {
        eprintln!(
            "error: the asm backend only supports --arch x86_64 for now (got '{}'; ARM64 is planned)",
            arch
        );
        return 2;
    }
    let path = match input {
        Some(p) => p,
        None => {
            eprintln!("usage: qantara emit-asm <file.py> -o out.s");
            return 2;
        }
    };
    let detected = match lang.as_deref() {
        Some("py") | Some("python") => "py",
        Some(other) => other,
        None => {
            if path != "-" && qantara::go::is_go_path(Path::new(&path)) {
                "go"
            } else if path != "-" && qantara::js::is_ts_path(Path::new(&path)) {
                "ts"
            } else if path != "-" && qantara::js::is_js_path(Path::new(&path)) {
                "js"
            } else {
                "py"
            }
        }
    };
    if detected != "py" {
        eprintln!(
            "error: the x86-64 asm backend only supports Python for now ('{}' is not supported yet; direct JS/TS/Go assembly backends are planned)",
            detected
        );
        return 2;
    }
    let src = if path == "-" {
        let mut s = String::new();
        if let Err(e) = io::stdin().read_to_string(&mut s) {
            eprintln!("cannot read stdin: {}", e);
            return 1;
        }
        s
    } else {
        match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("cannot read {}: {}", path, e);
                return 1;
            }
        }
    };
    match qantara::emit_asm(&src) {
        Ok(text) => {
            let out = out.unwrap_or_else(|| default_asm_out(&path));
            if let Err(e) = fs::write(&out, &text) {
                eprintln!("cannot write {}: {}", out, e);
                return 1;
            }
            println!("wrote {} ({} bytes)", out, text.len());
            0
        }
        Err(e) => {
            eprintln!("error: {}", e);
            1
        }
    }
}

"""

TARGET_ASM_MAIN = """    if target == "asm" {
        if lang != "py" {
            eprintln!(
                "error: --target asm only supports Python for now ('{}' is not supported yet)",
                lang
            );
            process::exit(2);
        }
        if arch != "x86_64" && arch != "x86-64" {
            eprintln!(
                "error: the asm backend only supports --arch x86_64 for now (got '{}')",
                arch
            );
            process::exit(2);
        }
        match qantara::emit_asm(&src) {
            Ok(text) => {
                let out = out_path.unwrap_or_else(|| default_asm_out(&path));
                if let Err(e) = fs::write(&out, &text) {
                    eprintln!("cannot write {}: {}", out, e);
                    process::exit(1);
                }
                println!("wrote {} ({} bytes)", out, text.len());
                return;
            }
            Err(e) => {
                eprintln!("error: {}", e);
                process::exit(1);
            }
        }
    }
"""

OLD_HELP_WASM = """    println!("    qantara emit-wasm <file.py> [-o out.wasm]  compile a Python subset to a standalone WebAssembly (WASI) module");
"""
NEW_HELP_WASM = OLD_HELP_WASM + """    println!("    qantara emit-asm <file.py> [-o out.s]      compile a Python subset to x86-64 Linux assembly (GNU as, AT&T)");
"""

OLD_HELP_TARGET = """    println!("    --target <rust|wasm>  output backend (default: rust; wasm = direct WebAssembly module, Python only)");
"""
NEW_HELP_TARGET = """    println!("    --target <rust|wasm|asm>  output backend (default: rust; wasm = direct WebAssembly, asm = direct x86-64 assembly, Python only)");
    println!("    --arch <x86_64>  target arch for --target asm / emit-asm (x86_64 only for now)");
"""

OLD_DEFAULT_WASM = """fn default_wasm_out(path: &str) -> String {
    if path == "-" {
        "out.wasm".to_string()
    } else {
        Path::new(path).with_extension("wasm").display().to_string()
    }
}
"""

OLD_DISPATCH = """    if args.len() >= 2 && args[1] == "emit-wasm" {
        let code = run_wasm_cli(&args[2..]);
        process::exit(code);
    }
"""
NEW_DISPATCH = OLD_DISPATCH + """    if args.len() >= 2 && args[1] == "emit-asm" {
        let code = run_asm_cli(&args[2..]);
        process::exit(code);
    }
"""

OLD_LANG_TARGET = """    let mut lang_opt: Option<String> = None;
    let mut target = String::from("rust");
"""
NEW_LANG_TARGET = OLD_LANG_TARGET + """    let mut arch = String::from("x86_64");
"""

OLD_TARGET_ARM = """            "--target" => match next {
                Some(v) => {
                    if v == "rust" || v == "wasm" {
                        target = v;
                        i += 2;
                    } else {
                        eprintln!("error: unknown target '{}' (use rust or wasm)", v);
                        process::exit(2);
                    }
                }
                None => {
                    eprintln!("error: --target needs 'rust' or 'wasm'");
                    process::exit(2);
                }
            },
"""
NEW_TARGET_ARM = """            "--target" => match next {
                Some(v) => {
                    if v == "rust" || v == "wasm" || v == "asm" {
                        target = v;
                        i += 2;
                    } else {
                        eprintln!("error: unknown target '{}' (use rust, wasm or asm)", v);
                        process::exit(2);
                    }
                }
                None => {
                    eprintln!("error: --target needs 'rust', 'wasm' or 'asm'");
                    process::exit(2);
                }
            },
            "--arch" => match next {
                Some(v) => {
                    arch = v;
                    i += 2;
                }
                None => {
                    eprintln!("error: --arch needs an architecture");
                    process::exit(2);
                }
            },
"""

OLD_TARGET_EQ = """                } else if let Some(v) = other.strip_prefix("--target=") {
                    if v == "rust" || v == "wasm" {
                        target = v.to_string();
                        i += 1;
                    } else {
                        eprintln!("error: unknown target '{}' (use rust or wasm)", v);
                        process::exit(2);
                    }
"""
NEW_TARGET_EQ = """                } else if let Some(v) = other.strip_prefix("--target=") {
                    if v == "rust" || v == "wasm" || v == "asm" {
                        target = v.to_string();
                        i += 1;
                    } else {
                        eprintln!("error: unknown target '{}' (use rust, wasm or asm)", v);
                        process::exit(2);
                    }
                } else if let Some(v) = other.strip_prefix("--arch=") {
                    arch = v.to_string();
                    i += 1;
"""

def main_rs_patch(s):
    if "emit-asm <file.py>" not in s:
        s = rep_once(s, OLD_HELP_WASM, NEW_HELP_WASM, "main help emit-asm")
    if "--target <rust|wasm|asm>" not in s:
        s = rep_once(s, OLD_HELP_TARGET, NEW_HELP_TARGET, "main help target")
    if "fn default_asm_out" not in s:
        s = rep_once(s, OLD_DEFAULT_WASM, OLD_DEFAULT_WASM + "\n" + ASM_CLI, "main asm cli funcs")
    if "args[1] == \"emit-asm\"" not in s:
        s = rep_once(s, OLD_DISPATCH, NEW_DISPATCH, "main dispatch")
    if "let mut target = String::from(\"rust\");\n    let mut arch" not in s:
        s = rep_once(s, OLD_LANG_TARGET, NEW_LANG_TARGET, "main arch var")
    if "\"--arch\" => match next" not in s:
        s = rep_once(s, OLD_TARGET_ARM, NEW_TARGET_ARM, "main --target arm")
    if "other.strip_prefix(\"--arch=\")" not in s:
        s = rep_once(s, OLD_TARGET_EQ, NEW_TARGET_EQ, "main --target= arm")
    if "if target == \"asm\" {" not in s:
        s = rep_once(s, "    if target == \"wasm\" {\n", TARGET_ASM_MAIN + "    if target == \"wasm\" {\n", "main target asm")
    return s

README_TOP_OLD = """# قنطرة (Qantara)

## ما الجديد في v0.43.0"""
README_TOP_NEW = """# قنطرة (Qantara)

## ما الجديد في v0.46.0

- **backend مباشر: x86-64 asm** — `qantara emit-asm file.py -o out.s` و`qantara file.py --target asm -o out.s`: مولّد تعليمات x86-64 (GNU as، صيغة AT&T) مباشرة من شجرة Python المحلّلة، من غير Rust ولا rustc؛ الملف الناتج يتجمّع ويتوصّل بـ`cc -nostdlib -static` (من غير libc) ويتشغّل على لينكس x86-64.
- نفس تمثيل القيم الموسوم (i64: int بعمق 61 بت، bool، None، float كمؤشر f64، str [طول+بايتات]، list [طول/سعة/بيانات]) ونفس الـruntime المكتوب بلغة Python الفرعية الدنيا المستخدم في WASM (`src/asm/x64.rs` يولّد تعليمات الذاكرة/الـfloat لكل intrinsic)، وطباعة الأعداد العشرية والعائمة بنفس دقة `repr` في بايثون، والطباعة عبر syscall `write` والخروج عبر `exit_group`، ومنطقة ذاكرة 256 ميجا بـ`mmap`.
- **المدعوم**: نفس نطاق WASM (حساب بدلالات بايثون بما فيها `//` و`%` على الأرضية، مقارنات، and/or/not، if/while/for-range/for-list، break/continue، دوال واستدعاء ذاتي، print/str/int/float/len/abs/bool، f-strings بدون spec، قوائم append/فهرسة/إسناد/len/تكرار).
- **الرفض الواضح**: JS/TS/Go (Python فقط حاليًا)، import، classes، try، with، match، generators/lambda/comprehensions/dicts/tuples/sets، slices، f-string spec، غير list.append، defaults/*args/**kwargs، nested defs، وأعداد خارج ±2^60.
- **اختبارات**: `tests/asm.rs` يتجمّع ويشغّل native على ubuntu runner ويقارن stdout مع `python3` لنفس 9 fixtures في `fixtures_wasm/` + القسمة على صفر (خروج غير صفري) + رفض الميزات غير المدعومة + CLI (`emit-asm`، `--target asm`، `--arch x86_64`).

## ما الجديد في v0.43.0"""

README_ASM_SECTION = """

## backend مباشر: x86-64 (v0.46.0)

`qantara emit-asm <file.py> -o out.s` يبني ملف تجميع x86-64 (GNU as، صيغة AT&T) لينكس مباشرة من شجرة Python المحلّلة — من غير مصدر Rust ولا rustc ولا libc. ونفس الشيء من الأمر الرئيسي:

```bash
qantara emit-asm fixtures_wasm/02_fib.py -o fib.s
cc -nostdlib -static -o fib fib.s && ./fib
qantara fixtures_wasm/01_arith.py --target asm -o arith.s
qantara emit-asm fixtures_wasm/01_arith.py --arch x86_64 -o arith.s
```

**التمثيل والـruntime**: نفس تمثيل WASM بالظبط — كل قيمة i64 موسومة: int بعمق 61 بت (`n << 3`، المدى ±2^60)، bool، None، float (مؤشر لـ f64)، str (مؤشر لـ [طول u32 + بايتات])، list (مؤشر لـ [طول، سعة، بيانات]). الـruntime هو نفس مصدر `src/wasm/runtime.rs` المكتوب بلغة Python الفرعية الدنيا (raw-int) وبيتجمّع مع البرنامج؛ الـintrinsics (`wasm_load8/store8/load32/store32/load64/store64/memsize/memgrow/fd_write` وعمليات الـfloat) بتتولّد كتعليمات x86-64 أصلية. منطقة ذاكرة 256 ميجا بتتحجز بـ`mmap` (bump allocator)، و`print()` بيستخدم syscall `write` على fd 1 والخروج بـ`exit_group` (trap القسمة على صفر يخرج بكود 1).

**المدعوم**: نفس نطاق backend الـWASM:
- حرفيات int/float/str/bool/None، المتغيرات والعوامات العلوية، الدوال والاستدعاء الذاتي (recursion).
- الحساب: `+ - * / // % **` بدلالات بايثون (// و% نحو الأرضية)، المقارنات، و`and/or/not` بقيمة الطرف مع short-circuit.
- الجمل: if/elif/else، while، for range بخطوة، for على القوائم، break/continue، return.
- الدوال المدمجة: `print()` (مسافات وسطر جديد)، `str()`، `int()`، `float()`، `len()`، `abs()`، `bool()`.
- نصوص: `+` و`==`/`<` ومقارنة و`len` وf-strings (بدون مواصفات تنسيق).
- قوائم: حرفية، `append`، فهرسة (بالسالب)، إسناد عنصر، `len`، `for v in xs`، طباعة.
- طباعة float مطابقة لـ`repr` في بايثون (نفس خوارزمية أقصر تمثيل round-trip: `0.1 + 0.2` ← `0.30000000000000004`).

**الحدود (كلها برسالة رفض واضحة)**:
- Python فقط حاليًا؛ JS/TS/Go مرفوضة، و`--arch` غير `x86_64` مرفوض (`ARM64` جاي).
- غير مدعوم بعد: import/المكتبات القياسية، الكلاسات، try/except، with، match، yield/generators، lambda، comprehensions، dict/tuple/set، الشرائح، مواصفات f-string (`{x:.2f}`)، الطرق غير `list.append`، الوسائط الافتراضية و`*args`/`**kwargs`، تعريف الدوال المتداخلة.
- الأعداد خارج ±2^60 مرفوضة وقت الترجمة، والحساب يلتف عند التجاوز (مش bigint).
- القسمة على صفر trap (خروج بكود غير صفري) مش استثناء قابل للصيد، ومفيش `input()`/ملفات/شبكة.
- المخرج لينكس x86-64 فقط (System V، بدون libc)؛ التجميع بـ`cc -nostdlib -static` أو `as`+`ld`.

**الاختبارات**: `tests/asm.rs` يولّد `.s` لكل برنامج في `fixtures_wasm/` (نفس الـ9 fixtures: حساب، فيبوناتشي، حلقات، fizzbuzz، نصوص، منطق بولي، تنسيق طباعة، أعداد أولية، قوائم) ويتجمّع بـ`cc -nostdlib -static` ويتشغّل native على ubuntu runner ويقارن الناتج بالبايت مع `python3`، زائد اختبار trap القسمة على صفر (خروج غير صفري)، ورفض الميزات غير المدعومة، واختبارات CLI (`emit-asm`، `--target asm`، `--arch x86_64`).

**ما بعده**: ARM64 asm (اختبار بـqemu على CI) وتوسيع تغطية الـbackends (نصوص أكثر، dicts، استثناءات).
"""

def readme_patch(s):
    if "## ما الجديد في v0.46.0" not in s:
        s = rep_once(s, README_TOP_OLD, README_TOP_NEW, "readme top")
    if "## backend مباشر: x86-64 (v0.46.0)" not in s:
        s = s.rstrip() + "\n" + README_ASM_SECTION
    return s

CHANGELOG_NEW = """## v0.46.0 — backend مباشر: x86-64 asm (Python → ELF بدون Rust ولا libc) (2026-12-31)

- **`qantara emit-asm <file.py> -o out.s [--arch x86_64]`** وأيضًا `qantara <file.py> --target asm -o out.s`: backend جديد يولّد تجميع GNU as x86-64 (صيغة AT&T) لينكس مباشرة من شجرة Python المحلّلة — مفيش مصدر Rust ولا rustc ولا libc في الطريق؛ الملف الناتج يتجمّع ويتوصّل بـ`cc -nostdlib -static` (أو `as`+`ld`) ويتشغّل native.
- **نفس تمثيل القيم والـruntime بتاع WASM**: `src/asm/x64.rs` بيولّد كل التعليمات؛ الـruntime (`src/wasm/runtime.rs` + `SHIFT_RT`) بيتجمّع مع البرنامج كدوال أصلية، والـintrinsics (`wasm_load8/store8/load32/load32s/store32/load64/store64/memsize/memgrow/fd_write` وعمليات float بما فيها `f_bits_hi/lo`) بتتولّد كتعليمات x86-64. القيم i64 موسومة (int 61 بت `n<<3`، bool، None، float مؤشر f64، str [طول+بايتات]، list [طول/سعة/بيانات])، مع ذاكرة 256 ميجا محجوزة بـ`mmap` وbump allocator، و`print()` عبر syscall `write` (fd 1) و`exit_group` للخروج، وقسمة على صفر trap بتخرج بكود غير صفري.
- **طباعة float مطابقة لبايثون**: نفس خوارزمية bignum base 1e9 + أقصر تمثيل round-trip، فـ`0.1 + 0.2` → `0.30000000000000004` و`1/3` و`2/7` زي `repr` بالظبط.
- **المدعوم**: نفس نطاق WASM — int/float/str/bool/None، عوامات ومتغيرات علوية، دوال واستدعاء ذاتي، `+ - * / // % **` بدلالات بايثون، مقارنات، and/or/not، if/while/for-range/for-list، break/continue، print/str/int/float/len/abs/bool، f-strings بدون spec، قوائم (append/فهرسة سالبة/إسناد/len/تكرار/طباعة).
- **رفض واضح**: JS/TS/Go (Python فقط حاليًا)، `--arch` غير x86_64، import/المكتبات، classes، try/except، with، match، yield/generators، lambda، comprehensions، dict/tuple/set، slices، f-string specs، غير list.append، defaults/*args/**kwargs، nested defs، أعداد خارج ±2^60.
- **اختبارات**: `tests/asm.rs` (7 اختبارات) + نفس `fixtures_wasm/` (9 fixtures) تتجمّع وتتوصّل بـ`cc -nostdlib -static` وتشغّل native وتقارن stdout مع `python3`، trap القسمة على صفر، رفض الميزات، وCLI (`emit-asm`، `--target asm`، `--arch x86_64`، رفض arch/lang غير مدعومين). README فيه قسم «backend مباشر: x86-64».

"""

def changelog_patch(s):
    if "## v0.46.0" in s:
        return s
    if not s.startswith("## v0.45.0"):
        print("PATCH FAIL changelog: unexpected start")
        sys.exit(1)
    return CHANGELOG_NEW + s

def cargo_patch(s):
    if '"0.46.0"' in s:
        return s
    return rep_once(s, 'version = "0.45.0"', 'version = "0.46.0"', "Cargo.toml")

def lock_patch(s):
    if 'version = "0.46.0"' in s:
        return s
    return rep_once(s, 'version = "0.45.0"', 'version = "0.46.0"', "Cargo.lock")

patch_file("src/lib.rs", lib_patch)
patch_file("src/wasm/mod.rs", wasm_mod_patch)
patch_file("src/main.rs", main_rs_patch)
patch_file("README.md", readme_patch)
patch_file("CHANGELOG.md", changelog_patch)
patch_file("Cargo.toml", cargo_patch)
patch_file("Cargo.lock", lock_patch)
print("patch ok")
