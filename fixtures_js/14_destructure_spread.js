// destructuring, spread and rest parameters
const pair = [10, 20];
const [a, b] = pair;
console.log(a, b);

const more = [1, 2, 3, 4];
const [first, second] = more;
console.log(first, second);

const person = { name: "Mona", age: 30, city: "Cairo" };
const { name, city } = person;
console.log(name, city);
const { age: years } = person;
console.log(years);

const merged = [...pair, 99];
console.log(merged);
const part = [0, ...pair, 7];
const combo = [...more, 9];
console.log(combo, part.length);

const base = { a: 1, b: 2 };
const copy = { ...base, b: 3, c: 4 };
console.log(copy);
console.log(base);

function sum(...nums) {
  let total = 0;
  for (const n of nums) {
    total += n;
  }
  return total;
}
console.log(sum());
console.log(sum(1, 2));
console.log(sum(1, 2, 3, 4, 5));

function greet(greeting, ...names) {
  let out = greeting;
  for (const n of names) {
    out += " " + n;
  }
  return out;
}
console.log(greet("hi"));
console.log(greet("hi", "Ali", "Sara"));

const nums = [3, 4];
console.log(sum(...nums));
console.log(Math.max(...nums));
const args = ["a", "b"];
function joinAll(...parts) {
  return parts.join("-");
}
console.log(joinAll(...args, "c"));
const arrowRest = (...xs) => xs.length;
console.log(arrowRest(1, 2, 3));
