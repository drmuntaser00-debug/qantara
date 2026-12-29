class MyError(Exception):
    pass

class OtherError(Exception):
    pass

def risky(x):
    if x < 0:
        raise MyError("negative value")
    if x == 0:
        raise OtherError("zero value")
    return x * 10

for v in [-1, 0, 5]:
    try:
        print(risky(v))
    except MyError as e:
        print("my error:", e)
    except OtherError as e:
        print("other error:", e)

def double_raise():
    try:
        raise MyError("inner")
    except MyError as e:
        print("caught inner:", e)
        raise

try:
    double_raise()
except MyError as e:
    print("outer:", e)

total = 0
try:
    total = 1
    raise OtherError("boom")
except MyError:
    total = 2
except OtherError as e:
    print("boom msg:", e)
    total = 3
finally:
    print("finally", total)
print("total", total)
