class Greeter:
    def __init__(self, prefix="hi", times=1):
        self.prefix = prefix
        self.times = times

    def greet(self, name, punct="!"):
        return self.prefix + " " + name + punct

    def repeat(self, *items):
        out = ""
        for x in items:
            out = out + x
        return out


g = Greeter()
print(g.greet("ali"))
print(g.greet("sara", punct="?"))
g2 = Greeter("yo", 2)
print(g2.greet("omar", "!!"))
print(g2.repeat("a", "b", "c"))
print(g2.repeat())
