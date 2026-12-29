def parse_num(s):
    result = 0
    tag = ""
    try:
        result = int(s)
    except ValueError:
        result = -1
        tag = "error"
    else:
        tag = "ok"
    return result, tag


def divide(a, b):
    value = 0
    status = ""
    try:
        value = a // b
    except ZeroDivisionError:
        value = -1
        status = "div0"
    else:
        status = "done"
    finally:
        status = status + "!"
    return value, status


v, t = parse_num("42")
print(v)
print(t)
v, t = parse_num("abc")
print(v)
print(t)
r1, s1 = divide(10, 2)
print(r1)
print(s1)
r2, s2 = divide(10, 0)
print(r2)
print(s2)
