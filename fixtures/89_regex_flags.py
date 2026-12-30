import re

m = re.match(r"hello", "HELLO world", re.IGNORECASE)
if m:
    print(m.group(0))
else:
    print("no")
f = re.fullmatch(r"abc", "ABC", re.I)
if f:
    print("full")
else:
    print("no")
s = re.search(r"WORLD", "hello world", re.IGNORECASE)
if s:
    print(s.group(0))
else:
    print("no")
print(re.escape("a.b+c?"))
