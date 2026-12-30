// template literals with ${} interpolation and nesting
const name = "world";
const n = 3;
console.log(`hello ${name}`);
console.log(`n = ${n}, double = ${n * 2}`);
console.log(`sum ${1 + 2} and flag ${n > 2}`);
console.log(`nested: ${`inner ${n}`}`);
console.log(`plain text`);
console.log(`dollar $ and brace { }`);
let count = 0;
for (let i = 1; i <= 3; i++) {
  count += i;
  console.log(`after ${i}: ${count}`);
}
const items = ["pen", "book"];
console.log(`first = ${items[0]}, count = ${items.length}`);
