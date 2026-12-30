#[test]
fn v038_splat_literals_convert() {
    let ok_cases = [
        ("dict spread", "a = {\"x\": 1}\nb = {**a, \"y\": 2}\nprint(b[\"x\"])\n"),
        ("list spread", "xs = [1, 2]\nys = [*xs, 3]\nprint(ys)\n"),
        ("set spread", "xs = [1, 2]\nzs = {*xs, 9}\nprint(sorted(zs))\n"),
        ("tuple spread", "xs = [1, 2]\nt = (*xs, 5)\nprint(t[2])\n"),
        ("del dict key", "d = {\"a\": 1}\ndel d[\"a\"]\nprint(len(d))\n"),
        ("raise expression", "def f(e):\n    raise e or ValueError(\"x\")\n"),
        ("shift assign", "def f(x):\n    x >>= 1\n    x <<= 2\n    return x\nprint(f(8))\n"),
        ("annotated attr", "class C:\n    def __init__(self):\n        self.n: int = 5\n    def get(self):\n        return self.n\nprint(C().get())\n"),
        ("slice assign", "xs = [1, 2, 3, 4]\nxs[1:3] = [7]\nprint(xs)\n"),
        ("big hex literal", "x = 0xFFFFFFFFFFFFFFFFF\nprint(x != 0)\n"),
        ("walrus in if", "def f(s):\n    if (n := len(s)) > 2:\n        return n\n    return 0\nprint(f(\"abcd\"))\n"),
        ("generator bare return", "def g(n):\n    i = 0\n    while i < n:\n        if i == 2:\n            return\n        yield i\n        i += 1\nprint(list(g(5)))\n"),
        ("complex init", "class Box:\n    def __init__(self, x):\n        self.x = x\n        if x > 0:\n            self.x = self.x + 1\n    def get(self):\n        return self.x\nprint(Box(1).get())\n"),
        ("dataclass defaults", "from dataclasses import dataclass\n@dataclass\nclass P:\n    x: int\n    y: str = \"a\"\nprint(P(1).y)\n"),
        ("dunder enter exit", "class Resp:\n    def __enter__(self):\n        return True\n    def __exit__(self, *exc):\n        return False\nprint(Resp().__enter__())\n"),
        ("getitem dunder", "class Bag:\n    def __getitem__(self, k):\n        return k\nprint(1)\n"),
        ("annotated field with const", "class P:\n    seen = [1]\n    def __init__(self):\n        self.items: list = [2]\nprint(1)\n"),
    ];
    for (name, src) in ok_cases {
        let out = qantara::convert(src);
        assert!(out.is_ok(), "{} should convert: {:?}", name, out.err());
    }
}

#[test]
fn v038_codegen_markers_are_emitted() {
    let d = qantara::convert("a = {\"x\": 1}\nb = {**a, \"y\": 2}\nprint(b[\"x\"])\n").unwrap();
    assert!(d.contains(".extend("), "dict spread codegen: {}", d);
    let l = qantara::convert("xs = [1, 2]\nys = [*xs, 3]\nprint(ys)\n").unwrap();
    assert!(l.contains(".extend("), "list spread codegen: {}", l);
    let del = qantara::convert("d = {\"a\": 1}\ndel d[\"a\"]\nprint(len(d))\n").unwrap();
    assert!(del.contains(".remove("), "del codegen: {}", del);
    let sh = qantara::convert("def f(x):\n    x >>= 1\n    x <<= 2\n    return x\n").unwrap();
    assert!(sh.contains("wrapping_shr") && sh.contains("wrapping_shl"), "shift assign codegen: {}", sh);
    let sl = qantara::convert("xs = [1, 2, 3]\nxs[1:2] = [9]\nprint(xs)\n").unwrap();
    assert!(sl.contains(".splice("), "slice assign codegen: {}", sl);
    let ci = qantara::convert("class Box:\n    def __init__(self, x):\n        self.x = x\n        if x > 0:\n            self.x = self.x + 1\n").unwrap();
    assert!(ci.contains("__q_init"), "complex init codegen: {}", ci);
    let kw = qantara::convert("def f(**kw):\n    return len(kw)\nprint(f(a=1, b=\"s\"))\n").unwrap();
    assert!(kw.contains("HashMap<String, QVal>"), "mixed kwargs codegen: {}", kw);
}
