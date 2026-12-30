// try/catch/finally and throw with strings and Error objects
function safeDiv(a, b) {
  try {
    if (b === 0) {
      throw new Error("divide by zero");
    }
    return a / b;
  } catch (e) {
    console.log("caught:", e.message);
    return 0;
  }
}
console.log(safeDiv(10, 2));
console.log(safeDiv(5, 0));

try {
  throw "boom";
} catch (err) {
  console.log("string error:", err);
}

let order = [];
try {
  order.push("try");
  throw new Error("fail");
  order.push("never");
} catch (e) {
  order.push("catch:" + e.name);
} finally {
  order.push("finally");
}
console.log(order);

function withFinally() {
  let log = "";
  try {
    log += "a";
  } catch (e) {
    log += "b";
  } finally {
    log += "c";
  }
  return log;
}
console.log(withFinally());

function nested() {
  try {
    try {
      throw new Error("inner");
    } catch (e) {
      throw "wrapped: " + e.message;
    }
  } catch (e2) {
    return "outer " + e2;
  }
}
console.log(nested());

function noFinallyThrow() {
  try {
    throw new Error("x");
  } catch (e) {
    return "handled " + e.message;
  }
  return "unreachable";
}
console.log(noFinallyThrow());
