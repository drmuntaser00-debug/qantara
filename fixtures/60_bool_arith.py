print(True + 1)
print(1 + True)
print(True + True)
print(False * 5)
print(3 - True)
print(True / 2)
print(2 * True)
print(-True)
print(abs(-7))
print(sum([1, 2, 3]))
print(sum([1, 2, 3], 10))
print(7 // 2, -7 // 2, 7 % 3, -7 % 3)
s = "ab" * -2
print(s)
xs = [1, 2] * -1
print(xs)
ys = [1, 2] * 0
print(ys)
r = 0
try:
    r = 10 // 0
except ZeroDivisionError:
    r = -1
print(r)
try:
    r = int(10 / 0)
except ZeroDivisionError:
    r = -2
print(r)
