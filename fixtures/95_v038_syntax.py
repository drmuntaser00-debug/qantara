def gen(n):
    i = 0
    while i < n:
        if i == 3:
            return
        yield i
        i += 1


class Box:
    def __init__(self, start, bump=1):
        self.value = start
        self.bump = bump
        if bump > 0:
            self.value += bump

    def __enter__(self):
        return True

    def __exit__(self, *exc):
        return False


base = {"a": 1}
merged = {**base, "b": 2}
xs = [1, 2]
ys = [*xs, 3]
zs = {*xs, 9}
tup = (*xs, 5)
mask = 0x80
while mask > 0:
    mask >>= 1
pairs = [10, 20, 30, 40]
pairs[1:3] = [7, 8, 9]
if (count := len(ys)) > 2:
    count = count + 1
big = 0xFFFFFFFFFFFFFFFFF
b = Box(1)
box2 = Box(1, bump=4)
print(merged["a"], merged["b"], ys, mask, pairs, count, big != 0, b.value, box2.value)
print(sorted(zs), tup[0], tup[1], tup[2])
