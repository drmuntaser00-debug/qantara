from collections import Counter

path = "qantara_word_count.txt"
with open(path, "w") as f:
    f.write("the quick brown fox jumps over the lazy dog\n")
    f.write("the dog barks and the fox runs\n")

text = ""
with open(path, "r") as f:
    text = f.read()

words = text.lower().split()
counts = Counter(words)
print(f"total words: {len(words)}")
for word in sorted(counts):
    print(f"{word}: {counts[word]}")
top = counts.most_common(1)
print(top)
