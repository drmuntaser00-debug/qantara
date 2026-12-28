from collections import Counter, defaultdict, deque
words = ["red", "blue", "red", "green", "red", "blue"]
c = Counter(words)
print(c["red"])
print(c["green"])
print(c["missing"])
print(len(c))
for k in sorted(c):
    print(k, c[k])
top = c.most_common(2)
print(top)
dd = defaultdict(int)
dd["x"] += 1
dd["y"] += 5
dd["x"] += 3
print(dd["x"])
print(dd["y"])
print(dd["not_set"])
for k in sorted(dd):
    print(k, dd[k])
q = deque([1, 2, 3])
q.append(4)
q.appendleft(0)
print(len(q))
print(q[0])
print(q[-1])
print(q.popleft())
print(q.pop())
print(len(q))
for item in q:
    print(item)
