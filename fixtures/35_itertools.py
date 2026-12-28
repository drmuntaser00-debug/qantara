import itertools
a = [1, 2, 3]
b = [10, 20]
print(list(itertools.chain(a, b)))
print(list(itertools.product(a, b)))
print(len(list(itertools.product(a, b))))
pairs = itertools.product([0, 1], ["x", "y"])
for p in pairs:
    print(p)
print(list(itertools.product([1], [2, 3])))
