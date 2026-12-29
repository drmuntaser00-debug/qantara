p = "README.md"
s = open(p, encoding="utf-8").read()
a = "$ ./target/release/qantara --check bad.py"
assert a in s
s = s.replace(a, "$ ./target/release/qantara bad.py", 1)
open(p, "w", encoding="utf-8").write(s)
