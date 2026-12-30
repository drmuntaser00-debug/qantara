// closures, higher-order array methods and template literals
interface Item {
  name: string;
  price: number;
}

const items: Item[] = [
  { name: "book", price: 12 },
  { name: "pen", price: 3 },
  { name: "bag", price: 25 },
];

const withTax = (p: number): number => p * 2;
const labels: string[] = items.map(
  (it: Item): string => `${it.name}: ${withTax(it.price)}`
);
console.log(labels);

const total = items.reduce(
  (acc: number, it: Item): number => acc + it.price,
  0
);
console.log(total);

const makeAdder = (base: number) => (x: number): number => x + base;
const add5 = makeAdder(5);
console.log(add5(10));
