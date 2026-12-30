import datetime

d = datetime.date(2024, 2, 28)
print(d)
print(d.replace(day=29))
print(d.replace(year=2025))
print(d.replace(month=3, day=1))
now = datetime.datetime.now()
print(now.year >= 2000)
