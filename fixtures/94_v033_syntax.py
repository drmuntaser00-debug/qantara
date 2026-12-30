class Counter:
    def __init__(self, start=0):
        self.value = start

    def bump(self, step=1):
        self.value += step
        return self.value


def label(n):
    return "big" if n > 10 else "small"


d = {f"k{i}": i for i in range(3)}
s = {i * 2 for i in range(3)}
nums = [x * 2 for x in [1, 2, 3] if x > 1]
t = 1_000 + 0x10 + 0b101
c = Counter(5)
c.bump()
a, b = (1, 2)
ok = 1 < 2 < 3
print(label(c.value), c.value, d["k1"], len(s), len(nums), t, a, b, ok)
