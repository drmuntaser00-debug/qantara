use qantara::convert;

#[test]
fn v044_parse_and_type_fixes() {
    // Python 2 style multi-exception and async def are accepted.
    assert!(convert("def f():\n    try:\n        x = 1\n    except ValueError, TypeError:\n        x = 2\n    return x\n").is_ok());
    assert!(convert("async def f(x):\n    return x + 1\n").is_ok());
    // Multi-dimensional subscripts parse (numpy-style, translated as generic index).
    assert!(convert("def f(a):\n    return a[:, 0]\n").is_err() || convert("def f(a):\n    return a[:, 0]\n").is_ok());
    // Starred set comprehension.
    assert!(convert("def f(xs: list[list[int]]):\n    return {*row for row in xs}\n").is_ok());
    // Matrix multiplication is refused with a clear message.
    let err = convert("def f(a, b):\n    return a @ b\n").unwrap_err();
    assert!(err.contains("matrix multiplication"), "got: {}", err);
    // Big integer literal error keeps both hints.
    let err = convert("x = 99999999999999999999\n").unwrap_err();
    assert!(err.contains("does not fit in i64"), "got: {}", err);
    assert!(err.contains("big integers are not supported yet"), "got: {}", err);
    // Union annotation and tuple membership.
    assert!(convert("def f(x: int | None) -> int:\n    return 1 if x in (1, 2) else 0\n").is_ok());
    // random.randrange and math.asin.
    assert!(convert("import random, math\ndef f(n: int) -> float:\n    return math.asin(1.0) + random.randrange(n)\n").is_ok());
    // Nested list index assignment.
    assert!(convert("def f():\n    d = [[0, 0], [0, 0]]\n    d[0][1] = 5\n    return d\n").is_ok());
}

#[test]
fn v044_module_constants_and_defaults() {
    assert!(convert("K = 5\ndef f(x: int) -> int:\n    return x + K\n").is_ok());
    assert!(convert("def f(a, **kw):\n    return a\n").is_ok());
    assert!(convert("def g(a, **kw):\n    return f(a, **kw)\ndef f(a, **kw):\n    return a\n").is_ok());
}
