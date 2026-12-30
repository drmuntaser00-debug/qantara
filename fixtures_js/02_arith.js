// arithmetic, precedence, compound assignment, update operators and comparisons
let a = 2 + 3 * 4;
let b = (2 + 3) * 4;
console.log(a, b);

let c = 10 - 4 - 3;
console.log(c);

let d = -5 + 2;
console.log(d);

let e = 2 ** 3 ** 2;
console.log(e);

let x = 5;
x += 3;
x *= 2;
x -= 1;
console.log(x);
x++;
console.log(x);
console.log(--x);

console.log(1 < 2, 2 <= 2, 3 > 4, 4 >= 4);
console.log(1 == "1", 1 === "1", 1 != 2, 1 !== 1);
console.log(true && false, true || false, !true);
console.log(0.1 + 0.2);
console.log("a" + "b" + 1 + 2);
console.log(1 + 2 + "a");
console.log("str" + 5 * 2);
console.log(17 / 5);
console.log(100 % 7);
