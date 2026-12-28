import random
x = random.random()
print(x >= 0 and x < 1)
n = random.randint(1, 6)
print(n >= 1 and n <= 6)
items = [10, 20, 30]
c = random.choice(items)
print(c == 10 or c == 20 or c == 30)
nums = [1, 2, 3, 4, 5]
random.shuffle(nums)
print(len(nums))
total = 0
for v in nums:
    total += v
print(total)
random.seed(123)
a = random.randint(1, 100)
random.seed(123)
b = random.randint(1, 100)
print(a == b)
