import json

d = json.loads("null")
match d:
    case None:
        print("null")
    case _:
        print("not null")

pair = (3, 4)
match pair:
    case (x, y):
        print(x + y)

row = ["a", "b"]
match row:
    case [first, second]:
        print(first + second)
    case _:
        print("no")

nums = [1, 2, 3]
match nums:
    case [1, b]:
        print(b)
    case [1, b, c]:
        print(b + c)
    case _:
        print("?")


class Point:
    def __init__(self, x, y):
        self.x = x
        self.y = y


p = Point(0, 0)
match p:
    case Point(x=0, y=0):
        print("origin")
    case Point(x=x, y=y):
        print(x + y)

q = Point(2, 5)
match q:
    case Point(x=0, y=0):
        print("origin")
    case Point(x=a, y=b):
        print(a, b)
