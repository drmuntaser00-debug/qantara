// optional parameters and minimal string/number enums
enum Color {
  Red = "RED",
  Green = "GREEN",
  Blue = "BLUE",
}

enum Level {
  Low,
  Mid = 5,
  High,
}

function greet(name: string, punct?: string): string {
  if (punct === undefined) {
    return "Hello " + name;
  }
  return "Hello " + name + punct;
}

console.log(Color.Red, Color.Green, Color.Blue);
console.log(Level.Low, Level.Mid, Level.High);
console.log(greet("Mona"));
console.log(greet("Mona", "!"));
