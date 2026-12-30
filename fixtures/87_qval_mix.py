def mix():
    x = 10
    x = x + 2.5
    print(x)
    y = 5
    y = "abc"
    if y:
        print("yes")
    else:
        print("no")
    y = ""
    if y:
        print("bad")
    else:
        print("empty")
    y = 0
    if y:
        print("bad")
    else:
        print("zero")
    y = 1
    print(y == 1)
    print(1 == y)
    print(y < 2)
    print(y != "1")
    z = 2
    z = 3.5
    print(z > 3)
    print(z + 1)
    z = z + 1
    print(z)
    s = "a"
    s = s * 3
    print(s)
    s = 7
    print(s)
    a = 1
    a = 0.5
    print(a // 0.25)

mix()
