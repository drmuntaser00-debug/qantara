import pathlib
p = pathlib.Path('src/project_mode.rs')
s = p.read_text(encoding='utf-8')
old = 'module {{}} failed", "{}"); __failed += 1; }}\n", full, full));'
new = 'module {{}} failed", "{}"); __failed += 1; }}\n", full));'
if old not in s:
    raise SystemExit('pattern not found')
s = s.replace(old, new, 1)
p.write_text(s, encoding='utf-8')
print('ok')
