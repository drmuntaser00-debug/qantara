# Python's and/or expressions return an operand, not a boolean.
print(0 or 5)
print(7 and 9)
print(0 and 9)
print(7 or 9)
print("" or "fallback")
print("qantara" and "compiler")
def fallback():
    print("fallback called")
    return 42

print(0 or fallback())
print(1 or fallback())
word = "preserve me"
selected = word or "fallback"
print(word)
print(selected)
