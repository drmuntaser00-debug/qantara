nums = [1, 2, 3, 4, 5, 6]
doubled = [x * 2 for x in nums]
print(doubled)
evens = [x for x in nums if x % 2 == 0]
print(evens)
squares = [n * n for n in range(1, 5)]
print(squares)
words = ["hi", "there", "ok"]
lens = [len(w) for w in words]
print(lens)
long_words = [w.upper() for w in words if len(w) > 2]
print(long_words)
chars = [c for c in "abc"]
print(chars)
