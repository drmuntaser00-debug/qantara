// closures capture variables by reference and see outer assignments
let total = 0;
function add(n) {
  total += n;
  return total;
}
console.log(add(5), add(3), total);

function makeCounter(start) {
  let value = start;
  return {
    inc: (by) => {
      value += by;
      return value;
    },
    dec: (by) => {
      value -= by;
      return value;
    },
    get: () => value
  };
}

const c1 = makeCounter(10);
const c2 = makeCounter(100);
console.log(c1.inc(1), c1.inc(2), c1.get());
console.log(c2.dec(10), c2.get());
console.log(c1.get());

const incTotal = () => {
  total++;
};
incTotal();
incTotal();
console.log(total);
