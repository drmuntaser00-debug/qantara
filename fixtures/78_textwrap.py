import textwrap

text = "the quick brown fox jumps over the lazy dog"
print(textwrap.wrap(text, 15))
print(textwrap.fill(text, 20))
for line in textwrap.wrap(text, 12):
    print(line)
