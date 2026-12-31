xs = []
for i in range(5):
    xs.append(i * i)
print(xs, len(xs), xs[0], xs[4], xs[-1])
total = 0
for v in xs:
    total += v
print(total)
xs[1] = 100
print(xs)
ws = ["a", "b", "c"]
print(ws, len(ws))
