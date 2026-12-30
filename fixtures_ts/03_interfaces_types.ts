// interfaces and type aliases are parsed and ignored
interface Point {
  x: number;
  y: number;
}

type Vec = { dx: number; dy: number };
type Id = number | string;

interface Named extends Point {
  name: string;
}

const p: Point = { x: 3, y: 4 };
const v: Vec = { dx: 1, dy: 2 };
let id: Id = "abc";
console.log(p.x + v.dx, p.y + v.dy, id);
id = 42;
console.log(id);
console.log(p);
