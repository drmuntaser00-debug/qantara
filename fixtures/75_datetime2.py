from datetime import date, timedelta
import datetime

d = date(2024, 3, 1)
print(d.weekday(), d.isoformat())
print(d.strftime("%A"), d.strftime("%B"), d.strftime("%j"))
d2 = date.fromisoformat("2024-03-01")
print(d2 == d, d2.weekday(), d2.isoformat())
print(datetime.date.fromisoformat("2025-12-31").isoformat())
td = timedelta(days=2)
print(td.days, td.total_seconds())
print((date(2024, 3, 3) - d).days)
t = date.today()
print(t.year > 2000, t.month >= 1, t.weekday() >= 0)
n = datetime.datetime.now()
print(n.year > 2000)
