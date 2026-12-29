import csv
from collections import Counter
from datetime import datetime

rows = [["2026-12-29 10:00:00", "INFO", "started"], ["2026-12-29 10:05:00", "ERROR", "timeout"], ["2026-12-29 10:07:00", "WARN", "slow query"], ["2026-12-29 10:20:00", "ERROR", "timeout"], ["2026-12-29 10:30:00", "INFO", "slow query"], ["2026-12-29 11:00:00", "ERROR", "timeout"]]
with open("q_logs_demo.csv", "w") as f:
    w = csv.DictWriter(f, fieldnames=["time", "level", "msg"])
    w.writeheader()
    for r in rows:
        w.writerow({"time": r[0], "level": r[1], "msg": r[2]})

with open("q_logs_demo.csv", "r") as f:
    reader = csv.DictReader(f)
    logs = list(reader)

print("entries:", len(logs))
levels = Counter([row["level"] for row in logs])
for level in sorted(levels.keys()):
    print(level, levels[level])
msgs = Counter([row["msg"] for row in logs])
top = msgs.most_common(2)
for msg, n in top:
    print("top:", msg, n)

start = datetime(2026, 12, 29, 10, 0, 0)
end = datetime(2026, 12, 29, 11, 0, 0)
print("window:", start.strftime("%Y-%m-%d %H:%M"), "->", end.strftime("%H:%M"))
print("seconds:", (end - start).seconds)
