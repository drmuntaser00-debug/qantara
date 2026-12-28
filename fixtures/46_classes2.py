class Shape:
    SIDES = 0
    def __init__(self, label):
        self.label = label
    def describe(self):
        return f"{self.label} has {self.SIDES} sides"
    def __str__(self):
        return "Shape(" + self.label + ")"

class Rect(Shape):
    SIDES = 4
    def __init__(self, label, w, h):
        super().__init__(label)
        self.w = w
        self.h = h
    def area(self):
        return self.w * self.h
    def describe(self):
        return self.tag() + " area " + str(self.area())
    def tag(self):
        return "rect:" + self.label

class Square(Rect):
    def __init__(self, label, side):
        super().__init__(label, side, side)
    def describe(self):
        return "square " + self.tag()

class Point:
    def __init__(self, x, y):
        self.x = x
        self.y = y
    def __repr__(self):
        return f"Point({self.x}, {self.y})"

r = Rect("r1", 3, 4)
print(r.area())
print(r.describe())
sq = Square("s1", 5)
print(sq.area())
print(sq.describe())
print(r)
print(sq)
print(Rect.SIDES)
print(Shape.SIDES)
p = Point(1, 2)
print(p)
print(f"p={p}")
