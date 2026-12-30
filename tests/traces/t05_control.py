def trace_find(xs, target):
    pos = -1
    for i, x in enumerate(xs):
        if x == target:
            pos = i
            break
    else:
        pos = -1
    return pos

def trace_walrus(xs):
    n = 0
    while (v := xs[n] if n < len(xs) else 0) > 0:
        n += 1
    return n

print(trace_find([4, 8, 15], 15))
print(trace_find([4, 8, 15], 9))
print(trace_walrus([2, 3, 4, 0, 5]))
