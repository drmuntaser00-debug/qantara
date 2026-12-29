class Formatter:
    def __init__(self, prefix="# "):
        self.prefix = prefix

    def line(self, text, suffix=""):
        return self.prefix + text + suffix


fmt = Formatter()
print(fmt.line("hello"))
print(fmt.line("hi", suffix="!"))
print(Formatter("> ").line("done"))
