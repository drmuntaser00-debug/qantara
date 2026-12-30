from pathlib import Path

tp = Path("src/plan/templates.rs")
t = tp.read_text(encoding="utf-8")
a = "use __CRATE__::server::{self, Request};"
assert a in t
t = t.replace(a, "use __CRATE__::server;")
b = "use __CRATE__::server::Request;"
assert b in t
t = t.replace(b, "use __CRATE__::server;")
c = "= Request {"
assert c in t
t = t.replace(c, "= server::Request {")
tp.write_text(t, encoding="utf-8")
print("imports unified")
