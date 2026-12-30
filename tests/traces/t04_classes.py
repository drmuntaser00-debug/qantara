class Point:
    def __init__(self, x, y):
        self.x = x
        self.y = y

    def __lt__(self, other):
        return self.x + self.y < other.x + other.y

    def __gt__(self, other):
        return self.x + self.y > other.x + other.y

a = Point(1, 4)
b = Point(3, 3)
print(a < b)
print(a > b)
print(b < a)
