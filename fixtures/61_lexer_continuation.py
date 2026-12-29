"""Triple double quoted
multi-line string."""
s1 = '''single triple
line two'''
a = 1 + \
    2
total = (
    1 +
    2 +  # comment inside brackets
    3
)
nums = [
    10,
    20,
    30,
]
d = {
    "k": 5,
}
print(s1)
print(a)
print(total)
print(1 + \
      2)
print(nums[1] + d["k"])
print(len(s1.split("\n")))
print(a + total + nums[2])
