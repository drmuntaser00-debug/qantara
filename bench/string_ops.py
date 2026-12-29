parts = ["seed"]
for i in range(30000):
    parts.append("item-" + str(i))
text = ",".join(parts)
print(len(text))
