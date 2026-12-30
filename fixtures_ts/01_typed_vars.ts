// typed variables and typed functions
let count: number = 5;
const label: string = "items";
let flag: boolean = true;
console.log(count, label, flag);

count = count + 3;
console.log(count * 2);

function add(a: number, b: number): number {
  return a + b;
}
console.log(add(4, 6));
