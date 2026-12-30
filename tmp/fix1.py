from pathlib import Path

tp = Path("src/plan/templates.rs")
t = tp.read_text(encoding="utf-8")
bad = "out.push('" + chr(10) + "');"
good = "out.push('" + chr(92) + "n');"
assert bad in t, "bad literal not found"
t = t.replace(bad, good, 1)
tp.write_text(t, encoding="utf-8")
print("fixed newline literal")
