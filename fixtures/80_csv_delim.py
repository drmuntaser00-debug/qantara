import csv

with open("data.txt", "w") as f:
    w = csv.writer(f, delimiter=";")
    w.writerow(["a", "b;c", "d"])
    w.writerow(["1", "2", "3"])

with open("data.txt", "r") as f:
    r = csv.reader(f, delimiter=";")
    for row in r:
        print(row)

with open("data2.txt", "w") as f:
    w2 = csv.writer(f)
    w2.writerow(["x", "y"])
    w2.writerow(["1", "2"])

with open("data2.txt", "r") as f:
    r2 = csv.reader(f)
    for row in r2:
        print(row)
