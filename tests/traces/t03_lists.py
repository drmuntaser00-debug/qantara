def trace_pairs(xs, ys):
    out = []
    for a in xs:
        for b in ys:
            if a != b:
                out.append(a * 10 + b)
    return out

def trace_squares(n):
    return [i * i for i in range(n) if i % 2 == 1]

print(trace_pairs([1, 2], [2, 3]))
print(trace_squares(6))
