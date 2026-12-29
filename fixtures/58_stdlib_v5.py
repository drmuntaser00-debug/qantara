import os
import json
import time
import csv
from datetime import date, datetime, timedelta
from collections import defaultdict, deque
from itertools import groupby, islice, repeat
from functools import lru_cache
from pathlib import Path

d = date(2026, 12, 29)
print(d.strftime("%Y-%m-%d"), d.weekday())
dt = datetime(2026, 1, 2, 3, 4, 5)
print(dt.strftime("%Y-%m-%d %H:%M:%S"))
print((d + timedelta(days=3)).isoformat(), (d - timedelta(days=2)).isoformat())

t1 = time.monotonic()
t2 = time.perf_counter()
print(t1 > 0, t2 > 0)

with open("q_v5_dict.csv", "w") as f:
    w = csv.DictWriter(f, fieldnames=["name", "score"])
    w.writeheader()
    w.writerow({"name": "ali", "score": "10"})
    w.writerow({"name": "sara", "score": "12"})
with open("q_v5_dict.csv", "r") as f:
    r = csv.DictReader(f)
    rows = list(r)
print(len(rows))
for row in rows:
    print(row["name"], row["score"])

obj = {"a": 1, "b": 2}
print(json.dumps(obj, indent=2))
print(json.dumps([1, 2, 3], indent=2))

dd = defaultdict(int)
dd["a"] += 1
dd["b"] += 2
print(dd.get("a", 0), dd.get("zz", 7))
print(dd.pop("b", -1), dd.pop("zz", -2))
print(dd.setdefault("c", 9), dd.setdefault("a", 100))
dd.update({"d": 4})
print(sorted(dd.keys()), sorted(dd.values()))
for k in sorted(dd.keys()):
    print(k, dd[k])
cp = dd.copy()
cp.clear()
print(len(cp), len(dd))

q = deque([1, 2, 3, 4])
q.rotate(1)
print(list(q))
q.rotate(-2)
print(list(q))
q.appendleft(0)
q.rotate(0)
print(q.popleft(), list(q))

xs = [1, 1, 2, 2, 2, 3]
for k, g in groupby(xs):
    print(k, list(g))
print(list(islice([10, 20, 30, 40, 50], 2)))
print(list(islice([10, 20, 30, 40, 50], 1, 4)))
print(list(repeat("ab", 3)))
print(list(repeat(7, 0)))

@lru_cache
def add2(a, b):
    return a + b

@lru_cache(maxsize=16)
def triple(a):
    return a * 3

print(add2(2, 3), triple(4))
print(add2(2, 3), triple(4))

os.makedirs("q_v5_paths", exist_ok=True)
with open("q_v5_paths/a.txt", "w") as f:
    f.write("a")
with open("q_v5_paths/b.txt", "w") as f:
    f.write("b")
with open("q_v5_paths/c.md", "w") as f:
    f.write("c")
print(os.path.isfile("q_v5_paths/a.txt"), os.path.isdir("q_v5_paths"), os.path.isfile("q_v5_paths"))
print(os.path.dirname("q_v5_paths/a.txt"), os.path.basename("q_v5_paths/a.txt"))
base, ext = os.path.splitext("q_v5_paths/a.txt")
print(base, ext)
print(os.path.basename(os.path.abspath("q_v5_paths/a.txt")) == "a.txt")

p = Path("q_v5_paths")
txts = sorted([str(f) for f in p.glob("*.txt")])
print(len(txts))
for t in txts:
    print(t)
names = sorted([f.name for f in p.iterdir()])
print(names)
