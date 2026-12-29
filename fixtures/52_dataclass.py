from dataclasses import dataclass

@dataclass
class Point:
    x: int
    y: int
    def dist2(self):
        return self.x * self.x + self.y * self.y

p = Point(3, 4)
print(p.x, p.y)
print(p.dist2())
q = Point(1, 2)
print(q.x + q.y)
