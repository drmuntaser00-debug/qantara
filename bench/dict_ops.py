counts = {"0": 0}
for i in range(50000):
    counts[str(i % 500)] = i
print(len(counts), counts["42"])
