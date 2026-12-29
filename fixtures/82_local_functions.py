def outer(n):
    def add_one(x):
        return x + 1

    def add_twice(x):
        return add_one(add_one(x))

    total = 0
    for i in range(n):
        total = total + add_twice(i)
    return total


def fact(k):
    def step(v):
        if v <= 1:
            return 1
        return v * step(v - 1)

    return step(k)


def apply_all():
    def triple(x, mult=3):
        return x * mult

    return triple(4) + triple(4, 5)


class Counter:
    def __init__(self, start):
        self.value = start

    def bump(self, n):
        def inc(v):
            return v + 1

        out = self.value
        for i in range(n):
            out = inc(out)
        return out


print(outer(5))
print(fact(5))
print(apply_all())
c = Counter(10)
print(c.bump(3))
