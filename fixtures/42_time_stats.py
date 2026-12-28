import time
import statistics
from string import ascii_letters, digits
print(len(ascii_letters))
print(len(digits))
print(digits)
t0 = time.time()
time.sleep(0.01)
t1 = time.time()
print(t1 >= t0)
vals = [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]
print(f"{statistics.mean(vals):.4f}")
print(f"{statistics.median(vals):.4f}")
print(f"{statistics.stdev(vals):.4f}")
print(statistics.median([1.0, 2.0, 3.0, 4.0]))
print(f"{statistics.mean([1.0, 2.0, 3.0]):.2f}")
