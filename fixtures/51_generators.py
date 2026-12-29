def evens(n):
    for i in range(n):
        if i % 2 == 0:
            yield i

def squares(n):
    i = 0
    while i < n:
        yield i * i
        i += 1

print(list(evens(6)))
for v in evens(7):
    print(v)
print(sum(squares(5)))
print(list(evens(4)))

def total(n):
    s = 0
    for x in evens(n):
        s += x
    return s

print(total(10))
