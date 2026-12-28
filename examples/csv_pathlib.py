import csv
from pathlib import Path
import statistics


def main():
    folder = Path("qantara_out")
    folder.mkdir(exist_ok=True)
    file = folder / "scores.csv"
    rows = [["name", "score"], ["ali", "14"], ["sara", "18"], ["omar", "11"], ["lina", "20"]]
    with open(str(file), "w") as f:
        w = csv.writer(f)
        for row in rows:
            w.writerow(row)
    print("written:", file.exists(), file.name, file.suffix)
    with open(str(file), "r") as f:
        r = csv.reader(f)
        data = list(r)
    print("rows:", len(data))
    header = data[0]
    print("columns:", header[0], header[1])
    scores = []
    for row in data[1:]:
        scores.append(float(row[1]))
    print(f"mean: {statistics.mean(scores):.2f}")
    print("max score:", max(scores))
    print("first score:", data[1][1])


if __name__ == "__main__":
    main()
