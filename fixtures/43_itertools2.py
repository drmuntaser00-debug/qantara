import itertools
xs = [1, 2, 3, 4]
print(list(itertools.combinations(xs, 2)))
print(list(itertools.combinations(xs, 3)))
print(len(list(itertools.combinations([1, 2, 3], 2))))
print(list(itertools.accumulate([1, 2, 3, 4])))
print(list(itertools.accumulate([1.5, 2.5, 0.5])))
for a, b in itertools.combinations([1, 2, 3], 2):
    print(a + b)
