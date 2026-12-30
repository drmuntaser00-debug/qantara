def trace_add(a, b):
    total = a + b
    return total * 2

def trace_divmod(a, b):
    q = a // b
    r = a % b
    return q * 100 + r

print(trace_add(2, 3))
print(trace_add(-4, 10))
print(trace_divmod(17, 5))
