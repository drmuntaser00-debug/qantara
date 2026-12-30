import itertools

print(list(itertools.product([1, 2], repeat=2)))
print(list(itertools.product(["a", "b"], ["x", "y"])))
print(list(itertools.pairwise([1, 2, 3, 4])))
