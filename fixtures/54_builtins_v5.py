xs = [3, 1, 4, 1, 5, 9, 2, 6]
for i, v in enumerate(xs):
    if i < 4:
        print(i, v)
print(sum(xs))
print(sum(xs, 10))
print(sum([1.5, 2.5], 1.0))
print(min(xs), max(xs))
print(min(xs, key=lambda v: -v), max(xs, key=lambda v: -v))
print(min(["bb", "a", "ccc"], key=len))
print(max(["bb", "a", "ccc"], key=len))
print(sorted(xs))
print(sorted(xs, reverse=True))
print(sorted(["bb", "a", "ccc"], key=len))
words = ["apple", "fig", "banana"]
print(sorted(words, key=len))
print(min(words, key=len), max(words, key=len))
print(any([0, 1, 0]), all([1, 2, 3]))
print(abs(-5), abs(-2.5))
print(round(2.5), round(3.5), round(1.2345, 2), round(1234, -2))
print(isinstance(1, int), isinstance(1.5, float), isinstance("x", str), isinstance(True, bool), isinstance(True, int), isinstance("x", int))
print(chr(65), chr(97), ord("A"), ord("z"))
print(repr("hi"), repr(42), repr(True), repr([1, 2, 3]), repr((1, 2)))
print(str("hi"), str(42), str(True), str(1.5), str([1, 2]))
names = ["a", "bb", "ccc"]
lens = list(map(len, names))
print(lens)
def double(x):
    return x * 2
print(list(map(double, [1, 2, 3])))
def is_even(x):
    return x % 2 == 0
print(list(filter(is_even, range(1, 8))))
print(list(map(lambda x: x + 1, [1, 2, 3])))
print(list(filter(lambda x: x > 2, [1, 2, 3, 4])))
pairs = list(zip([1, 2, 3], ["a", "b", "c"]))
print(pairs)
for a, b in zip([1, 2], [10, 20, 30]):
    print(a, b)
print(repr({"a": 1, "b": 2}))
