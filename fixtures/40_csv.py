import csv
rows = [["name", "score"], ["ali", "10"], ["sara", "12"]]
with open("q_csv_demo.csv", "w") as f:
    w = csv.writer(f)
    w.writerow(rows[0])
    w.writerow(rows[1])
    w.writerow(rows[2])
with open("q_csv_demo.csv", "r") as f:
    r = csv.reader(f)
    data = list(r)
print(len(data))
for row in data:
    print(row[0], row[1])
with open("q_csv_demo2.csv", "w") as f:
    w2 = csv.writer(f)
    w2.writerow(["a,b", "say \"hi\"", "plain"])
with open("q_csv_demo2.csv", "r") as f:
    r2 = csv.reader(f)
    d2 = list(r2)
print(d2[0][0])
print(d2[0][1])
print(d2[0][2])
