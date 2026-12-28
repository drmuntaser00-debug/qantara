vals = [10, 20, 30]
res = 0
try:
    res = vals[5]
except Exception:
    res = -1
print(res)
n = 0
try:
    n = int("abc")
except Exception:
    n = 42
print(n)
try:
    res = int("12")
except Exception:
    res = 0
print(res)
