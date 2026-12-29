import collections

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
