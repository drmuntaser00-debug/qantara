class Box:
    def __init__(self, v):
        self.v = v

    def __lt__(self, other):
        return self.v < other.v

    def __gt__(self, other):
        return self.v > other.v


def first_at_least(xs, limit):
    res = -1
    for x in xs:
        if x >= limit:
            res = x
            break
    else:
        res = -1
    return res


def pairs(xs, ys):
    return [a * 10 + b for a in xs for b in ys if a != b]


def count_pos(xs):
    n = 0
    while (v := xs[n] if n < len(xs) else 0) > 0:
        n += 1
    return n


def chain(x):
    out = {"v": 0}
    out["v"] = y = ~x
    return out["v"] + y


a = Box(2)
b = Box(5)
print(first_at_least([1, 4, 7], 5))
print(pairs([1, 2], [2, 3]))
print(count_pos([2, 3, 0, 4]))
print(chain(5))
print(a < b, a > b)
print(-7 // 3, 17 % 5)
