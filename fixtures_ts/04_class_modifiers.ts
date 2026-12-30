// classes: typed fields, constructor params and access modifiers
class Account {
  private owner: string;
  readonly id: number;
  balance: number = 0;

  constructor(owner: string, id: number) {
    this.owner = owner;
    this.id = id;
  }

  deposit(amount: number): number {
    this.balance = this.balance + amount;
    return this.balance;
  }

  summary(): string {
    return this.owner + "#" + this.id + "=" + this.balance;
  }

  static empty(owner: string): Account {
    return new Account(owner, 0);
  }
}

const acc = new Account("sara", 7);
console.log(acc.summary());
console.log(acc.deposit(50));
console.log(acc.deposit(25));
console.log(acc.summary());
const emptyAcc = Account.empty("omar");
console.log(emptyAcc.summary());
