// getters/setters (classes + object literals), instanceof and typeof
class Person {
  constructor(first, last) {
    this.first = first;
    this.last = last;
  }

  get full() {
    return this.first + " " + this.last;
  }

  set full(value) {
    const parts = value.split(" ");
    this.first = parts[0];
    this.last = parts[1];
  }

  greet() {
    return "hi " + this.full;
  }
}

const p = new Person("Mona", "Ali");
console.log(p.full);
p.full = "Sara Hassan";
console.log(p.first, p.last, p.full);
console.log(p.greet());

class Student extends Person {
  year = 1;

  get label() {
    return this.full + " (" + this.year + ")";
  }
}

const s = new Student("Omar", "Said");
s.year = 3;
console.log(s.label);
console.log(s instanceof Student, s instanceof Person, p instanceof Student);
console.log(
  typeof 1,
  typeof "x",
  typeof true,
  typeof undefined,
  typeof null,
  typeof p,
  typeof p.greet
);

const box = {
  _v: 5,
  get value() {
    return this._v * 2;
  },
  set value(x) {
    this._v = x + 1;
  }
};
console.log(box.value);
box.value = 10;
console.log(box._v, box.value);
