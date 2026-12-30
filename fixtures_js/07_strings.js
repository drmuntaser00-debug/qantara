// strings: length, indexing, case, slice, search and split
const s = "Qantara";
console.log(s.length);
console.log(s.toUpperCase(), s.toLowerCase());
console.log(s[0], s[1]);
console.log(s.slice(1, 4));
console.log(s.slice(-3));
console.log(s.indexOf("tan"), s.indexOf("zzz"));
console.log(s.includes("anta"), s.includes("xyz"));
const trimmed = "  hi there  ".trim();
console.log(trimmed);
const parts = "a,b,c".split(",");
console.log(parts, parts.length, parts[2]);
console.log("ab".repeat(3));
console.log("hello".charAt(1), "hello".charAt(9));
console.log("hello".startsWith("he"), "hello".endsWith("lo"));
console.log("a" + "b" + "c");
console.log("x".concat("y", 1));
console.log("hello world".replace("world", "there"));
