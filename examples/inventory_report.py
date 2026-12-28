class Item:
    def __init__(self, name, price, qty):
        self.name = name
        self.price = price
        self.qty = qty

    def total(self):
        return self.price * self.qty

    def label(self):
        return f"{self.name} x{self.qty} @ {self.price:.2f}"

class Inventory:
    def __init__(self, title, tax):
        self.title = title
        self.tax = tax

    def line_total(self, price, qty):
        subtotal = price * qty
        return subtotal + subtotal * self.tax

items = [Item("notebook", 12.5, 3), Item("pen", 2.0, 10), Item("backpack", 45.0, 1)]
inv = Inventory("stock", 0.1)
print(f"== {inv.title} ==")
grand = 0.0
for it in items:
    print(f"{it.label()} -> {it.total():.2f}")
    grand += inv.line_total(it.price, it.qty)
print(f"grand total: {grand:.2f}")
