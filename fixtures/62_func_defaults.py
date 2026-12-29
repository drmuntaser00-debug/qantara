def greet(name, greeting="hello", times=2):
    out = ""
    i = 0
    while i < times:
        out = out + greeting + " " + name + "\n"
        i += 1
    return out


def total(*nums):
    s = 0
    for n in nums:
        s += n
    return s


def area(width: int, height: int = 3) -> int:
    return width * height


def add(a: int, /, b: int = 10) -> int:
    return a + b


print(greet("ali"))
print(greet("sara", greeting="hi"))
print(greet("omar", "hey", 1), end="")
print(area(4))
print(area(4, 5))
print(area(4, height=6))
print(total(1, 2, 3))
print(total())
print(add(5))
print(add(5, 7))
