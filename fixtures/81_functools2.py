import operator
from functools import wraps

pairs = [("b", 2), ("a", 3), ("c", 1)]
pairs.sort(key=operator.itemgetter(1))
print(pairs)
print(sorted(pairs, key=operator.itemgetter(0)))
print(operator.add(2, 3))
print(operator.sub(10, 4))
print(operator.mul(3, 5))
print(operator.truediv(7, 2))


@wraps(operator.add)
def scale(x):
    return x * 10


print(scale(4))
