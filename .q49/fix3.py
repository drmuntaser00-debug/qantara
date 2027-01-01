import pathlib
p = pathlib.Path('tests/fixtures.rs')
s = p.read_text(encoding='utf-8')
old = 'let src2 = "def broken():\\n    x = 1\\n    x = \\"two\\"\\n    return x\\nprint(broken())\\n";'
new = 'let src2 = "def broken():\\n    return input()\\nprint(broken())\\n";'
if old not in s:
    raise SystemExit('pattern not found')
s = s.replace(old, new, 1)
p.write_text(s, encoding='utf-8')
print('ok')
