// typed classes with accessors, instanceof, bitwise and object helpers
class Rect {
  w: number;
  h: number;

  constructor(w: number, h: number) {
    this.w = w;
    this.h = h;
  }

  get area(): number {
    return this.w * this.h;
  }

  set scale(k: number) {
    this.w = this.w * k;
    this.h = this.h * k;
  }
}

const r = new Rect(2, 3);
console.log(r.area);
r.scale = 2;
console.log(r.area);
console.log(r instanceof Rect, typeof r, typeof r.area);

const bits: number = (5 & 3) | (1 << 4);
console.log(bits, ~5, -8 >>> 1);
const ks: string[] = Object.keys({ p: 1, q: 2 });
console.log(ks, Number.isInteger(4.5));

const point = { x: 1, y: 2 };
console.log(delete point.x, Object.keys(point));
