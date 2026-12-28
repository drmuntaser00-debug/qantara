class Box:
    def __init__(self, side):
        self.side = side
    def volume(self):
        return self.side * self.side * self.side
