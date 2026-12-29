class MyError(Exception):
    pass


def check(x):
    assert x > 0, "x must be positive"
    return x


try:
    check(5)
    assert 1 == 1
    print("ok")
except AssertionError as e:
    print("bad")

try:
    check(-1)
except AssertionError as e:
    print("caught:", e)

try:
    raise MyError
except Exception as e:
    print("generic")
except MyError:
    print("specific")
