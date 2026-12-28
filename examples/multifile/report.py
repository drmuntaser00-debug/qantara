from geometry import Rectangle, square_area


def describe_all(widths, height):
    total = 0
    for w in widths:
        r = Rectangle(w, height)
        print(f"{r} -> {r.area()}")
        total += r.area()
    print("total area:", total)
    print("square 5:", square_area(5))
