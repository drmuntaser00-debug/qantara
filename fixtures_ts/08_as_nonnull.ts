// `as` assertions, non-null `!` and optional interface members
type User = { name: string; age?: number };

interface Box {
  value: string | null;
}

function firstNonEmpty(a: string, b: string): string {
  const pick: string = a!;
  return pick + (b as string);
}

const users: User[] = [{ name: "Ali", age: 30 }, { name: "Sara" }];
const first = users[0]!;
console.log(first.name, first.age);
console.log(firstNonEmpty("hello ", "world"));

const box: Box = { value: null };
const val = box.value;
if (val !== null) {
  console.log(val as string);
} else {
  console.log("empty");
}
