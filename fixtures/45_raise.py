def parse_age(text):
    if text == "":
        raise ValueError("empty age")
    if text == "bad":
        raise Exception("bad age")
    return len(text)

for t in ["", "bad", "21"]:
    try:
        print(parse_age(t))
    except ValueError as e:
        print("value error:", e)
    except Exception as e:
        print("other error:", e)

xs = [1, 2, 3]
res = 0
try:
    res = xs[10]
except IndexError as e:
    print("index error")
    res = -1
print(res)
