d = {"a": 1, "b": 2}
d["c"] = 3
print(d["a"])
print(d["c"])
print(len(d))
print("a" in d)
print("z" in d)
print("z" not in d)
k = "b"
print(d[k])
d[k] = 10
print(d["b"])
print(d[k])
