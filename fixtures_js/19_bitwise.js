// bitwise operators with JavaScript 32-bit semantics
console.log(5 & 3, 5 | 2, 5 ^ 1, ~5);
console.log(1 << 4, 16 >> 2, -8 >> 1, -8 >>> 1);
console.log((2147483647 + 1) | 0);
console.log(1 << 31, (1 << 31) >> 31, (1 << 31) >>> 31);
console.log(-1 >>> 0, 4294967295 | 0);
console.log(3.9 | 0, -3.9 | 0);
console.log((1 << 3) | (2 << 1), 255 & 15);
let bits = 6;
bits = bits ^ 3;
console.log(bits);
