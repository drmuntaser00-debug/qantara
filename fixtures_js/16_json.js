// JSON.stringify and JSON.parse on plain values
console.log(JSON.stringify(42));
console.log(JSON.stringify("hi"));
console.log(JSON.stringify(true));
console.log(JSON.stringify(null));
console.log(JSON.stringify([1, 2, 3]));
console.log(JSON.stringify({ a: 1, b: "two", c: true }));
console.log(JSON.stringify({ nested: { x: [1, 2] }, empty: [] }));

const data = '{"name":"Sara","scores":[10,20,30],"ok":true,"meta":null}';
const parsed = JSON.parse(data);
console.log(parsed.name);
console.log(parsed.scores.length, parsed.scores[1]);
console.log(parsed.ok, parsed.meta);

const back = JSON.stringify(parsed);
console.log(back);
const again = JSON.parse(back);
console.log(again.name, again.scores[2]);

console.log(JSON.parse("123"));
console.log(JSON.parse('"quoted"'));
console.log(JSON.parse("[true, false, null]"));

function tryParse(s) {
  try {
    return JSON.parse(s);
  } catch (e) {
    return "bad json";
  }
}
console.log(tryParse("not json"));
console.log(tryParse('{"k":1}').k);

console.log(JSON.stringify({ a: 1, b: undefined, c: 2 }));
console.log(JSON.stringify([1, null, 3]));
console.log(JSON.stringify("line\nbreak"));
