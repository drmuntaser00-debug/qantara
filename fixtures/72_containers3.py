xs = [3, 1, 4, 1, 5, 9]
ys = sorted(xs, reverse=True)
print(ys)
xs.sort(reverse=True)
print(xs)
words = ["pear", "fig", "banana", "kiwi"]
words.sort(key=len)
print(words)
words.sort(key=lambda w: w[-1], reverse=True)
print(words)
pairs = [("b", 2), ("a", 3), ("c", 1)]
pairs.sort(key=lambda p: p[1])
print(pairs)
print(sorted(pairs, key=lambda p: p[0]))
def second(p):
    return p[1]
print(second(("x", 1)))
pairs.sort(key=second)
print(pairs)
a = [1, 2, 3]
b = [10, 20]
c = [100, 200, 300]
print(list(zip(a, b, c)))
print(list(enumerate(["x", "y"], 5)))
d = dict([("k1", 10), ("k2", 20)])
print(d["k1"], d["k2"], len(d))
dd = dict(pairs)
print(dd["a"], dd["b"], dd["c"], len(dd))
