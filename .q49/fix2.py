import pathlib
p = pathlib.Path('src/project_mode.rs')
s = p.read_text(encoding='utf-8')
if '", full, full));' not in s:
    raise SystemExit('pattern not found')
s = s.replace('", full, full));', '", full));', 1)
p.write_text(s, encoding='utf-8')
print('ok')
