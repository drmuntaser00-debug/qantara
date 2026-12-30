// object literals as maps: get/set with dot and bracket keys
const user = { name: "Mona", age: 30, active: true };
console.log(user.name, user.age);
console.log(user["name"]);
user.age = 31;
user.city = "Cairo";
console.log(user.age, user.city);
console.log(user);

const scores = {};
scores.math = 95;
scores["science"] = 88;
console.log(scores);
console.log(scores.math + scores.science);
console.log(user.missing);

const settings = { theme: "dark", nested: { level: 2 } };
console.log(settings.nested.level);
console.log(settings.hasOwnProperty("theme"), settings.hasOwnProperty("zzz"));

const keys = { "first name": "Ali", count: 2 };
console.log(keys["first name"], keys.count);
console.log(keys);
