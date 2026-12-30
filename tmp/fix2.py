from pathlib import Path

tp = Path("src/plan/templates.rs")
t = tp.read_text(encoding="utf-8")
q = chr(92) + chr(34)
old_reg = "POST /api/register {"
new_reg = "POST /api/register {{"
assert old_reg in t
t = t.replace(old_reg, new_reg, 1)
old_login = "POST /api/login    {"
new_login = "POST /api/login    {{"
assert old_login in t
t = t.replace(old_login, new_login, 1)
old_close = q + "}" + chr(34) + ");"
new_close = q + "}}" + chr(34) + ");"
cnt = t.count(old_close)
assert cnt == 1, cnt
t = t.replace(old_close, new_close, 1)
old_tok = q + "} -> token" + chr(34) + ");"
new_tok = q + "}} -> token" + chr(34) + ");"
assert old_tok in t
t = t.replace(old_tok, new_tok, 1)
tp.write_text(t, encoding="utf-8")
print("braces fixed")
