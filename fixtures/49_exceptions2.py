def check(x):
    if x < 0:
        raise ValueError("neg")
    if x == 0:
        raise KeyError("zero")
    return x * 2

for v in [-1, 0, 2]:
    res = 0
    try:
        res = check(v)
    except (ValueError, KeyError):
        print("err", v)
    if res != 0:
        print("ok", res)

def g():
    try:
        raise ValueError("inner")
    except ValueError:
        print("re-raising")
        raise

ok = 0
errmsg = ""
try:
    g()
except ValueError as e:
    ok = 1
    errmsg = e
print(ok, errmsg)

out = 0
try:
    out = 1
    raise ValueError("x")
except ValueError:
    out = 2
finally:
    print("fin", out)
print(out)

value = 0
try:
    value = 5
finally:
    print("always", value)
print(value)
