import sys


class match:
    def __init__(self, fn, pub):
        self.fn = fn
        self.pub = pub
        self.type = fn + pub

    def loop(self, move):
        return self.type + move


def fact(n: int) -> int:
    return 1 if n in {0, 1} else n * fact(n - 1)


m = match(2, 3)
print(m.loop(4))
print(fact(5))
print("done", file=sys.stderr)
