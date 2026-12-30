// typed functions and arrows with return types
function area(w: number, h: number): number {
  return w * h;
}

const double = (n: number): number => n * 2;

const total = (a: number, b: number): number => {
  const sum: number = a + b;
  return sum * 2;
};

console.log(area(3, 4));
console.log(double(7));
console.log(total(2, 5));
