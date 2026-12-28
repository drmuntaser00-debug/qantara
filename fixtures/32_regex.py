import re
text = "order 42 has 7 items, total 105 dollars"
nums = re.findall("\\d+", text)
print(nums)
print(len(nums))
words = re.findall("[a-z]+", text)
print(words)
print("42" in nums)
m = re.search("total (\\d+)", text)
print(m is not None)
print(m.group())
print(m.start())
none_m = re.search("xyz", text)
print(none_m is None)
if m:
    print("found")
else:
    print("not found")
if none_m:
    print("yes")
else:
    print("no")
print(re.findall("o.", "one two"))
letters = re.findall("[A-Za-z]+", "Hi There 123")
print(letters)
print(re.match("order", text) is not None)
print(re.match("42", text) is None)
