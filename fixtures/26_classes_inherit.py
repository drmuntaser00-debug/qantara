class Animal:
    def __init__(self, name):
        self.name = name

    def speak(self):
        return self.name + " makes a sound"

class Dog(Animal):
    def __init__(self, name, breed):
        super().__init__(name)
        self.breed = breed

    def speak(self):
        return self.name + " barks"

    def describe(self):
        return self.name + " is a " + self.breed

d = Dog("rex", "lab")
print(d.speak())
print(d.describe())
print(d.name)
print(d.breed)
