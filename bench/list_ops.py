nums = [0]
for i in range(100000):
    nums.append((i * 7919) % 100003)
nums.sort()
print(nums[0], nums[-1], sum(nums))
