total = 0
for i in range(1, 101):
    total += i
print(total)
evens = 0
for i in range(0, 20, 2):
    evens += i
print(evens)
n = 10
s = 0
while n > 0:
    s += n
    n -= 1
print(s)
out = 0
for i in range(20):
    if i % 3 == 0:
        continue
    if i > 15:
        break
    out += i
print(out)
