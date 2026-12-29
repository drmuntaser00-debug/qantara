xs = [1, 2, 3]
xs.insert(1, 9)
print(xs)
print(xs.index(3), xs.count(9))
ys = xs.copy()
ys.reverse()
print(ys, xs)
d = {"a": 1, "b": 2}
print(d.get("a", 0), d.get("z", 99))
print(d.pop("b", -1), d.pop("zz", -5))
print(d.setdefault("c", 3), d.setdefault("a", 100))
d.update({"d": 4})
print(d.get("c", 0), d.get("d", 0))
print(sorted(d.keys()), sorted(d.values()))
items = d.items()
print(list(items))
t = (1, 2, 2, 3)
print(t.count(2), t.index(3), t.count(9))
a = {1, 2, 3}
b = {2, 3, 4}
print(sorted(a.union(b)))
print(sorted(a.intersection(b)))
print(sorted(a.difference(b)))
a.add(5)
a.discard(99)
a.discard(1)
print(sorted(a))
a.remove(2)
print(sorted(a))
s = {1, 2, 3}
s |= {3, 4}
print(sorted(s))
s &= {2, 3, 4}
print(sorted(s))
s -= {4}
print(sorted(s))
print(sorted({1, 2, 3} ^ {3, 4}))
