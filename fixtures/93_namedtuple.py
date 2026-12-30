import collections

Point = collections.namedtuple("Point", ["x", "y"])
p = Point(3, 4)
print(p.x)
print(p.y)
print(p[0])
i = 1
print(p[i])
d = p._asdict()
print(d["x"])
print(d["y"])
