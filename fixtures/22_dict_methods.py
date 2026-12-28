d = {"a": 1, "b": 2, "c": 3}
for k in d.keys():
    print(k, d[k])
for v in d.values():
    print(v)
for k, v in d.items():
    print(k, v)
print(d.get("b", 0))
print(d.get("z", 99))
d.update({"d": 4})
print(len(d))
for k in d.keys():
    print(k)
print("c" in d)
d.pop("a")
print(len(d))
print("a" in d)
