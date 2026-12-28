class Account:
    def __init__(self, owner, balance):
        self.owner = owner
        self.balance = balance
        self.deposits = 0

    def deposit(self, amount):
        self.balance += amount
        self.deposits += 1
        return self.balance

    def withdraw(self, amount):
        if amount > self.balance:
            return 0
        self.balance -= amount
        return amount

    def summary(self):
        return f"{self.owner}: {self.balance} ({self.deposits} deposits)"

a = Account("maya", 100)
a.deposit(50)
print(a.balance)
print(a.withdraw(30))
print(a.withdraw(500))
print(a.summary())
b = a
b.deposit(10)
print(a.balance)
print(b.balance)
