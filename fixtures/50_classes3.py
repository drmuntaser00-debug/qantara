class Animal:
    def __init__(self, name):
        self.name = name
    def speak(self):
        return self.name + " makes a sound"
    def label(self):
        return "Animal:" + self.name

class Dog(Animal):
    def __init__(self, name, breed):
        super().__init__(name)
        self.breed = breed
    def speak(self):
        return super().speak() + " (woof)"
    def label(self):
        return super().label() + "/" + self.breed
    @property
    def info(self):
        return self.name + ":" + self.breed
    def __eq__(self, other):
        return self.name == other.name and self.breed == other.breed

d1 = Dog("rex", "lab")
d2 = Dog("rex", "lab")
d3 = Dog("max", "pug")
print(d1.speak())
print(d1.label())
print(d1.info)
print(d1 == d2)
print(d1 == d3)
print(d1 != d3)

class Point:
    def __init__(self, x, y):
        self.x = x
        self.y = y

p1 = Point(1, 2)
p2 = Point(1, 2)
print(p1 == p1)
print(p1 == p2)
