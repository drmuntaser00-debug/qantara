import re

m = re.match("hello", "HELLO world", re.IGNORECASE)
if m:
    print(m.group(0))
else:
    print("no")
f = re.fullmatch("abc", "ABC", re.I)
if f:
    print("full")
else:
    print("no")
s = re.search("WORLD", "hello world", re.IGNORECASE)
if s:
    print(s.group(0))
else:
    print("no")
print(re.escape("a.b+c?"))
