import os.path
path = "qantara_sample.txt"
with open(path, "w") as f:
    f.write("alpha\n")
    f.write("beta\n")
    f.write("gamma\n")
print(os.path.exists(path))
print(os.path.basename(path))
print(os.path.join("data", "sub", "x.txt"))
with open(path, "r") as f:
    content = f.read()
print(content.strip())
lines = content.split("\n")
print(len(lines))
with open(path, "r") as f:
    for line in f:
        print(line.strip())
with open(path, "r") as f:
    parts = f.readlines()
print(len(parts))
print(parts[0].strip())
with open(path, "a") as f:
    f.write("delta\n")
with open(path, "r") as f:
    print(len(f.readlines()))
