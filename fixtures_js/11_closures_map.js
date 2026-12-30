// closures: arrows capturing outer variables + array higher-order methods
const offset = 10;
const addOffset = x => x + offset;
console.log(addOffset(5));
console.log(addOffset(-3));

const nums = [1, 2, 3, 4, 5];
const doubled = nums.map(x => x * 2);
console.log(doubled);
console.log(nums);

function square(x) {
  return x * x;
}
console.log(nums.map(square));

const evens = nums.filter(n => n % 2 === 0);
console.log(evens.length);

const total = nums.reduce((acc, n) => acc + n, 0);
console.log(total);
console.log([1, 2, 3].reduce((a, b) => a + b));

nums.forEach(n => {
  if (n > 3) {
    console.log("big", n);
  }
});

console.log(nums.find(n => n > 3));
console.log(nums.find(n => n > 100));
console.log(nums.some(n => n === 5), nums.some(n => n === 9));
console.log(nums.every(n => n > 0), nums.every(n => n > 2));

const words = ["pear", "fig", "banana", "kiwi"];
const byLen = words.slice();
byLen.sort((a, b) => a.length - b.length);
console.log(byLen);
const desc = [3, 1, 10, 2];
desc.sort((a, b) => b - a);
console.log(desc);
console.log(desc.indexOf(10));

const makeAdder = base => x => x + base;
const add7 = makeAdder(7);
console.log(add7(3));
