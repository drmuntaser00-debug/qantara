put("fixtures/85_statistics2.py", r'''import statistics

data = [1, 2, 2, 3, 4]
print(statistics.mode(data))
print(statistics.mode(["x", "y", "y"]))
print(round(statistics.variance([1, 3, 5])))
print(statistics.mean(data))
print(statistics.median([1, 2, 3, 4]))
''')

patch("tests/golden/INDEX.md",
"85_statistics2 bc28dd6a4415ff5e 12",
"85_statistics2 e9b9508fdeeb62a5 14")

put("scripts/q21_patches/msg.txt", "v0.21.0: stdlib breadth part 2 + local functions on the typed IR path (85 fixtures green)\n")
