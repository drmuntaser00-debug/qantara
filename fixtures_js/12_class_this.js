// classes: constructor, methods, fields, this, new, static + extends
class Counter {
  count = 0;
  step = 1;

  constructor(start) {
    this.count = start;
  }

  inc(by) {
    this.count = this.count + by * this.step;
    return this.count;
  }

  value() {
    return this.count;
  }

  static make(start, step) {
    const c = new Counter(start);
    c.step = step;
    return c;
  }
}

const c = new Counter(5);
console.log(c.count, c.step);
console.log(c.inc(1));
console.log(c.inc(2));
console.log(c.value());

const d = Counter.make(0, 5);
d.inc(2);
console.log(d.count, d.value());
console.log(c.count);

class Animal {
  constructor(name) {
    this.name = name;
  }

  speak() {
    return this.name + " makes a sound";
  }
}

class Dog extends Animal {
  breed = "lab";

  speak() {
    return this.name + " barks";
  }
}

const dog = new Dog("Rex");
console.log(dog.name, dog.breed);
console.log(dog.speak());
const an = new Animal("Cat");
console.log(an.speak());
