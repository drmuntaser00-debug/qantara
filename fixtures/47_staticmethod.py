class Math:
    @staticmethod
    def add(a, b):
        return a + b
    @staticmethod
    def square(x):
        return x * x
    def __init__(self, base):
        self.base = base
    def shifted(self, x):
        return Math.add(self.base, x)

print(Math.add(2, 3))
print(Math.square(6))
m = Math(10)
print(m.shifted(5))
print(m.add(1, 2))
