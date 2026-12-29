import itertools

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
