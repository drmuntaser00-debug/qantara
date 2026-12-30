// Object.keys/values/entries/assign, Array.from, splice, Number.isInteger,
// String()/toString(radix), delete
const obj = { a: 1, b: 2, c: 3 };
console.log(Object.keys(obj));
console.log(Object.values(obj));
console.log(Object.entries(obj));

const target = { x: 1 };
const merged = Object.assign(target, { y: 2, z: 3 }, { x: 9 });
console.log(merged.x, merged.y, merged.z);
console.log(target.x, target.y);

console.log(Array.from("abc"));
console.log(Array.from([1, 2, 3]).length);
console.log(Array.from([1, 2, 3], (x) => x * 2));

const arr = [1, 2, 3, 4, 5];
const removed = arr.splice(1, 2);
console.log(removed, arr);
const added = arr.splice(1, 0, 9, 8);
console.log(added, arr);
const replaced = arr.splice(-2, 1, 7);
console.log(replaced, arr);

console.log(Number.isInteger(4), Number.isInteger(4.5), Number.isInteger("4"));
console.log(String(42), String(true), String([1, 2]));
console.log((255).toString(16), (10).toString(2), (-255).toString(16));
console.log((42).toString());

const point = { x: 1, y: 2 };
console.log(delete point.x, point.y, Object.keys(point));
console.log(point.x);
