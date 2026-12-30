// generic function and generic arrow type parameters are erased
function identity<T>(value: T): T {
  return value;
}

const wrap = <T>(value: T): T => value;
const pair = (a: number, b: number): number[] => [a, b];

console.log(identity(7));
console.log(identity("hi"));
console.log(wrap(true));
console.log(pair(1, 2));
