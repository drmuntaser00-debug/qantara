def classify(x):
    result = ""
    match x:
        case 1 | 2:
            result = "low"
        case 3:
            result = "three"
        case _:
            result = "other"
    return result


def describe(value):
    out = 0
    match value:
        case 0:
            out = 100
        case n:
            out = n * 10
    return out


def grade(score):
    label = "?"
    match score:
        case 100:
            label = "perfect"
        case _ if score > 95:
            label = "top"
        case _:
            label = "ok"
    return label


print(classify(1))
print(classify(2))
print(classify(3))
print(classify(9))
print(describe(0))
print(describe(4))
print(grade(100))
print(grade(96))
print(grade(90))

name = "b"
match name:
    case "a":
        print("A")
    case "b":
        print("B")
    case _:
        print("?")

flag = True
match flag:
    case True:
        print("yes")
    case False:
        print("no")
