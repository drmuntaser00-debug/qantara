// arrays: literals, index, length, push/pop, join, slice, for..of
const nums = [3, 1, 4, 1, 5];
console.log(nums.length);
console.log(nums[0], nums[2], nums[9]);
console.log(nums);

let sum = 0;
for (const n of nums) {
  sum += n;
}
console.log("sum", sum);

nums.push(9);
console.log(nums.length, nums[nums.length - 1]);
console.log(nums.join("-"));
console.log(nums.join());
console.log(nums.indexOf(4), nums.indexOf(42));
console.log(nums.includes(5), nums.includes(7));

const sliced = nums.slice(1, 4);
console.log(sliced);

nums[0] = 100;
console.log(nums[0], nums);
console.log(nums.pop());
console.log(nums);

const words = ["b", "a", "c"];
console.log(words);
words.reverse();
console.log(words);
const sorted = ["b", "a", "c"];
sorted.sort();
console.log(sorted);

const grid = [[1, 2], [3, 4]];
console.log(grid[1][0]);
console.log(grid);

let total = 0;
for (const row of grid) {
  for (const v of row) {
    total += v;
  }
}
console.log("grid sum", total);

const empty = [];
console.log(empty, empty.length);
