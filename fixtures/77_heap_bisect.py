import bisect
import heapq

h = [5, 1, 9, 3]
heapq.heapify(h)
print(heapq.heappop(h))
print(heapq.heappop(h))
heapq.heappush(h, 7)
print(heapq.heappop(h))
print(heapq.heappop(h))
print(heapq.heappop(h))
print(heapq.nlargest(2, [4, 1, 7, 3, 9]))
print(heapq.nsmallest(3, [4, 1, 7, 3, 9]))

a = [1, 3, 5, 7]
print(bisect.bisect_left(a, 5))
print(bisect.bisect_right(a, 5))
print(bisect.bisect_left(a, 4))
bisect.insort(a, 4)
print(a)
bisect.insort(a, 0)
print(a)
