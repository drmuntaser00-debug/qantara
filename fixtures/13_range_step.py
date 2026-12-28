for i in range(1, 10, 2):
    print(i)
for i in range(5, 0, -1):
    print(i)
for i in range(10, 0, -3):
    print(i)
s = 0
step = 2
for i in range(0, 10, step):
    s += i
print(s)
for i in range(3):
    if i == 1:
        continue
    print(i)
n = 0
while True:
    n += 1
    if n == 3:
        break
print(n)
