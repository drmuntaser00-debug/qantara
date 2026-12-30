use std::path::Path;

#[test]
fn v033_syntax_is_accepted() {
    let ok_cases = [
        ("tuple assign", "a, b = (1, 2)\n"),
        ("chained assign", "a = b = 0\n"),
        ("multi import", "import math, sys\n"),
        ("raise from", "def f():\n    raise ValueError(\"x\") from None\n"),
        ("shift", "x = 1 << 2\ny = x >> 1\n"),
        ("chained compare", "ok = 1 < 2 < 3\n"),
        ("math inf", "import math\nx = math.inf\ny = math.nan\n"),
        ("dict comprehension", "d = {k: k * 2 for k in range(3)}\n"),
        ("set comprehension", "s = {k * 2 for k in range(3)}\n"),
        ("ternary", "x = 1 if True else 2\n"),
        ("numbers", "x = 1_000 + 0x10 + 0b101\n"),
        ("semicolon", "x = 1; y = 2\n"),
        ("fstring nested quote", "d = {\"k\": 1}\ns = f\"{d[\"k\"]}\"\n"),
    ];
    for (name, src) in ok_cases {
        assert!(qantara::convert(src).is_ok(), "{} should convert: {:?}", name, qantara::convert(src).err());
    }
    for (name, src) in [
        ("lambda defaults", "x = lambda v=0: v\n"),
        ("bare yield", "def g():\n    yield\n"),
        ("generic with", "with 1 as x:\n    n = x\n"),
        ("starred call", "print(*[1, 2])\n"),
        ("classmethod", "class C:\n    @classmethod\n    def make(cls):\n        return cls()\n"),
    ] {
        assert!(qantara::check(src).is_ok(), "{} should parse", name);
    }
    let sh = qantara::convert("x = 1 << 2\n").unwrap();
    assert!(sh.contains("wrapping_shl"), "shift codegen: {}", sh);
    let m = qantara::convert("import math\nx = math.inf\n").unwrap();
    assert!(m.contains("INFINITY"), "math.inf codegen: {}", m);
}

#[test]
fn v033_relative_import_converts() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/v033_pkg/main.py");
    let src = std::fs::read_to_string(&path).unwrap();
    let rust = qantara::convert_file(&src, &path)
        .unwrap_or_else(|e| panic!("relative import convert failed: {}", e));
    assert!(rust.contains("greet"), "missing greet in {}", rust);
    assert!(rust.contains("qantara"), "missing call arg in {}", rust);
}
