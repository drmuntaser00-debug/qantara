prices = {"apple": 3, "banana": 2, "cherry": 8}
prices["date"] = 5
prices["banana"] = 4
total = 0
for key in ["apple", "banana", "cherry", "date"]:
    value = prices[key]
    total += value
    print(key, value)
print("items:", len(prices))
print("total:", total)
print("has apple:", "apple" in prices)
print("has kiwi:", "kiwi" in prices)

tags = "fresh,sweet,local".split(",")
tags.append("organic")
print(tags)
print("FRESH".lower())
print("qantara".upper())

scores = [7, 2, 9, 4]
scores.sort()
print(scores)
print(scores[-1])
