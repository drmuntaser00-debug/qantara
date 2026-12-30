// for..in over object keys and do..while loops
const obj = { a: 1, b: 2, c: 3 };
const keys = [];
for (const k in obj) {
  keys.push(k + "=" + obj[k]);
}
console.log(keys.join(","));

let total = 0;
for (const k in obj) {
  total += obj[k];
}
console.log(total);

let count = 0;
do {
  count++;
} while (count < 4);
console.log(count);

let n = 0;
do {
  n += 2;
} while (false);
console.log(n);

let acc = [];
let i = 0;
do {
  i++;
  if (i === 2) {
    continue;
  }
  if (i > 4) {
    break;
  }
  acc.push(i);
} while (i < 10);
console.log(acc);
