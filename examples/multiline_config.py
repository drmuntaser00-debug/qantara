"""Example: multi-line config text, line continuation and richer functions."""

CONFIG_TEXT = """name=qantara
mode=fast
"""
DEFAULTS = (
    "a",
    "b",
)


def render(key, value="unset", prefix=">>"):
    return prefix + " " + key + "=" + value


def sum_all(*values):
    total = 0
    for v in values:
        total += v
    return total


def classify(code: int) -> str:
    label = "other"
    match code:
        case 200 | 201:
            label = "ok"
        case 404:
            label = "missing"
        case _:
            label = "other"
    return label


def try_parse(text):
    n = 0
    status = ""
    try:
        n = int(text)
    except ValueError:
        n = -1
        status = "bad"
    else:
        status = "good"
    return n, status


lines = CONFIG_TEXT.strip().split("\n")
count = len(lines) + \
    len(DEFAULTS)
parts = (
    render("host", "localhost")
    + " "
    + render("port", "8080", prefix="--")
)
print(lines[0])
print(lines[1])
print(count)
print(parts)
print(sum_all(1, 2, 3, 4))
print(classify(404))
print(classify(201))
print(classify(500))
v, st = try_parse("7")
print(v)
print(st)
v, st = try_parse("x")
print(v)
print(st)
