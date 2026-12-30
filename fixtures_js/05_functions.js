// function declarations, recursion, arrow functions and missing arguments
function add(a, b) {
  return a + b;
}

function fact(n) {
  if (n <= 1) {
    return 1;
  }
  return n * fact(n - 1);
}

const square = (x) => x * x;

const greet = (name) => {
  return "hello, " + name + "!";
};

const absv = (x) => {
  if (x < 0) {
    return -x;
  }
  return x;
};

const double = (v) => v * 2;

function noop() {}

function sign(n) {
  if (n > 0) {
    return 1;
  } else if (n < 0) {
    return -1;
  }
  return 0;
}

console.log(add(2, 3), square(7), greet("qantara"));
console.log(absv(-9), absv(4), double(21));
console.log(fact(6));
console.log(noop());
console.log(sign(-3), sign(0), sign(8));
console.log(add(5));
