put("fixtures/76_itertools3.py", r'''import itertools

print(list(itertools.islice(itertools.count(10, 5), 4)))
print(list(itertools.islice(itertools.cycle([1, 2, 3]), 8)))
print(list(itertools.zip_longest([1, 2, 3], [10, 20], fillvalue=0)))
print(list(itertools.takewhile(lambda x: x < 5, [1, 2, 5, 3])))
print(list(itertools.dropwhile(lambda x: x < 3, [1, 2, 3, 1, 4])))
print(list(itertools.filterfalse(lambda x: x % 2 == 0, [1, 2, 3, 4, 5])))


def add(a, b):
    return a + b


print(list(itertools.starmap(add, [(1, 2), (3, 4)])))
print(list(itertools.permutations([1, 2, 3], 2)))
print(list(itertools.combinations_with_replacement([1, 2], 2)))
''')

put("fixtures/77_heap_bisect.py", r'''import bisect
import heapq

h = [5, 1, 9, 3]
heapq.heapify(h)
print(heapq.heappop(h))
print(heapq.heappop(h))
heapq.heappush(h, 7)
print(heapq.heappop(h))
print(heapq.heappop(h))
print(heapq.heappop(h))
print(heapq.nlargest(2, [4, 1, 7, 3, 9]))
print(heapq.nsmallest(3, [4, 1, 7, 3, 9]))

a = [1, 3, 5, 7]
print(bisect.bisect_left(a, 5))
print(bisect.bisect_right(a, 5))
print(bisect.bisect_left(a, 4))
bisect.insort(a, 4)
print(a)
bisect.insort(a, 0)
print(a)
''')

put("fixtures/78_textwrap.py", r'''import textwrap

text = "the quick brown fox jumps over the lazy dog"
print(textwrap.wrap(text, 15))
print(textwrap.fill(text, 20))
for line in textwrap.wrap(text, 12):
    print(line)
''')

put("fixtures/79_pathlib2.py", r'''from pathlib import Path

p = Path("data/report.tar.gz")
print(p.name)
print(p.suffix)
print(p.with_suffix(".md"))
print(p.with_name("summary.txt"))
print(Path("data/report.txt").relative_to(Path("data")))
print(list(Path("/a/b/c.txt").parts))
print(Path("notes.txt").with_suffix(""))
f = Path("sample.txt")
f.write_text("hello world")
print(f.stat().st_size)
print(f.exists())
''')

put("fixtures/80_csv_delim.py", r'''import csv

with open("data.txt", "w") as f:
    w = csv.writer(f, delimiter=";")
    w.writerow(["a", "b;c", "d"])
    w.writerow(["1", "2", "3"])

with open("data.txt", "r") as f:
    r = csv.reader(f, delimiter=";")
    for row in r:
        print(row)

with open("data2.txt", "w") as f:
    w2 = csv.writer(f)
    w2.writerow(["x", "y"])
    w2.writerow(["1", "2"])

with open("data2.txt", "r") as f:
    r2 = csv.reader(f)
    for row in r2:
        print(row)
''')

put("fixtures/81_functools2.py", r'''import operator
from functools import wraps

pairs = [("b", 2), ("a", 3), ("c", 1)]
pairs.sort(key=operator.itemgetter(1))
print(pairs)
print(sorted(pairs, key=operator.itemgetter(0)))
print(operator.add(2, 3))
print(operator.sub(10, 4))
print(operator.mul(3, 5))
print(operator.truediv(7, 2))


@wraps(operator.add)
def scale(x):
    return x * 10


print(scale(4))
''')

put("fixtures/83_collections2.py", r'''import collections

c1 = collections.Counter(["a", "b", "a"])
c2 = collections.Counter(["a", "b", "b"])
c3 = c1 + c2
print(c3["a"])
print(c3["b"])
print(c3["z"])
c4 = c3 - c1
print(c4["b"])
print(c4["a"])
print(c1.most_common(1))

od = collections.OrderedDict([("b", 2), ("a", 1)])
print(od["a"])
print(od["b"])
print(len(od))
print(od.get("a", 0))
''')

put("fixtures/84_stringio.py", r'''import io

buf = io.StringIO()
n = buf.write("hello")
buf.write(" ")
buf.write("world")
print(n)
print(buf.getvalue())
print(len(buf.getvalue()))

buf2 = io.StringIO("start")
buf2.write("-end")
print(buf2.getvalue())
''')

put("fixtures/85_statistics2.py", r'''import statistics

data = [1, 2, 2, 3, 4]
print(statistics.mode(data))
print(statistics.mode(["x", "y", "y"]))
print(statistics.variance([1, 3, 5]))
print(statistics.mean(data))
print(statistics.median(data))
''')

gp = "tests/golden/INDEX.md"
gs = open(gp, encoding="utf-8").read()
add = """76_itertools3 14cc777eac20a82c 177
77_heap_bisect af890e93b880a785 68
78_textwrap a4b8534c8ca4852e 142
79_pathlib2 479cd8e78bfeed30 104
80_csv_delim ce5679967b0d31e2 56
81_functools2 8cf5881c0de96ab0 76
83_collections2 fe8ace85cb405a0a 29
84_stringio febd580ae1a2fc4e 23
85_statistics2 bc28dd6a4415ff5e 12
"""
if "76_itertools3" not in gs:
    if not gs.endswith("\n"):
        gs += "\n"
    gs += add
    open(gp, "w", encoding="utf-8").write(gs)
put("scripts/q21_patches/msg.txt", "v0.21.0: stdlib breadth part 2 (itertools, heapq, bisect, textwrap, pathlib, csv, collections, StringIO, statistics, operator) + local functions\n")
