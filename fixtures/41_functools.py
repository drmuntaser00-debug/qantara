from functools import reduce, partial
def add(a, b):
    return a + b
xs = [1, 2, 3, 4]
print(reduce(add, xs))
print(reduce(add, xs, 100))
print(reduce(lambda a, b: a * b, xs))
add10 = partial(add, 10)
print(add10(5))
print(add10(20))
nums = [1, 2, 3]
total = reduce(add, nums)
print(total)
