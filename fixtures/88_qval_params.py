def echo(x):
    print(x)
    return x


def choose(flag):
    if flag:
        return 10
    return "ten"


print(echo(1))
print(echo("a"))
print(echo(2.5))
print(choose(1))
print(choose(0))
vals = [1, "two", 3.5, True]
for v in vals:
    print(v)
print(len(vals))
print(vals[1])
