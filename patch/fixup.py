import pathlib
root = pathlib.Path(__file__).resolve().parent.parent
p = root / "src" / "codegen.rs"
s = p.read_text(encoding="utf-8")
a = 'format!("(({}).as_str() == "{}")", acc, escape_str_lit(s)),'
b = 'format!("(({}).as_str() == \\"{}\\")", acc, escape_str_lit(s)),'
c = '" __qkw.insert("{}".to_string(), {});",'
d = '" __qkw.insert(\\"{}\\".to_string(), {});",'
s2 = s.replace(a, b).replace(c, d)
if s2 == s:
    print("fixup: nothing to change")
else:
    p.write_text(s2, encoding="utf-8")
    print("fixup: escaped quotes restored")
