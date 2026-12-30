// for, while, break/continue and nested loops
let sum = 0;
for (let i = 0; i < 10; i++) {
  if (i === 7) {
    break;
  }
  sum += i;
}
console.log(sum);

let count = 0;
let j = 0;
while (true) {
  j++;
  if (j % 3 === 0) {
    continue;
  }
  count++;
  if (j >= 10) {
    break;
  }
}
console.log(count);

for (let r = 0; r < 4; r++) {
  let line = "";
  for (let c = 0; c < r; c++) {
    line += "*";
  }
  console.log(line);
}

for (let i = 1; i <= 20; i++) {
  if (i % 15 === 0) {
    console.log("FizzBuzz");
  } else if (i % 3 === 0) {
    console.log("Fizz");
  } else if (i % 5 === 0) {
    console.log("Buzz");
  } else {
    console.log(i);
  }
}
