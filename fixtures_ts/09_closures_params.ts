// typed closures, function expressions, destructured and default parameters
let count: number = 0;
const bump = (by: number): number => {
  count += by;
  return count;
};
console.log(bump(2), bump(3), count);

function makeAdder(base: number) {
  return function(x: number): number {
    return x + base;
  };
}
const add5 = makeAdder(5);
console.log(add5(10));

const greet = (name: string = "Mona", punct: string = "!"): string => name + punct;
console.log(greet(), greet("Ali"));

const pair = ({ a, b }: { a: number; b: number }): number => a + b;
console.log(pair({ a: 4, b: 6 }));

const items: number[] = [1, 2, 3];
console.log(Array.from(items).length);
