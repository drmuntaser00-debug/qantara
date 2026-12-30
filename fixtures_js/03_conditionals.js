// if / else if / else and variables (let, const, var)
let n = 7;
const limit = 10;
var flag = true;

if (n > limit) {
  console.log("big");
} else if (n === limit) {
  console.log("equal");
} else {
  console.log("small");
}

if (flag) {
  console.log("flag on");
}

if (!flag || n === 7) {
  console.log("either branch");
}

const empty = "";
if (empty) {
  console.log("not printed");
} else {
  console.log("empty string is falsy");
}

let total = 0;
for (let i = 1; i <= 5; i++) {
  if (i % 2 === 0) {
    continue;
  }
  total += i;
}
console.log("total", total);

let k = 3;
while (k > 0) {
  console.log("k =", k);
  k--;
}
