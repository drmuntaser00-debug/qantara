// switch/case/default, fallthrough, ternary and nested conditionals
function grade(score) {
  let g = "";
  switch (true) {
    case score >= 90:
      g = "A";
      break;
    case score >= 80:
      g = "B";
      break;
    case score >= 70:
      g = "C";
      break;
    default:
      g = "F";
  }
  return g;
}
console.log(grade(95), grade(82), grade(71), grade(40));

function dayType(d) {
  let out = "";
  switch (d) {
    case 1:
    case 7:
      out = "weekend";
      break;
    case 2:
    case 3:
    case 4:
    case 5:
    case 6:
      out = "weekday";
      break;
    default:
      out = "unknown";
  }
  return out;
}
console.log(dayType(1), dayType(3), dayType(7), dayType(9));

let n = 4;
switch (n) {
  case 1:
    console.log("one");
    break;
  case 4:
    console.log("four");
    break;
  default:
    console.log("other");
}

const a = 12;
const label = a % 2 === 0 ? "even" : "odd";
console.log(label, a > 10 ? "big" : "small");
console.log(a > 100 ? "huge" : a > 5 ? "medium" : "tiny");

let fall = "";
switch (2) {
  case 1:
    fall += "a";
  case 2:
    fall += "b";
  case 3:
    fall += "c";
    break;
  case 4:
    fall += "d";
}
console.log(fall);
