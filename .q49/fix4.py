import pathlib
p = pathlib.Path('tests/fixtures.rs')
s = p.read_text(encoding='utf-8')
old = '    return input()'
bs = chr(92)
new = '    x = 1' + bs + 'n    x = input()' + bs + 'n    return x'
if old not in s:
    raise SystemExit('pattern not found')
s = s.replace(old, new, 1)
p.write_text(s, encoding='utf-8')
print('ok')
