class Rectangle:
    def __init__(self, w, h):
        self.w = w
        self.h = h

    def area(self):
        return self.w * self.h

    def __str__(self):
        return f"Rectangle({self.w}x{self.h})"


def square_area(side):
    return side * side
