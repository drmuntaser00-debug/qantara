name = "Qantara"
print(name + " " + "WASM", len(name))
s = "hello world"
print(s, name == "Qantara", "a" < "b", "abc" == "abc", "abc" != "abd")
print(str(42) + "!", int("123") + 7, float("2.5") * 2)
print(f"{name} has {len(name)} letters")
msg = ""
for i in range(3):
    msg = msg + str(i) + ","
print(msg)
