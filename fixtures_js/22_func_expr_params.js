// function expressions, destructured parameters and default parameters
const add = function(a, b) {
  return a + b;
};
console.log(add(2, 3));

const square = function(x) {
  return x * x;
};
console.log(square(6));

const withDefault = (a, b = 10) => a + b;
console.log(withDefault(1), withDefault(1, 2));

function greet(greeting = "hi", name = "there") {
  return greeting + ", " + name;
}
console.log(greet(), greet("hello"), greet("hello", "Mona"));

const pick = ({ a, b }) => a * 10 + b;
console.log(pick({ a: 2, b: 3 }));

function sumPair({ x, y }, scale = 1) {
  return (x + y) * scale;
}
console.log(sumPair({ x: 1, y: 4 }), sumPair({ x: 1, y: 4 }, 3));

const f = function(v = 5) {
  return v * 2;
};
console.log(f(), f(8));

const nums = [1, 2, 3];
console.log(nums.map(function(x) { return x + 1; }));
const obj = { add: function(a, b) { return a + b; } };
console.log(obj.add(4, 5));
