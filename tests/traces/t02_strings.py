def trace_words(text):
    parts = text.split(",")
    return "|".join(p.strip().upper() for p in parts if p.strip())

def trace_fmt(name, n):
    return f"{name}:{n:03d}"

print(trace_words(" a, b ,c "))
print(trace_fmt("item", 7))
